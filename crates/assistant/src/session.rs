//! The editor side: tool calls run against the [`Editor`] inside one [`Turn`] (one undo step for
//! the whole assistant turn).
//!
//! - [`AssistantSession`] drives a threaded [`Assistant`] from the UI thread: [`AssistantSession::send`]
//!   opens the turn, [`AssistantSession::pump`] (each frame) runs the tool calls and closes the
//!   turn when it is over, reporting [`TurnChanges`] in [`TurnEnd::changes`].
//! - [`HeadlessAssistant`] runs a whole turn synchronously on the calling thread (CLI, tests).

use crate::assistant::{Assistant, SendError, Waker};
use crate::conversation::{Conversation, ToolOutcome, ToolUse, TurnEnd};
use crate::credentials::ApiKey;
use crate::request::Config;
use crate::transport::Transport;
use crate::turn_loop::{self, Env, Event};
use diagcraft_engine::Editor;
use diagcraft_library::Catalog;
use diagcraft_tools::{FileAccess, ToolOptions, ToolSet, Turn};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The tools as the assistant uses them: file access unrestricted (it acts for the user in front
/// of it), undo steps labelled "Claude: ...".
pub fn assistant_toolset(catalog: Arc<Catalog>) -> ToolSet {
    ToolSet::with_options(catalog, ToolOptions { files: FileAccess::Unrestricted, label_prefix: "Claude".to_owned() })
}

/// The undo label of a turn: `Claude: <the start of the message>`.
pub fn turn_label(text: &str) -> String {
    let simple = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut label: String = simple.chars().take(40).collect();
    if simple.chars().count() > 40 {
        label.push('…');
    }
    format!("Claude: {label}")
}

/// Runs `calls` in `turn` and answers each.
pub fn run_tool_calls(tools: &ToolSet, turn: &mut Turn, editor: &mut Editor, calls: &[ToolUse]) -> Vec<ToolOutcome> {
    calls.iter().map(|c| ToolOutcome::from_result(c, &tools.call_in_turn(turn, editor, &c.name, &c.input))).collect()
}

/// The per-turn drawing context for the user message: the current page as describe_page gives it
/// (or a summary when it is very large), the selection's ids and the page count.
pub fn drawing_context(tools: &ToolSet, editor: &mut Editor) -> String {
    const MAX: usize = 60_000;
    let page = editor.page_index();
    let mut o = tools.call(editor, "describe_page", &json!({})).map(|r| r.data).unwrap_or_else(|_| json!({}));
    if !o.is_object() {
        o = json!({});
    }
    o["page"] = json!(page + 1);
    o["selection"] = Value::Array(editor.selection().iter().map(|id| json!(id.to_string())).collect());
    o["page_count"] = json!(editor.session.document().pages.len());
    let text = o.to_string();
    if text.len() <= MAX {
        return text;
    }
    let p = editor.page();
    json!({
        "page": page + 1,
        "name": p.map(|p| p.name.clone()).unwrap_or_default(),
        "shapes": p.map_or(0, |p| p.shapes.len()),
        "selection": o["selection"],
        "page_count": o["page_count"],
        "note": "page too large to inline; use describe_page",
    })
    .to_string()
}

/// A threaded [`Assistant`] wired to the editor. While a turn is open the canvas must not edit
/// the session (see [`Turn`]): the app refuses canvas input and MCP edits while
/// [`AssistantSession::busy`].
pub struct AssistantSession {
    pub assistant: Assistant,
    turn: Option<Turn>,
}

impl std::fmt::Debug for AssistantSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AssistantSession")
            .field("assistant", &self.assistant)
            .field("turn_open", &self.turn.is_some())
            .finish()
    }
}

impl AssistantSession {
    /// An assistant over `tools`' definitions.
    pub fn new(http: Arc<dyn Transport>, tools: &ToolSet) -> Self {
        AssistantSession { assistant: Assistant::new(http, tools.anthropic_tools(true)), turn: None }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.assistant.set_waker(waker);
    }

