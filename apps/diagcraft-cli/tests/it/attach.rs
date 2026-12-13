//! `diagcraft-cli mcp` in attach mode: calls go to the window that accepts agents in the settings
//! folder, otherwise to a drawing without a window inside the roots.
//!
//! The window here is craft's agent link in this process (the control server DiagCraft runs and
//! the connection file it publishes), with a thread that answers `diagcraft.tool` on an editor the
//! way the app does. The launcher's `AI-MCP` flag is turned off for the CLI (`CRAFT_FLAGS`), so
//! the settings in the temporary folder decide.

use craft::automation::agents::{AgentLink, AgentSettings, CONNECTION_FILE};
use craft::control::agents::AgentFolders;
use craft::ui::runtime::windows::WindowHost;
use diagcraft_agents::{AgentPrefs, WINDOW_METHOD, agent_toolset, folders_of, serve_tool};
use diagcraft_engine::{Editor, Session};
use diagcraft_library::Catalog;
use diagcraft_model::Document;
use diagcraft_tools::Roots;
use serde_json::{Value, json};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const CLI: &str = env!("CARGO_BIN_EXE_diagcraft-cli");

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("diagcraft-cli-attach-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["settings", "read", "write"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    dir
}

/// Runs `diagcraft-cli mcp <args>` with `lines` on stdin; the output and its JSON-RPC replies.
fn mcp(args: &[&std::ffi::OsStr], lines: &[Value]) -> (Output, Vec<Value>) {
    let mut child = Command::new(CLI)
        .arg("mcp")
        .args(args)
        .env("CRAFT_FLAGS", "-AI-MCP")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = String::new();
    for line in lines {
        input.push_str(&line.to_string());
        input.push('\n');
    }
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let replies = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("stdout must be JSON-RPC only: {e}: {l}")))
        .collect();
    (out, replies)
}

fn initialize() -> [Value; 2] {
    [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    ]
}

fn call(id: i64, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}})
}

fn by_id(replies: &[Value], id: i64) -> &Value {
    replies.iter().find(|r| r["id"] == id).unwrap_or_else(|| panic!("no reply {id} in {replies:?}"))
}

/// The open window: craft's agent link serving `diagcraft.tool` on `editor` from a thread.
struct FakeWindow {
    link: AgentLink,
    editor: Arc<Mutex<Editor>>,
}

impl FakeWindow {
    fn open(settings: &Path, files: &Path) -> FakeWindow {
        let mut link = AgentLink::new(Some(settings.to_path_buf()), "DiagCraft test");
        let host = WindowHost::of(&egui::Context::default());
        let update = link.sync(Some(&AgentSettings::default()), &host);
        let requests = update.requests.unwrap_or_else(|| panic!("the server did not start: {:?}", link.status()));
        assert!(settings.join(CONNECTION_FILE).is_file(), "the connection file is published");
        let editor = Arc::new(Mutex::new(Editor::new(Session::new(Document::default()))));
        let served = editor.clone();
        let folders: AgentFolders = folders_of(&[files.to_path_buf()], Some(files));
        let roots = Roots::new(&[files.to_path_buf()], &[files.to_path_buf()]).unwrap();
        std::thread::spawn(move || {
            let tools = agent_toolset(Arc::new(Catalog::default()), roots);
            for request in requests {
                if !request.dispatch.start() {
                    continue;
                }
                let answer = if request.method == WINDOW_METHOD {
                    let mut editor = served.lock().unwrap();
                    serve_tool(&tools, &mut editor, &folders, &request.params, None).map(|s| s.result)
                } else {
                    Err(format!("unknown method {}", request.method))
                };
                let reply = match answer {
                    Ok(result) => json!({"ok": true, "result": result}),
                    Err(error) => json!({"ok": false, "error": error}),
                };
                let _ = request.reply.send(reply);
            }
        });
        FakeWindow { link, editor }
    }

    fn shapes(&self) -> Vec<String> {
        let editor = self.editor.lock().unwrap();
        editor.page().unwrap().shapes.iter().map(|s| s.text.clone()).collect()
    }
}

