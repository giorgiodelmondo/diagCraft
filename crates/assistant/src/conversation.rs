//! The conversation (the `messages` array) and what a response does to it: refusals discard the
//! partial output, tool calls are checked (strict JSON, then the tool's schema) and answered in
//! one user message, a cut-off tool call is answered with an error so the history stays valid,
//! and after a mid-output server-side fallback the blocks before the fallback boundary are echoed
//! as the docs require. History is append-only except for [`Conversation::trim`] at the start of
//! a turn.

use crate::error::{AssistantError, ErrorKind};
use crate::stream::{Accumulator, Usage};
use diagcraft_tools::schema;
use diagcraft_tools::{Block, ToolError, ToolResult, TurnChanges};
use serde_json::{Value, json};

/// Messages kept before old turns are dropped.
pub const MAX_MESSAGES: usize = 200;
/// Images (screenshots) kept in the history; older ones become a short text.
pub const MAX_IMAGES: usize = 3;

/// One tool call the model asked for, checked and ready to run.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolUse {
    pub id: String,
    pub name: String,
    /// A JSON object that matched the tool's schema.
    pub input: Value,
}

/// The answer to one tool call: a `tool_result` block's content.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolOutcome {
    /// The tool_use id it answers.
    pub id: String,
    pub name: String,
    pub is_error: bool,
    /// A string, or an array of content blocks (text, image).
    pub content: Value,
    /// A short line for the panel.
    pub summary: String,
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut s: String = text.chars().take(max).collect();
    s.push('…');
    s
}

impl ToolOutcome {
    /// The outcome of running `call` with diagcraft-tools.
    pub fn from_result(call: &ToolUse, outcome: &Result<ToolResult, ToolError>) -> ToolOutcome {
        match outcome {
            Ok(r) => {
                let blocks = r.content();
                let content = match blocks.as_slice() {
                    [Block::Text(text)] => Value::String(text.clone()),
                    _ => Value::Array(blocks.iter().map(Block::to_anthropic).collect()),
                };
                let summary = shorten(&r.data.to_string(), 160);
                ToolOutcome { id: call.id.clone(), name: call.name.clone(), is_error: false, content, summary }
            }
            Err(e) => ToolOutcome {
                id: call.id.clone(),
                name: call.name.clone(),
                is_error: true,
                content: Value::String(e.text()),
                summary: e.to_string(),
            },
        }
    }

    /// An error answer (`is_error: true`) with `text` as its content.
    pub fn error(id: &str, name: &str, text: impl Into<String>) -> ToolOutcome {
        let text = text.into();
        ToolOutcome {
            id: id.to_owned(),
            name: name.to_owned(),
            is_error: true,
            summary: shorten(&text, 160),
            content: Value::String(text),
        }
    }

    /// The `tool_result` block.
    pub fn to_block(&self) -> Value {
        let mut b = json!({ "type": "tool_result", "tool_use_id": self.id, "content": self.content });
        if self.is_error {
            b["is_error"] = Value::Bool(true);
        }
        b
    }
}

/// Why a turn ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// The model finished (`end_turn`).
    EndTurn,
    /// `max_tokens`: the reply was cut off.
    MaxTokens,
    StopSequence,
    /// The request was declined (`refusal`); see [`TurnEnd::refusal`].
    Refusal,
    /// Stopped by the user.
    Stopped,
    /// The request failed (an [`crate::Event::Error`] came first).
    Error,
    /// More tool round trips than [`crate::Config::max_steps`].
    MaxSteps,
    /// Another stop reason (e.g. `pause_turn` after too many resumes).
    Other(String),
}

/// Details of a refusal (`stop_details`; informational, may be missing).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refusal {
    /// `cyber`, `bio`, `frontier_llm`, `reasoning_extraction`, `general_harms`, ...
    pub category: Option<String>,
    pub explanation: Option<String>,
    /// A model to retry on directly, when the fallback could not run.
    pub recommended_model: Option<String>,
}

impl Refusal {
    fn from_details(details: Option<&Value>) -> Refusal {
        let get = |k: &str| details.and_then(|d| d[k].as_str()).map(str::to_owned);
        Refusal {
            category: get("category"),
            explanation: get("explanation"),
            recommended_model: get("recommended_model"),
        }
    }

    /// A message for the user.
    pub fn message(&self) -> String {
        match &self.category {
            Some(c) => format!("Claude declined this request ({c})."),
            None => "Claude declined this request.".to_owned(),
        }
    }
}

