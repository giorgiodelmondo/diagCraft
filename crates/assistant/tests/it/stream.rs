//! The SSE parser and the message accumulator (lDiagrams `sseParser`, `accumulatorToolInput`).

use crate::{Canned, FakeTransport, U, fixture, key, sse, text, tool_use};
use diagcraft_assistant::sse::{SseEvent, SseParser};
use diagcraft_assistant::{Accumulator, Config, ErrorKind, Step, stream_message};
use serde_json::json;
use std::sync::atomic::AtomicBool;

fn accumulate(bytes: &[u8]) -> (Accumulator, Vec<Step>) {
    let mut p = SseParser::new();
    let mut acc = Accumulator::new();
    let mut steps = Vec::new();
    // byte-sized reads: events split anywhere
    for b in bytes {
        for ev in p.feed(std::slice::from_ref(b)) {
            steps.push(acc.apply(&ev.event, &serde_json::from_str(&ev.data).unwrap()));
        }
    }
    (acc, steps)
}

#[test]
fn sse_parser() {
    let stream = b"event: a\r\ndata: {\"x\":1}\r\n\r\n: comment\n\nevent: b\ndata: line1\ndata: line2\n\ndata:nospace\n\nevent: c\rdata: cr\r\r\n";
    let mut p = SseParser::new();
    let mut all = Vec::new();
    for b in stream {
        all.extend(p.feed(std::slice::from_ref(b)));
    }
    let ev = |e: &str, d: &str| SseEvent { event: e.into(), data: d.into() };
    assert_eq!(all, vec![ev("a", "{\"x\":1}"), ev("b", "line1\nline2"), ev("", "nospace"), ev("c", "cr")]);
    // the same stream in one piece
    assert_eq!(SseParser::new().feed(stream).len(), 4);
}

#[test]
fn accumulator_tool_input() {
    let s = sse(
        "tool_use",
        &[
            json!({"type": "thinking", "thinking": "plan"}),
            text("Placing parts."),
            tool_use("toolu_1", "search_symbols", json!({"query": "op amp"})),
        ],
        U { input: 1000, output: 50, cache_read: 900 },
    );
    let (acc, steps) = accumulate(&s);
    assert!(acc.complete());
    assert_eq!(acc.stop_reason(), Some("tool_use"));
    let content = acc.content();
    assert_eq!(content.len(), 3);
    assert_eq!(content[0]["thinking"], "plan");
    assert_eq!(content[0]["signature"], "EqQBCkgIARABGAIiQL==");
    assert_eq!(content[1]["text"], "Placing parts.");
    assert_eq!(content[2]["input"], json!({"query": "op amp"}));
    let u = acc.usage();
    assert_eq!((u.input_tokens, u.cache_read_input_tokens, u.output_tokens), (1000, 900, 50));
    assert!(acc.invalid_inputs().is_empty());
    assert!(steps.contains(&Step::ToolUseStarted { id: "toolu_1".into(), name: "search_symbols".into() }));
    assert!(steps.contains(&Step::Thinking("plan".into())));
    assert_eq!(acc.message()["stop_reason"], "tool_use");
    assert_eq!(acc.model(), Some("claude-sonnet-5-5"));
}

#[test]
fn recorded_tool_use_stream_with_crlf() {
    let (acc, _) = accumulate(&fixture("tool_use_thinking.sse"));
    assert!(acc.complete());
    let content = acc.content();
    assert_eq!(content[0]["type"], "thinking");
    assert_eq!(content[0]["signature"], "ErUBCkYIBBgCIkB");
    assert_eq!(content[2]["input"], json!({"query": "resistor", "limit": 3}));
    assert_eq!(acc.usage().cache_creation_input_tokens, 5120);
    assert_eq!(acc.usage().output_tokens, 89);
}

#[test]
fn invalid_tool_input_is_recorded_not_parsed_leniently() {
    let mut broken = tool_use("toolu_x", "add_shape", json!({}));
    broken["raw"] = json!("{\"x\": 10, \"text\": \"unterminated");
    let mut array = tool_use("toolu_y", "add_shape", json!({}));
    array["raw"] = json!("[1, 2]");
    let (acc, _) = accumulate(&sse("tool_use", &[broken, array], crate::U0));
    assert_eq!(acc.invalid_inputs()["toolu_x"], "{\"x\": 10, \"text\": \"unterminated");
    assert_eq!(acc.invalid_inputs()["toolu_y"], "[1, 2]", "input must be an object");
    assert_eq!(acc.content()[0]["input"], json!({}));
}

#[test]
fn fallback_block_and_served_by() {
    let (acc, steps) = accumulate(&fixture("fallback_midstream.sse"));
    assert!(steps.contains(&Step::Fallback { from: "claude-sonnet-5-5".into(), to: "claude-sonnet-5".into() }));
    assert!(acc.fallback_served());
    assert_eq!(acc.content()[2]["type"], "fallback");
}

#[test]
fn unknown_events_and_fields_are_ignored() {
    let mut s = String::from_utf8(sse("end_turn", &[text("ok")], crate::U0)).unwrap();
    s = s.replace("event: ping", "event: future_event\ndata: {\"type\":\"future_event\",\"x\":1}\n\nevent: ping");
    let (acc, _) = accumulate(s.as_bytes());
    assert!(acc.complete());
    assert_eq!(acc.content(), vec![json!({"type": "text", "text": "ok"})]);
}

#[test]
fn stream_errors() {
    let cancel = AtomicBool::new(false);
    let config = Config::default();
    let req = config.http_request(&key("k-0000"), &json!({}));
    // an error event inside a 200 stream
    let http = FakeTransport::new(vec![Canned::ok(fixture("overloaded_midstream.sse"))]);
    let mut texts = Vec::new();
    let e = stream_message(&*http, &req, &cancel, &mut |s| texts.push(s)).unwrap_err();
    assert_eq!((e.kind, e.status), (ErrorKind::Overloaded, 529));
    assert!(e.retryable());
    assert_eq!(texts, vec![Step::Text("Let me".into()), Step::Error]);
    // a stream cut before message_stop
    let full = sse("end_turn", &[text("hello")], crate::U0);
    let http = FakeTransport::new(vec![Canned::ok(full[..full.len() / 2].to_vec())]);
    let e = stream_message(&*http, &req, &cancel, &mut |_| {}).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Incomplete);
    // HTTP errors carry the API's error type
    let http = FakeTransport::new(vec![Canned::status(
        429,
        r#"{"type":"error","error":{"type":"rate_limit_error","message":"slow down","details":{"error_code":"enforced_spend_limit_reached"}}}"#,
    )]);
    let e = stream_message(&*http, &req, &cancel, &mut |_| {}).unwrap_err();
    assert_eq!((e.kind, e.status, e.error_type.as_str()), (ErrorKind::Billing, 429, "rate_limit_error"));
    let http = FakeTransport::new(vec![Canned::status(413, "<html>too large</html>")]);
    let e = stream_message(&*http, &req, &cancel, &mut |_| {}).unwrap_err();
    assert_eq!((e.kind, e.message.as_str()), (ErrorKind::RequestTooLarge, "<html>too large</html>"));
    // cancelled
    let http = FakeTransport::new(vec![Canned::ok(fixture("text_cached.sse"))]);
    let e = stream_message(&*http, &req, &AtomicBool::new(true), &mut |_| {}).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Cancelled);
}
