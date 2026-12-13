//! The ACP backend: starts the agent the person picked as a child process and holds the protocol's
//! side of the conversation (initialize, the session, prompts, permission questions, sign-in,
//! modes, models and select options). The chat sees only [`Event`]s.

use crate::acp::{self, ConfigParse, Incoming, McpBridge};
use crate::backend::{ChatBackend, Event, PromptPart, StartContext, WriteAsk};
use crate::process::{AgentProcess, FromAgent};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    Initialize,
    SessionNew,
    Prompt,
    Authenticate,
    SetMode,
    SetModel,
    SetConfig,
}

/// How long a cancelled message may take to finish before an unresponsive agent is disconnected.
pub const CANCEL_GRACE: Duration = Duration::from_secs(5);

/// Variables the agent doesn't inherit: DiagCraft's own settings folder override would otherwise
/// reach the agent's MCP server (which is told its folder on its command line anyway).
const ENV_REMOVE: &[&str] = &["DIAGCRAFT_CONFIG_DIR"];

/// A restart (New chat) on a thread: the old process ends before the new one starts.
struct Restart {
    result: Receiver<Result<AgentProcess, String>>,
    worker: std::thread::JoinHandle<()>,
    cancelled: Arc<AtomicBool>,
}

impl Restart {
    fn stop(self, wait: bool) {
        self.cancelled.store(true, Ordering::Release);
        if wait {
            let _ = self.worker.join();
            if let Ok(Ok(mut proc)) = self.result.try_recv() {
                proc.shutdown(true);
            }
        }
        // Otherwise dropping the receiver disposes of a replacement sent later.
    }
}

/// The ACP backend.
pub struct AcpBackend {
    proc: Option<AgentProcess>,
    argv: Vec<String>,
    wake: Arc<dyn Fn() + Send + Sync>,
    restart: Option<Restart>,
    restart_error: Option<String>,
    /// A message was being answered when New chat restarted the agent: it ends once the new
    /// session is open.
    retired_turn: bool,
    cwd: PathBuf,
    /// The agent is Claude Code's adapter ([`acp::is_claude_adapter`]): it may write its plan.
    claude: bool,
    bridge: Option<McpBridge>,
    /// The agent's `initialize` reply.
    init: Value,
    note: String,
    next_id: u64,
    pending: HashMap<u64, Pending>,
    session: Option<String>,
    agent: String,
    images: bool,
    auth: Vec<acp::AuthMethod>,
    /// Open permission questions: the chat's key → the agent's request id.
    permissions: HashMap<u64, Value>,
    next_key: u64,
    cancelling: Option<(u64, Instant)>,
    exited: bool,
    config_pending: Option<(u64, String)>,
    /// The session reported select options: they, not the older modes and models, are its state.
    modern_config: bool,
}

impl AcpBackend {
    /// Starts `argv` and says hello (`initialize`); the session follows when the agent answers.
    pub fn start(argv: &[String], ctx: StartContext) -> Result<AcpBackend, String> {
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::from(ctx.wake);
        let process_wake = wake.clone();
        let proc = AgentProcess::spawn(argv, &ctx.cwd, ENV_REMOVE, move || process_wake())?;
        let mut b = AcpBackend {
            proc: Some(proc),
            argv: argv.to_vec(),
            wake,
            restart: None,
            restart_error: None,
            retired_turn: false,
            claude: acp::is_claude_adapter(argv),
            cwd: ctx.cwd,
            bridge: ctx.bridge,
            init: Value::Null,
            note: acp::SYSTEM_NOTE.to_owned(),
            next_id: 0,
            pending: HashMap::new(),
            session: None,
            agent: String::new(),
            images: false,
            auth: Vec::new(),
            permissions: HashMap::new(),
            next_key: 0,
            cancelling: None,
            exited: false,
            config_pending: None,
            modern_config: false,
        };
        if b.claude {
            tidy_plans(&b.cwd.join(acp::PLANS_FOLDER), std::time::SystemTime::now());
        }
        b.initialize();
        Ok(b)
    }

    /// The system note the next session gets.
    pub fn set_note(&mut self, note: &str) {
        note.clone_into(&mut self.note);
    }

    fn initialize(&mut self) {
        self.request(Pending::Initialize, "initialize", acp::initialize_params(env!("CARGO_PKG_VERSION")));
    }

    fn request(&mut self, what: Pending, method: &str, params: Value) {
        if self.proc.is_none() {
            return;
        }
        self.next_id += 1;
        self.pending.insert(self.next_id, what);
        self.send(&acp::request(self.next_id, method, params));
    }

    fn send(&self, message: &Value) {
        if let Some(proc) = &self.proc {
            proc.send(message);
        }
    }

