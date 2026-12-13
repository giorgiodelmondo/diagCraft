//! The conversation against a scripted in-process backend: each message is one undo step, tool
//! calls pass the gate inside the message's turn, approvals, limits, the agent's own questions,
//! sign-in, the agent ending, Stop and New chat.

use crate::tools;
use diagcraft_agent_chat::acp::{AuthKind, AuthMethod, PermissionOption, ToolStatus};
use diagcraft_agent_chat::{
    Chat, ChatBackend, ChatSettings, Event, Item, Policy, PromptPart, State, ToolReply, ToolRequest, WriteAsk,
};
use diagcraft_engine::Editor;
use diagcraft_tools::{ErrorCode, ToolSet};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Script {
    events: VecDeque<Event>,
    prompts: Vec<Vec<PromptPart>>,
    cancels: u32,
    answers: Vec<(u64, Option<String>)>,
    new_sessions: u32,
    shut: bool,
}

struct Scripted(Arc<Mutex<Script>>);

impl ChatBackend for Scripted {
    fn poll(&mut self) -> Vec<Event> {
        self.0.lock().unwrap().events.drain(..).collect()
    }
    fn prompt(&mut self, parts: &[PromptPart]) {
        self.0.lock().unwrap().prompts.push(parts.to_vec());
    }
    fn cancel(&mut self) {
        self.0.lock().unwrap().cancels += 1;
    }
    fn new_session(&mut self) {
        let mut s = self.0.lock().unwrap();
        s.new_sessions += 1;
        s.events.push_back(Event::Ready { agent: "Scripted 2".into(), images: false });
    }
    fn answer_permission(&mut self, key: u64, option: Option<&str>) {
        self.0.lock().unwrap().answers.push((key, option.map(str::to_owned)));
    }
    fn shutdown(&mut self, _wait: bool) {
        self.0.lock().unwrap().shut = true;
    }
}

struct Fixture {
    chat: Chat,
    script: Arc<Mutex<Script>>,
    editor: Editor,
    tools: ToolSet,
    settings: ChatSettings,
}

impl Fixture {
    /// A chat connected to a scripted agent that is ready.
    fn new() -> Fixture {
        let script = Arc::new(Mutex::new(Script::default()));
        let mut f = Fixture {
            chat: Chat::new(),
            script: script.clone(),
            editor: Editor::default(),
            tools: tools(),
            settings: ChatSettings::default(),
        };
        f.chat.connect(&mut f.editor, Box::new(Scripted(script)), "scripted");
        assert_eq!(f.chat.state(), State::Starting);
        f.event(Event::Ready { agent: "Scripted 1".into(), images: false });
        assert_eq!(f.chat.state(), State::Ready);
        f
    }

    fn pump(&mut self) -> Option<String> {
        self.chat.pump(&mut self.editor, &self.tools, &self.settings).status
    }

    fn event(&mut self, e: Event) -> Option<String> {
        self.script.lock().unwrap().events.push_back(e);
        self.pump()
    }

    fn send(&mut self, text: &str) -> bool {
        let parts = self.chat.prompt_parts(&mut self.editor, &self.tools, &self.settings, text);
        self.chat.send(&mut self.editor, text, parts)
    }

    /// Sends a tool call as the bridge would; its answer arrives on the receiver.
    fn call(&self, name: &str, args: Value) -> Receiver<ToolReply> {
        let (tx, rx) = channel();
        let request = ToolRequest::new(name, args, move |r| {
            let _ = tx.send(r);
        });
        self.chat.tool_sender().send(request).unwrap();
        rx
    }

    fn shapes(&self) -> usize {
        self.editor.session.document().pages[0].shapes.len()
    }
}

fn rect(x: f64) -> Value {
    json!({"kind": "rectangle", "x": x, "y": 40, "text": "Box"})
}

