//! `diagcraft-cli mcp` over stdio (lDiagrams `cli_mcp_stdio`, tests/mcp_stdio_check.cmake): a
//! scripted JSON-RPC session on stdin, the responses checked on stdout.

use serde_json::Value;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const CLI: &str = env!("CARGO_BIN_EXE_diagcraft-cli");

fn roots(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("diagcraft-cli-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (read, write) = (base.join("read"), base.join("write"));
    std::fs::create_dir_all(&read).unwrap();
    std::fs::create_dir_all(&write).unwrap();
    (read, write)
}

const SESSION: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"ctest","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add_shape","arguments":{"kind":"rectangle","x":50,"y":40,"text":"Block"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"list_pages","arguments":{}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"describe_page","arguments":{}}}
"#;

#[test]
fn stdio_session() {
    let (read, write) = roots("session");
    let mut child = Command::new(CLI)
        .arg("mcp")
        .arg("--automation-read-root")
        .arg(&read)
        .arg("--automation-write-root")
        .arg(&write)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(SESSION.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let replies: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("stdout must be JSON-RPC only: {e}: {l}")))
        .collect();
    assert_eq!(replies.len(), 5, "one reply per request, none for the notification");
    let by_id = |id: i64| replies.iter().find(|r| r["id"] == id).unwrap();
    assert_eq!(by_id(1)["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(by_id(1)["result"]["serverInfo"]["name"], "diagcraft");
    assert!(by_id(2)["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "place_symbol"));
    assert_eq!(by_id(3)["result"]["isError"], false);
    assert_eq!(by_id(4)["result"]["structuredContent"]["pages"][0]["shapes"], 1);
    let shapes = by_id(5)["result"]["structuredContent"]["shapes"].as_array().unwrap();
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0]["text"], "Block");
}

#[test]
fn refuses_to_start_without_roots() {
    let (read, _) = roots("noroots");
    let out =
        Command::new(CLI).arg("mcp").arg("--automation-read-root").arg(&read).stdin(Stdio::null()).output().unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--automation-write-root"));
}
