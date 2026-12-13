//! AI agents in the open window (attach mode): an agent the person already uses drives this
//! window through `diagcraft-cli mcp`, as craft's design for apps says
//! (`craft::control::agents`, "Adding an app").
//!
//! - At start the connection file a crashed run left is removed and the launcher's switch is
//!   watched; a change asks for a frame.
//! - Agents may connect while `agents_allowed(AI-MCP flag, the launcher's switch, Let AI Agents
//!   Use DiagCraft)` and Allow Agent Control are on: one app-wide choice, saved with craft's agent
//!   settings in `agents.json` in the settings folder (`diagcraft_agents`), never per drawing.
//! - Each frame the link follows that choice (it listens on loopback with a token and publishes
//!   the connection file `diagcraft-cli mcp` reads), and the requests that came are answered:
//!   `diagcraft.tool {name, arguments}` runs one tool on the drawing, one undo step per call.
//!   While the assistant works or an edit is under way, only tools that look are run.

use crate::i18n::{tr, trf};
use craft::automation::ControlChannel;
use craft::automation::agents::{AgentLink, AgentSwitch, LinkProblem, remove_stale_connection};
use craft::automation::control::result_reply;
use craft::control::agents::{AgentFolders, AgentSettings};
use craft::ui::runtime::windows::WindowHost;
use diagcraft_agents::{APP_ID, APP_NAME, AgentPrefs, Served, WINDOW_METHOD, agent_toolset, folder_roots, serve_tool};
use diagcraft_engine::Editor;
use diagcraft_library::Catalog;
use diagcraft_tools::{Roots, ToolSet};
use egui::Context;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};

/// The agents' side of the window.
pub struct Agents {
    /// The settings folder: `agents.json`, the token and the connection file.
    dir: Option<PathBuf>,
    prefs: AgentPrefs,
    switch: AgentSwitch,
    /// The UI's context, for the switch's wake (known from the first frame).
    wake: Arc<OnceLock<Context>>,
    link: AgentLink,
    channel: Option<ControlChannel>,
    /// The agents' tools and folders; made again after the settings or the libraries change.
    tools: Option<(ToolSet, AgentFolders)>,
    /// The symbol libraries the tools use, loaded on a thread while agents may connect (loading
    /// takes seconds, which the window must not wait for).
    catalog: Option<Arc<Catalog>>,
    loading: Option<Receiver<Catalog>>,
}