/// How a turn ended.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurnEnd {
    pub stop: Option<StopReason>,
    /// Summed over the turn's requests.
    pub usage: Usage,
    pub refusal: Option<Refusal>,
    /// The model that produced the last response (a fallback model after a fallback).
    pub model: Option<String>,
    /// Whether a server-side fallback model served a response of the turn.
    pub fallback_served: bool,
    /// What the turn changed in the drawing (filled by the editor side: [`crate::AssistantSession`],
    /// [`crate::HeadlessAssistant`]; empty from a bare [`crate::Assistant`]).
    pub changes: TurnChanges,
}

impl TurnEnd {
    pub fn stop_reason(&self) -> StopReason {
        self.stop.clone().unwrap_or(StopReason::Error)
    }
}

/// What a response does to the conversation.
pub(crate) enum Response {
    /// Declined: nothing was added.
    Refusal(Refusal),
    /// The turn is over.
    Done(StopReason),
    /// `max_tokens` cut a tool call: answered with errors, the turn is over.
    Truncated,
    /// `pause_turn`: send the request again as it is.
    Pause,
    /// Tool calls to answer.
    Tools(Calls),
}

/// The tool calls of a response.
pub(crate) struct Calls {
    /// To be executed.
    pub run: Vec<ToolUse>,
    /// Already answered (invalid input).
    pub rejected: Vec<ToolOutcome>,
    /// Every tool_use id of the response, in order.
    pub order: Vec<String>,
}

/// The conversation: the `messages` of the next request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conversation {
    messages: Vec<Value>,
}

impl Conversation {
    pub fn new() -> Self {
        Conversation::default()
    }

    pub fn messages(&self) -> &[Value] {
        &self.messages
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
    }

    /// Adds the user's message: the drawing context (if any) then the text. Joins a user message
    /// left without an answer (after a refusal or a stop).
    pub(crate) fn push_user(&mut self, text: &str, context: Option<&str>) {
        let mut blocks = Vec::new();
        if let Some(c) = context.filter(|c| !c.trim().is_empty()) {
            blocks.push(json!({ "type": "text", "text": format!("<drawing_context>\n{c}\n</drawing_context>") }));
        }
        blocks.push(json!({ "type": "text", "text": text }));
        self.push_user_blocks(blocks);
    }

    fn push_user_blocks(&mut self, blocks: Vec<Value>) {
        if let Some(last) = self.messages.last_mut().filter(|m| m["role"] == "user")
            && let Some(content) = last.get_mut("content").and_then(Value::as_array_mut)
        {
            content.extend(blocks);
            return;
        }
        self.messages.push(json!({ "role": "user", "content": blocks }));
    }

    /// Answers tool calls: every result of a response in one user message, in `order`.
    pub(crate) fn push_tool_results(&mut self, order: &[String], outcomes: &[ToolOutcome]) {
        let blocks: Vec<Value> = order
            .iter()
            .map(|id| match outcomes.iter().find(|o| &o.id == id) {
                Some(o) => o.to_block(),
                None => ToolOutcome::error(id, "", "not executed").to_block(),
            })
            .collect();
        if !blocks.is_empty() {
            self.push_user_blocks(blocks);
        }
    }

    /// Bounds the history before a new turn: at most [`MAX_MESSAGES`] messages starting at a
    /// user message that is not only tool results, at most [`MAX_IMAGES`] images. An edit makes
    /// earlier thinking blocks invalid, so they are dropped too (once; the cache rebuilds).
    pub(crate) fn trim(&mut self) -> bool {
        let before = self.messages.len();
        if self.messages.len() > MAX_MESSAGES {
            let excess = self.messages.len() - MAX_MESSAGES;
            self.messages.drain(..excess);
        }
        while self.messages.first().is_some_and(|m| !starts_a_turn(m)) {
            self.messages.remove(0);
        }
        let mut edited = self.messages.len() != before;
        edited |= drop_old_images(&mut self.messages, MAX_IMAGES);
        if edited {
            for m in self.messages.iter_mut().filter(|m| m["role"] == "assistant") {
                if let Some(content) = m.get_mut("content").and_then(Value::as_array_mut) {
                    content.retain(|b| !matches!(b["type"].as_str(), Some("thinking" | "redacted_thinking")));
                }
            }
            self.messages.retain(|m| m["role"] != "assistant" || m["content"].as_array().is_none_or(|c| !c.is_empty()));
        }
        edited
    }

