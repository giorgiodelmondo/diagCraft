//! The tool loop (lDiagrams `assistantToolLoop`): threaded through [`AssistantSession`] and
//! synchronous through [`HeadlessAssistant`]; request shape and prompt-cache stability.

use crate::{Canned, FakeTransport, U, fixture, key, run_until_done, sse, streamed_text, text, tool_use, tools};
use diagcraft_assistant::{
    API_VERSION, AssistantSession, Config, Event, HeadlessAssistant, StopReason, Transport, drawing_context,
};
use diagcraft_engine::Editor;
use serde_json::{Value, json};
use std::sync::Arc;

fn loop_responses() -> Vec<Canned> {
    vec![
        Canned::ok(sse(
            "tool_use",
            &[
                text("Let me find parts."),
                tool_use("toolu_a", "search_symbols", json!({"query": "regulator"})),
                tool_use("toolu_b", "place_symbol", json!({"symbol_id": "electronics:regulator", "x": 60, "y": 80})),
            ],
            crate::U0,
        )),
        Canned::ok(sse(
            "tool_use",
            &[
                tool_use("toolu_c", "add_shape", json!({"x": 120, "y": 80, "text": "Load"})),
                tool_use("toolu_d", "screenshot_page", json!({"max_pixels": 256})),
            ],
            U { input: 2000, output: 30, cache_read: 1800 },
        )),
        Canned::ok(sse(
            "end_turn",
            &[text("Placed a regulator and a load.")],
            U { input: 2500, output: 15, cache_read: 2400 },
        )),
    ]
}

/// The tools + system prefix of a request body, serialized (what the cache keys on).
fn prefix(body: &Value) -> String {
    format!("{}{}", body["tools"], body["system"])
}

