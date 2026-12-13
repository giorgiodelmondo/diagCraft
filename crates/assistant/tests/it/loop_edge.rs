//! Edge cases of the loop: invalid tool input and refusals (lDiagrams
//! `assistantInvalidJsonAndRefusal`), HTTP errors (`assistantHttpError`), retries, truncated tool
//! calls, server-side fallbacks, stop, pause_turn, step limit.

use crate::{AUTH_ERROR, Canned, FakeTransport, U0, fixture, key, run_until_done, sse, text, tool_use, tools};
use diagcraft_assistant::{
    Assistant, AssistantSession, Config, ErrorKind, Event, HeadlessAssistant, SendError, StopReason, ToolOutcome,
    Transport,
};
use diagcraft_engine::Editor;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn errors(events: &[Event]) -> Vec<diagcraft_assistant::AssistantError> {
    events.iter().filter_map(|e| if let Event::Error(e) = e { Some(e.clone()) } else { None }).collect()
}

fn session(http: &Arc<FakeTransport>, config: Config) -> AssistantSession {
    let mut s = AssistantSession::new(http.clone(), &tools());
    s.assistant.set_config(config);
    s
}

fn quick() -> Config {
    Config { retry_delay: Duration::from_millis(1), ..Config::default() }
}

#[test]
fn invalid_json_and_refusal() {
    let tools = tools();
    let mut ed = Editor::default();
    let mut broken = tool_use("toolu_x", "add_shape", json!({}));
    broken["raw"] = json!("{\"x\": 10, \"text\": \"unterminated");
    let http = FakeTransport::new(vec![
        Canned::ok(sse(
            "tool_use",
            &[
                broken,
                tool_use("toolu_s", "add_shape", json!({"x": "ten"})),
                tool_use("toolu_ok", "list_pages", json!({})),
            ],
            U0,
        )),
        Canned::ok(sse("end_turn", &[text("Fixed.")], U0)),
    ]);
    let mut s = session(&http, quick());
    s.send(&mut ed, &key("k-1234"), "add a box", None).unwrap();
    let (events, _) = run_until_done(&mut s, &mut ed, &tools);
    let calls: Vec<String> = events
        .iter()
        .filter_map(|e| {
            if let Event::ToolCalls(c) = e { Some(c.iter().map(|c| c.id.clone()).collect::<Vec<_>>()) } else { None }
        })
        .flatten()
        .collect();
    assert_eq!(calls, vec!["toolu_ok"], "only valid input reaches the editor");
    let msgs = http.json(1)["messages"].as_array().unwrap().clone();
    let res = msgs.last().unwrap()["content"].as_array().unwrap().clone();
    assert_eq!(res.len(), 3, "every tool_use answered, in order");
    assert_eq!(res[0]["is_error"], true);
    let raw: serde_json::Value = serde_json::from_str(res[0]["content"].as_str().unwrap()).unwrap();
    assert_eq!(raw["INVALID_JSON"], "{\"x\": 10, \"text\": \"unterminated");
    assert_eq!(res[1]["is_error"], true);
    assert!(res[1]["content"].as_str().unwrap().contains("invalid_input"), "schema failure: {}", res[1]);
    assert!(res[2].get("is_error").is_none());
    assert_eq!(ed.session.document().pages[0].shapes.len(), 0, "not executed");
    let failed: Vec<bool> =
        events.iter().filter_map(|e| if let Event::ToolFinished { ok, .. } = e { Some(*ok) } else { None }).collect();
    assert_eq!(failed, vec![false, false, true]);

    // Refusal: partial output discarded, details reported, the conversation ends with the user.
    http.push(Canned::ok(sse("refusal", &[text("I can")], U0)));
    let before = s.assistant.conversation().messages().len();
    s.send(&mut ed, &key("k-1234"), "something", None).unwrap();
    let (_, end) = run_until_done(&mut s, &mut ed, &tools);
    assert_eq!(end.stop, Some(StopReason::Refusal));
    let refusal = end.refusal.unwrap();
    assert_eq!(refusal.category.as_deref(), Some("cyber"));
    assert!(refusal.message().contains("cyber"));
    let msgs = s.assistant.conversation().messages();
    assert_eq!(msgs.len(), before + 1, "only the user message");
    assert_eq!(msgs.last().unwrap()["role"], "user");

    // The next message joins the unanswered user message (roles keep alternating).
    http.push(Canned::ok(sse("end_turn", &[text("ok")], U0)));
    s.send(&mut ed, &key("k-1234"), "again", None).unwrap();
    run_until_done(&mut s, &mut ed, &tools);
    let msgs = s.assistant.conversation().messages();
    assert_eq!(msgs[msgs.len() - 2]["content"].as_array().unwrap().len(), 2, "merged user blocks");
}

