//! The conversation: what the panel shows, the message being answered (a [`Turn`]: everything the
//! agent changes while answering one message is one undo step), the tool calls waiting for the
//! person's Allow or Deny, and the agent's own questions.
//!
//! - A message opens a turn on the drawing ([`Turn::begin`]) and sends it to the backend. While
//!   the turn is open the drawing is the agent's ([`Chat::busy`]): the app keeps the canvas, its
//!   commands and scripts off it. The turn ends when the backend says the message is answered (or
//!   the agent ends, or the drawing closes): its changes are kept as one undo step, the shapes it
//!   added or changed are selected, and [`Chat::banner`] offers Keep or Undo.
//! - Every tool call reaches the chat as a [`ToolRequest`] ([`Chat::tool_sender`]): from the
//!   agent's MCP server through the window's bridge, or from a backend's own tool loop. Each passes
//!   [`gate::judge`] and runs inside the open turn ([`ToolSet::call_in_turn`]); outside a turn it is
//!   refused. One waiting for Allow or Deny is declined after [`APPROVAL_TIMEOUT`].

use crate::acp::{self, AuthMethod, ConfigOption, ModelInfo, PermissionOption, ToolStatus};
use crate::backend::{ChatBackend, ContextKind, Event, PromptPart, ToolRequest, WriteAsk};
use crate::gate::{self, Verdict};
use crate::settings::ChatSettings;
use diagcraft_engine::Editor;
use diagcraft_model::ShapeId;
use diagcraft_tools::{ErrorCode, ToolError, ToolSet, Turn, TurnChanges};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Most entries kept in the conversation; older ones are dropped.
pub const MAX_ITEMS: usize = 2000;
/// Longest text kept in one entry, in bytes.
pub const MAX_ITEM_TEXT: usize = 200_000;
/// Longest message sent, in characters.
pub const MAX_PROMPT: usize = 100_000;
/// Tool calls of any kind one message may make.
pub const MAX_REQUESTS: u32 = 400;
/// How long a tool call waits for Allow or Deny: `diagcraft-cli mcp` stops waiting for the window
/// after about a minute.
pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(50);
/// The longer side of the page picture sent with a message, pixels.
pub const PICTURE_PIXELS: u32 = 960;
/// The undo label's prefix.
pub const LABEL_PREFIX: &str = "Agent chat";

/// Where the chat stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No agent connected.
    Off,
    Starting,
    Ready,
    /// A message is being answered.
    Busy,
    NeedsAuth,
    /// The agent ended.
    Exited,
    /// The agent never got ready.
    Failed,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Off => "Not connected",
            State::Starting => "Starting…",
            State::Ready => "Ready",
            State::Busy => "Working…",
            State::NeedsAuth => "Sign-in needed",
            State::Exited => "Agent ended",
            State::Failed => "Could not start",
        }
    }

    /// The agent's process runs.
    pub fn running(self) -> bool {
        matches!(self, State::Starting | State::Ready | State::Busy | State::NeedsAuth)
    }
}

/// How a note reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Good,
    Warn,
    Bad,
}

/// One entry of the conversation.
/// A permission question as it arrives ([`Event::Permission`]).
struct Question {
    key: u64,
    title: String,
    kind: Option<String>,
    options: Vec<PermissionOption>,
    write: Option<WriteAsk>,
    plan: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// What the person sent.
    User(String),
    /// What the agent wrote (`thought`: its reasoning).
    Reply {
        text: String,
        thought: bool,
    },
    /// One of its tool calls.
    Tool {
        id: String,
        title: String,
        status: Option<ToolStatus>,
        output: Option<String>,
    },
    /// Its plan.
    Plan(Vec<(String, String)>),
    /// It asks before running something of its own (`answer`: the option's name, once answered;
    /// `plan`: the plan it asks to approve).
    Permission {
        key: u64,
        title: String,
        options: Vec<PermissionOption>,
        answer: Option<String>,
        plan: Option<String>,
    },
    /// One of its DiagCraft tool calls waits for Allow or Deny (`answer` once answered).
    Approval {
        id: u64,
        title: String,
        tool: String,
        answer: Option<bool>,
    },
    Notice {
        text: String,
        tone: Tone,
    },
}