    fn open_session(&mut self) {
        self.config_pending = None;
        self.pending.retain(|_, request| *request != Pending::SetConfig);
        let params = acp::session_new_params(&self.cwd, self.bridge.as_ref(), &self.init, &self.note, self.claude);
        self.request(Pending::SessionNew, "session/new", params);
    }

    fn session_opened(&mut self, v: &Value, out: &mut Vec<Event>) {
        let Some(s) = v.get("sessionId").and_then(Value::as_str) else {
            out.push(Event::Error("the agent opened no session (no sessionId)".into()));
            return;
        };
        // The old message of a New chat ends before Ready: its late reply must not end a new one.
        if std::mem::take(&mut self.retired_turn) {
            out.push(Event::TurnEnded { reason: "cancelled".into() });
        }
        self.session = Some(s.to_owned());
        if let ConfigParse::Snapshot(options) = acp::config_options(v) {
            self.modern_config = true;
            out.push(Event::ConfigOptions(options));
        } else {
            self.modern_config = false;
            if let Some((current, available)) = acp::modes(v) {
                out.push(Event::Modes { current, available });
            }
            if let Some((current, available)) = acp::models(v) {
                out.push(Event::Models { current, available });
            }
        }
        out.push(Event::Ready { agent: self.agent.clone(), images: self.images });
    }

    fn config_answered(&mut self, id: u64, v: &Value, out: &mut Vec<Event>) {
        if let Some((request_id, config_id)) = self.config_pending.take() {
            if request_id != id {
                self.config_pending = Some((request_id, config_id));
                return;
            }
            let result = match acp::config_options(v) {
                ConfigParse::Snapshot(o) => Ok(o),
                _ => Err("the agent returned no valid options".into()),
            };
            out.push(Event::ConfigOptionFinished { id: config_id, result });
        }
    }

    fn failed(&mut self, id: u64, what: Pending, code: i64, message: String, out: &mut Vec<Event>) {
        if what == Pending::SetConfig
            && let Some((request_id, config_id)) = self.config_pending.take()
        {
            if request_id == id {
                out.push(Event::ConfigOptionFinished { id: config_id, result: Err(message.clone()) });
            } else {
                self.config_pending = Some((request_id, config_id));
            }
        }
        let auth = code == acp::AUTH_REQUIRED || message.to_ascii_lowercase().contains("auth");
        if auth {
            self.session = None;
            self.modern_config = false;
            self.config_pending = None;
            self.pending.retain(|_, request| *request != Pending::SetConfig);
            if what == Pending::Prompt {
                out.push(Event::TurnEnded { reason: "auth".into() });
            }
            out.push(Event::AuthRequired { methods: self.auth.clone() });
            return;
        }
        match what {
            // `session/set_model` is still unstable: an agent may list models and not serve it.
            Pending::SetModel if code == acp::METHOD_NOT_FOUND => log::debug!("no session/set_model: {message}"),
            Pending::SetModel => out.push(Event::ModelRejected(message)),
            Pending::SetConfig => {}
            Pending::Prompt => {
                out.push(Event::TurnEnded { reason: "error".into() });
                out.push(Event::Error(message));
            }
            _ => out.push(Event::Error(message)),
        }
    }

    fn replied(&mut self, id: u64, result: Result<Value, (i64, String)>, out: &mut Vec<Event>) {
        let Some(what) = self.pending.remove(&id) else { return };
        if self.cancelling.is_some_and(|(request, _)| request == id) {
            self.cancelling = None;
        }
        match (what, result) {
            (Pending::Initialize, Ok(v)) => {
                self.agent = acp::agent_info(&v);
                self.images = acp::takes_images(&v);
                self.auth = acp::auth_methods(&v);
                self.init = v;
                self.open_session();
            }
            (Pending::SessionNew, Ok(v)) => self.session_opened(&v, out),
            (Pending::Prompt, Ok(v)) => {
                let reason = v.get("stopReason").and_then(Value::as_str).unwrap_or("");
                let reason = if reason == "end_turn" { String::new() } else { reason.to_owned() };
                out.push(Event::TurnEnded { reason });
            }
            // Signed in: open the session again.
            (Pending::Authenticate, Ok(_)) => self.open_session(),
            (Pending::SetMode | Pending::SetModel, Ok(_)) => {}
            (Pending::SetConfig, Ok(v)) => self.config_answered(id, &v, out),
            (what, Err((code, message))) => self.failed(id, what, code, message, out),
        }
    }