#[test]
fn http_errors() {
    let tools = tools();
    let mut ed = Editor::default();
    let http = FakeTransport::new(vec![Canned::status(401, AUTH_ERROR), Canned::network("Host not found")]);
    let mut s = session(&http, Config { max_retries: 0, ..quick() });
    s.send(&mut ed, &key("bad"), "hi", None).unwrap();
    let (events, end) = run_until_done(&mut s, &mut ed, &tools);
    let e = &errors(&events)[0];
    assert_eq!((e.kind, e.status), (ErrorKind::Authentication, 401));
    assert!(e.user_message().contains("rejected"));
    assert_eq!(end.stop, Some(StopReason::Error));
    assert!(!end.changes.committed, "a failed turn leaves no undo step");
    s.send(&mut ed, &key("bad"), "hi again", None).unwrap();
    let (events, _) = run_until_done(&mut s, &mut ed, &tools);
    assert!(errors(&events)[0].user_message().contains("Network"));
    // No key: refused before any request.
    assert!(diagcraft_assistant::ApiKey::new("  ").is_none());
    // Empty text: refused, no turn opened.
    assert_eq!(s.send(&mut ed, &key("k"), "   ", None), Err(SendError::Empty));
    assert!(!s.busy());
    assert_eq!(http.requests().len(), 2);
    assert_eq!(ed.session.undo_count(), 0);
}

#[test]
fn retries_before_streaming_only() {
    let tools = tools();
    let mut ed = Editor::default();
    let overloaded = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
    let http = FakeTransport::new(vec![
        Canned::status(529, overloaded),
        Canned::network("connection reset"),
        Canned::ok(sse("end_turn", &[text("done")], U0)),
    ]);
    let mut s = session(&http, quick());
    s.send(&mut ed, &key("k"), "hi", None).unwrap();
    let (events, end) = run_until_done(&mut s, &mut ed, &tools);
    assert_eq!(end.stop, Some(StopReason::EndTurn));
    assert!(errors(&events).is_empty());
    assert_eq!(http.requests().len(), 3);
    // An error after text streamed is not retried (the text would repeat).
    http.push(Canned::ok(fixture("overloaded_midstream.sse")));
    s.send(&mut ed, &key("k"), "hi", None).unwrap();
    let (events, end) = run_until_done(&mut s, &mut ed, &tools);
    assert_eq!(end.stop, Some(StopReason::Error));
    assert_eq!(errors(&events)[0].kind, ErrorKind::Overloaded);
    assert_eq!(http.requests().len(), 4);
}

#[test]
fn max_tokens_cuts_a_tool_call() {
    let tools = tools();
    let mut ed = Editor::default();
    let mut cut = tool_use("toolu_cut", "add_shape", json!({}));
    cut["raw"] = json!("{\"x\": 10, \"y\": 2");
    let http = FakeTransport::new(vec![Canned::ok(sse("max_tokens", &[text("Adding"), cut], U0))]);
    let mut s = session(&http, quick());
    s.send(&mut ed, &key("k"), "add", None).unwrap();
    let (events, end) = run_until_done(&mut s, &mut ed, &tools);
    assert_eq!(end.stop, Some(StopReason::MaxTokens));
    assert_eq!(errors(&events)[0].kind, ErrorKind::MaxTokens);
    assert!(!events.iter().any(|e| matches!(e, Event::ToolCalls(_))), "never run");
    let msgs = s.assistant.conversation().messages();
    assert_eq!(msgs.last().unwrap()["content"][0]["tool_use_id"], "toolu_cut");
    assert_eq!(msgs.last().unwrap()["content"][0]["is_error"], true);
    assert_eq!(ed.session.document().pages[0].shapes.len(), 0);
}

#[test]
fn server_side_fallback_echo() {
    let tools = tools();
    let mut ed = Editor::default();
    let http = FakeTransport::new(vec![Canned::ok(fixture("fallback_midstream.sse"))]);
    let mut s = session(&http, quick());
    s.send(&mut ed, &key("k"), "explain", None).unwrap();
    let (events, end) = run_until_done(&mut s, &mut ed, &tools);
    assert!(events.contains(&Event::Fallback { from: "claude-sonnet-5-5".into(), to: "claude-sonnet-5".into() }));
    assert!(end.fallback_served);
    let msgs = s.assistant.conversation().messages();
    let types: Vec<&str> = msgs[1]["content"].as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(types, vec!["text", "fallback", "text"], "thinking before the boundary is not echoed");
}

