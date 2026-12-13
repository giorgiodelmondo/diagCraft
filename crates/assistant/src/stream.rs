//! A streamed response: the [`Accumulator`] rebuilds the message from the SSE events
//! (`message_start`, `content_block_start` / `_delta` / `_stop`, `message_delta`, `message_stop`,
//! `ping`, `error`; unknown events and fields are ignored), and [`stream_message`] runs one
//! request through a [`Transport`].

use crate::error::{AssistantError, ErrorKind};
use crate::sse::SseParser;
use crate::transport::{HttpRequest, Transport};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};

/// Token usage of one request, or summed over a turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Input tokens processed at full price (the uncached remainder).
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Written to the prompt cache.
    pub cache_creation_input_tokens: u64,
    /// Served from the prompt cache.
    pub cache_read_input_tokens: u64,
}

impl Usage {
    pub fn add(&mut self, o: &Usage) {
        self.input_tokens += o.input_tokens;
        self.output_tokens += o.output_tokens;
        self.cache_creation_input_tokens += o.cache_creation_input_tokens;
        self.cache_read_input_tokens += o.cache_read_input_tokens;
    }

    /// The whole prompt: uncached + cache write + cache read.
    pub fn prompt_tokens(&self) -> u64 {
        self.input_tokens + self.cache_creation_input_tokens + self.cache_read_input_tokens
    }

    pub fn summary(&self) -> String {
        format!(
            "input {} (cache read {}, cache write {}), output {}",
            self.input_tokens, self.cache_read_input_tokens, self.cache_creation_input_tokens, self.output_tokens
        )
    }

    /// Overwrites the fields present in a `usage` object (`message_delta` usage is cumulative).
    fn read(&mut self, u: &Value) {
        let get = |k: &str, field: &mut u64| {
            if let Some(v) = u.get(k).and_then(Value::as_u64) {
                *field = v;
            }
        };
        get("input_tokens", &mut self.input_tokens);
        get("output_tokens", &mut self.output_tokens);
        get("cache_creation_input_tokens", &mut self.cache_creation_input_tokens);
        get("cache_read_input_tokens", &mut self.cache_read_input_tokens);
    }
}

/// What one event changed, for live display.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    None,
    /// Assistant text.
    Text(String),
    /// A thinking summary or progress note.
    Thinking(String),
    /// A tool call began streaming.
    ToolUseStarted {
        id: String,
        name: String,
    },
    /// A server-side fallback: `from` declined, `to` continues.
    Fallback {
        from: String,
        to: String,
    },
    /// `message_stop`.
    Done,
    /// `event: error`.
    Error,
}

/// Rebuilds a message from stream events. Tool inputs are parsed strictly at
/// `content_block_stop` (eager input streaming: the server does not validate them); unparseable
/// input is kept in [`Accumulator::invalid_inputs`] by tool_use id.
#[derive(Debug, Default)]
pub struct Accumulator {
    message: Map<String, Value>,
    blocks: BTreeMap<u64, Value>,
    partial_json: HashMap<u64, String>,
    invalid_inputs: HashMap<String, String>,
    stop_reason: Option<String>,
    stop_details: Option<Value>,
    usage: Usage,
    fallback_served: bool,
    complete: bool,
    error: Option<(String, String)>,
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn append(block: &mut Value, field: &str, text: &str) {
    let mut current = s(&block[field]);
    current.push_str(text);
    block[field] = Value::String(current);
}

impl Accumulator {
    pub fn new() -> Self {
        Accumulator::default()
    }

    /// Applies one event (`event` is the SSE event name, `data` its JSON).
    pub fn apply(&mut self, event: &str, data: &Value) -> Step {
        let kind = data["type"].as_str().unwrap_or(event);
        match kind {
            "message_start" => {
                if let Some(m) = data["message"].as_object() {
                    self.message = m.clone();
                }
                self.usage.read(&data["message"]["usage"]);
                Step::None
            }
            "content_block_start" => self.block_start(data),
            "content_block_delta" => self.block_delta(data),
            "content_block_stop" => {
                self.block_stop(data["index"].as_u64().unwrap_or(0));
                Step::None
            }
            "message_delta" => {
                let delta = &data["delta"];
                if let Some(r) = delta["stop_reason"].as_str() {
                    self.stop_reason = Some(r.to_owned());
                }
                if let Some(d) = delta.get("stop_details").filter(|d| !d.is_null()) {
                    self.stop_details = Some(d.clone());
                }
                let usage = &data["usage"];
                self.usage.read(usage);
                if usage["iterations"].as_array().is_some_and(|its| its.iter().any(|i| i["type"] == "fallback_message"))
                {
                    self.fallback_served = true;
                }
                Step::None
            }
            "message_stop" => {
                self.complete = true;
                Step::Done
            }
            "error" => {
                self.error = Some((s(&data["error"]["type"]), s(&data["error"]["message"])));
                Step::Error
            }
            _ => Step::None, // ping and future events
        }
    }

    fn block_start(&mut self, data: &Value) -> Step {
        let index = data["index"].as_u64().unwrap_or(0);
        let block = data["content_block"].clone();
        let step = match block["type"].as_str() {
            Some("tool_use") => Step::ToolUseStarted { id: s(&block["id"]), name: s(&block["name"]) },
            Some("fallback") => Step::Fallback { from: s(&block["from"]["model"]), to: s(&block["to"]["model"]) },
            _ => Step::None,
        };
        self.blocks.insert(index, block);
        step
    }