#[test]
fn a_messages_changes_undo_as_one_step() {
    let mut f = Fixture::new();
    assert!(f.send("draw two boxes"));
    assert!(f.chat.busy());
    assert_eq!(f.chat.state(), State::Busy);
    let prompts = f.script.lock().unwrap().prompts.clone();
    assert!(
        matches!(&prompts[0][..], [PromptPart::Text(t), PromptPart::Context(c)] if t == "draw two boxes" && c.contains("page 1 of 1"))
    );
    let (a, b) = (f.call("add_shape", rect(40.0)), f.call("add_shape", rect(90.0)));
    let looked = f.call("list_pages", json!({}));
    f.pump();
    assert!(a.try_recv().unwrap().unwrap().changed);
    assert!(b.try_recv().unwrap().unwrap().changed);
    assert!(looked.try_recv().unwrap().is_ok());
    assert_eq!(f.shapes(), 2, "the canvas shows the turn as it goes");
    let status = f.event(Event::TurnEnded { reason: String::new() }).unwrap();
    assert!(status.contains("added 2"), "{status}");
    assert!(!f.chat.busy());
    assert_eq!(f.editor.selection().len(), 2, "what the message added is selected");
    let banner = f.chat.banner().unwrap().clone();
    assert_eq!(banner.changes.count(), 2);
    assert_eq!(f.editor.session.undo_text(), Some("Agent chat: draw two boxes"));
    assert!(f.editor.undo());
    assert_eq!(f.shapes(), 0, "one undo takes the whole message back");
    assert_eq!(f.editor.session.undo_text(), None);
}

#[test]
fn keep_and_undo_follow_the_banner() {
    let mut f = Fixture::new();
    f.send("one box");
    let r = f.call("add_shape", rect(40.0));
    f.pump();
    r.try_recv().unwrap().unwrap();
    f.event(Event::TurnEnded { reason: String::new() });
    assert!(f.chat.undo(&mut f.editor));
    assert_eq!(f.shapes(), 0);
    assert!(f.chat.banner().is_none());
    // Something else done since: the banner's Undo leaves it alone.
    f.send("another");
    let r = f.call("add_shape", rect(40.0));
    f.pump();
    r.try_recv().unwrap().unwrap();
    f.event(Event::TurnEnded { reason: String::new() });
    f.tools.call(&mut f.editor, "add_shape", &rect(120.0)).unwrap();
    assert!(!f.chat.undo(&mut f.editor));
    assert_eq!(f.shapes(), 2);
}

#[test]
fn tool_calls_outside_a_message_are_refused() {
    let mut f = Fixture::new();
    let r = f.call("add_shape", rect(40.0));
    f.pump();
    let error = r.try_recv().unwrap().unwrap_err();
    assert_eq!(error.code, ErrorCode::Forbidden);
    assert!(error.message.contains("no message in progress"), "{}", error.message);
    assert_eq!(f.shapes(), 0);
}

#[test]
fn a_change_that_asks_waits_for_allow_and_joins_the_same_step() {
    let mut f = Fixture::new();
    f.settings.policy = Policy::Ask;
    f.send("box then another");
    let first = f.call("add_shape", rect(40.0));
    f.pump();
    assert!(first.try_recv().is_err(), "it waits for the person");
    assert_eq!(f.chat.waiting(), 1);
    let Some(Item::Approval { id, title, .. }) = f.chat.items().last().cloned() else { panic!("no approval") };
    assert!(title.starts_with("Add shape"), "{title}");
    assert_eq!(f.chat.approve(&mut f.editor, &f.tools, id, true, false), None);
    assert!(first.try_recv().unwrap().unwrap().changed);
    let second = f.call("add_shape", rect(90.0));
    f.pump();
    let Some(Item::Approval { id, .. }) = f.chat.items().last().cloned() else { panic!("no approval") };
    f.chat.approve(&mut f.editor, &f.tools, id, false, false);
    assert_eq!(second.try_recv().unwrap().unwrap_err().code, ErrorCode::Forbidden);
    f.event(Event::TurnEnded { reason: String::new() });
    assert_eq!(f.shapes(), 1);
    assert!(f.editor.undo());
    assert_eq!(f.shapes(), 0);
}