    fn handle(&mut self, msg: Incoming, out: &mut Vec<Event>) {
        let current = |s: &str, me: &Self| me.session.as_deref() == Some(s);
        match msg {
            Incoming::Reply { id, result } => self.replied(id, result, out),
            Incoming::Text { thought, text } => out.push(Event::Text { thought, text }),
            Incoming::Tool { id, title, kind, status, output } => {
                out.push(Event::Tool { id, title, kind, status, output });
            }
            // Only during the current session's message.
            Incoming::Plan { session, entries }
                if current(&session, self) && self.pending.values().any(|p| *p == Pending::Prompt) =>
            {
                out.push(Event::Plan(entries));
            }
            Incoming::Permission { rpc, title, kind, options, writes, plan } => {
                self.next_key += 1;
                self.permissions.insert(self.next_key, rpc);
                let plans = self.cwd.join(acp::PLANS_FOLDER);
                let write =
                    writes.map(|path| WriteAsk { plan_file: self.claude && acp::is_plan_file(&plans, &path), path });
                out.push(Event::Permission { key: self.next_key, title, kind, options, write, plan });
            }
            Incoming::AuthStatus(s) => out.push(Event::AuthStatus(s)),
            Incoming::ModeChanged(m) if !self.modern_config => {
                out.push(Event::Modes { current: m, available: Vec::new() })
            }
            Incoming::ModelChanged(m) if !self.modern_config => {
                out.push(Event::Models { current: m, available: Vec::new() });
            }
            Incoming::ConfigOptions { session, options } if current(&session, self) => {
                out.push(Event::ConfigOptions(options));
            }
            Incoming::Unsupported { rpc, method } => {
                self.send(&acp::reply_error(
                    rpc,
                    acp::METHOD_NOT_FOUND,
                    &format!("DiagCraft does not serve `{method}`"),
                ));
            }
            Incoming::Plan { .. }
            | Incoming::ModeChanged(_)
            | Incoming::ModelChanged(_)
            | Incoming::ConfigOptions { .. }
            | Incoming::Ignored => {}
        }
    }

    fn finish_exit(&mut self, tail: Vec<String>) -> Event {
        self.exited = true;
        self.session = None;
        self.pending.clear();
        self.cancelling = None;
        self.config_pending = None;
        Event::Exited { tail }
    }

    /// Takes the restarted process when it is there; `Some` events when the restart is over
    /// without one, or still running (nothing else to read then).
    fn poll_restart(&mut self, out: &mut Vec<Event>) -> bool {
        let Some(restart) = &self.restart else { return false };
        match restart.result.try_recv() {
            Ok(Ok(proc)) => {
                self.restart = None;
                self.proc = Some(proc);
                self.initialize();
                false
            }
            Err(TryRecvError::Empty) => true,
            result => {
                self.restart = None;
                let error = match result {
                    Ok(Err(error)) => error,
                    _ => "the agent ended while restarting".to_owned(),
                };
                out.push(self.finish_exit(vec![error]));
                true
            }
        }
    }

    /// [`ChatBackend::poll`] at `now`.
    pub fn poll_at(&mut self, now: Instant) -> Vec<Event> {
        let mut out = Vec::new();
        if self.exited {
            return out;
        }
        if let Some(error) = self.restart_error.take() {
            out.push(self.finish_exit(vec![error]));
            return out;
        }
        if self.poll_restart(&mut out) {
            return out;
        }
        for _ in 0..512 {
            let Some(proc) = &self.proc else { break };
            match proc.from_agent.try_recv() {
                Ok(FromAgent::Line(l)) => {
                    if let Some(m) = acp::parse(&l) {
                        self.handle(m, &mut out);
                    }
                }
                Ok(FromAgent::Exited(tail)) => {
                    out.push(self.finish_exit(tail));
                    break;
                }
                Err(_) => break,
            }
        }
        // Replies are read first: an acknowledgement already waiting keeps the connection.
        if self.cancelling.is_some_and(|(_, started)| now.saturating_duration_since(started) >= CANCEL_GRACE) {
            self.shutdown(false);
            out.push(self.finish_exit(vec!["the agent did not stop when asked, so it was disconnected".to_owned()]));
        }
        out
    }

    /// Feeds one line as if the agent had sent it (tests).
    #[doc(hidden)]
    pub fn feed(&mut self, line: &str) -> Vec<Event> {
        let mut out = Vec::new();
        if let Some(m) = acp::parse(line) {
            self.handle(m, &mut out);
        }
        out
    }

    /// The id of the last request sent (tests).
    #[doc(hidden)]
    pub fn last_request_id(&self) -> u64 {
        self.next_id
    }

    /// Whether a restart is still under way (tests).
    #[doc(hidden)]
    pub fn restarting(&self) -> bool {
        self.restart.is_some()
    }
}

