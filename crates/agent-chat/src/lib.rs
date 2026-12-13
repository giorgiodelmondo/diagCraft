//! DiagCraft's agent chat, without UI: the Assistant panel talks to a coding agent the person
//! already has (Claude Code, Codex, Gemini CLI, OpenCode, ...) on their own subscription, over the
//! Agent Client Protocol. DiagCraft never handles the agent's credentials: an agent that needs a
//! sign-in says so, and the panel shows the agent's own login command.
//!
//! - [`backend`]: the [`ChatBackend`] seam. [`AcpBackend`] starts the agent as a child process
//!   ([`process`]) and speaks ACP over its stdio ([`acp`]); [`ApiBackend`] (optional) calls the
//!   Anthropic Messages API with the person's key instead.
//! - The agent gets DiagCraft's tools as an MCP server, `diagcraft-cli mcp` pointed at the chat's
//!   own connection folder ([`acp::McpBridge`]): its calls come back into this window's chat as
//!   [`ToolRequest`]s ([`Chat::tool_sender`]).
//! - [`gate`]: what each tool call may do (run, ask the person first, never).
//! - [`Chat`]: the conversation; each message is one [`diagcraft_tools::Turn`], so everything
//!   the agent changes while answering it undoes as one step.
//! - [`discover`]: which agents are installed; [`settings`]: the chat's app-wide settings;
//!   [`markdown`], [`export`]: replies as blocks, the conversation as Markdown.

pub mod acp;
mod acp_client;
mod api_backend;
pub mod backend;
mod chat;
pub mod discover;
pub mod export;
pub mod gate;
pub mod markdown;
pub mod process;
pub mod settings;

pub use acp_client::{AcpBackend, CANCEL_GRACE};
pub use api_backend::ApiBackend;
pub use backend::{ChatBackend, ContextKind, Event, PromptPart, StartContext, ToolReply, ToolRequest, WriteAsk};
pub use chat::{
    APPROVAL_TIMEOUT, Banner, Chat, Item, LABEL_PREFIX, MAX_ITEMS, MAX_PROMPT, MAX_REQUESTS, PICTURE_PIXELS, Pumped,
    State, Tone, brief_context, turn_label,
};
pub use gate::Policy;
pub use settings::ChatSettings;

use std::path::{Path, PathBuf};

/// The chat's folder in DiagCraft's settings folder.
pub const CHAT_FOLDER: &str = "agent-chat";

/// The agent's working folder: an empty folder of DiagCraft's own, so an agent's own file tools
/// (where it has them) see nothing of the person's.
pub fn work_dir(settings_dir: Option<&Path>) -> PathBuf {
    settings_dir.map_or_else(|| std::env::temp_dir().join("diagcraft-agent-chat"), |d| d.join(CHAT_FOLDER).join("work"))
}

/// The chat's connection folder: the token, connection file and consent `diagcraft-cli mcp
/// --settings-dir` reads for the chat's own bridge.
pub fn link_dir(settings_dir: &Path) -> PathBuf {
    settings_dir.join(CHAT_FOLDER).join("link")
}

/// Overrides where `diagcraft-cli` is looked for.
pub const CLI_ENV: &str = "DIAGCRAFT_CLI";

/// `diagcraft-cli`: [`CLI_ENV`], else beside `exe` (the app), else on the search path.
pub fn find_cli(exe: Option<&Path>) -> Option<PathBuf> {
    let name = if cfg!(windows) { "diagcraft-cli.exe" } else { "diagcraft-cli" };
    if let Some(p) = std::env::var_os(CLI_ENV).map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    exe.and_then(Path::parent)
        .map(|d| d.join(name))
        .filter(|p| p.is_file())
        .or_else(|| discover::find_in("diagcraft-cli", &discover::search_dirs()))
}