#[test]
fn calls_go_to_the_window_that_accepts_agents() {
    let dir = temp("window");
    let settings = dir.join("settings");
    let window = FakeWindow::open(&settings, &dir.join("write"));
    assert!(window.link.status().port.is_some());

    // No roots: a window takes the calls, so none are needed.
    let mut lines = initialize().to_vec();
    lines.push(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    lines.push(call(3, "add_shape", json!({"kind": "rectangle", "x": 50, "y": 40, "text": "From the agent"})));
    lines.push(call(4, "list_pages", json!({})));
    lines.push(call(5, "agent_folders", json!({})));
    let (out, replies) = mcp(&["--settings-dir".as_ref(), settings.as_os_str()], &lines);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let tools = by_id(&replies, 2)["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "add_shape") && tools.iter().any(|t| t["name"] == "agent_folders"));
    assert_eq!(
        by_id(&replies, 3)["result"]["isError"],
        false,
        "{}\n{:?}",
        String::from_utf8_lossy(&out.stderr),
        by_id(&replies, 3)
    );
    assert_eq!(by_id(&replies, 4)["result"]["structuredContent"]["pages"][0]["shapes"], 1);
    let write = by_id(&replies, 5)["result"]["structuredContent"]["write_folder"].as_str().unwrap().to_owned();
    assert_eq!(PathBuf::from(write), dir.join("write"), "the window's folders");

    // The window's drawing changed, one undo step labelled as the agent's.
    assert_eq!(window.shapes(), ["From the agent"]);
    let label = window.editor.lock().unwrap().session.undo_text().map(str::to_owned);
    assert_eq!(label.as_deref(), Some("Agent: Add shape"));

    // The window closes: the connection file goes, and calls fall back to the roots.
    drop(window);
    assert!(!settings.join(CONNECTION_FILE).exists());
    let (out, replies) = mcp(&["--settings-dir".as_ref(), settings.as_os_str()], &initialize());
    assert!(!out.status.success(), "no window, no consent, no roots: refuses to start");
    assert!(replies.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--automation-write-root"));
}

#[test]
fn without_a_window_calls_run_headless_in_the_roots() {
    let dir = temp("headless");
    let settings = dir.join("settings");
    let (read, write) = (dir.join("read"), dir.join("write"));
    let args = [
        "--settings-dir".as_ref(),
        settings.as_os_str(),
        "--automation-read-root".as_ref(),
        read.as_os_str(),
        "--automation-write-root".as_ref(),
        write.as_os_str(),
    ];
    let mut lines = initialize().to_vec();
    lines.push(call(2, "add_shape", json!({"kind": "rectangle", "x": 10, "y": 10, "text": "Here"})));
    lines.push(call(3, "describe_page", json!({})));
    lines.push(call(4, "agent_folders", json!({})));
    lines.push(call(5, "export", json!({"path": dir.join("outside.svg")})));
    let (out, replies) = mcp(&args, &lines);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(by_id(&replies, 2)["result"]["isError"], false);
    assert_eq!(by_id(&replies, 3)["result"]["structuredContent"]["shapes"][0]["text"], "Here");
    let folders = &by_id(&replies, 4)["result"]["structuredContent"];
    assert!(folders["write_folder"].as_str().unwrap().ends_with("write"), "{folders}");
    assert_eq!(by_id(&replies, 5)["result"]["isError"], true, "export stays inside the write roots");

    // The person lets agents in, but DiagCraft is closed: --when-closed error says so rather than
    // starting the app.
    let prefs = AgentPrefs { let_agents_use: true, ..AgentPrefs::default() };
    diagcraft_agents::save(&settings, &prefs).unwrap();
    let mut lines = initialize().to_vec();
    lines.push(call(2, "list_pages", json!({})));
    let (out, replies) =
        mcp(&["--settings-dir".as_ref(), settings.as_os_str(), "--when-closed".as_ref(), "error".as_ref()], &lines);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let reply = &by_id(&replies, 2)["result"];
    assert_eq!(reply["isError"], true);
    assert!(reply.to_string().contains("isn't running"), "{reply}");
}