#[test]
fn assistant_tool_loop() {
    let tools = tools();
    let mut ed = Editor::default();
    let http = FakeTransport::new(loop_responses());
    let mut session = AssistantSession::new(http.clone(), &tools);
    let context = drawing_context(&tools, &mut ed);
    session.send(&mut ed, &key("test-key"), "place a regulator and a load", Some(&context)).unwrap();
    assert!(session.busy());
    assert!(session.send(&mut ed, &key("test-key"), "again", None).is_err(), "one turn at a time");
    let (events, end) = run_until_done(&mut session, &mut ed, &tools);
    assert!(!session.busy());
    assert_eq!(http.requests().len(), 3);
    let finished: Vec<(&str, bool)> = events
        .iter()
        .filter_map(|e| if let Event::ToolFinished { id, ok, .. } = e { Some((id.as_str(), *ok)) } else { None })
        .collect();
    assert_eq!(finished, vec![("toolu_a", true), ("toolu_b", true), ("toolu_c", true), ("toolu_d", true)]);
    assert_eq!(streamed_text(&events), "Let me find parts.Placed a regulator and a load.");
    assert_eq!(events.iter().filter(|e| matches!(e, Event::StepStarted(_))).count(), 3);

    // Request shape.
    let req = http.json(0);
    let r0 = &http.requests()[0];
    assert_eq!(req["model"], "claude-sonnet-5-5");
    assert_eq!(req["stream"], true);
    assert_eq!(req["max_tokens"], 64000);
    assert_eq!(req["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(req["cache_control"]["type"], "ephemeral");
    assert_eq!(req["thinking"]["type"], "adaptive");
    assert_eq!(req["output_config"]["effort"], "medium");
    assert_eq!(req["fallbacks"], "default");
    assert!(req.get("temperature").is_none() && req.get("tool_choice").is_none());
    assert_eq!(r0.header("anthropic-beta"), Some("server-side-fallback-2026-07-01"));
    assert_eq!(r0.header("anthropic-version"), Some(API_VERSION));
    assert_eq!(r0.header("x-api-key"), Some("test-key"));
    assert_eq!(r0.header("content-type"), Some("application/json"));
    assert_eq!(r0.url, "https://api.anthropic.com/v1/messages");
    let defs = req["tools"].as_array().unwrap();
    assert!(defs.iter().all(|t| t["eager_input_streaming"] == true));
    let names: Vec<&str> = defs.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.windows(2).all(|w| w[0] < w[1]), "tools sorted by name");
    let cached: Vec<usize> = (0..defs.len()).filter(|&i| defs[i].get("cache_control").is_some()).collect();
    assert_eq!(cached, vec![defs.len() - 1], "breakpoint on the last tool only");
    let first_user = &req["messages"][0]["content"];
    assert!(first_user[0]["text"].as_str().unwrap().starts_with("<drawing_context>\n{"));
    assert_eq!(first_user[1]["text"], "place a regulator and a load");

    // Prompt-cache prefix: byte-identical across the turn's requests.
    assert_eq!(prefix(&http.json(1)), prefix(&req));
    assert_eq!(prefix(&http.json(2)), prefix(&req));

    // The second request carries the assistant turn and all tool results in one user message.
    let msgs = http.json(1)["messages"].as_array().unwrap().clone();
    assert_eq!(msgs.len(), 3);
    assert_eq!(msgs[1]["role"], "assistant");
    assert_eq!(msgs[1]["content"][1]["input"]["query"], "regulator");
    let results = msgs[2]["content"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(
        (results[0]["tool_use_id"].as_str(), results[1]["tool_use_id"].as_str()),
        (Some("toolu_a"), Some("toolu_b"))
    );
    assert!(results.iter().all(|r| r.get("is_error").is_none()));
    assert!(results[1]["content"].as_str().unwrap().contains("\"ok\":true"));
    // The screenshot's result carries an image block.
    let msgs3 = http.json(2)["messages"].as_array().unwrap().clone();
    let results3 = msgs3.last().unwrap()["content"].as_array().unwrap().clone();
    assert_eq!(results3[1]["content"][1]["type"], "image");
    assert_eq!(results3[1]["content"][1]["source"]["media_type"], "image/png");

    // One undo step for the whole turn, usage summed.
    assert_eq!(end.stop, Some(StopReason::EndTurn));
    assert_eq!(end.changes.added.len(), 2);
    assert!(end.changes.committed);
    assert_eq!(ed.session.undo_count(), 1);
    assert_eq!(ed.session.undo_text(), Some("Claude: place a regulator and a load"));
    assert_eq!(end.usage.input_tokens, 100 + 2000 + 2500);
    assert_eq!(end.usage.cache_read_input_tokens, 1800 + 2400);
    assert_eq!(end.usage.output_tokens, 20 + 30 + 15);
    assert_eq!(session.assistant.conversation().messages().len(), 6); // user, asst, results, asst, results, asst

    // A second turn: the history so far is a byte-identical prefix of the next request.
    let before = serde_json::to_string(session.assistant.conversation().messages()).unwrap();
    http.push(Canned::ok(fixture("text_cached.sse")));
    session.send(&mut ed, &key("test-key"), "anything else?", None).unwrap();
    let (_, end2) = run_until_done(&mut session, &mut ed, &tools);
    assert!(end2.usage.cache_read_input_tokens > 0, "recorded cache hit");
    let sent = serde_json::to_string(&http.json(3)["messages"]).unwrap();
    let common = sent.bytes().zip(before.bytes()).take_while(|(a, b)| a == b).count();
    assert!(
        sent.starts_with(&before[..before.len() - 1]),
        "history is append-only; differs at {common}: {:?} vs {:?}",
        &sent[common.saturating_sub(80)..(common + 80).min(sent.len())],
        &before[common.saturating_sub(80)..(common + 80).min(before.len())]
    );
    assert!(!end2.changes.committed, "no edits, no undo step");
    assert_eq!(ed.session.undo_count(), 1);
}

#[test]
fn models_and_fallbacks() {
    let mut config = Config::default();
    let body = config.body(&[], &[]);
    assert!(body.get("tools").is_none(), "no empty tools array");
    for model in ["claude-opus-5-5", "claude-sonnet-5-5"] {
        config.model = model.into();
        assert_eq!(config.body(&[], &[])["fallbacks"], "default");
        assert_eq!(config.betas(), vec!["server-side-fallback-2026-07-01"]);
    }
    // Haiku: no server-side fallback.
    config.model = "claude-haiku-5-5".into();
    assert!(config.body(&[], &[]).get("fallbacks").is_none());
    assert!(config.betas().is_empty());
    config.model = "claude-sonnet-5-5".into();
    config.server_fallbacks = false;
    assert!(config.body(&[], &[]).get("fallbacks").is_none());
    config.effort = None;
    assert!(config.body(&[], &[]).get("output_config").is_none());
    assert_eq!(diagcraft_assistant::MODELS[0].id, diagcraft_assistant::DEFAULT_MODEL);
    // The system prompt is constant and free of RF content.
    let system = diagcraft_assistant::SYSTEM_PROMPT;
    assert!(system.contains("DiagCraft") && system.contains("millimetres") && system.contains("timing"));
    assert!(!system.contains("RF") && !system.contains("run_lua") && !system.contains("lDiagrams"));
}

#[test]
fn headless_turn() {
    let tools = tools();
    let mut ed = Editor::default();
    let http = FakeTransport::new(loop_responses());
    let transport: Arc<dyn Transport> = http.clone();
    let mut a = HeadlessAssistant::new(transport, key("headless-key"));
    let mut events = Vec::new();
    let end = a.run_turn(&tools, &mut ed, "build it", None, &mut |e| events.push(e.clone()));
    assert_eq!(end.stop, Some(StopReason::EndTurn));
    assert_eq!(end.changes.added.len(), 2);
    assert_eq!(ed.session.undo_count(), 1);
    assert!(matches!(events.last(), Some(Event::TurnDone(_))));
    assert_eq!(events.iter().filter(|e| matches!(e, Event::ToolCalls(_))).count(), 2);
    assert_eq!(a.conversation.messages().len(), 6);
    assert_eq!(http.requests().len(), 3);
}
