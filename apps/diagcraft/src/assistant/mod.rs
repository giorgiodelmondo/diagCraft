//! The Assistant panel: a chat with a coding agent the person already has (Claude Code, Codex,
//! Gemini CLI, OpenCode, ...) on their own subscription, over the Agent Client Protocol
//! (`diagcraft-agent-chat`). DiagCraft never handles the agent's credentials: an agent that needs
//! a sign-in says so, and the panel shows the agent's own login command. Calling the Anthropic API
//! with a key of the person's stays available as a second backend.
//!
//! - Nothing is started while DiagCraft doesn't let AI agents use it: one app-wide choice (Tools ›
//!   Let AI Agents Use DiagCraft, or the launcher's switch), never per drawing. Turning it off
//!   stops the agent.
//! - The agent gets DiagCraft's tools as `diagcraft-cli mcp`, bridged to this window's chat
//!   ([`link`]): each call passes the gate (run, ask the person, or never) and runs inside the
//!   message's turn.
//! - A message is one undo step. While it is answered the canvas, the commands and scripts leave
//!   the drawing alone; when it ends, the shapes it added or changed are selected and a banner
//!   offers Keep or Undo.
//! - The chat's settings (on or off, the agent, the permissions, a custom agent's command) are
//!   app-wide, in `agent-chat.json` next to `agents.json` in the settings folder.

mod link;
mod view;

use crate::agents::Agents;
use crate::i18n::{tr, trf};
use craft::control::agents::AgentFolders;
use diagcraft_agent_chat::acp::{McpBridge, split_command};
use diagcraft_agent_chat::discover::{self, Detection};
use diagcraft_agent_chat::settings::{API_AGENT, CUSTOM_AGENT, TEST_AGENT, TEST_AGENT_ENV};
use diagcraft_agent_chat::{AcpBackend, ApiBackend, Chat, ChatBackend, ChatSettings, StartContext, Tone};
use diagcraft_agents::{agent_toolset, folder_roots};
use diagcraft_assistant::{KeyringStore, Onboarding, OnboardingEvent, UreqTransport};
use diagcraft_engine::Editor;
use diagcraft_library::Catalog;
use diagcraft_tools::{Roots, ToolSet};
use egui::{Context, Ui};
use link::ChatLink;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// One agent the picker offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    /// Its command; empty for the API backend.
    pub argv: Vec<String>,
}

/// What the person did in the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Send,
    Stop,
    NewChat,
    Keep,
    Undo,
    /// Give the app-wide consent (the app does it).
    Allow,
    Connect,
    Disconnect,
    Refresh,
    Pick(String),
    Authenticate(String),
    Permission(usize, Option<String>),
    Approve {
        id: u64,
        allow: bool,
        always: bool,
    },
    SetMode(String),
    SetModel(String),
    SetConfig(String, String),
    Settings(ChatSettings),
    SaveKey,
    ForgetKey,
    CopyChat,
    Copy(String),
}

/// The panel's state, the chat and its bridge.
pub struct AssistantPanel {
    chat: Chat,
    settings: ChatSettings,
    settings_dir: Option<PathBuf>,
    link: ChatLink,
    catalog: Arc<Catalog>,
    /// The chat's tools and the folders they were made for.
    tools: Option<(ToolSet, AgentFolders)>,
    /// The app's agent folders, as the last frame found them.
    folders: AgentFolders,
    detection: Option<Detection>,
    detecting: Option<Receiver<Detection>>,
    /// The agent picked in the picker.
    picked: String,
    input: String,
    key_input: String,
    custom_input: String,
    /// The API backend's key (made when that backend is picked).
    onboarding: Option<Onboarding>,
    show_settings: bool,
    ctx: Option<Context>,
}