    pub fn busy(&self) -> bool {
        self.assistant.busy() || self.turn.is_some()
    }

    /// Opens the turn (one undo step) and sends the message.
    pub fn send(
        &mut self,
        editor: &mut Editor,
        key: &ApiKey,
        text: &str,
        context: Option<&str>,
    ) -> Result<(), SendError> {
        if self.busy() {
            return Err(SendError::Busy);
        }
        let turn = Turn::begin(editor, &turn_label(text));
        match self.assistant.send(key, text, context) {
            Ok(()) => {
                self.turn = Some(turn);
                Ok(())
            }
            Err(e) => {
                turn.rollback(editor);
                Err(e)
            }
        }
    }

    /// Polls the assistant, runs tool calls against `editor`, and closes the turn when it is over
    /// (its changes kept as one undo step, reported in [`TurnEnd::changes`]). Call each frame.
    pub fn pump(&mut self, editor: &mut Editor, tools: &ToolSet) -> Vec<Event> {
        let mut events = self.assistant.poll();
        for e in &mut events {
            match e {
                Event::ToolCalls(calls) => {
                    let outcomes = match self.turn.as_mut() {
                        Some(turn) => run_tool_calls(tools, turn, editor, calls),
                        None => calls.iter().map(|c| ToolOutcome::error(&c.id, &c.name, "not executed")).collect(),
                    };
                    self.assistant.submit_tool_results(outcomes);
                }
                Event::TurnDone(end) => {
                    if let Some(turn) = self.turn.take() {
                        end.changes = turn.end(editor);
                    }
                }
                _ => {}
            }
        }
        events
    }

    pub fn cancel(&mut self) {
        self.assistant.cancel();
    }

    /// Stops the turn and closes it now, keeping its changes (e.g. before the document closes);
    /// later [`AssistantSession::pump`] calls still deliver the turn's last events (tool calls are
    /// answered "not executed", [`Event::TurnDone`] has no changes).
    pub fn abort(&mut self, editor: &mut Editor) -> Option<diagcraft_tools::TurnChanges> {
        self.assistant.cancel();
        self.turn.take().map(|t| t.end(editor))
    }
}

/// Runs whole turns synchronously on the calling thread, against an editor it is given.
pub struct HeadlessAssistant {
    pub http: Arc<dyn Transport>,
    pub key: ApiKey,
    pub config: Config,
    pub conversation: Conversation,
    /// Set (from another thread) to stop the running turn.
    pub cancel: Arc<AtomicBool>,
}

impl std::fmt::Debug for HeadlessAssistant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeadlessAssistant")
            .field("key", &self.key)
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl HeadlessAssistant {
    pub fn new(http: Arc<dyn Transport>, key: ApiKey) -> Self {
        HeadlessAssistant {
            http,
            key,
            config: Config::default(),
            conversation: Conversation::new(),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Runs one turn: the tool calls go to `editor` inside one [`Turn`]; `on_event` sees every
    /// event, [`Event::TurnDone`] last.
    pub fn run_turn(
        &mut self,
        tools: &ToolSet,
        editor: &mut Editor,
        text: &str,
        context: Option<&str>,
        on_event: &mut dyn FnMut(&Event),
    ) -> TurnEnd {
        let defs = tools.anthropic_tools(true);
        self.conversation.trim();
        self.conversation.push_user(text, context);
        let env = Env { http: &*self.http, key: &self.key, config: &self.config, tools: &defs, cancel: &self.cancel };
        let mut turn = Turn::begin(editor, &turn_label(text));
        let mut end = {
            let mut emit = |e: Event| on_event(&e);
            let mut exec = |calls: Vec<ToolUse>| Some(run_tool_calls(tools, &mut turn, editor, &calls));
            turn_loop::run(&env, &mut self.conversation, &mut emit, &mut exec)
        };
        end.changes = turn.end(editor);
        on_event(&Event::TurnDone(end.clone()));
        end
    }
}
