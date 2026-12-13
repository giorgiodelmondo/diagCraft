//! The ACP backend against the scripted agent: the session lifecycle, streaming, permission
//! questions, cancelling, sign-in, New chat, the agent ending, and the MCP bridge it is given.

use crate::{fake_agent, start_context, until};
use diagcraft_agent_chat::acp::{AuthKind, McpBridge, ToolStatus};
use diagcraft_agent_chat::{AcpBackend, ChatBackend, Event, PromptPart};
use std::time::{Duration, Instant};

fn ready(backend: &mut AcpBackend) -> Vec<Event> {
    until(backend, |e| matches!(e, Event::Ready { .. }))
}

fn text(events: &[Event]) -> String {
    events
        .iter()
        .filter_map(|e| if let Event::Text { thought: false, text } = e { Some(text.as_str()) } else { None })
        .collect()
}

fn ended(e: &Event) -> bool {
    matches!(e, Event::TurnEnded { .. })
}

#[test]
fn a_session_opens_and_a_message_streams_its_answer() {
    let (ctx, _) = start_context("stream");
    let mut b = AcpBackend::start(&[fake_agent()], ctx).unwrap();
    let events = ready(&mut b);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Modes { current, available } if current == "default" && available.len() == 2))
    );
    assert!(events.iter().any(|e| matches!(e, Event::Models { available, .. } if available.len() == 2)));
    assert!(matches!(events.last(), Some(Event::Ready { agent, images: true }) if agent.starts_with("Fake Agent")));
    b.prompt(&[
        PromptPart::Text("hello there".into()),
        PromptPart::Image { mime: "image/png".into(), base64: "AA==".into() },
    ]);
    let events = until(&mut b, ended);
    assert!(events.iter().any(|e| matches!(e, Event::Text { thought: true, .. })));
    assert_eq!(text(&events), "**Fake agent** here. You said: hello there (1 picture(s))");
    assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason.is_empty()));
    b.shutdown(true);
    assert_eq!(b.pid(), None);
}

#[test]
fn a_permission_question_is_answered_with_the_option_picked() {
    let (ctx, _) = start_context("ask");
    let mut b = AcpBackend::start(&[fake_agent()], ctx).unwrap();
    ready(&mut b);
    b.prompt(&[PromptPart::Text("ask me".into())]);
    let events = until(&mut b, |e| matches!(e, Event::Permission { .. }));
    let Some(Event::Permission { key, title, kind, options, .. }) = events.last().cloned() else { unreachable!() };
    assert_eq!((title.as_str(), kind.as_deref(), options.len()), ("Run the fake check", Some("execute"), 2));
    b.answer_permission(key, Some("no"));
    let events = until(&mut b, ended);
    assert!(text(&events).starts_with("You picked no."), "{events:?}");
    b.shutdown(true);
}

#[test]
fn stop_cancels_the_message_and_open_questions() {
    let (ctx, _) = start_context("cancel");
    let mut b = AcpBackend::start(&[fake_agent()], ctx).unwrap();
    ready(&mut b);
    b.prompt(&[PromptPart::Text("slow please".into())]);
    until(&mut b, |e| matches!(e, Event::Text { thought: true, .. }));
    b.cancel();
    let events = until(&mut b, ended);
    assert!(matches!(events.last(), Some(Event::TurnEnded { reason }) if reason == "cancelled"));
    assert!(b.pid().is_some(), "a cancelled message keeps the connection");
    b.shutdown(true);
}

#[test]
fn an_agent_that_needs_a_sign_in_says_how_and_opens_the_session_after_it() {
    let (ctx, _) = start_context("auth");
    let mut b = AcpBackend::start(&[fake_agent(), "--needs-auth".into()], ctx).unwrap();
    let events = until(&mut b, |e| matches!(e, Event::AuthRequired { .. }));
    let Some(Event::AuthRequired { methods }) = events.last() else { unreachable!() };
    assert!(matches!(&methods[0].kind, AuthKind::Terminal { args, .. } if args == &["--login"]));
    assert_eq!(methods[1].kind, AuthKind::Agent);
    b.authenticate("fake-agent");
    ready(&mut b);
    b.shutdown(true);
}

#[test]
fn new_chat_restarts_the_agent_and_the_old_one_ends() {
    let (ctx, _) = start_context("restart");
    let mut b = AcpBackend::start(&[fake_agent()], ctx).unwrap();
    ready(&mut b);
    let old = b.pid().unwrap();
    b.new_session();
    ready(&mut b);
    let new = b.pid().unwrap();
    assert_ne!(old, new);
    b.shutdown(true);
}

#[test]
fn an_agent_that_ends_is_reported_once() {
    let (ctx, _) = start_context("exit");
    let mut b = AcpBackend::start(&[fake_agent()], ctx).unwrap();
    ready(&mut b);
    b.prompt(&[PromptPart::Text("exit now".into())]);
    until(&mut b, |e| matches!(e, Event::Exited { .. }));
    let deadline = Instant::now() + Duration::from_millis(300);
    while Instant::now() < deadline {
        assert!(b.poll().is_empty(), "the exit is reported only once");
    }
}

#[test]
fn a_program_that_isnt_there_fails_to_start() {
    let (ctx, _) = start_context("missing");
    let missing = std::env::temp_dir().join("no-such-agent-dc").to_string_lossy().into_owned();
    assert!(AcpBackend::start(&[missing], ctx).is_err());
}

#[test]
fn the_agents_tool_calls_reach_the_mcp_server_it_was_given() {
    let (mut ctx, _) = start_context("bridge");
    // The scripted agent answers `mcp ...` as an MCP server that echoes each call: it stands in
    // for `diagcraft-cli mcp` here.
    ctx.bridge = Some(McpBridge { cli: fake_agent().into(), link_dir: ctx.cwd.join("link") });
    let mut b = AcpBackend::start(&[fake_agent()], ctx).unwrap();
    ready(&mut b);
    b.prompt(&[PromptPart::Text("draw\ntool:list_pages {}".into())]);
    let events = until(&mut b, ended);
    let done = events.iter().find_map(|e| match e {
        Event::Tool { status: Some(ToolStatus::Completed), output, .. } => output.clone(),
        _ => None,
    });
    assert_eq!(done.as_deref(), Some("echo list_pages {}"), "{events:?}");
    assert!(
        events.iter().any(|e| matches!(e, Event::Tool { title: Some(t), .. } if t == "mcp__diagcraft-app__list_pages"))
    );
    b.shutdown(true);
}