    /// Applies a complete response. `tools` are the Messages API tool definitions (their schemas
    /// check the inputs).
    pub(crate) fn apply(&mut self, acc: &Accumulator, tools: &[Value]) -> Response {
        let stop = acc.stop_reason().unwrap_or("end_turn").to_owned();
        if stop == "refusal" {
            // Discard the partial output: the conversation ends with the user's message.
            return Response::Refusal(Refusal::from_details(acc.stop_details()));
        }
        let content = sanitize_fallback(acc.content());
        let calls: Vec<&Value> = content.iter().filter(|b| b["type"] == "tool_use").collect();
        let (run, rejected, order) = check_calls(&calls, acc, tools);
        if !content.is_empty() {
            self.messages.push(json!({ "role": "assistant", "content": content }));
        }
        match stop.as_str() {
            "pause_turn" => Response::Pause,
            "tool_use" if !order.is_empty() => Response::Tools(Calls { run, rejected, order }),
            _ if !order.is_empty() => {
                // e.g. max_tokens cut a tool call: never run it, but answer every tool_use.
                let outcomes: Vec<ToolOutcome> = calls
                    .iter()
                    .map(|b| {
                        ToolOutcome::error(
                            b["id"].as_str().unwrap_or_default(),
                            b["name"].as_str().unwrap_or_default(),
                            format!("not executed: the response stopped ({stop})"),
                        )
                    })
                    .collect();
                self.push_tool_results(&order, &outcomes);
                if stop == "max_tokens" { Response::Truncated } else { Response::Done(stop_reason(&stop)) }
            }
            _ => Response::Done(stop_reason(&stop)),
        }
    }
}

fn stop_reason(stop: &str) -> StopReason {
    match stop {
        "end_turn" => StopReason::EndTurn,
        "max_tokens" => StopReason::MaxTokens,
        "stop_sequence" => StopReason::StopSequence,
        "refusal" => StopReason::Refusal,
        other => StopReason::Other(other.to_owned()),
    }
}

/// A user message that begins a turn (has something other than tool results).
fn starts_a_turn(m: &Value) -> bool {
    m["role"] == "user" && m["content"].as_array().is_some_and(|c| c.iter().any(|b| b["type"] != "tool_result"))
}

/// Replaces all but the newest `keep` images inside tool results with a text block.
fn drop_old_images(messages: &mut [Value], keep: usize) -> bool {
    let mut seen = 0;
    let mut changed = false;
    for m in messages.iter_mut().rev() {
        // `get_mut`, not `[]`: indexing a missing key mutably would insert a null.
        let Some(content) = m.get_mut("content").and_then(Value::as_array_mut) else { continue };
        for block in content.iter_mut().rev() {
            let Some(inner) = block.get_mut("content").and_then(Value::as_array_mut) else { continue };
            for b in inner.iter_mut().rev() {
                if b["type"] == "image" {
                    seen += 1;
                    if seen > keep {
                        *b = json!({ "type": "text", "text": "[older screenshot removed]" });
                        changed = true;
                    }
                }
            }
        }
    }
    changed
}

/// After a mid-output server-side fallback, the blocks before the last `fallback` block are
/// echoed without thinking, tool_use and other model-internal blocks; the fallback block stays
/// where it is.
fn sanitize_fallback(content: Vec<Value>) -> Vec<Value> {
    let Some(last) = content.iter().rposition(|b| b["type"] == "fallback") else { return content };
    content
        .into_iter()
        .enumerate()
        .filter(|(i, b)| *i >= last || matches!(b["type"].as_str(), Some("text" | "fallback")))
        .map(|(_, b)| b)
        .collect()
}

/// Checks the tool calls of a response: input that was not a JSON object is answered with
/// `{"INVALID_JSON": raw}`, input that does not match the tool's schema with the schema error;
/// the rest is to be run.
fn check_calls(calls: &[&Value], acc: &Accumulator, tools: &[Value]) -> (Vec<ToolUse>, Vec<ToolOutcome>, Vec<String>) {
    let mut run = Vec::new();
    let mut rejected = Vec::new();
    let mut order = Vec::new();
    for b in calls {
        let id = b["id"].as_str().unwrap_or_default().to_owned();
        let name = b["name"].as_str().unwrap_or_default().to_owned();
        order.push(id.clone());
        if let Some(raw) = acc.invalid_inputs().get(&id) {
            rejected.push(ToolOutcome::error(&id, &name, json!({ "INVALID_JSON": raw }).to_string()));
            continue;
        }
        let input = if b["input"].is_null() { json!({}) } else { b["input"].clone() };
        let def = tools
            .iter()
            .find(|t| t["name"] == name.as_str())
            .or_else(|| tools.iter().find(|t| t["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(&name))));
        if let Some(def) = def
            && let Err(e) = schema::validate(&input, &def["input_schema"])
        {
            rejected.push(ToolOutcome::error(&id, &name, ToolError::invalid(e).text()));
            continue;
        }
        // An unknown name is answered by the tool set (with the list of tools).
        run.push(ToolUse { id, name, input });
    }
    (run, rejected, order)
}

/// The error a turn ends with when it ran out of steps.
pub(crate) fn max_steps_error(steps: u32) -> AssistantError {
    AssistantError::new(ErrorKind::MaxSteps, format!("Stopped after {steps} tool steps."))
}