#[test]
fn files_ask_and_always_allow_is_handed_back_for_the_settings() {
    let mut f = Fixture::new();
    f.send("export it");
    let path = std::env::temp_dir().join("dc-agent-chat-export.svg");
    let r = f.call("export", json!({"path": path.to_string_lossy()}));
    f.pump();
    let Some(Item::Approval { id, tool, .. }) = f.chat.items().last().cloned() else { panic!("no approval") };
    assert_eq!(tool, "export");
    assert_eq!(f.chat.approve(&mut f.editor, &f.tools, id, true, true).as_deref(), Some("export"));
    // The tools of this test deny files: the call ran and the tools said no.
    assert_eq!(r.try_recv().unwrap().unwrap_err().code, ErrorCode::Disabled);
    f.settings.remember("scripted", "export");
    let r = f.call("export", json!({"path": path.to_string_lossy()}));
    f.pump();
    assert!(r.try_recv().is_ok(), "always allowed: no question");
}

#[test]
fn undo_past_the_message_asks() {
    let mut f = Fixture::new();
    f.tools.call(&mut f.editor, "add_shape", &rect(10.0)).unwrap();
    f.send("undo that");
    let r = f.call("undo", json!({}));
    f.pump();
    assert!(r.try_recv().is_err());
    assert!(
        matches!(f.chat.items().last(), Some(Item::Approval { title, .. }) if title.contains("before this message"))
    );
}

#[test]
fn the_change_limit_stops_the_agent() {
    let mut f = Fixture::new();
    f.settings.turn_limit = 1;
    f.send("many boxes");
    let (a, b, c) = (f.call("add_shape", rect(10.0)), f.call("add_shape", rect(50.0)), f.call("list_pages", json!({})));
    f.pump();
    assert!(a.try_recv().unwrap().is_ok());
    let refused = b.try_recv().unwrap().unwrap_err();
    assert!(refused.message.contains("limit of 1"), "{}", refused.message);
    assert!(c.try_recv().unwrap().is_ok(), "reads don't count");
    assert_eq!(f.shapes(), 1);
}

#[test]
fn an_unknown_tool_gets_the_tools_own_error() {
    let mut f = Fixture::new();
    f.send("x");
    let r = f.call("run_lua", json!({}));
    f.pump();
    assert_eq!(r.try_recv().unwrap().unwrap_err().code, ErrorCode::UnknownTool);
}

fn options() -> Vec<PermissionOption> {
    vec![
        PermissionOption { id: "once".into(), name: "Allow".into(), kind: "allow_once".into() },
        PermissionOption { id: "no".into(), name: "Reject".into(), kind: "reject_once".into() },
    ]
}

#[test]
fn the_agents_own_questions_are_answered_by_the_policy_or_asked() {
    let mut f = Fixture::new();
    f.send("go");
    f.event(Event::Permission {
        key: 1,
        title: "mcp__diagcraft-app__add_shape".into(),
        kind: Some("other".into()),
        options: options(),
        write: None,
        plan: None,
    });
    assert_eq!(
        f.script.lock().unwrap().answers,
        [(1, Some("once".to_owned()))],
        "DiagCraft's own tools: the gate decides"
    );
    f.event(Event::Permission {
        key: 2,
        title: "Run rm -rf".into(),
        kind: Some("execute".into()),
        options: options(),
        write: None,
        plan: None,
    });
    assert_eq!(f.script.lock().unwrap().answers.len(), 1, "anything else asks");
    let at = f.chat.items().len() - 1;
    assert_eq!(f.chat.waiting(), 1);
    f.chat.answer_permission(at, Some("no"));
    assert_eq!(f.script.lock().unwrap().answers[1], (2, Some("no".to_owned())));
    assert!(matches!(&f.chat.items()[at], Item::Permission { answer: Some(a), .. } if a == "Reject"));
    f.settings.policy = Policy::All;
    f.event(Event::Permission {
        key: 3,
        title: "Run tests".into(),
        kind: Some("execute".into()),
        options: options(),
        write: None,
        plan: None,
    });
    assert_eq!(f.script.lock().unwrap().answers[2], (3, Some("once".to_owned())));
}

