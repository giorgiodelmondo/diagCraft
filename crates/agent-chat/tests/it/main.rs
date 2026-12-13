//! Integration tests of the agent chat: the ACP backend against a scripted agent
//! (`diagcraft-fake-acp-agent`, which never makes a model request), the conversation's turns, gate
//! and approvals against a scripted in-process backend, and the API backend against a fake HTTP
//! transport. No real agent is started and nothing reaches the network. The scripted agent's tests
//! need the `fake-agent` feature (`cargo xtask gate` turns it on).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cognitive_complexity,
    reason = "test helpers fail loudly; scenario tests are long"
)]

#[cfg(feature = "fake-agent")]
mod acp_agent;
mod api;
mod turns;

use diagcraft_agent_chat::{ChatBackend, Event, StartContext, ToolRequest};
use diagcraft_library::{Catalog, LibraryKind};
use diagcraft_tools::{FileAccess, ToolOptions, ToolSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// The scripted agent.
#[cfg(feature = "fake-agent")]
pub fn fake_agent() -> String {
    env!("CARGO_BIN_EXE_diagcraft-fake-acp-agent").to_owned()
}

/// The repository's built-in libraries (loaded once).
pub fn catalog() -> Arc<Catalog> {
    static CATALOG: OnceLock<Arc<Catalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            let mut cat = Catalog::new();
            let mut errors = Vec::new();
            let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libs"));
            cat.load_root(&root, LibraryKind::Builtin, &mut errors);
            Arc::new(cat)
        })
        .clone()
}

/// The tools, files denied.
pub fn tools() -> ToolSet {
    ToolSet::with_options(catalog(), ToolOptions { files: FileAccess::Denied, label_prefix: "Agent".into() })
}

/// A start context in a fresh folder; the receiver gets the backend's own tool calls.
pub fn start_context(name: &str) -> (StartContext, Receiver<ToolRequest>) {
    let cwd = std::env::temp_dir().join(format!("dc-agent-chat-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cwd);
    std::fs::create_dir_all(&cwd).unwrap();
    let (tools, rx) = channel();
    (StartContext { cwd, bridge: None, tools, wake: Box::new(|| {}) }, rx)
}

/// Polls `backend` until an event matches `want`; every event polled, the match last.
pub fn until(backend: &mut dyn ChatBackend, want: impl Fn(&Event) -> bool) -> Vec<Event> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut all = Vec::new();
    while Instant::now() < deadline {
        for event in backend.poll() {
            let done = want(&event);
            all.push(event);
            if done {
                return all;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out; events: {all:?}");
}
