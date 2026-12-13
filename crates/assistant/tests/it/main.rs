//! Integration tests of diagcraft-assistant: the assistant cases of lDiagrams
//! `tests/test_ai.cpp` (sseParser, accumulatorToolInput, assistantToolLoop,
//! assistantInvalidJsonAndRefusal, assistantHttpError, apiKeyNeverLeaks, credentialsAndMask,
//! onboardingStateMachine) and more, against a fake transport that replays recorded SSE streams.
//! Nothing here calls the real API or touches the real keychain.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cognitive_complexity,
    reason = "test helpers fail loudly; scenario tests are long"
)]

mod credentials;
mod leaks;
mod loop_edge;
mod onboarding;
mod stream;
mod tool_loop;

use diagcraft_assistant::{
    ApiKey, AssistantSession, Event, HttpRequest, HttpResponse, Transport, TurnEnd, assistant_toolset,
};
use diagcraft_engine::Editor;
use diagcraft_library::{Catalog, LibraryKind};
use diagcraft_tools::ToolSet;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ fake HTTP layer

/// A canned response.
#[derive(Clone, Debug, Default)]
pub struct Canned {
    pub status: u16,
    pub body: Vec<u8>,
    pub network_error: Option<String>,
    /// A pause before each chunk (a slow stream).
    pub delay: Duration,
}

impl Canned {
    pub fn ok(body: impl Into<Vec<u8>>) -> Canned {
        Canned { status: 200, body: body.into(), ..Canned::default() }
    }

    pub fn status(status: u16, body: &str) -> Canned {
        Canned { status, body: body.as_bytes().to_vec(), ..Canned::default() }
    }

    pub fn network(error: &str) -> Canned {
        Canned { network_error: Some(error.into()), ..Canned::default() }
    }
}

/// Delivers the body in small uneven chunks (exercises the SSE parser across reads).
struct ChunkReader {
    data: Vec<u8>,
    at: usize,
    delay: Duration,
}