    fn block_delta(&mut self, data: &Value) -> Step {
        let index = data["index"].as_u64().unwrap_or(0);
        let delta = &data["delta"];
        let block = self.blocks.entry(index).or_insert_with(|| json!({}));
        match delta["type"].as_str() {
            Some("text_delta") => {
                let text = s(&delta["text"]);
                append(block, "text", &text);
                Step::Text(text)
            }
            Some("thinking_delta") => {
                let text = s(&delta["thinking"]);
                append(block, "thinking", &text);
                Step::Thinking(text)
            }
            Some("signature_delta") => {
                append(block, "signature", &s(&delta["signature"]));
                Step::None
            }
            Some("input_json_delta") => {
                self.partial_json
                    .entry(index)
                    .or_default()
                    .push_str(delta["partial_json"].as_str().unwrap_or_default());
                Step::None
            }
            Some("citations_delta") => {
                if !block["citations"].is_array() {
                    block["citations"] = json!([]);
                }
                if let Some(list) = block["citations"].as_array_mut() {
                    list.push(delta["citation"].clone());
                }
                Step::None
            }
            _ => Step::None,
        }
    }

    fn block_stop(&mut self, index: u64) {
        let Some(block) = self.blocks.get_mut(&index) else { return };
        let Some(raw) = self.partial_json.remove(&index) else { return };
        if raw.trim().is_empty() {
            if block.get("input").is_none() {
                block["input"] = json!({});
            }
            return;
        }
        match serde_json::from_str::<Value>(&raw) {
            Ok(v @ Value::Object(_)) => block["input"] = v,
            _ => {
                if block["type"] == "tool_use" {
                    self.invalid_inputs.insert(s(&block["id"]), raw);
                }
                block["input"] = json!({});
            }
        }
    }

    /// The message: `{id, model, role, content, stop_reason, stop_details?, usage}`.
    pub fn message(&self) -> Value {
        let mut m = self.message.clone();
        m.insert("role".into(), "assistant".into());
        m.insert("content".into(), Value::Array(self.content()));
        m.insert("stop_reason".into(), self.stop_reason.clone().map_or(Value::Null, Value::String));
        if let Some(d) = &self.stop_details {
            m.insert("stop_details".into(), d.clone());
        }
        m.insert(
            "usage".into(),
            json!({
                "input_tokens": self.usage.input_tokens,
                "output_tokens": self.usage.output_tokens,
                "cache_creation_input_tokens": self.usage.cache_creation_input_tokens,
                "cache_read_input_tokens": self.usage.cache_read_input_tokens,
            }),
        );
        Value::Object(m)
    }

    /// The content blocks in index order.
    pub fn content(&self) -> Vec<Value> {
        self.blocks.values().cloned().collect()
    }

    pub fn stop_reason(&self) -> Option<&str> {
        self.stop_reason.as_deref()
    }

    pub fn stop_details(&self) -> Option<&Value> {
        self.stop_details.as_ref()
    }

    pub fn usage(&self) -> Usage {
        self.usage
    }

    /// The model that produced the message (a fallback model after a server-side fallback).
    pub fn model(&self) -> Option<&str> {
        self.message.get("model").and_then(Value::as_str)
    }

    /// Whether a fallback model served the message (`usage.iterations` has a `fallback_message`).
    pub fn fallback_served(&self) -> bool {
        self.fallback_served
    }

    /// `message_stop` was received.
    pub fn complete(&self) -> bool {
        self.complete
    }

    /// The `event: error` of the stream: `(type, message)`.
    pub fn error(&self) -> Option<(&str, &str)> {
        self.error.as_ref().map(|(t, m)| (t.as_str(), m.as_str()))
    }

    /// Tool inputs that were not a JSON object, by tool_use id (the raw text).
    pub fn invalid_inputs(&self) -> &HashMap<String, String> {
        &self.invalid_inputs
    }
}

/// The most of an error body that is read.
const MAX_ERROR_BODY: u64 = 64 * 1024;

/// Sends `request` and reads the stream, calling `on_step` for each event. Checks `cancel` after
/// every read. `Ok` only for a complete message (`message_stop`, no `error` event).
pub fn stream_message(
    http: &dyn Transport,
    request: &HttpRequest,
    cancel: &AtomicBool,
    on_step: &mut dyn FnMut(Step),
) -> Result<Accumulator, AssistantError> {
    let cancelled = || AssistantError::new(ErrorKind::Cancelled, "stopped");
    let response = http.post(request).map_err(AssistantError::network)?;
    if response.status != 200 {
        let mut body = Vec::new();
        // A failed read leaves what was read: the status alone classifies the error.
        let _ = response.body.take(MAX_ERROR_BODY).read_to_end(&mut body);
        return Err(AssistantError::from_response(response.status, &body));
    }
    let mut reader = response.body;
    let mut sse = SseParser::new();
    let mut acc = Accumulator::new();
    let mut buf = vec![0u8; 16 * 1024];
    while !acc.complete() {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(AssistantError::network(format!("the stream broke: {e}"))),
        };
        for ev in sse.feed(&buf[..n]) {
            let Ok(data) = serde_json::from_str::<Value>(&ev.data) else { continue };
            let step = acc.apply(&ev.event, &data);
            if step != Step::None {
                on_step(step);
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    if let Some((kind, message)) = acc.error() {
        return Err(AssistantError::from_stream(kind, message));
    }
    if !acc.complete() {
        return Err(AssistantError::new(ErrorKind::Incomplete, "the stream ended before message_stop"));
    }
    Ok(acc)
}