impl AssistantPanel {
    pub fn new(catalog: Catalog) -> Self {
        let settings_dir = diagcraft_agents::settings_dir();
        let settings = settings_dir.as_deref().map(diagcraft_agent_chat::settings::load).unwrap_or_default();
        AssistantPanel {
            chat: Chat::new(),
            picked: settings.agent.clone(),
            custom_input: settings.custom_command.clone(),
            link: ChatLink::new(settings_dir.as_deref()),
            settings,
            settings_dir,
            catalog: Arc::new(catalog),
            tools: None,
            folders: AgentFolders::default(),
            detection: None,
            detecting: None,
            input: String::new(),
            key_input: String::new(),
            onboarding: None,
            show_settings: false,
            ctx: None,
        }
    }

    /// A message is being answered: the drawing is the agent's until it ends.
    pub fn busy(&self) -> bool {
        self.chat.busy()
    }

    /// The shapes the last message added and changed, while its banner offers Keep or Undo: the
    /// canvas marks them.
    pub fn marks(&self) -> Option<crate::canvas::AgentMarks> {
        let banner = self.chat.banner()?;
        let c = &banner.changes;
        Some(crate::canvas::AgentMarks { added: c.added.clone(), changed: c.changed.clone() })
    }

    /// Stops the message being answered and closes it, keeping what it did (before the drawing
    /// closes or is replaced).
    pub fn abort(&mut self, editor: &mut Editor) {
        self.chat.abort(editor);
    }

    /// Stops the agent and its bridge, waiting for the agent to end (the window closes).
    pub fn close(&mut self, editor: &mut Editor) {
        self.chat.shutdown(editor);
        self.link.close();
    }

    /// Forgets the tools, so the next call loads the symbol libraries again.
    pub fn libraries_changed(&mut self, catalog: Catalog) {
        self.catalog = Arc::new(catalog);
        self.tools = None;
    }

    fn save_settings(&mut self) {
        let Some(dir) = &self.settings_dir else { return };
        if let Err(error) = diagcraft_agent_chat::settings::save(dir, &self.settings) {
            log::warn!("{error}");
            self.chat.notice(trf("The chat's settings could not be saved: {error}", &[("error", &error)]), Tone::Warn);
        }
    }

    /// Makes the chat's tools over the app's agent folders when they are missing or the folders
    /// changed.
    fn ensure_tools(&mut self, folders: &AgentFolders) {
        if self.tools.as_ref().is_none_or(|(_, f)| f != folders) {
            let roots = folder_roots(folders).unwrap_or_else(|error| {
                log::warn!("agent folders: {error}");
                Roots::default()
            });
            self.tools = Some((agent_toolset(self.catalog.clone(), roots), folders.clone()));
        }
    }

