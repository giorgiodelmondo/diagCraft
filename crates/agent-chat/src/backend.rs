//! The seam between the chat and whatever answers it. The chat ([`crate::Chat`]: the conversation,
//! sign-in, permission questions, turns, undo, the tool gate) only talks to a [`ChatBackend`]. The
//! first backend is [`crate::AcpBackend`], which drives an agent the person already has over the
//! Agent Client Protocol; [`crate::ApiBackend`] calls the Anthropic Messages API itself with the
//! person's key. A backend's tool calls reach the chat as [`ToolRequest`]s, whether they come from
//! the agent's MCP server through the window's bridge or from the backend's own tool loop
//! ([`StartContext::tools`]): they all pass the same gate, count against the same per-message
//! limit and undo as one step.

use crate::acp::{AuthMethod, ConfigOption, McpBridge, ModelInfo, PermissionOption, ToolStatus};
use diagcraft_tools::{ToolError, ToolResult};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

/// One part of a message to the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptPart {
    /// What the person wrote.
    Text(String),
    /// Where the person is in the drawing (page, selection), as the chat words it.
    Context(String),
    /// A picture of the page (PNG), sent only to agents that take images.
    Image { mime: String, base64: String },
}

/// What a backend reports to the chat.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Ready for a message. `agent`: its name and version; `images`: it takes pictures.
    Ready { agent: String, images: bool },
    /// Text it streams (`thought`: its reasoning, shown dimmed).
    Text { thought: bool, text: String },
    /// A new tool call, or news about one.
    Tool { id: String, title: Option<String>, kind: Option<String>, status: Option<ToolStatus>, output: Option<String> },
    /// Its plan, replaced whole: each entry with its status.
    Plan(Vec<(String, String)>),
    /// It asks before running something of its own; answered with [`ChatBackend::answer_permission`].
    /// `write`: the file one of its own write tools would write; `plan`: the plan it asks the
    /// person to approve.
    Permission {
        key: u64,
        title: String,
        kind: Option<String>,
        options: Vec<PermissionOption>,
        write: Option<WriteAsk>,
        plan: Option<String>,
    },
    /// It needs the person to sign in; `methods` are its own ways to do so (none: a key is needed).
    AuthRequired { methods: Vec<AuthMethod> },
    /// What it says about its login.
    AuthStatus(String),
    /// Its own modes (ask, accept edits, plan, ...) and the current one (empty list: only the
    /// current one changed).
    Modes { current: String, available: Vec<(String, String)> },
    /// Its models (empty list: only the current one changed).
    Models { current: String, available: Vec<ModelInfo> },
    /// It refused the model it was just sent, and says why.
    ModelRejected(String),
    /// Its select options, a whole snapshot.
    ConfigOptions(Vec<ConfigOption>),
    /// A change of a select option was answered.
    ConfigOptionFinished { id: String, result: Result<Vec<ConfigOption>, String> },
    /// The message is answered (`reason`: why it stopped, empty for a normal end).
    TurnEnded { reason: String },
    /// Something failed; the backend still runs unless [`Event::Exited`] follows.
    Error(String),
    /// It ended; its last error output.
    Exited { tail: Vec<String> },
}

/// What a tool call is answered with: the tool's result, or why it did not run.
pub type ToolReply = Result<ToolResult, ToolError>;

/// One tool call for the chat to judge and run in the current message's turn.
pub struct ToolRequest {
    /// The tool's name ([`diagcraft_tools::ToolSet`]).
    pub name: String,
    /// Its arguments (an object).
    pub arguments: Value,
    /// Takes the answer; called exactly once.
    pub reply: Box<dyn FnOnce(ToolReply) + Send>,
}

impl ToolRequest {
    /// A request answered through `reply`.
    pub fn new(name: impl Into<String>, arguments: Value, reply: impl FnOnce(ToolReply) + Send + 'static) -> Self {
        ToolRequest { name: name.into(), arguments, reply: Box::new(reply) }
    }

    /// Answers it.
    pub fn answer(self, reply: ToolReply) {
        (self.reply)(reply);
    }
}

impl std::fmt::Debug for ToolRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolRequest").field("name", &self.name).field("arguments", &self.arguments).finish()
    }
}