#[test]
fn the_agent_writes_only_its_plan_and_the_person_approves_it() {
    let mut f = Fixture::new();
    f.settings.policy = Policy::All;
    f.send("plan it");
    let write = |key: u64, path: &str, plan_file: bool| Event::Permission {
        key,
        title: format!("Write {path}"),
        kind: Some("edit".into()),
        options: options(),
        write: Some(WriteAsk { path: path.into(), plan_file }),
        plan: None,
    };
    f.event(write(1, "/w/plans/p.md", true));
    assert_eq!(f.script.lock().unwrap().answers, [(1, Some("once".to_owned()))], "its plan");
    // any other write is declined, even when everything is allowed
    f.event(write(2, "/home/me/.bashrc", false));
    assert_eq!(f.script.lock().unwrap().answers[1], (2, Some("no".to_owned())));
    assert!(matches!(f.chat.items().last(), Some(Item::Notice { text, .. }) if text.contains(".bashrc")));
    // the plan to approve goes to the person, with its text
    f.event(Event::Permission {
        key: 3,
        title: "Ready to code?".into(),
        kind: Some("switch_mode".into()),
        options: options(),
        write: None,
        plan: Some("1. Draw the states".into()),
    });
    assert_eq!(f.script.lock().unwrap().answers.len(), 2);
    assert!(
        matches!(f.chat.items().last(), Some(Item::Permission { plan: Some(p), answer: None, .. }) if p.starts_with("1."))
    );
}

#[test]
fn streamed_text_joins_and_tool_updates_change_their_call() {
    let mut f = Fixture::new();
    f.send("hi");
    for (thought, text) in [(true, "thinking "), (true, "more"), (false, "Hel"), (false, "lo")] {
        f.event(Event::Text { thought, text: text.into() });
    }
    f.event(Event::Tool {
        id: "t".into(),
        title: Some("list_pages".into()),
        kind: None,
        status: Some(ToolStatus::Pending),
        output: None,
    });
    f.event(Event::Tool {
        id: "t".into(),
        title: None,
        kind: None,
        status: Some(ToolStatus::Completed),
        output: Some("1 page".into()),
    });
    f.event(Event::Plan(vec![("a".into(), "pending".into())]));
    f.event(Event::Plan(vec![("a".into(), "completed".into())]));
    let items = f.chat.items();
    assert_eq!(items[1], Item::Reply { text: "thinking more".into(), thought: true });
    assert_eq!(items[2], Item::Reply { text: "Hello".into(), thought: false });
    assert_eq!(
        items[3],
        Item::Tool {
            id: "t".into(),
            title: "list_pages".into(),
            status: Some(ToolStatus::Completed),
            output: Some("1 page".into())
        }
    );
    assert_eq!(items[4], Item::Plan(vec![("a".into(), "completed".into())]));
    assert_eq!(items.len(), 5);
    assert!(f.chat.transcript().contains("Hello"));
}

#[test]
fn a_message_sent_while_the_agent_starts_goes_when_it_is_ready() {
    let script = Arc::new(Mutex::new(Script::default()));
    let mut f = Fixture {
        chat: Chat::new(),
        script: script.clone(),
        editor: Editor::default(),
        tools: tools(),
        settings: ChatSettings::default(),
    };
    f.chat.connect(&mut f.editor, Box::new(Scripted(script)), "scripted");
    assert!(f.send("early"));
    assert!(f.chat.queued() && !f.chat.busy());
    assert!(!f.send("second"), "one message waits at a time");
    f.event(Event::Ready { agent: "S".into(), images: false });
    assert!(f.chat.busy());
    assert_eq!(f.script.lock().unwrap().prompts.len(), 1);
}

#[test]
fn a_sign_in_ends_the_message_and_lists_the_agents_methods() {
    let mut f = Fixture::new();
    f.send("hello");
    let method =
        AuthMethod { id: "login".into(), name: "Login".into(), description: String::new(), kind: AuthKind::Agent };
    f.event(Event::TurnEnded { reason: "auth".into() });
    f.event(Event::AuthRequired { methods: vec![method.clone()] });
    assert_eq!(f.chat.state(), State::NeedsAuth);
    assert_eq!(f.chat.auth_methods(), [method]);
    assert!(!f.send("again"), "nothing is sent until the agent is signed in");
    f.chat.authenticate("login");
    f.event(Event::Ready { agent: String::new(), images: false });
    assert_eq!(f.chat.state(), State::Ready);
    assert!(f.chat.auth_methods().is_empty());
}

