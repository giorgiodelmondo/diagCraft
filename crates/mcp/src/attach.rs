//! Attach mode: `diagcraft-cli mcp` sends each tool call to the open DiagCraft window when it
//! accepts agents, otherwise to a session without a window (craft's [`Live`]).
//!
//! Before every call [`Live::resolve`] reads the connection file in DiagCraft's settings folder:
//! a window that accepts agents gets the call as [`WINDOW_METHOD`] over craft's control channel
//! (challenged sign-in with the token its file names); otherwise the call runs on a headless
//! editor, with the folders given on the command line when the person doesn't let agents use
//! DiagCraft (as `mcp` always worked), or as the closed-app choice says when they do
//! (`--when-closed launch|headless|error`, else the saved `whenAppClosed`). `--headless` skips
//! the window altogether.

use crate::options::{OPEN_FLAG, Options, READ_ROOT_FLAG, WRITE_ROOT_FLAG};
use crate::server::{DiagTools, GUIDE, INFO, open_drawing};
use craft::automation::client::{ConnectError, ControlClient};
use craft::control::agents::{
    AgentFolders, FOLDERS_TOOL, HeadlessFolders, LaunchFn, Live, LiveConfig, Route, WhenAppClosed, Window, find_window,
    folders_answer, folders_tool, probe, read_connection,
};
use craft::mcp::roots::{Access, Roots};
use craft::mcp_server::{Options as ServerOptions, Server, Tools};
use diagcraft_agents::{APP_ID, APP_NAME, WINDOW_METHOD, consent, folders_of, tool_params};
use diagcraft_library::Catalog;
use diagcraft_model::Document;
use diagcraft_tools::{ErrorCode, ToolError, ToolResult, ToolSet};
use serde_json::Value;
use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// The settings folder to look for the open window in (tests; DiagCraft's own otherwise).
pub const SETTINGS_DIR_FLAG: &str = "--settings-dir";
/// What to do while DiagCraft lets agents in but is closed: `launch`, `headless` or `error`.
pub const WHEN_CLOSED_FLAG: &str = "--when-closed";
/// Never use the open window: a session without one, on the roots given.
pub const HEADLESS_FLAG: &str = "--headless";

/// How to start the server in attach mode.
pub const ATTACH_USAGE: &str = "diagcraft-cli mcp [--open <drawing>] [--automation-read-root <dir>...] \
     [--automation-write-root <dir>...] [--when-closed launch|headless|error] [--headless]";

/// The options of `diagcraft-cli mcp`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachOptions {
    /// The drawing and the roots of a session without a window.
    pub mcp: Options,
    /// Where DiagCraft's settings and connection file are; `None` is DiagCraft's own folder.
    pub settings_dir: Option<PathBuf>,
    /// Overrides the saved closed-app choice.
    pub when_closed: Option<WhenAppClosed>,
    /// Never use the open window.
    pub headless: bool,
}

impl AttachOptions {
    /// The options from the arguments after `mcp`. The roots are required with `--headless`
    /// only; [`serve_attached`] requires them when no window can take the calls.
    pub fn parse(args: &[String]) -> Result<AttachOptions, String> {
        let mut o = AttachOptions::default();
        let mut rest = Vec::new();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((f, v)) if f.starts_with("--") => (f, Some(v.to_owned())),
                _ => (arg.as_str(), None),
            };
            if [OPEN_FLAG, READ_ROOT_FLAG, WRITE_ROOT_FLAG].contains(&flag) {
                rest.push(arg.clone());
                if inline.is_none()
                    && let Some(value) = it.next()
                {
                    rest.push(value.clone());
                }
                continue;
            }
            if flag == HEADLESS_FLAG && inline.is_none() {
                o.headless = true;
                continue;
            }
            if ![SETTINGS_DIR_FLAG, WHEN_CLOSED_FLAG].contains(&flag) {
                return Err(format!("unknown argument `{arg}`\nusage: {ATTACH_USAGE}"));
            }
            let value = inline
                .or_else(|| it.next().cloned())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("{flag} needs a value\nusage: {ATTACH_USAGE}"))?;
            if flag == SETTINGS_DIR_FLAG {
                o.settings_dir = Some(PathBuf::from(value));
            } else {
                let choice = WhenAppClosed::parse(&value).ok_or_else(|| {
                    format!("{WHEN_CLOSED_FLAG} is one of {}, not `{value}`", WhenAppClosed::NAMES.join(", "))
                })?;
                o.when_closed = Some(choice);
            }
        }
        o.mcp = Options::parse_loose(&rest, ATTACH_USAGE)?;
        if o.headless {
            o.mcp.require_roots(ATTACH_USAGE)?;
        }
        Ok(o)
    }
}

/// What every client is told at `initialize` in attach mode.
pub fn attach_instructions() -> String {
    format!(
        "{GUIDE} When {APP_NAME} is open and lets agents use it, each call works on the drawing in its window, \
         where the person sees it; otherwise on a drawing without a window. {FOLDERS_TOOL} tells the folders \
         files may be opened from and exported to."
    )
}