/// How much of the drawing a backend wants with each message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextKind {
    /// The page, the selection and the page count (the agent reads more with its tools).
    Brief,
    /// The current page described in full ([`diagcraft_assistant::drawing_context`]).
    Full,
}

/// What a backend gets to start.
pub struct StartContext {
    /// Its working folder: an empty folder of DiagCraft's own, not the person's files.
    pub cwd: PathBuf,
    /// The MCP server that reaches this window, for backends that start MCP servers; `None` when
    /// it could not be set up.
    pub bridge: Option<McpBridge>,
    /// Where tool calls run in process go, for backends that run their own tool loop.
    pub tools: Sender<ToolRequest>,
    /// Wakes the window when something arrives.
    pub wake: Box<dyn Fn() + Send + Sync>,
}

/// A file one of the agent's own write tools asks to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteAsk {
    pub path: PathBuf,
    /// It is Claude Code's plan, in the plan folder of DiagCraft's own working folder
    /// ([`crate::acp::is_plan_file`]): the one write the chat allows.
    pub plan_file: bool,
}

/// A chat backend. Methods never block the frame; answers arrive through [`ChatBackend::poll`].
pub trait ChatBackend {
    /// What arrived since the last call.
    fn poll(&mut self) -> Vec<Event>;
    /// Sends a message (only after [`Event::Ready`] and while no message is being answered).
    fn prompt(&mut self, parts: &[PromptPart]);
    /// Stops the message being answered; open permission questions count as cancelled.
    fn cancel(&mut self);
    /// Releases the conversation and starts a fresh one; [`Event::Ready`] follows. A message
    /// being answered is cancelled first. A process backend may restart its agent.
    fn new_session(&mut self);
    /// Answers an [`Event::Permission`] with one of its options (`None`: cancelled).
    fn answer_permission(&mut self, key: u64, option: Option<&str>);
    /// Asks the backend to sign in by itself with one of its methods (it opens the browser).
    fn authenticate(&mut self, _method: &str) {}
    /// Uses one of the models it reported in [`Event::Models`].
    fn set_model(&mut self, _model: &str) {}
    /// Switches to one of the modes it reported in [`Event::Modes`].
    fn set_mode(&mut self, _mode: &str) {}
    /// Sets one of the select options it reported in [`Event::ConfigOptions`].
    fn set_config_option(&mut self, _id: &str, _value: &str) {}
    /// How much of the drawing it wants with each message.
    fn context_kind(&self) -> ContextKind {
        ContextKind::Brief
    }
    /// Its process, for status and tests.
    fn pid(&self) -> Option<u32> {
        None
    }
    /// Ends it and everything it started. `wait`: block until done (quitting).
    fn shutdown(&mut self, wait: bool);
}

/// A message's parts as ACP content blocks.
pub fn content_blocks(parts: &[PromptPart]) -> Vec<Value> {
    parts
        .iter()
        .map(|p| match p {
            PromptPart::Text(t) => serde_json::json!({"type": "text", "text": t}),
            PromptPart::Context(t) => serde_json::json!({"type": "text", "text": format!("[DiagCraft] {t}")}),
            PromptPart::Image { mime, base64 } => {
                serde_json::json!({"type": "image", "mimeType": mime, "data": base64})
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_go_as_image_blocks_and_the_context_as_marked_text() {
        let b = content_blocks(&[
            PromptPart::Text("hi".into()),
            PromptPart::Context("page 1 of 2".into()),
            PromptPart::Image { mime: "image/png".into(), base64: "AA==".into() },
        ]);
        assert_eq!(b[0]["text"], "hi");
        assert_eq!(b[1]["text"], "[DiagCraft] page 1 of 2");
        assert_eq!(b[2]["type"], "image");
        assert_eq!(b[2]["mimeType"], "image/png");
    }

    #[test]
    fn a_tool_request_is_answered_through_its_reply() {
        let (tx, rx) = std::sync::mpsc::channel();
        let request = ToolRequest::new("list_pages", serde_json::json!({}), move |r| {
            let _ = tx.send(r);
        });
        assert_eq!(format!("{request:?}"), r#"ToolRequest { name: "list_pages", arguments: Object {} }"#);
        request.answer(Err(ToolError::failed("no")));
        assert!(rx.recv().unwrap().is_err());
    }
}
