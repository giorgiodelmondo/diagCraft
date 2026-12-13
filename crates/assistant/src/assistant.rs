//! The threaded assistant for the app: the network work runs on a background thread per turn,
//! events come back over a channel ([`Assistant::poll`] from the UI thread, each frame or when
//! the waker fires), and tool calls come to the UI thread (where the editor lives) as
//! [`Event::ToolCalls`], answered with [`Assistant::submit_tool_results`].

use crate::conversation::{Conversation, StopReason, ToolOutcome, TurnEnd};
use crate::credentials::ApiKey;
use crate::error::{AssistantError, ErrorKind};
use crate::request::Config;
use crate::transport::Transport;
use crate::turn_loop::{self, Env, Event};
use serde_json::Value;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::Duration;

/// Called from the assistant's thread when events are waiting (e.g. egui's `request_repaint`).
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Why [`Assistant::send`] did not start a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendError {
    /// A turn is running.
    Busy,
    /// The message is empty.
    Empty,
    /// The thread could not be started.
    Thread(String),
}

impl fmt::Display for SendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SendError::Busy => f.write_str("the assistant is busy"),
            SendError::Empty => f.write_str("the message is empty"),
            SendError::Thread(e) => write!(f, "could not start the assistant: {e}"),
        }
    }
}

impl std::error::Error for SendError {}

enum Msg {
    Event(Event),
    Finished(Box<Conversation>, TurnEnd),
}

struct Running {
    events: Receiver<Msg>,
    results: Sender<Vec<ToolOutcome>>,
    cancel: Arc<AtomicBool>,
    /// The conversation when the turn started, restored if the thread dies.
    snapshot: Conversation,
    awaiting_tools: bool,
}

/// The in-app assistant: the conversation and its turns. Owned by the UI thread.
pub struct Assistant {
    http: Arc<dyn Transport>,
    tools: Arc<Vec<Value>>,
    config: Config,
    conversation: Conversation,
    running: Option<Running>,
    clear_when_done: bool,
    waker: Option<Waker>,
}

impl fmt::Debug for Assistant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Assistant")
            .field("model", &self.config.model)
            .field("messages", &self.conversation.messages().len())
            .field("busy", &self.busy())
            .finish_non_exhaustive()
    }
}