/// The message being answered.
struct OpenTurn {
    turn: Turn,
    label: String,
    /// Tool calls that may change the drawing, counted against the limit.
    changes: u32,
    requests: u32,
    limit_told: bool,
}

/// A tool call waiting for Allow or Deny.
struct Held {
    id: u64,
    request: ToolRequest,
    since: Instant,
}

/// The last message's changes, while the banner offers Keep or Undo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    pub changes: TurnChanges,
    /// The undo step's label.
    pub label: String,
}

/// What a frame of the chat did, for the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pumped {
    /// For the status bar: a message ended.
    pub status: Option<String>,
}

/// The undo label of a message: `Agent chat: <its start>`.
pub fn turn_label(text: &str) -> String {
    let simple = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut label: String = simple.chars().take(40).collect();
    if simple.chars().count() > 40 {
        label.push('…');
    }
    format!("{LABEL_PREFIX}: {label}")
}

/// Where the person is, for the agent: the page, the selection and the page count.
pub fn brief_context(editor: &Editor) -> String {
    let pages = editor.session.document().pages.len();
    let page = editor.page_index();
    let name = editor.page().map(|p| p.name.clone()).unwrap_or_default();
    let selection: Vec<String> = editor.selection().iter().take(50).map(ToString::to_string).collect();
    let selected = if selection.is_empty() {
        "nothing selected".to_owned()
    } else {
        format!("selected shape ids: {}", selection.join(", "))
    };
    format!("The user is on page {} of {pages} (\"{name}\"), {selected}.", page + 1)
}

/// The conversation with one agent.
pub struct Chat {
    backend: Option<Box<dyn ChatBackend>>,
    agent_id: String,
    agent: String,
    images: bool,
    state: State,
    items: Vec<Item>,
    turn: Option<OpenTurn>,
    /// A message waiting for the agent to get ready, with its parts.
    queued: Option<(String, Vec<PromptPart>)>,
    held: Vec<Held>,
    next_approval: u64,
    tools_tx: Sender<ToolRequest>,
    tools_rx: Receiver<ToolRequest>,
    auth: Vec<AuthMethod>,
    auth_status: Option<String>,
    modes: Vec<(String, String)>,
    mode: String,
    models: Vec<ModelInfo>,
    model: String,
    config: Vec<ConfigOption>,
    banner: Option<Banner>,
}

impl Default for Chat {
    fn default() -> Self {
        Chat::new()
    }
}

impl Chat {
    pub fn new() -> Self {
        let (tools_tx, tools_rx) = channel();
        Chat {
            backend: None,
            agent_id: String::new(),
            agent: String::new(),
            images: false,
            state: State::Off,
            items: Vec::new(),
            turn: None,
            queued: None,
            held: Vec::new(),
            next_approval: 0,
            tools_tx,
            tools_rx,
            auth: Vec::new(),
            auth_status: None,
            modes: Vec::new(),
            mode: String::new(),
            models: Vec::new(),
            model: String::new(),
            config: Vec::new(),
            banner: None,
        }
    }

    /// Where tool calls for this chat go (the window's bridge, a backend's own loop).
    pub fn tool_sender(&self) -> Sender<ToolRequest> {
        self.tools_tx.clone()
    }

    pub fn state(&self) -> State {
        if self.turn.is_some() { State::Busy } else { self.state }
    }

    /// A message is being answered: the drawing is the agent's until it ends.
    pub fn busy(&self) -> bool {
        self.turn.is_some()
    }