#[test]
fn stop_while_tools_are_awaited() {
    let http = FakeTransport::new(vec![Canned::ok(sse(
        "tool_use",
        &[tool_use("t1", "list_pages", json!({})), tool_use("t2", "list_pages", json!({}))],
        U0,
    ))]);
    let mut a = Assistant::new(http.clone(), tools().anthropic_tools(true));
    a.send(&key("k"), "go", None).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !a.awaiting_tool_results() {
        a.poll();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    a.cancel();
    let mut done = None;
    while done.is_none() {
        done = a.poll().into_iter().find_map(|e| if let Event::TurnDone(end) = e { Some(end) } else { None });
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(done.unwrap().stop, Some(StopReason::Stopped));
    assert!(!a.busy());
    assert!(!a.submit_tool_results(vec![]), "nothing awaited any more");
    let last = a.conversation().messages().last().unwrap().clone();
    assert_eq!(last["content"].as_array().unwrap().len(), 2, "every call answered");
    assert!(last["content"][0]["content"].as_str().unwrap().contains("stopped by the user"));
    assert_eq!(http.requests().len(), 1);
    a.reset();
    assert!(a.conversation().is_empty());
}

#[test]
fn partial_tool_results_are_completed() {
    let http = FakeTransport::new(vec![
        Canned::ok(sse(
            "tool_use",
            &[tool_use("t1", "list_pages", json!({})), tool_use("t2", "list_pages", json!({}))],
            U0,
        )),
        Canned::ok(sse("end_turn", &[text("ok")], U0)),
    ]);
    let mut a = Assistant::new(http.clone(), tools().anthropic_tools(true));
    a.send(&key("k"), "go", None).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut finished = false;
    while !finished {
        for e in a.poll() {
            if let Event::ToolCalls(calls) = &e {
                assert!(a.submit_tool_results(vec![ToolOutcome::error(&calls[1].id, &calls[1].name, "custom")]));
            }
            finished |= matches!(e, Event::TurnDone(_));
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let res = http.json(1)["messages"][2]["content"].clone();
    assert_eq!((res[0]["tool_use_id"].as_str(), res[0]["content"].as_str()), (Some("t1"), Some("not executed")));
    assert_eq!(res[1]["content"], "custom");
}

#[test]
fn pause_turn_and_step_limit() {
    let tools = tools();
    let mut ed = Editor::default();
    // pause_turn: the response is appended and the request sent again, without a user message.
    let http = FakeTransport::new(vec![
        Canned::ok(sse("pause_turn", &[text("Working")], U0)),
        Canned::ok(sse("end_turn", &[text(" done")], U0)),
    ]);
    let transport: Arc<dyn Transport> = http.clone();
    let mut a = HeadlessAssistant::new(transport, key("k"));
    let end = a.run_turn(&tools, &mut ed, "go", None, &mut |_| {});
    assert_eq!(end.stop, Some(StopReason::EndTurn));
    let second = http.json(1);
    assert_eq!(second["messages"].as_array().unwrap().len(), 2);
    assert_eq!(second["messages"][1]["role"], "assistant");

    // max_steps: the loop ends with an error after that many requests.
    let looping = sse("tool_use", &[tool_use("t", "list_pages", json!({}))], U0);
    let http = FakeTransport::new(vec![Canned::ok(looping.clone()), Canned::ok(looping.clone()), Canned::ok(looping)]);
    let transport: Arc<dyn Transport> = http.clone();
    let mut a = HeadlessAssistant::new(transport, key("k"));
    a.config.max_steps = 2;
    let mut events = Vec::new();
    let end = a.run_turn(&tools, &mut ed, "loop", None, &mut |e| events.push(e.clone()));
    assert_eq!(end.stop, Some(StopReason::MaxSteps));
    assert_eq!(errors(&events)[0].kind, ErrorKind::MaxSteps);
    assert_eq!(http.requests().len(), 2);
}

#[test]
fn history_is_trimmed_at_turn_boundaries() {
    let tools = tools();
    let mut ed = Editor::default();
    let http = FakeTransport::new(Vec::new());
    for _ in 0..4 {
        http.push(Canned::ok(sse("tool_use", &[tool_use("t", "screenshot_page", json!({"max_pixels": 256}))], U0)));
    }
    http.push(Canned::ok(sse("end_turn", &[json!({"type": "thinking", "thinking": "x"}), text("ok")], U0)));
    http.push(Canned::ok(sse("end_turn", &[text("ok")], U0)));
    let transport: Arc<dyn Transport> = http.clone();
    let mut a = HeadlessAssistant::new(transport, key("k"));
    a.run_turn(&tools, &mut ed, "shots", None, &mut |_| {});
    a.run_turn(&tools, &mut ed, "next", None, &mut |_| {});
    let last = http.json(5)["messages"].to_string();
    assert_eq!(last.matches("\"type\":\"image\"").count(), diagcraft_assistant::MAX_IMAGES);
    assert!(last.contains("older screenshot removed"));
    assert!(!last.contains("\"thinking\""), "thinking dropped after an edit of the history");
}