    /// Looks for installed agents off the window thread.
    fn detect(&mut self) {
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new().name("agent-discovery".into()).spawn(move || {
            let _ = tx.send(discover::detect());
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
        match spawned {
            Ok(_) => self.detecting = Some(rx),
            Err(error) => log::warn!("agent discovery: {error}"),
        }
    }

    /// The agents the picker offers: those found, the custom command, the test command, the API.
    pub fn choices(&self) -> Vec<Choice> {
        let mut out: Vec<Choice> = Vec::new();
        for found in self.detection.iter().flat_map(|d| &d.found) {
            let mut label = found.name.to_owned();
            if let Some(v) = &found.version {
                label.push_str(&format!(" {v}"));
            }
            let login = found.login.words();
            if !login.is_empty() {
                label.push_str(&format!(" ({login})"));
            }
            out.push(Choice { id: found.id.to_owned(), label, argv: found.argv.clone() });
        }
        let custom = split_command(&self.settings.custom_command);
        if !custom.is_empty() {
            out.push(Choice { id: CUSTOM_AGENT.into(), label: tr("Custom Agent").into(), argv: custom });
        }
        let test = std::env::var(TEST_AGENT_ENV).map(|c| split_command(&c)).unwrap_or_default();
        if !test.is_empty() {
            out.push(Choice { id: TEST_AGENT.into(), label: tr("Test Agent").into(), argv: test });
        }
        out.push(Choice { id: API_AGENT.into(), label: tr("Claude API (your API key)").into(), argv: Vec::new() });
        out
    }

    /// The picked agent, else the one used last, else the first found.
    fn current(&self, choices: &[Choice]) -> Option<Choice> {
        choices
            .iter()
            .find(|c| c.id == self.picked)
            .or_else(|| choices.iter().find(|c| c.id == self.settings.agent))
            .or_else(|| choices.first())
            .cloned()
    }

    fn onboarding(&mut self) -> &mut Onboarding {
        self.onboarding
            .get_or_insert_with(|| Onboarding::new(Box::new(KeyringStore::new()), Arc::new(UreqTransport::new())))
    }

    /// Starts the picked agent.
    fn connect(&mut self, editor: &mut Editor) {
        let Some(choice) = self.current(&self.choices()) else { return };
        let folders = self.folders.clone();
        self.ensure_tools(&folders);
        let wake = self.ctx.clone();
        let cwd = diagcraft_agent_chat::work_dir(self.settings_dir.as_deref());
        if let Err(error) = std::fs::create_dir_all(&cwd) {
            self.chat.failed(format!("{}: {error}", cwd.display()));
            return;
        }
        let exe = std::env::current_exe().ok();
        let cli = diagcraft_agent_chat::find_cli(exe.as_deref());
        let bridge = cli.zip(self.link.dir()).map(|(cli, dir)| McpBridge { cli, link_dir: dir.to_path_buf() });
        let start = StartContext {
            cwd,
            bridge: bridge.clone(),
            tools: self.chat.tool_sender(),
            wake: Box::new(move || {
                if let Some(ctx) = &wake {
                    ctx.request_repaint();
                }
            }),
        };
        let started: Result<Box<dyn ChatBackend>, String> = if choice.id == API_AGENT {
            let key = self.onboarding().api_key().cloned();
            let defs = self.tools.as_ref().map(|(t, _)| t.anthropic_tools(true)).unwrap_or_default();
            match key {
                Some(key) => Ok(Box::new(ApiBackend::start(Arc::new(UreqTransport::new()), key, defs, start))),
                None => Err(tr("enter an API key first").to_owned()),
            }
        } else {
            AcpBackend::start(&choice.argv, start).map(|b| Box::new(b) as Box<dyn ChatBackend>)
        };
        match started {
            Ok(backend) => {
                self.chat.connect(editor, backend, &choice.id);
                if bridge.is_none() {
                    self.chat.notice(
                        tr("diagcraft-cli was not found next to DiagCraft: the agent can't reach the drawing"),
                        Tone::Warn,
                    );
                }
            }
            Err(error) => self
                .chat
                .failed(trf("{agent} could not start: {error}", &[("agent", &choice.label), ("error", &error)])),
        }
        if self.settings.agent != choice.id {
            self.settings.agent = choice.id;
            self.save_settings();
        }
    }

    /// Takes the agent's events and runs its tool calls; call each frame. `agents` says whether
    /// AI agents may use DiagCraft and which folders they may use. Returns a message for the
    /// status bar when a message ended.
    pub fn pump(&mut self, ctx: &Context, editor: &mut Editor, agents: &Agents) -> Option<String> {
        self.ctx.get_or_insert_with(|| ctx.clone());
        if let Some(event) = self.onboarding.as_mut().and_then(Onboarding::poll) {
            match event {
                OnboardingEvent::Validated(text) => self.chat.notice(text, Tone::Good),
                OnboardingEvent::Failed(text) => self.chat.notice(text, Tone::Bad),
            }
        }
        if let Some(found) = self.detecting.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.detection = Some(found);
            self.detecting = None;
        }
        let allowed = agents.allowed() && self.settings.enabled;
        if !allowed && self.chat.connected() {
            self.chat.disconnect(editor);
            self.chat.notice(tr("The agent was stopped: AI agents may not use DiagCraft now"), Tone::Warn);
        }
        let folders = agents.settings().folders(diagcraft_agents::APP_NAME);
        let want = (allowed && self.chat.connected()).then(|| agents.settings());
        let sender = self.chat.tool_sender();
        self.link.frame(ctx, want, &sender, &folders);
        self.ensure_tools(&folders);
        self.folders = folders;
        let (tools, _) = self.tools.as_ref()?;
        self.chat.pump(editor, tools, &self.settings).status
    }

    /// The Assistant panel; `allowed` is the app-wide consent to AI agents, which the person can
    /// give here when `can_allow`. Returns true when they asked to allow it.
    pub fn panel(&mut self, ui: &mut Ui, editor: &mut Editor, allowed: bool, can_allow: bool) -> bool {
        self.ctx.get_or_insert_with(|| ui.ctx().clone());
        if self.detection.is_none() && self.detecting.is_none() && allowed && self.settings.enabled {
            self.detect();
        }
        let choices = self.choices();
        let current = self.current(&choices);
        let actions = view::show(ui, self, &choices, current.as_ref(), allowed, can_allow);
        let mut allow = false;
        for action in actions {
            allow |= action == Action::Allow;
            self.act(action, editor, ui.ctx());
        }
        allow
    }

    fn act(&mut self, action: Action, editor: &mut Editor, ctx: &Context) {
        match action {
            Action::Send => self.send(editor),
            Action::Stop => self.chat.cancel(),
            Action::NewChat => {
                if !self.chat.new_chat() {
                    self.chat.notice(tr("Wait for the message to be answered, or press Stop"), Tone::Info);
                }
            }
            Action::Keep => self.chat.keep(),
            Action::Undo => {
                self.chat.undo(editor);
            }
            Action::Allow => {}
            Action::Connect => self.connect(editor),
            Action::Disconnect => self.chat.disconnect(editor),
            Action::Refresh => self.detect(),
            Action::Pick(id) => self.picked = id,
            Action::Authenticate(method) => self.chat.authenticate(&method),
            Action::Permission(index, option) => self.chat.answer_permission(index, option.as_deref()),
            Action::Approve { id, allow, always } => self.approve(editor, id, allow, always),
            Action::SetMode(mode) => self.chat.set_mode(&mode),
            Action::SetModel(model) => self.chat.set_model(&model),
            Action::SetConfig(id, value) => self.chat.set_config_option(&id, &value),
            Action::Settings(settings) => {
                self.settings = settings;
                self.save_settings();
            }
            Action::SaveKey => {
                let key = std::mem::take(&mut self.key_input);
                if !self.onboarding().submit_key(key.trim()) {
                    self.chat.notice(tr("That does not look like an API key"), Tone::Bad);
                }
            }
            Action::ForgetKey => {
                if let Err(error) = self.onboarding().remove_stored_key() {
                    self.chat.notice(error, Tone::Bad);
                }
                self.onboarding().refresh();
            }
            Action::CopyChat => {
                ctx.copy_text(self.chat.transcript());
                self.chat.notice(tr("The conversation was copied as Markdown"), Tone::Info);
            }
            Action::Copy(text) => ctx.copy_text(text),
        }
    }

    fn approve(&mut self, editor: &mut Editor, id: u64, allow: bool, always: bool) {
        let Some((tools, _)) = self.tools.as_ref() else { return };
        if let Some(tool) = self.chat.approve(editor, tools, id, allow, always) {
            let agent = self.chat.agent_id().to_owned();
            self.settings.remember(&agent, &tool);
            self.save_settings();
        }
    }

    fn send(&mut self, editor: &mut Editor) {
        let text = self.input.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let Some((tools, _)) = self.tools.as_ref() else { return };
        let parts = self.chat.prompt_parts(editor, tools, &self.settings, &text);
        if self.chat.send(editor, &text, parts) {
            self.input.clear();
        } else if self.chat.busy() {
            self.chat.notice(tr("Wait for the answer, or press Stop"), Tone::Info);
        } else {
            self.chat.notice(tr("Connect an agent first"), Tone::Info);
        }
    }
}