impl ChatBackend for AcpBackend {
    fn poll(&mut self) -> Vec<Event> {
        self.poll_at(Instant::now())
    }

    fn prompt(&mut self, parts: &[PromptPart]) {
        if let Some(s) = self.session.clone() {
            self.request(Pending::Prompt, "session/prompt", acp::prompt_params(&s, parts));
        }
    }

    fn cancel(&mut self) {
        // Open permission questions are answered "cancelled" first, as the protocol asks.
        for (_, rpc) in self.permissions.drain() {
            if let Some(proc) = &self.proc {
                proc.send(&acp::permission_reply(rpc, None));
            }
        }
        if let Some(s) = &self.session {
            self.send(&acp::notification("session/cancel", json!({"sessionId": s})));
            // Repeated Stop presses don't postpone the deadline; an idle session needs none.
            if self.cancelling.is_none() {
                self.cancelling = self
                    .pending
                    .iter()
                    .find_map(|(&id, request)| (*request == Pending::Prompt).then_some(id))
                    .map(|id| (id, Instant::now()));
            }
        }
    }

    fn new_session(&mut self) {
        if self.restart.is_some() || self.proc.is_none() {
            return;
        }
        self.retired_turn = self.pending.values().any(|p| *p == Pending::Prompt);
        self.cancel();
        let Some(mut proc) = self.proc.take() else { return };
        self.session = None;
        self.init = Value::Null;
        self.auth.clear();
        self.pending.clear();
        self.cancelling = None;
        self.modern_config = false;
        self.config_pending = None;
        self.exited = false;
        let (tx, result) = channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let (argv, cwd, wake) = (self.argv.clone(), self.cwd.clone(), self.wake.clone());
        let spawned = std::thread::Builder::new().name("agent-chat-restart".into()).spawn(move || {
            proc.shutdown(true);
            if stop.load(Ordering::Acquire) {
                return;
            }
            let process_wake = wake.clone();
            let next = AgentProcess::spawn(&argv, &cwd, ENV_REMOVE, move || process_wake());
            let _ = tx.send(next);
            wake();
        });
        match spawned {
            Ok(worker) => self.restart = Some(Restart { result, worker, cancelled }),
            Err(error) => {
                self.restart_error = Some(error.to_string());
                (self.wake)();
            }
        }
    }

    fn answer_permission(&mut self, key: u64, option: Option<&str>) {
        if let Some(rpc) = self.permissions.remove(&key) {
            self.send(&acp::permission_reply(rpc, option));
        }
    }

    fn authenticate(&mut self, method: &str) {
        self.request(Pending::Authenticate, "authenticate", json!({"methodId": method}));
    }

    fn set_model(&mut self, model: &str) {
        if let Some(s) = self.session.clone() {
            self.request(Pending::SetModel, "session/set_model", json!({"sessionId": s, "modelId": model}));
        }
    }

    fn set_mode(&mut self, mode: &str) {
        if let Some(s) = self.session.clone() {
            self.request(Pending::SetMode, "session/set_mode", json!({"sessionId": s, "modeId": mode}));
        }
    }

    fn set_config_option(&mut self, id: &str, value: &str) {
        if self.config_pending.is_some() {
            return;
        }
        if let Some(s) = self.session.clone() {
            self.request(Pending::SetConfig, "session/set_config_option", acp::set_config_option_params(&s, id, value));
            self.config_pending = Some((self.next_id, id.to_owned()));
        }
    }

    fn pid(&self) -> Option<u32> {
        self.proc.as_ref().and_then(AgentProcess::pid)
    }

    fn shutdown(&mut self, wait: bool) {
        if let Some(restart) = self.restart.take() {
            restart.stop(wait);
        }
        if let Some(proc) = self.proc.as_mut() {
            proc.shutdown(wait);
        }
        self.proc = None;
    }
}

impl Drop for AcpBackend {
    fn drop(&mut self) {
        self.shutdown(false);
    }
}

/// How long a plan file is kept after its last change: long enough for any conversation still going.
const PLAN_KEPT: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);

/// Makes Claude Code's plan folder and deletes the plans in it not changed for [`PLAN_KEPT`]:
/// nothing reads them once the conversation is over. Links stay, and what they lead to.
fn tidy_plans(plans: &std::path::Path, now: std::time::SystemTime) {
    let _ = std::fs::create_dir_all(plans);
    let Ok(entries) = std::fs::read_dir(plans) else { return };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .ok()
            .filter(std::fs::Metadata::is_file)
            .and_then(|m| m.modified().ok())
            .and_then(|changed| now.duration_since(changed).ok())
            .is_some_and(|age| age > PLAN_KEPT);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