impl Assistant {
    /// An assistant over `tools`, the Messages API tool definitions
    /// (`ToolSet::anthropic_tools(true)`: sorted, with eager input streaming).
    pub fn new(http: Arc<dyn Transport>, tools: Vec<Value>) -> Self {
        Assistant {
            http,
            tools: Arc::new(tools),
            config: Config::default(),
            conversation: Conversation::new(),
            running: None,
            clear_when_done: false,
            waker: None,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Applies from the next turn on.
    pub fn set_config(&mut self, config: Config) {
        self.config = config;
    }

    /// Called whenever events are waiting.
    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// The conversation (as of the turn's start while a turn runs).
    pub fn conversation(&self) -> &Conversation {
        self.running.as_ref().map_or(&self.conversation, |r| &r.snapshot)
    }

    /// A turn is running.
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// The thread waits for [`Assistant::submit_tool_results`].
    pub fn awaiting_tool_results(&self) -> bool {
        self.running.as_ref().is_some_and(|r| r.awaiting_tools)
    }

    /// Starts a turn with the user's `text` and the drawing `context` (current page, selection;
    /// see [`crate::drawing_context`]).
    pub fn send(&mut self, key: &ApiKey, text: &str, context: Option<&str>) -> Result<(), SendError> {
        if self.running.is_some() {
            return Err(SendError::Busy);
        }
        if text.trim().is_empty() {
            return Err(SendError::Empty);
        }
        let snapshot = self.conversation.clone();
        let mut conv = std::mem::take(&mut self.conversation);
        conv.trim();
        conv.push_user(text, context);
        let (event_tx, events) = channel();
        let (results, results_rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            http: self.http.clone(),
            tools: self.tools.clone(),
            config: self.config.clone(),
            key: key.clone(),
            cancel: cancel.clone(),
            events: event_tx,
            results: results_rx,
            waker: self.waker.clone(),
        };
        let spawned = std::thread::Builder::new().name("diagcraft-assistant".into()).spawn(move || worker.run(conv));
        if let Err(e) = spawned {
            self.conversation = snapshot;
            return Err(SendError::Thread(e.to_string()));
        }
        self.clear_when_done = false;
        self.running = Some(Running { events, results, cancel, snapshot, awaiting_tools: false });
        Ok(())
    }

    /// The events since the last call. [`Event::TurnDone`] comes last for a turn; by then
    /// [`Assistant::busy`] is false.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        let Some(running) = self.running.as_mut() else { return out };
        loop {
            match running.events.try_recv() {
                Ok(Msg::Event(e)) => {
                    if matches!(e, Event::ToolCalls(_)) {
                        running.awaiting_tools = true;
                    }
                    out.push(e);
                }
                Ok(Msg::Finished(conv, end)) => {
                    self.conversation = *conv;
                    self.end_turn(end, &mut out);
                    return out;
                }
                Err(TryRecvError::Empty) => return out,
                Err(TryRecvError::Disconnected) => {
                    // The thread ended without finishing (it panicked): back to the turn's start.
                    self.conversation = running.snapshot.clone();
                    out.push(Event::Error(AssistantError::new(ErrorKind::Other, "the assistant stopped unexpectedly")));
                    self.end_turn(TurnEnd { stop: Some(StopReason::Error), ..TurnEnd::default() }, &mut out);
                    return out;
                }
            }
        }
    }

    fn end_turn(&mut self, end: TurnEnd, out: &mut Vec<Event>) {
        self.running = None;
        if std::mem::take(&mut self.clear_when_done) {
            self.conversation.clear();
        }
        out.push(Event::TurnDone(end));
    }

    /// Answers the last [`Event::ToolCalls`]: one outcome per call (missing ones are answered
    /// "not executed"). False when no answer is awaited.
    pub fn submit_tool_results(&mut self, results: Vec<ToolOutcome>) -> bool {
        let Some(running) = self.running.as_mut().filter(|r| r.awaiting_tools) else { return false };
        running.awaiting_tools = false;
        running.results.send(results).is_ok()
    }

    /// Stops the running turn; [`Event::TurnDone`] with [`StopReason::Stopped`] follows (once the
    /// stream's next bytes arrive, or at once while tool results are awaited).
    pub fn cancel(&mut self) {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Forgets the conversation (a running turn is stopped first).
    pub fn reset(&mut self) {
        if self.running.is_some() {
            self.cancel();
            self.clear_when_done = true;
        } else {
            self.conversation.clear();
        }
    }
}

impl Drop for Assistant {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// The turn's thread.
struct Worker {
    http: Arc<dyn Transport>,
    tools: Arc<Vec<Value>>,
    config: Config,
    key: ApiKey,
    cancel: Arc<AtomicBool>,
    events: Sender<Msg>,
    results: Receiver<Vec<ToolOutcome>>,
    waker: Option<Waker>,
}

impl Worker {
    fn wake(&self) {
        if let Some(w) = &self.waker {
            w();
        }
    }

    fn run(self, mut conv: Conversation) {
        let env =
            Env { http: &*self.http, key: &self.key, config: &self.config, tools: &self.tools, cancel: &self.cancel };
        let mut emit = |e: Event| {
            let _ = self.events.send(Msg::Event(e));
            self.wake();
        };
        let mut exec = |_calls| loop {
            match self.results.recv_timeout(Duration::from_millis(50)) {
                Ok(results) => return Some(results),
                Err(RecvTimeoutError::Timeout) if !self.cancel.load(Ordering::Relaxed) => {}
                Err(_) => return None,
            }
        };
        let end = turn_loop::run(&env, &mut conv, &mut emit, &mut exec);
        let _ = self.events.send(Msg::Finished(Box::new(conv), end));
        self.wake();
    }
}