    /// An agent is connected (its backend runs).
    pub fn connected(&self) -> bool {
        self.backend.is_some()
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// The id of the agent connected (or last connected).
    pub fn agent_id(&self) -> &str {
        &self.agent_id
    }

    /// The agent's name and version, once it said.
    pub fn agent(&self) -> &str {
        &self.agent
    }

    /// The agent takes pictures.
    pub fn takes_images(&self) -> bool {
        self.images
    }

    /// Its sign-in methods while it needs a sign-in.
    pub fn auth_methods(&self) -> &[AuthMethod] {
        &self.auth
    }

    /// What it says about its login.
    pub fn auth_status(&self) -> Option<&str> {
        self.auth_status.as_deref()
    }

    /// Its modes and the current one.
    pub fn modes(&self) -> (&[(String, String)], &str) {
        (&self.modes, &self.mode)
    }

    /// Its models and the current one.
    pub fn models(&self) -> (&[ModelInfo], &str) {
        (&self.models, &self.model)
    }

    /// Its select options.
    pub fn config_options(&self) -> &[ConfigOption] {
        &self.config
    }

    /// The last message's changes, while they may be kept or undone.
    pub fn banner(&self) -> Option<&Banner> {
        self.banner.as_ref()
    }

    /// A message waits for the agent to get ready.
    pub fn queued(&self) -> bool {
        self.queued.is_some()
    }

    /// Tool calls and questions waiting for the person.
    pub fn waiting(&self) -> usize {
        let questions = self.items.iter().filter(|i| matches!(i, Item::Permission { answer: None, .. })).count();
        self.held.len() + questions
    }

    pub fn notice(&mut self, text: impl Into<String>, tone: Tone) {
        self.push(Item::Notice { text: text.into(), tone });
    }

    fn push(&mut self, item: Item) {
        self.items.push(item);
        if self.items.len() > MAX_ITEMS {
            let over = self.items.len() - MAX_ITEMS;
            self.items.drain(..over);
        }
    }

    /// Starts talking to `backend` (agent `agent_id`). A connected agent is let go first.
    pub fn connect(&mut self, editor: &mut Editor, backend: Box<dyn ChatBackend>, agent_id: &str) {
        self.disconnect(editor);
        self.backend = Some(backend);
        agent_id.clone_into(&mut self.agent_id);
        self.agent.clear();
        self.state = State::Starting;
        self.auth.clear();
        self.auth_status = None;
        self.modes.clear();
        self.mode.clear();
        self.models.clear();
        self.model.clear();
        self.config.clear();
    }

    /// A start that failed before there was a backend.
    pub fn failed(&mut self, why: impl Into<String>) {
        self.state = State::Failed;
        self.notice(why, Tone::Bad);
    }

    /// Stops the agent (and the message it answers, keeping what it did).
    pub fn disconnect(&mut self, editor: &mut Editor) {
        self.abort(editor);
        if let Some(mut backend) = self.backend.take() {
            backend.shutdown(false);
        }
        self.queued = None;
        self.state = State::Off;
    }

    /// Stops the agent and waits for it to end (the window closes).
    pub fn shutdown(&mut self, editor: &mut Editor) {
        self.abort(editor);
        if let Some(mut backend) = self.backend.take() {
            backend.shutdown(true);
        }
        self.state = State::Off;
    }

    /// The message's parts: the text, where the person is, and a picture of the page when the
    /// agent takes pictures and the settings ask for one.
    pub fn prompt_parts(
        &self,
        editor: &mut Editor,
        tools: &ToolSet,
        settings: &ChatSettings,
        text: &str,
    ) -> Vec<PromptPart> {
        let text: String = text.chars().take(MAX_PROMPT).collect();
        let full = self.backend.as_ref().is_some_and(|b| b.context_kind() == ContextKind::Full);
        let context = if full { diagcraft_assistant::drawing_context(tools, editor) } else { brief_context(editor) };
        let mut parts = vec![PromptPart::Text(text), PromptPart::Context(context)];
        if self.images && settings.attach_picture {
            match diagcraft_tools::render_page(editor.session.document(), editor.page_index(), PICTURE_PIXELS) {
                Ok(image) => parts
                    .push(PromptPart::Image { mime: "image/png".into(), base64: diagcraft_tools::base64(&image.png) }),
                Err(error) => log::warn!("page picture: {error}"),
            }
        }
        parts
    }

    /// Sends `text` with `parts` ([`Chat::prompt_parts`]): at once when the agent is ready, when it
    /// gets ready while it starts. False when it can't be sent now (nothing connected, a message
    /// being answered, a sign-in needed).
    pub fn send(&mut self, editor: &mut Editor, text: &str, parts: Vec<PromptPart>) -> bool {
        let text = text.trim();
        if text.is_empty() || self.busy() || self.queued.is_some() || self.backend.is_none() {
            return false;
        }
        match self.state {
            State::Ready => {
                self.push(Item::User(text.to_owned()));
                self.start_turn(editor, text, &parts);
                true
            }
            State::Starting => {
                self.push(Item::User(text.to_owned()));
                self.notice("Sent once the agent is ready", Tone::Info);
                self.queued = Some((text.to_owned(), parts));
                true
            }
            _ => false,
        }
    }

    fn start_turn(&mut self, editor: &mut Editor, text: &str, parts: &[PromptPart]) {
        let Some(backend) = self.backend.as_mut() else { return };
        self.banner = None;
        let label = turn_label(text);
        let turn = Turn::begin(editor, &label);
        self.turn = Some(OpenTurn { turn, label, changes: 0, requests: 0, limit_told: false });
        backend.prompt(parts);
    }

    /// Stops the message being answered; waiting tool calls are declined. The turn ends when the
    /// agent says so (or is disconnected for not stopping).
    pub fn cancel(&mut self) {
        if let Some(backend) = self.backend.as_mut() {
            backend.cancel();
        }
        if self.queued.take().is_some() {
            self.notice("The message was not sent", Tone::Warn);
        }
        self.decline_all("stopped by the user");
        for item in &mut self.items {
            if let Item::Permission { answer: answer @ None, .. } = item {
                *answer = Some("Cancelled".into());
            }
        }
    }

    /// Stops the message being answered and closes its turn now, keeping what it did (the drawing
    /// closes or is replaced).
    pub fn abort(&mut self, editor: &mut Editor) {
        if self.turn.is_some() {
            self.cancel();
            let _ = self.finish_turn(editor);
            self.notice("Stopped: the drawing was closed", Tone::Warn);
        }
        self.banner = None;
    }

    /// A fresh conversation with the same agent (it may restart). Not while a message is answered.
    pub fn new_chat(&mut self) -> bool {
        if self.busy() {
            return false;
        }
        self.items.clear();
        self.banner = None;
        self.queued = None;
        self.decline_all("a new chat started");
        if let Some(backend) = self.backend.as_mut() {
            backend.new_session();
            self.state = State::Starting;
        }
        true
    }

    /// Keeps the last message's changes (hides the banner).
    pub fn keep(&mut self) {
        self.banner = None;
    }

    /// Undoes the last message's changes, while they are still the last thing done.
    pub fn undo(&mut self, editor: &mut Editor) -> bool {
        let Some(banner) = self.banner.take() else { return false };
        if editor.session.undo_text() != Some(banner.label.as_str()) {
            self.notice("Not undone: something else was done since", Tone::Warn);
            return false;
        }
        let undone = editor.undo();
        if undone {
            self.notice("Undone", Tone::Info);
        }
        undone
    }

    /// Answers the agent's question at `index` of [`Chat::items`] with its option `option`
    /// (`None`: cancelled).
    pub fn answer_permission(&mut self, index: usize, option: Option<&str>) {
        let Some(Item::Permission { key, options, answer: answer @ None, .. }) = self.items.get_mut(index) else {
            return;
        };
        let name = option.and_then(|o| options.iter().find(|x| x.id == o)).map_or("Cancelled", |o| o.name.as_str());
        *answer = Some(name.to_owned());
        let key = *key;
        if let Some(backend) = self.backend.as_mut() {
            backend.answer_permission(key, option);
        }
    }

    /// Asks the agent to sign in by itself with `method`.
    pub fn authenticate(&mut self, method: &str) {
        if let Some(backend) = self.backend.as_mut() {
            backend.authenticate(method);
            self.state = State::Starting;
        }
    }

    pub fn set_mode(&mut self, mode: &str) {
        if let Some(backend) = self.backend.as_mut() {
            backend.set_mode(mode);
            mode.clone_into(&mut self.mode);
        }
    }

    pub fn set_model(&mut self, model: &str) {
        if let Some(backend) = self.backend.as_mut() {
            backend.set_model(model);
            model.clone_into(&mut self.model);
        }
    }

    pub fn set_config_option(&mut self, id: &str, value: &str) {
        if let Some(backend) = self.backend.as_mut() {
            backend.set_config_option(id, value);
        }
    }

    /// Answers the tool call waiting as approval `id`: runs it in the turn when `allow`. Returns
    /// the tool's name when the person always allows it (`always`), for the settings.
    pub fn approve(
        &mut self,
        editor: &mut Editor,
        tools: &ToolSet,
        id: u64,
        allow: bool,
        always: bool,
    ) -> Option<String> {
        let at = self.held.iter().position(|h| h.id == id)?;
        let held = self.held.remove(at);
        for item in &mut self.items {
            if let Item::Approval { id: i, answer: answer @ None, .. } = item
                && *i == id
            {
                *answer = Some(allow);
            }
        }
        let name = held.request.name.clone();
        match (allow, self.turn.as_mut()) {
            (true, Some(open)) => {
                if tools.find(&name).is_some_and(|t| t.mutates()) {
                    open.changes += 1;
                }
                let reply = tools.call_in_turn(&mut open.turn, editor, &name, &held.request.arguments);
                held.request.answer(reply);
                (always).then_some(name)
            }
            (true, None) => {
                held.request.answer(Err(ToolError::failed("the message ended before the user allowed this")));
                None
            }
            (false, _) => {
                held.request.answer(Err(ToolError::new(ErrorCode::Forbidden, "the user declined this")));
                None
            }
        }
    }

    fn decline_all(&mut self, why: &str) {
        for held in self.held.drain(..) {
            held.request.answer(Err(ToolError::new(ErrorCode::Forbidden, format!("declined: {why}"))));
            for item in &mut self.items {
                if let Item::Approval { id, answer: answer @ None, .. } = item
                    && *id == held.id
                {
                    *answer = Some(false);
                }
            }
        }
    }

    /// Takes the backend's events and the tool calls; call each frame.
    pub fn pump(&mut self, editor: &mut Editor, tools: &ToolSet, settings: &ChatSettings) -> Pumped {
        let mut out = Pumped::default();
        let events = self.backend.as_mut().map(|b| b.poll()).unwrap_or_default();
        for event in events {
            if let Some(status) = self.on_event(editor, settings, event) {
                out.status = Some(status);
            }
        }
        self.run_requests(editor, tools, settings);
        let stale: Vec<u64> =
            self.held.iter().filter(|h| h.since.elapsed() >= APPROVAL_TIMEOUT).map(|h| h.id).collect();
        for id in stale {
            let _ = self.approve(editor, tools, id, false, false);
            self.notice("Declined: nobody answered in time", Tone::Warn);
        }
        out
    }

    fn append_text(&mut self, thought: bool, text: &str) {
        if let Some(Item::Reply { text: last, thought: t }) = self.items.last_mut()
            && *t == thought
        {
            if last.len() + text.len() <= MAX_ITEM_TEXT {
                last.push_str(text);
            }
            return;
        }
        self.push(Item::Reply { text: acp::clip(text, MAX_ITEM_TEXT), thought });
    }

    fn tool_update(&mut self, id: String, title: Option<String>, status: Option<ToolStatus>, output: Option<String>) {
        let known = self.items.iter_mut().rev().find(|i| matches!(i, Item::Tool { id: x, .. } if *x == id));
        if let Some(Item::Tool { title: t, status: s, output: o, .. }) = known {
            if let Some(title) = title {
                *t = title;
            }
            if status.is_some() {
                *s = status;
            }
            if output.is_some() {
                *o = output;
            }
            return;
        }
        let title = title.unwrap_or_else(|| "Tool".to_owned());
        self.push(Item::Tool { id, title, status, output });
    }

    fn on_ready(&mut self, editor: &mut Editor, agent: String, images: bool) {
        if !agent.is_empty() {
            self.agent = agent;
        }
        self.images = images;
        self.auth.clear();
        self.state = State::Ready;
        if let Some((text, parts)) = self.queued.take() {
            self.start_turn(editor, &text, &parts);
        }
    }

    /// The agent asks before running something of its own: questions about DiagCraft's tools are
    /// allowed (the gate decides on the call itself), others follow the policy or wait.
    /// The agent asks before running something of its own. The chat's own MCP tools are checked by
    /// DiagCraft's gate, so they're allowed here; so is Claude Code writing its plan in its plan
    /// folder. Any other write of one of the agent's own write tools is declined without asking,
    /// whatever the policy. A plan to approve always goes to the person. Otherwise "always allow"
    /// or the policy may answer, and the chat says so; otherwise the person is asked.
    fn on_permission(&mut self, settings: &ChatSettings, question: Question) {
        let Question { key, title, kind, options, write, plan } = question;
        if let Some(write) = write.as_ref().filter(|w| !w.plan_file) {
            let decline = options
                .iter()
                .find(|o| o.kind == "reject_once")
                .or_else(|| options.iter().find(|o| o.kind.starts_with("reject")));
            if let Some(backend) = self.backend.as_mut() {
                backend.answer_permission(key, decline.map(|o| o.id.as_str()));
            }
            self.notice(
                format!("Declined writing {} (agents may write only their plan)", write.path.display()),
                Tone::Warn,
            );
            return;
        }
        let once = options
            .iter()
            .find(|o| o.kind == "allow_once")
            .or_else(|| options.iter().find(|o| o.kind == "allow_always"));
        let why = if plan.is_some() {
            None
        } else if acp::is_bridge_tool(&title, kind.as_deref()) {
            Some("DiagCraft checks its own tools")
        } else if write.is_some() {
            Some("it is the agent's plan")
        } else if settings.always_allowed(&self.agent_id, &title) {
            Some("always allowed")
        } else if settings.policy == gate::Policy::All {
            Some("everything is allowed")
        } else {
            None
        };
        match (why, once.map(|o| o.id.clone())) {
            (Some(why), Some(option)) => {
                if let Some(backend) = self.backend.as_mut() {
                    backend.answer_permission(key, Some(&option));
                }
                self.notice(format!("Allowed {title} ({why})"), Tone::Info);
            }
            _ => self.push(Item::Permission { key, title, options, answer: None, plan }),
        }
    }

    fn on_event(&mut self, editor: &mut Editor, settings: &ChatSettings, event: Event) -> Option<String> {
        match event {
            Event::Ready { agent, images } => self.on_ready(editor, agent, images),
            Event::Text { thought, text } => self.append_text(thought, &text),
            Event::Tool { id, title, status, output, .. } => self.tool_update(id, title, status, output),
            Event::Plan(entries) => match self.items.last_mut() {
                Some(Item::Plan(plan)) => *plan = entries,
                _ => self.push(Item::Plan(entries)),
            },
            Event::Permission { key, title, kind, options, write, plan } => {
                self.on_permission(settings, Question { key, title, kind, options, write, plan });
            }
            Event::AuthRequired { methods } => return self.on_auth_required(editor, methods),
            Event::AuthStatus(s) => self.auth_status = Some(s),
            Event::Modes { current, available } => {
                if !available.is_empty() {
                    self.modes = available;
                }
                self.mode = current;
            }
            Event::Models { current, available } => {
                if !available.is_empty() {
                    self.models = available;
                }
                self.model = current;
            }
            Event::ModelRejected(why) => self.notice(format!("The agent refused that model: {why}"), Tone::Warn),
            Event::ConfigOptions(options) => self.config = options,
            Event::ConfigOptionFinished { result, .. } => match result {
                Ok(options) => self.config = options,
                Err(why) => self.notice(format!("The agent refused that setting: {why}"), Tone::Warn),
            },
            Event::TurnEnded { reason } => return self.on_turn_ended(editor, &reason),
            Event::Error(message) => self.notice(message, Tone::Bad),
            Event::Exited { tail } => return self.on_exited(editor, &tail),
        }
        None
    }

    fn on_auth_required(&mut self, editor: &mut Editor, methods: Vec<AuthMethod>) -> Option<String> {
        self.auth = methods;
        self.state = State::NeedsAuth;
        let status = self.turn.is_some().then(|| self.finish_turn(editor)).flatten();
        if self.queued.take().is_some() {
            self.notice("The message was not sent: sign in, then send it again", Tone::Warn);
        }
        status
    }

    fn on_turn_ended(&mut self, editor: &mut Editor, reason: &str) -> Option<String> {
        match reason {
            "" | "auth" | "error" => {}
            "cancelled" => self.notice("Stopped", Tone::Warn),
            "max_tokens" => self.notice("The agent stopped: its answer reached its length limit", Tone::Warn),
            "refusal" => self.notice("The agent declined to answer", Tone::Warn),
            other => self.notice(format!("The agent stopped: {other}"), Tone::Warn),
        }
        if self.state == State::Ready || self.state == State::Starting || self.state == State::Busy {
            self.state = State::Ready;
        }
        self.finish_turn(editor)
    }

    fn on_exited(&mut self, editor: &mut Editor, tail: &[String]) -> Option<String> {
        let last = tail.iter().rev().find(|l| !l.trim().is_empty()).cloned();
        self.state = if self.state == State::Starting { State::Failed } else { State::Exited };
        let why = last.map_or_else(|| "The agent ended".to_owned(), |l| format!("The agent ended: {l}"));
        self.notice(why, Tone::Bad);
        if self.queued.take().is_some() {
            self.notice("The message was not sent", Tone::Warn);
        }
        self.backend = None;
        self.finish_turn(editor)
    }

    /// Closes the open turn as one undo step; the status bar's message.
    fn finish_turn(&mut self, editor: &mut Editor) -> Option<String> {
        let open = self.turn.take()?;
        self.decline_all("the message ended");
        for item in &mut self.items {
            if let Item::Tool { status: status @ (None | Some(ToolStatus::Pending | ToolStatus::InProgress)), .. } =
                item
            {
                *status = Some(ToolStatus::Failed);
            }
        }
        let changes = open.turn.end(editor);
        if !changes.committed {
            return Some("The agent finished without changing the drawing".to_owned());
        }
        let shown: Vec<ShapeId> = changes
            .added
            .iter()
            .chain(&changes.changed)
            .copied()
            .filter(|id| editor.page().is_some_and(|p| p.shape(*id).is_some()))
            .collect();
        editor.set_selection(&shown);
        let status = format!(
            "The agent added {}, changed {} and removed {} shape(s) (one undo step)",
            changes.added.len(),
            changes.changed.len(),
            changes.removed.len()
        );
        self.banner = Some(Banner { changes, label: open.label });
        Some(status)
    }

    fn refuse(request: ToolRequest, message: impl Into<String>) {
        request.answer(Err(ToolError::new(ErrorCode::Forbidden, message)));
    }

    /// Judges and runs the tool calls that came.
    fn run_requests(&mut self, editor: &mut Editor, tools: &ToolSet, settings: &ChatSettings) {
        let requests: Vec<ToolRequest> = self.tools_rx.try_iter().take(64).collect();
        for request in requests {
            self.run_request(editor, tools, settings, request);
        }
    }

    fn run_request(&mut self, editor: &mut Editor, tools: &ToolSet, settings: &ChatSettings, request: ToolRequest) {
        let Some(open) = self.turn.as_mut() else {
            Self::refuse(request, "DiagCraft's chat has no message in progress: tools run only while it answers one");
            return;
        };
        open.requests += 1;
        if open.requests > MAX_REQUESTS {
            Self::refuse(request, format!("the limit of {MAX_REQUESTS} tool calls for one message is reached"));
            return;
        }
        let always = settings.always_allowed(&self.agent_id, &request.name);
        let verdict =
            gate::judge(tools.find(&request.name), &request.arguments, open.turn.calls(), settings.policy, always);
        let limit = settings.turn_limit;
        match verdict {
            Verdict::Run { change: true } if limit > 0 && open.changes >= limit => {
                let first = !std::mem::replace(&mut open.limit_told, true);
                Self::refuse(
                    request,
                    format!(
                        "the limit of {limit} changes for one message is reached: tell the user what is left to do"
                    ),
                );
                if first {
                    self.notice(format!("The agent reached the limit of {limit} changes for one message"), Tone::Warn);
                }
            }
            Verdict::Run { change } => {
                open.changes += u32::from(change);
                let reply = tools.call_in_turn(&mut open.turn, editor, &request.name, &request.arguments);
                request.answer(reply);
            }
            Verdict::Unknown => {
                let reply = tools.call_in_turn(&mut open.turn, editor, &request.name, &request.arguments);
                request.answer(reply);
            }
            Verdict::Ask(title) => {
                self.next_approval += 1;
                let id = self.next_approval;
                let tool = request.name.clone();
                self.push(Item::Approval { id, title, tool, answer: None });
                self.held.push(Held { id, request, since: Instant::now() });
            }
        }
    }

    /// The conversation as Markdown, for copying out.
    pub fn transcript(&self) -> String {
        crate::export::transcript(&self.agent, &self.items)
    }
}