impl Agents {
    /// Removes a stale connection file, reads the settings and watches the launcher's switch.
    pub fn new() -> Self {
        let dir = diagcraft_agents::settings_dir();
        if let Some(dir) = &dir {
            remove_stale_connection(dir);
        }
        let prefs = dir.as_deref().map(diagcraft_agents::load).unwrap_or_default();
        let wake: Arc<OnceLock<Context>> = Arc::new(OnceLock::new());
        let woken = wake.clone();
        let switch = AgentSwitch::watch(APP_ID, move || {
            if let Some(ctx) = woken.get() {
                ctx.request_repaint();
            }
        });
        let link = AgentLink::new(dir.clone(), format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION")));
        Agents { dir, prefs, switch, wake, link, channel: None, tools: None, catalog: None, loading: None }
    }

    /// The launcher's switch decides (the suite's `AI-MCP` flag is on); the app's own does nothing.
    pub fn launcher_decides(&self) -> bool {
        self.switch.mcp_flag()
    }

    /// craft's agent settings (control, folders, what happens when the window is closed).
    pub fn settings(&self) -> &AgentSettings {
        &self.prefs.settings
    }

    /// *Let AI Agents Use DiagCraft* is on.
    pub fn own_consent(&self) -> bool {
        self.prefs.let_agents_use
    }

    /// Agents (and the assistant) may use DiagCraft now.
    pub fn allowed(&self) -> bool {
        self.switch.allows(self.prefs.let_agents_use) && self.prefs.settings.allow_agent_control
    }

    /// The check of *Let AI Agents Use DiagCraft* in the menus: the app's own choice, or the
    /// launcher's while that decides.
    pub fn checked(&self) -> bool {
        if self.launcher_decides() { self.allowed() } else { self.own_consent() }
    }

    /// Turns *Let AI Agents Use DiagCraft* on or off and saves it; the status bar's message.
    pub fn set_own_consent(&mut self, on: bool) -> String {
        if self.launcher_decides() {
            return tr("AI agents are turned on and off in the launcher's AI agents setting").to_owned();
        }
        self.prefs.let_agents_use = on;
        let saved = match &self.dir {
            Some(dir) => diagcraft_agents::save(dir, &self.prefs),
            None => Err(tr("no settings folder: the choice lasts until DiagCraft quits").to_owned()),
        };
        let state = if on { tr("AI agents may use DiagCraft") } else { tr("AI agents may not use DiagCraft") };
        match saved {
            Ok(()) => state.to_owned(),
            Err(error) => {
                log::warn!("{error}");
                format!("{state} ({error})")
            }
        }
    }

    /// Forgets the tools, so the next call loads the symbol libraries again.
    pub fn libraries_changed(&mut self) {
        self.tools = None;
        self.catalog = None;
        self.loading = None;
    }

    /// The symbol libraries once loaded; starts loading them on a thread the first time. The
    /// thread asks for a frame when it is done.
    fn catalog(&mut self) -> Option<Arc<Catalog>> {
        if self.catalog.is_some() {
            return self.catalog.clone();
        }
        let Some(loading) = &self.loading else {
            let (tx, rx) = std::sync::mpsc::channel();
            let wake = self.wake.clone();
            let spawned = std::thread::Builder::new().name("diagcraft-agent-catalog".into()).spawn(move || {
                let _ = tx.send(crate::app::load_catalog().0);
                if let Some(ctx) = wake.get() {
                    ctx.request_repaint();
                }
            });
            if let Err(error) = spawned {
                log::warn!("agent symbol libraries: {error}");
                self.catalog = Some(Arc::new(crate::app::load_catalog().0));
                return self.catalog.clone();
            }
            self.loading = Some(rx);
            return None;
        };
        match loading.try_recv() {
            Ok(catalog) => {
                self.loading = None;
                self.catalog = Some(Arc::new(catalog));
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.loading = None, // the next frame tries again
        }
        self.catalog.clone()
    }

    /// Follows the settings and answers the agents' requests; call each frame. `busy` says why
    /// the drawing can't change now. Returns a status bar message when an agent changed it.
    pub fn frame(&mut self, ctx: &Context, editor: &mut Editor, busy: Option<&str>) -> Option<String> {
        let _ = self.wake.set(ctx.clone());
        let want = self.allowed().then_some(&self.prefs.settings);
        let update = self.link.sync(want, &WindowHost::of(ctx));
        if update.stopped {
            self.channel = None;
        }
        if let Some(requests) = update.requests {
            self.channel = Some(ControlChannel::new(requests));
        }
        if update.changed {
            self.tools = None;
        }
        // the requests wait in the channel (up to its reply deadline) until the libraries are in
        if self.channel.is_some() && self.tools.is_none() && self.catalog().is_none() {
            return None;
        }
        let mut edits = 0;
        while let Some(request) = self.channel.as_mut().and_then(ControlChannel::next_request) {
            let answer = self.answer(editor, &request.method, &request.params, busy);
            if answer.as_ref().is_ok_and(|served| served.changed) {
                edits += 1;
            }
            let _ = request.reply.send(result_reply(answer.map(|served| served.result)));
        }
        (edits > 0).then(|| {
            trf(
                "An AI agent changed the drawing ({edits} edit(s); Undo takes them back)",
                &[("edits", &edits.to_string())],
            )
        })
    }

    fn answer(
        &mut self,
        editor: &mut Editor,
        method: &str,
        params: &serde_json::Value,
        busy: Option<&str>,
    ) -> Result<Served, String> {
        if method != WINDOW_METHOD {
            return Err(format!("{APP_NAME} answers {WINDOW_METHOD} only, not {method}"));
        }
        if self.tools.is_none() {
            let folders = self.prefs.settings.folders(APP_NAME);
            let roots = folder_roots(&folders).unwrap_or_else(|error| {
                log::warn!("agent folders: {error}");
                self.link.note(LinkProblem::App(error));
                Roots::default()
            });
            let Some(catalog) = self.catalog() else { return Err("the symbol libraries are still loading".to_owned()) };
            self.tools = Some((agent_toolset(catalog, roots), folders));
        }
        let Some((tools, folders)) = &self.tools else { return Err("no tools".to_owned()) };
        serve_tool(tools, editor, folders, params, busy)
    }

    /// The status bar's word on agents while they may connect, or what keeps them out.
    pub fn status(&self) -> Option<String> {
        let status = self.link.status();
        match (&status.problem, status.port) {
            (Some(problem), _) => Some(trf("Agents: {problem}", &[("problem", &problem.to_string())])),
            (None, Some(port)) => Some(trf("Agents: on, port {port}", &[("port", &port.to_string())])),
            (None, None) => None,
        }
    }

    /// Stops listening and removes the connection file (the window closes).
    pub fn close(&mut self) {
        self.channel = None;
        self.link = AgentLink::new(None, String::new());
    }
}
