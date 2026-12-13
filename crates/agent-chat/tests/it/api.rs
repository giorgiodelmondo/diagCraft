//! The API backend behind the same seam: its tool calls pass the chat's gate and join the
//! message's undo step. A fake transport answers; nothing reaches the network.

use crate::{start_context, tools};
use diagcraft_agent_chat::{ApiBackend, Chat, ChatBackend, ChatSettings, ContextKind, State};
use diagcraft_assistant::{ApiKey, HttpRequest, HttpResponse, Transport};
use diagcraft_engine::Editor;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct FakeTransport(Mutex<VecDeque<Vec<u8>>>);

impl Transport for FakeTransport {
    fn post(&self, _request: &HttpRequest) -> Result<HttpResponse, String> {
        let body = self.0.lock().unwrap().pop_front().ok_or("no canned response")?;
        Ok(HttpResponse { status: 200, body: Box::new(std::io::Cursor::new(body)) })
    }
}

fn event(out: &mut String, name: &str, data: &Value) {
    out.push_str(&format!("event: {name}\ndata: {data}\n\n"));
}

/// A stream of one message with `blocks` (text or tool_use), as the API sends it.
fn sse(stop: &str, blocks: &[Value]) -> Vec<u8> {
    let mut s = String::new();
    event(
        &mut s,
        "message_start",
        &json!({"type": "message_start", "message": {"id": "m", "type": "message", "role": "assistant",
        "model": "claude-sonnet-5-5", "content": [], "stop_reason": null, "usage": {"input_tokens": 1, "output_tokens": 1}}}),
    );
    for (i, b) in blocks.iter().enumerate() {
        let start = |s: &mut String, block: Value| {
            event(
                s,
                "content_block_start",
                &json!({"type": "content_block_start", "index": i, "content_block": block}),
            );
        };
        if b["type"] == "text" {
            start(&mut s, json!({"type": "text", "text": ""}));
            event(
                &mut s,
                "content_block_delta",
                &json!({"type": "content_block_delta", "index": i, "delta": {"type": "text_delta", "text": b["text"]}}),
            );
        } else {
            start(&mut s, json!({"type": "tool_use", "id": b["id"], "name": b["name"], "input": {}}));
            event(
                &mut s,
                "content_block_delta",
                &json!({"type": "content_block_delta", "index": i, "delta": {"type": "input_json_delta", "partial_json": b["input"].to_string()}}),
            );
        }
        event(&mut s, "content_block_stop", &json!({"type": "content_block_stop", "index": i}));
    }
    event(
        &mut s,
        "message_delta",
        &json!({"type": "message_delta", "delta": {"stop_reason": stop}, "usage": {"output_tokens": 2}}),
    );
    event(&mut s, "message_stop", &json!({"type": "message_stop"}));
    s.into_bytes()
}

#[test]
fn the_api_backends_tool_calls_pass_the_gate_and_undo_as_one_step() {
    let tools = tools();
    let replies = vec![
        sse(
            "tool_use",
            &[
                json!({"type": "tool_use", "id": "a", "name": "add_shape", "input": {"kind": "rectangle", "x": 40, "y": 40}}),
                json!({"type": "tool_use", "id": "b", "name": "add_shape", "input": {"kind": "ellipse", "x": 90, "y": 40}}),
            ],
        ),
        sse("end_turn", &[json!({"type": "text", "text": "Two shapes."})]),
    ];
    let http: Arc<dyn Transport> = Arc::new(FakeTransport(Mutex::new(replies.into())));
    let (mut ctx, _) = start_context("api");
    let mut chat = Chat::new();
    ctx.tools = chat.tool_sender();
    let backend = ApiBackend::start(http, ApiKey::new("sk-ant-api03-test").unwrap(), tools.anthropic_tools(true), ctx);
    assert_eq!(backend.context_kind(), ContextKind::Full);
    let mut editor = Editor::default();
    let settings = ChatSettings::default();
    chat.connect(&mut editor, Box::new(backend), "api");
    chat.pump(&mut editor, &tools, &settings);
    assert_eq!(chat.state(), State::Ready);
    assert!(!chat.models().0.is_empty());
    let parts = chat.prompt_parts(&mut editor, &tools, &settings, "two shapes");
    assert!(chat.send(&mut editor, "two shapes", parts));
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut status = None;
    while status.is_none() {
        assert!(Instant::now() < deadline, "the message did not end: {:?}", chat.items());
        status = chat.pump(&mut editor, &tools, &settings).status;
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(status.unwrap().contains("added 2"));
    assert_eq!(editor.session.document().pages[0].shapes.len(), 2);
    assert!(editor.undo());
    assert_eq!(editor.session.document().pages[0].shapes.len(), 0, "one undo step");
    chat.disconnect(&mut editor);
}