impl Read for ChunkReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.data.len() {
            return Ok(0);
        }
        std::thread::sleep(self.delay);
        let n = 37.min(buf.len()).min(self.data.len() - self.at);
        buf[..n].copy_from_slice(&self.data[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// Replays canned responses in order and records the requests.
#[derive(Default)]
pub struct FakeTransport {
    queue: Mutex<VecDeque<Canned>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl FakeTransport {
    pub fn new(responses: Vec<Canned>) -> Arc<FakeTransport> {
        Arc::new(FakeTransport { queue: Mutex::new(responses.into()), requests: Mutex::default() })
    }

    pub fn push(&self, c: Canned) {
        self.queue.lock().unwrap().push_back(c);
    }

    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().unwrap().clone()
    }

    /// Request `i`'s body as JSON.
    pub fn json(&self, i: usize) -> Value {
        serde_json::from_slice(&self.requests.lock().unwrap()[i].body).unwrap()
    }
}

impl Transport for FakeTransport {
    fn post(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.requests.lock().unwrap().push(request.clone());
        let c = self.queue.lock().unwrap().pop_front().unwrap_or_else(|| {
            Canned::status(500, r#"{"type":"error","error":{"type":"api_error","message":"no canned response"}}"#)
        });
        if let Some(e) = c.network_error {
            return Err(e);
        }
        Ok(HttpResponse { status: c.status, body: Box::new(ChunkReader { data: c.body, at: 0, delay: c.delay }) })
    }
}

// ------------------------------------------------------------------ SSE streams

/// A recorded stream from `tests/it/fixtures`.
pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/it/fixtures")).join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn event(out: &mut String, name: &str, data: &Value) {
    out.push_str(&format!("event: {name}\ndata: {data}\n\n"));
}

/// Usage of a built stream.
#[derive(Clone, Copy)]
pub struct U {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
}

pub const U0: U = U { input: 100, output: 20, cache_read: 0 };

/// A stream for a message with `blocks` (text / thinking / tool_use / fallback; a tool_use may
/// carry `"raw"`, its input JSON text as streamed), as the API sends it.
pub fn sse(stop_reason: &str, blocks: &[Value], u: U) -> Vec<u8> {
    let mut s = String::new();
    event(
        &mut s,
        "message_start",
        &json!({"type": "message_start", "message": {
            "id": "msg_01", "type": "message", "role": "assistant", "model": "claude-sonnet-5-5",
            "content": [], "stop_reason": null, "stop_sequence": null,
            "usage": {"input_tokens": u.input, "cache_read_input_tokens": u.cache_read,
                      "cache_creation_input_tokens": 0, "output_tokens": 1}}}),
    );
    s.push_str(": keep-alive comment\n\n");
    event(&mut s, "ping", &json!({"type": "ping"}));
    for (i, b) in blocks.iter().enumerate() {
        block_events(&mut s, i, b);
    }
    let mut delta = json!({"stop_reason": stop_reason, "stop_sequence": null});
    if stop_reason == "refusal" {
        delta["stop_details"] = json!({"type": "refusal", "category": "cyber", "explanation": null});
    }
    event(
        &mut s,
        "message_delta",
        &json!({"type": "message_delta", "delta": delta, "usage": {"output_tokens": u.output}}),
    );
    event(&mut s, "message_stop", &json!({"type": "message_stop"}));
    s.into_bytes()
}

fn block_events(s: &mut String, i: usize, b: &Value) {
    let start = |s: &mut String, block: Value| {
        event(s, "content_block_start", &json!({"type": "content_block_start", "index": i, "content_block": block}));
    };
    let delta = |s: &mut String, d: Value| {
        event(s, "content_block_delta", &json!({"type": "content_block_delta", "index": i, "delta": d}));
    };
    match b["type"].as_str().unwrap() {
        "text" => {
            start(s, json!({"type": "text", "text": ""}));
            let t: Vec<char> = b["text"].as_str().unwrap().chars().collect();
            let cut = t.len().min(5);
            delta(s, json!({"type": "text_delta", "text": t[..cut].iter().collect::<String>()}));
            delta(s, json!({"type": "text_delta", "text": t[cut..].iter().collect::<String>()}));
        }
        "thinking" => {
            start(s, json!({"type": "thinking", "thinking": "", "signature": ""}));
            delta(s, json!({"type": "thinking_delta", "thinking": b["thinking"]}));
            delta(s, json!({"type": "signature_delta", "signature": "EqQBCkgIARABGAIiQL=="}));
        }
        "tool_use" => {
            start(s, json!({"type": "tool_use", "id": b["id"], "name": b["name"], "input": {}}));
            let raw = b["raw"].as_str().map_or_else(|| b["input"].to_string(), str::to_owned);
            let chars: Vec<char> = raw.chars().collect();
            for chunk in chars.chunks(7) {
                delta(s, json!({"type": "input_json_delta", "partial_json": chunk.iter().collect::<String>()}));
            }
        }
        _ => start(s, b.clone()),
    }
    event(s, "content_block_stop", &json!({"type": "content_block_stop", "index": i}));
}

pub fn text(t: &str) -> Value {
    json!({"type": "text", "text": t})
}

pub fn tool_use(id: &str, name: &str, input: Value) -> Value {
    json!({"type": "tool_use", "id": id, "name": name, "input": input})
}

pub const AUTH_ERROR: &str =
    r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"},"request_id":"req_011"}"#;

// ------------------------------------------------------------------ editor side

/// The repository's built-in libraries (loaded once).
pub fn catalog() -> Arc<Catalog> {
    static CATALOG: OnceLock<Arc<Catalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            let mut cat = Catalog::new();
            let mut errors = Vec::new();
            let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libs"));
            cat.load_root(&root, LibraryKind::Builtin, &mut errors);
            Arc::new(cat)
        })
        .clone()
}

pub fn tools() -> ToolSet {
    assistant_toolset(catalog())
}

pub fn key(k: &str) -> ApiKey {
    ApiKey::new(k).unwrap()
}

/// Pumps `session` until the turn is done; returns every event.
pub fn run_until_done(session: &mut AssistantSession, editor: &mut Editor, tools: &ToolSet) -> (Vec<Event>, TurnEnd) {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut all = Vec::new();
    while Instant::now() < deadline {
        for e in session.pump(editor, tools) {
            if let Event::TurnDone(end) = &e {
                let end = end.clone();
                all.push(e);
                return (all, end);
            }
            all.push(e);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the turn did not finish: {all:?}");
}

/// The streamed assistant text of `events`.
pub fn streamed_text(events: &[Event]) -> String {
    events.iter().filter_map(|e| if let Event::TextDelta(t) = e { Some(t.as_str()) } else { None }).collect()
}