#[test]
fn the_agent_ending_mid_message_keeps_what_it_did() {
    let mut f = Fixture::new();
    f.send("box");
    let r = f.call("add_shape", rect(40.0));
    f.pump();
    r.try_recv().unwrap().unwrap();
    let status = f.event(Event::Exited { tail: vec!["boom".into()] });
    assert!(status.unwrap().contains("added 1"));
    assert_eq!(f.chat.state(), State::Exited);
    assert!(!f.chat.connected());
    assert!(
        matches!(f.chat.items().iter().rev().find(|i| matches!(i, Item::Notice { .. })), Some(Item::Notice { text, .. }) if text.contains("boom"))
    );
    assert!(f.editor.undo());
    assert_eq!(f.shapes(), 0);
}

#[test]
fn stop_declines_what_waits_and_the_message_ends_when_the_agent_says() {
    let mut f = Fixture::new();
    f.settings.policy = Policy::Ask;
    f.send("box");
    let r = f.call("add_shape", rect(40.0));
    f.pump();
    f.chat.cancel();
    assert_eq!(f.script.lock().unwrap().cancels, 1);
    assert_eq!(r.try_recv().unwrap().unwrap_err().code, ErrorCode::Forbidden);
    assert!(f.chat.busy(), "the message ends when the agent says so");
    f.event(Event::TurnEnded { reason: "cancelled".into() });
    assert!(!f.chat.busy());
    assert!(matches!(f.chat.items().last(), Some(Item::Notice { text, .. }) if text == "Stopped"));
}

#[test]
fn closing_the_drawing_closes_the_message_at_once() {
    let mut f = Fixture::new();
    f.send("box");
    let r = f.call("add_shape", rect(40.0));
    f.pump();
    r.try_recv().unwrap().unwrap();
    f.chat.abort(&mut f.editor);
    assert!(!f.chat.busy());
    assert!(!f.editor.session.is_previewing());
    assert_eq!(f.editor.session.undo_text(), Some("Agent chat: box"));
    // A late call of the stopped message is refused.
    let late = f.call("add_shape", rect(90.0));
    f.event(Event::TurnEnded { reason: "cancelled".into() });
    assert!(late.try_recv().unwrap().is_err());
    assert_eq!(f.shapes(), 1);
}

#[test]
fn new_chat_clears_the_conversation_and_keeps_the_agent() {
    let mut f = Fixture::new();
    f.send("hi");
    assert!(!f.chat.new_chat(), "not while a message is answered");
    f.event(Event::TurnEnded { reason: String::new() });
    assert!(f.chat.new_chat());
    assert!(f.chat.items().is_empty());
    assert_eq!(f.chat.state(), State::Starting);
    f.pump();
    assert_eq!(f.chat.state(), State::Ready);
    assert_eq!(f.chat.agent(), "Scripted 2");
    assert_eq!(f.script.lock().unwrap().new_sessions, 1);
    f.chat.disconnect(&mut f.editor);
    assert!(f.script.lock().unwrap().shut);
    assert_eq!(f.chat.state(), State::Off);
}

#[test]
fn modes_models_and_options_follow_the_agent() {
    let mut f = Fixture::new();
    f.event(Event::Modes { current: "a".into(), available: vec![("a".into(), "A".into()), ("b".into(), "B".into())] });
    f.event(Event::Modes { current: "b".into(), available: Vec::new() });
    assert_eq!(f.chat.modes().0.len(), 2);
    assert_eq!(f.chat.modes().1, "b");
    f.event(Event::ModelRejected("nope".into()));
    assert!(matches!(f.chat.items().last(), Some(Item::Notice { text, .. }) if text.contains("nope")));
}

#[test]
fn a_picture_of_the_page_goes_only_to_agents_that_take_pictures() {
    let mut f = Fixture::new();
    f.settings.attach_picture = true;
    let parts = f.chat.prompt_parts(&mut f.editor, &f.tools, &f.settings, "look");
    assert_eq!(parts.len(), 2);
    f.event(Event::Ready { agent: "S".into(), images: true });
    let parts = f.chat.prompt_parts(&mut f.editor, &f.tools, &f.settings, "look");
    assert!(
        matches!(parts.last(), Some(PromptPart::Image { mime, base64 }) if mime == "image/png" && base64.starts_with("iVBOR"))
    );
}