/// A tool result that failed with `message`.
fn failed(message: &str) -> Value {
    ToolError::new(ErrorCode::Failed, message).mcp_result()
}

/// The open window's control connection, made again when it was lost.
#[derive(Clone)]
pub struct WindowClient(Rc<RefCell<WindowConn>>);

struct WindowConn {
    addr: SocketAddr,
    token: String,
    client: Option<ControlClient>,
}

impl WindowClient {
    /// Signs in to `window` with the challenge handshake.
    pub fn connect(window: &Window) -> Result<WindowClient, String> {
        let addr: SocketAddr = window.addr().parse().map_err(|e| format!("{}: {e}", window.addr()))?;
        let client = sign_in(addr, &window.token)?;
        Ok(WindowClient(Rc::new(RefCell::new(WindowConn { addr, token: window.token.clone(), client: Some(client) }))))
    }

    /// Runs tool `name` in the window; its MCP result, or why the window did not answer. A call is
    /// never sent twice: a connection lost during it is made again for the next call only.
    pub fn call(&self, name: &str, args: &Value) -> Result<Value, String> {
        let mut conn = self.0.borrow_mut();
        let mut client = match conn.client.take().filter(ControlClient::is_usable) {
            Some(client) => client,
            None => sign_in(conn.addr, &conn.token).map_err(|e| format!("couldn't reach {APP_NAME}'s window: {e}"))?,
        };
        let reply = client.call(WINDOW_METHOD, tool_params(name, args));
        if !client.is_broken() {
            conn.client = Some(client);
        }
        reply
    }
}

/// How many times a connection the network failed is tried (nothing is sent before the sign-in, so
/// trying again is safe): a busy system, or one checking a new program's first connections, can
/// hold a loopback connection past craft's connect timeout.
const CONNECT_ATTEMPTS: u32 = 4;
/// The pause between those attempts.
const CONNECT_PAUSE: std::time::Duration = std::time::Duration::from_millis(250);

