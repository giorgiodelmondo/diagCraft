//! The chat's bridge: the agent's MCP server (`diagcraft-cli mcp`) reaches this window's chat, not
//! the window's attach-mode channel.
//!
//! While an agent is connected and agents may use DiagCraft, the chat runs a control server of its
//! own (craft's [`AgentLink`]) with its own token and connection file in its own folder
//! ([`diagcraft_agent_chat::link_dir`]), where it also writes the consent `diagcraft-cli mcp` reads
//! (`agents.json`: agents allowed, closed app = error, the app's agent folders). The agent is given
//! `diagcraft-cli mcp --settings-dir <that folder> --when-closed error`, so the CLI's attach mode
//! sends every tool call here and never runs one headless. Each request becomes a
//! [`ToolRequest`] for the chat, which judges it with the gate and runs it inside the message's
//! turn: the agent's calls join the message's one undo step instead of being an undo step each
//! (what calls through the window's own channel are). The token never passes through the agent.

use craft::automation::ControlChannel;
use craft::automation::agents::{AgentLink, remove_stale_connection};
use craft::automation::control::result_reply;
use craft::control::agents::{AgentFolders, AgentSettings, FOLDERS_TOOL, WhenAppClosed, folders_answer};
use craft::ui::runtime::windows::WindowHost;
use diagcraft_agent_chat::ToolRequest;
use diagcraft_agents::{APP_NAME, AgentPrefs, WINDOW_METHOD};
use diagcraft_tools::{ToolResult, mcp_result};
use egui::Context;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

/// The chat's control server and the requests it brings.
pub struct ChatLink {
    /// The chat's connection folder; `None` without a settings folder.
    dir: Option<PathBuf>,
    link: AgentLink,
    channel: Option<ControlChannel>,
    /// The consent last written to the folder.
    written: Option<AgentSettings>,
}

impl ChatLink {
    /// The link of the chat whose app keeps its settings in `settings_dir`. A connection file a
    /// crashed run left there is removed.
    pub fn new(settings_dir: Option<&Path>) -> Self {
        let dir = settings_dir.map(diagcraft_agent_chat::link_dir);
        if let Some(dir) = &dir {
            remove_stale_connection(dir);
        }
        let link = AgentLink::new(dir.clone(), format!("{APP_NAME} {} (agent chat)", env!("CARGO_PKG_VERSION")));
        ChatLink { dir, link, channel: None, written: None }
    }

    /// The connection folder the agent's MCP server is pointed at.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The settings the chat's server runs with: the app's folders, any free port, an error when
    /// the window is gone.
    fn settings(app: &AgentSettings) -> AgentSettings {
        let mut own = app.clone();
        own.allow_agent_control = true;
        own.control_port = 0;
        own.when_app_closed = WhenAppClosed::Error;
        own
    }

    /// Writes the folder's consent when it changed.
    fn write_consent(&mut self, settings: &AgentSettings) {
        let Some(dir) = &self.dir else { return };
        if self.written.as_ref() == Some(settings) {
            return;
        }
        let prefs = AgentPrefs { let_agents_use: true, settings: settings.clone() };
        match diagcraft_agents::save(dir, &prefs) {
            Ok(()) => self.written = Some(settings.clone()),
            Err(error) => log::warn!("agent chat link: {error}"),
        }
    }

    /// Follows `want` (the app's agent settings while the chat's agent runs and agents may use
    /// DiagCraft; `None` stops the server) and hands the requests that came to `chat`. Requests
    /// for the folders tool are answered here with `folders`.
    pub fn frame(
        &mut self,
        ctx: &Context,
        want: Option<&AgentSettings>,
        chat: &Sender<ToolRequest>,
        folders: &AgentFolders,
    ) {
        let own = want.map(Self::settings);
        if let Some(own) = &own {
            self.write_consent(own);
        }
        let update = self.link.sync(own.as_ref(), &WindowHost::of(ctx));
        if update.stopped {
            self.channel = None;
        }
        if let Some(requests) = update.requests {
            self.channel = Some(ControlChannel::new(requests));
        }
        while let Some(request) = self.channel.as_mut().and_then(ControlChannel::next_request) {
            if request.method != WINDOW_METHOD {
                let _ = request.reply.send(result_reply(Err(format!("the agent chat answers {WINDOW_METHOD} only"))));
                continue;
            }
            let Some(name) = request.params.get("name").and_then(Value::as_str).map(str::to_owned) else {
                let _ = request.reply.send(result_reply(Err(format!("{WINDOW_METHOD} needs the tool's `name`"))));
                continue;
            };
            if name == FOLDERS_TOOL {
                let answer = ToolResult { data: folders_answer(folders), image: None, changed: false };
                let _ = request.reply.send(result_reply(Ok(answer.mcp_result())));
                continue;
            }
            let arguments = request.params.get("arguments").cloned().unwrap_or(Value::Null);
            let reply = request.reply;
            let tool = ToolRequest::new(name, arguments, move |outcome| {
                let _ = reply.send(result_reply(Ok(mcp_result(&outcome))));
            });
            if let Err(unsent) = chat.send(tool) {
                unsent.0.answer(Err(diagcraft_tools::ToolError::failed("the agent chat is closed")));
            }
        }
    }

    /// Stops the server and removes its connection file (the window closes).
    pub fn close(&mut self) {
        self.channel = None;
        self.link = AgentLink::new(None, String::new());
    }
}