/// Signs in to the window at `addr` with the challenge handshake, trying again after a network
/// failure; a refusal is final.
fn sign_in(addr: SocketAddr, token: &str) -> Result<ControlClient, String> {
    let mut attempt = 1;
    loop {
        match ControlClient::connect_challenged(addr, token) {
            Ok(client) => return Ok(client),
            Err(ConnectError::Transport(why)) if attempt < CONNECT_ATTEMPTS => {
                log::info!("connecting to {APP_NAME}'s window (attempt {attempt}): {why}");
                attempt += 1;
                std::thread::sleep(CONNECT_PAUSE);
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// A session without a window: a headless editor and the folders its files go through.
#[derive(Clone)]
pub struct Headless(Rc<RefCell<HeadlessSession>>);

struct HeadlessSession {
    tools: DiagTools,
    folders: AgentFolders,
}

impl Headless {
    /// A session over a new drawing, or `open` (inside a read root), with files inside `read` /
    /// `write` only. At least one folder is needed.
    pub fn new(
        catalog: Arc<Catalog>,
        open: Option<&Path>,
        read: &[PathBuf],
        write: &[PathBuf],
    ) -> Result<Self, String> {
        if read.is_empty() && write.is_empty() {
            return Err(format!("no folders to open files from or save them to ({READ_ROOT_FLAG}, {WRITE_ROOT_FLAG})"));
        }
        let roots = Roots::new(read, write).map_err(|e| e.to_string())?;
        let doc = match open {
            Some(path) => open_drawing(path, &roots)?,
            None => Document::default(),
        };
        let folders = folders_of(roots.read(), roots.write().first().map(PathBuf::as_path));
        Ok(Headless(Rc::new(RefCell::new(HeadlessSession { tools: DiagTools::new(catalog, roots, doc), folders }))))
    }

    /// Runs tool `name` on the headless editor; its MCP result.
    pub fn call(&self, name: &str, args: &Value) -> Value {
        let mut session = self.0.borrow_mut();
        if name == FOLDERS_TOOL {
            return ToolResult { data: folders_answer(&session.folders), image: None, changed: false }.mcp_result();
        }
        session.tools.call(name, args)
    }

    /// The drawing of the session (tests).
    pub fn document(&self) -> Document {
        self.0.borrow().tools.editor().session.document().clone()
    }
}

/// Where calls go.
enum Router {
    /// `--headless`, or no settings folder: always this session.
    Fixed(Headless),
    /// The open window when there is one; `dir` is the settings folder its connection file is in.
    Live { live: Box<Live<WindowClient, Headless>>, dir: PathBuf },
}

/// How long a listed window may take to accept a connection before a call goes elsewhere. craft
/// looks for the window with a shorter wait, which a busy system (or one checking a program's
/// first connections) can exceed: the call would then go to a session without a window, or fail.
const WINDOW_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Whether the connection file in `dir` lists a window and it accepts a connection within
/// [`WINDOW_WAIT`]. The connection also warms the way for craft's own, shorter check.
fn listed_window_answers(dir: &Path) -> bool {
    matches!(read_connection(dir), Ok(Some(c)) if probe(c.port, WINDOW_WAIT))
}

/// DiagCraft's tools in attach mode, served by craft's [`Server`].
pub struct AttachTools {
    listing: Vec<Value>,
    router: Router,
}

impl AttachTools {
    /// The tools of `options`; `settings_dir` is DiagCraft's settings folder (`None`: none, so
    /// headless only), `launch` starts the app when the closed-app choice says so. Errors: roots
    /// that cannot be used, a drawing outside them, no roots while no window can take the calls.
    pub fn new(
        options: &AttachOptions,
        settings_dir: Option<PathBuf>,
        catalog: Arc<Catalog>,
        launch: Option<LaunchFn>,
    ) -> Result<AttachTools, String> {
        let mut listing = ToolSet::new(catalog.clone()).mcp_tools();
        listing.push(folders_tool());
        let o = &options.mcp;
        let (read, write) = (o.read_roots.clone(), o.write_roots.clone());
        if !read.is_empty() || !write.is_empty() {
            let roots = Roots::new(&read, &write).map_err(|e| e.to_string())?;
            if let Some(open) = &o.open {
                roots.check(open, Access::Read).map_err(|e| e.to_string())?;
            }
        }
        let dir = match settings_dir.filter(|_| !options.headless) {
            Some(dir) => dir,
            None => {
                o.require_roots(ATTACH_USAGE)?;
                let session = Headless::new(catalog, o.open.as_deref(), &read, &write)?;
                return Ok(AttachTools { listing, router: Router::Fixed(session) });
            }
        };
        if !o.has_roots() && !agents_may_come(&dir) {
            o.require_roots(ATTACH_USAGE).map_err(|e| {
                format!("{e}\n(unless {APP_NAME} lets AI agents use it: Tools > Let AI Agents Use {APP_NAME})")
            })?;
        }
        let open = o.open.clone();
        let command_write = write.clone();
        let headless = move |folders: &HeadlessFolders| {
            // The command's own folders keep all their write roots; Live passes the first.
            let write = match &folders.write {
                Some(w) if command_write.first() == Some(w) => command_write.clone(),
                Some(w) => vec![w.clone()],
                None => Vec::new(),
            };
            Headless::new(catalog.clone(), open.as_deref(), &folders.read, &write)
        };
        let mut cfg = LiveConfig::new(APP_NAME, dir.clone(), consent, WindowClient::connect, headless);
        cfg.when_closed = options.when_closed;
        cfg.read_roots = read;
        cfg.write_root = write.first().cloned();
        cfg.launch = launch;
        Ok(AttachTools { listing, router: Router::Live { live: Box::new(Live::new(cfg)), dir } })
    }

    /// Where the next call goes.
    fn route(&self) -> Result<Route<WindowClient, Headless>, String> {
        match &self.router {
            Router::Fixed(session) => Ok(Route::Headless(session.clone())),
            Router::Live { live, dir } => {
                let listed = listed_window_answers(dir);
                let route = live.resolve();
                match route {
                    Ok(Route::Window(_)) => route,
                    // the window answered a moment ago: craft's check was only slow, so once more
                    _ if listed => live.resolve(),
                    _ => route,
                }
            }
        }
    }
}

/// Whether a window takes agents' calls in `dir` now, or the person lets agents use DiagCraft.
fn agents_may_come(dir: &Path) -> bool {
    let consent = consent(dir);
    (consent.allowed && consent.settings.allow_agent_control) || matches!(find_window(dir, APP_NAME), Ok(Some(_)))
}

impl Tools for AttachTools {
    fn instructions(&self) -> String {
        attach_instructions()
    }

    fn list(&mut self) -> Vec<Value> {
        self.listing.clone()
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        match self.route() {
            Ok(Route::Window(window)) => window.call(name, args).unwrap_or_else(|e| {
                log::info!("tool {name} in the window failed: {e}");
                failed(&e)
            }),
            Ok(Route::Headless(session)) => session.call(name, args),
            Err(e) => failed(&e),
        }
    }
}

/// Serves `input` / `output` in attach mode until `input` closes. `settings_dir` overrides
/// `options.settings_dir` and DiagCraft's own folder when given.
pub fn serve_attached(
    options: &AttachOptions,
    catalog: Arc<Catalog>,
    launch: Option<LaunchFn>,
    input: impl BufRead,
    output: impl Write,
) -> Result<(), String> {
    let dir = options.settings_dir.clone().or_else(diagcraft_agents::settings_dir);
    let tools = AttachTools::new(options, dir, catalog, launch)?;
    let server_options = ServerOptions { tool_errors_as_results: true, strict_request_ids: true, website_url: None };
    let mut server = Server::new(INFO, tools).with_options(server_options);
    server.serve(input, output).map_err(|e| format!("MCP stdio: {e}"))
}

/// [`serve_attached`] on this process's stdin / stdout; DiagCraft is started from beside this
/// executable when the closed-app choice says so.
pub fn serve_attached_stdio(options: &AttachOptions, catalog: Arc<Catalog>) -> Result<(), String> {
    let launch = std::env::current_exe().ok().and_then(|exe| craft::control::agents::launcher(&exe, APP_ID));
    serve_attached(options, catalog, launch, std::io::stdin().lock(), std::io::stdout().lock())
}
