//! Integration tests of diagcraft-mcp: lDiagrams `mcpJsonRpc` (the protocol around the tools),
//! the command line and the roots.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test helpers fail loudly")]

use craft::mcp_server::{Options as ServerOptions, Server};
use diagcraft_library::{Catalog, LibraryKind};
use diagcraft_mcp::{DiagTools, INFO, Options, open_drawing, serve};
use diagcraft_model::Document;
use diagcraft_tools::Roots;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

fn catalog() -> Arc<Catalog> {
    static CATALOG: OnceLock<Arc<Catalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            let mut cat = Catalog::new();
            let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libs"));
            cat.load_root(&root, LibraryKind::Builtin, &mut Vec::new());
            Arc::new(cat)
        })
        .clone()
}

/// `<temp>/diagcraft-mcp-<name>-<pid>` with `read`, `write` and `outside` folders.
fn folders(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("diagcraft-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dirs = (base.join("read"), base.join("write"), base.join("outside"));
    for d in [&dirs.0, &dirs.1, &dirs.2] {
        std::fs::create_dir_all(d).unwrap();
    }
    dirs
}

fn server(read: &Path, write: &Path) -> Server<DiagTools> {
    let roots = Roots::required(&[read.to_path_buf()], &[write.to_path_buf()]).unwrap();
    let options = ServerOptions { tool_errors_as_results: true, strict_request_ids: true, website_url: None };
    Server::new(INFO, DiagTools::new(catalog(), roots, Document::default())).with_options(options)
}

fn rpc(s: &mut Server<DiagTools>, line: &str) -> Value {
    serde_json::from_str(&s.handle_line(line).unwrap()).unwrap()
}

/// The JSON the model reads in a tool result's first block.
fn tool_text(r: &Value) -> Value {
    serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn json_rpc_session() {
    let (read, write, _) = folders("rpc");
    let mut s = server(&read, &write);
    let r = rpc(
        &mut s,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
    );
    assert_eq!(r["id"], 1);
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    assert_eq!(r["result"]["serverInfo"]["name"], "diagcraft");
    let instructions = r["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("describe_page") && !instructions.contains("RF"));
    assert!(instructions.contains("write roots"));
    let r =
        rpc(&mut s, r#"{"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#);
    assert_eq!(r["id"], "a");
    assert_eq!(r["result"]["protocolVersion"], craft::mcp_server::PROTOCOL_VERSION);

    assert!(s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    assert!(s.is_initialized());
    assert!(rpc(&mut s, r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#)["result"].is_object());
    let r = rpc(&mut s, r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#);
    assert_eq!(r["result"]["tools"].as_array().unwrap().len(), s.tools().tools().list().len());

    let r = rpc(
        &mut s,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"add_shape","arguments":{"x":40,"y":40,"text":"Hi"}}}"#,
    );
    assert_eq!(r["result"]["isError"], false);
    assert_eq!(r["result"]["structuredContent"]["text"], "Hi");
    assert_eq!(tool_text(&r)["ok"], true);
    assert_eq!(s.tools().editor().session.document().pages[0].shapes.len(), 1);
    assert_eq!(s.tools().editor().session.undo_count(), 1, "one call, one undo step");

    let r = rpc(
        &mut s,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"screenshot_page","arguments":{"max_pixels":256}}}"#,
    );
    let content = r["result"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 2);
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["mimeType"], "image/png");
    assert!(!content[1]["data"].as_str().unwrap().is_empty());
}

#[test]
fn errors_are_results_or_json_rpc_errors() {
    let (read, write, _) = folders("errors");
    let mut s = server(&read, &write);
    // tool errors (bad arguments included) are results the model can read
    let r =
        rpc(&mut s, r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"get_shape","arguments":{}}}"#);
    assert_eq!(r["result"]["isError"], true);
    let r = rpc(
        &mut s,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"get_shape","arguments":{"id":"00000000-0000-0000-0000-000000000001"}}}"#,
    );
    assert_eq!(r["result"]["isError"], true);
    assert_eq!(tool_text(&r)["error"]["code"], "not_found");
    let r = rpc(&mut s, r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"nope"}}"#);
    assert_eq!(r["result"]["isError"], true);
    let r =
        rpc(&mut s, r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"add_shape","arguments":[1]}}"#);
    assert_eq!(r["result"]["isError"], true);
    assert_eq!(s.tools().editor().session.document().pages[0].shapes.len(), 0);
    // protocol errors
    let code = |v: Value| v["error"]["code"].as_i64().unwrap();
    assert_eq!(code(rpc(&mut s, r#"{"jsonrpc":"2.0","id":10,"method":"nope/nope"}"#)), -32601);
    assert_eq!(code(rpc(&mut s, "{not json")), -32700);
    assert_eq!(code(rpc(&mut s, r#"{"id":11,"method":"ping"}"#)), -32600);
    assert_eq!(code(rpc(&mut s, r#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#)), -32600);
    let batch = rpc(
        &mut s,
        r#"[{"jsonrpc":"2.0","id":12,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/cancelled"}]"#,
    );
    assert_eq!(batch.as_array().unwrap().len(), 1);
}

#[test]
fn busy_refuses_edits_only() {
    let (read, write, _) = folders("busy");
    let mut s = server(&read, &write);
    s.tools().set_busy(Some(Box::new(|| Some("assistant busy".to_owned()))));
    let r =
        rpc(&mut s, r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"add_shape","arguments":{}}}"#);
    assert_eq!(r["result"]["isError"], true);
    assert_eq!(tool_text(&r)["error"]["code"], "busy");
    let r =
        rpc(&mut s, r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_pages","arguments":{}}}"#);
    assert_eq!(r["result"]["isError"], false);
}

#[test]
fn export_is_confined_to_the_write_roots() {
    let (read, write, outside) = folders("export");
    let mut s = server(&read, &write);
    let call = |path: &Path| {
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
               "params": {"name": "export", "arguments": {"path": path.to_string_lossy()}}})
        .to_string()
    };
    let r = rpc(&mut s, &call(&write.join("a.diagcraft")));
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert!(write.join("a.diagcraft").exists());
    let r = rpc(&mut s, &call(&outside.join("b.diagcraft")));
    assert_eq!(tool_text(&r)["error"]["code"], "forbidden");
    assert!(!outside.join("b.diagcraft").exists());
}

#[test]
fn the_command_line_requires_both_roots() {
    let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(Options::parse(&args(&[])).is_err());
    assert!(Options::parse(&args(&["--automation-read-root", "r"])).unwrap_err().contains("--automation-write-root"));
    assert!(Options::parse(&args(&["--automation-write-root", "w"])).is_err());
    assert!(Options::parse(&args(&["--automation-read-root"])).is_err());
    assert!(
        Options::parse(&args(&["--bogus", "x", "--automation-read-root", "r", "--automation-write-root", "w"]))
            .is_err()
    );
    let o = Options::parse(&args(&[
        "--automation-read-root",
        "r1",
        "--automation-read-root=r2",
        "--automation-write-root",
        "w",
        "--open",
        "d.diagcraft",
    ]))
    .unwrap();
    assert_eq!(o.read_roots, [PathBuf::from("r1"), PathBuf::from("r2")]);
    assert_eq!(o.write_roots, [PathBuf::from("w")]);
    assert_eq!(o.open, Some(PathBuf::from("d.diagcraft")));
}

#[test]
fn open_reads_only_inside_the_read_roots() {
    let (read, write, outside) = folders("open");
    let mut doc = Document::default();
    doc.pages[0].name = "Saved".into();
    for d in [&read, &outside] {
        diagcraft_io::file::save(&doc, &d.join("d.diagcraft")).unwrap();
    }
    let roots = Roots::required(std::slice::from_ref(&read), std::slice::from_ref(&write)).unwrap();
    assert_eq!(open_drawing(&read.join("d.diagcraft"), &roots).unwrap().pages[0].name, "Saved");
    assert!(open_drawing(&outside.join("d.diagcraft"), &roots).unwrap_err().contains("outside the read roots"));

    let options = Options {
        open: Some(outside.join("d.diagcraft")),
        read_roots: vec![read.clone()],
        write_roots: vec![write.clone()],
    };
    assert!(serve(&options, catalog(), &b""[..], Vec::new()).is_err(), "refuses to start");
    let missing = Options { read_roots: vec![read.join("missing")], ..options.clone() };
    assert!(serve(&Options { open: None, ..missing }, catalog(), &b""[..], Vec::new()).is_err(), "roots must exist");

    let input = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_pages","arguments":{}}}
"#;
    let mut out = Vec::new();
    let opened = Options { open: Some(read.join("d.diagcraft")), ..options };
    serve(&opened, catalog(), &input[..], &mut out).unwrap();
    let reply: Value = serde_json::from_slice(out.split(|&b| b == b'\n').next().unwrap()).unwrap();
    assert_eq!(reply["result"]["structuredContent"]["pages"][0]["name"], "Saved");
}

#[test]
fn attach_mode_takes_its_own_flags_and_needs_roots_only_headless() {
    use craft::control::agents::WhenAppClosed;
    use diagcraft_mcp::attach::AttachOptions;
    let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let none = AttachOptions::parse(&args(&[])).unwrap();
    assert_eq!(none, AttachOptions::default(), "roots are not required while a window may take the calls");
    let o = AttachOptions::parse(&args(&[
        "--settings-dir=s",
        "--when-closed",
        "headless",
        "--automation-read-root",
        "r",
        "--open=d.diagcraft",
    ]))
    .unwrap();
    assert_eq!(o.settings_dir, Some(PathBuf::from("s")));
    assert_eq!(o.when_closed, Some(WhenAppClosed::Headless));
    assert_eq!(o.mcp.read_roots, [PathBuf::from("r")]);
    assert_eq!(o.mcp.open, Some(PathBuf::from("d.diagcraft")));
    assert!(!o.headless);
    assert!(AttachOptions::parse(&args(&["--when-closed", "later"])).unwrap_err().contains("launch, headless, error"));
    assert!(AttachOptions::parse(&args(&["--bogus"])).is_err());
    assert!(AttachOptions::parse(&args(&["--settings-dir"])).is_err());
    let headless = AttachOptions::parse(&args(&["--headless", "--automation-read-root", "r"]));
    assert!(headless.unwrap_err().contains("--automation-write-root"), "--headless needs both roots");
    let headless =
        AttachOptions::parse(&args(&["--headless", "--automation-read-root", "r", "--automation-write-root", "w"]));
    assert!(headless.unwrap().headless);
}

#[test]
fn headless_attach_serves_the_roots_and_the_folders_tool() {
    use diagcraft_mcp::attach::{AttachOptions, serve_attached};
    let (read, write, _) = folders("attach");
    let options = AttachOptions {
        mcp: Options { open: None, read_roots: vec![read.clone()], write_roots: vec![write.clone()] },
        headless: true,
        ..AttachOptions::default()
    };
    let input = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"agent_folders","arguments":{}}}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"add_shape","arguments":{"kind":"rectangle","x":5,"y":5}}}
"#;
    let mut out = Vec::new();
    serve_attached(&options, catalog(), None, &input[..], &mut out).unwrap();
    let replies: Vec<Value> =
        out.split(|&b| b == b'\n').filter(|l| !l.is_empty()).map(|l| serde_json::from_slice(l).unwrap()).collect();
    let folders = &replies[0]["result"]["structuredContent"];
    assert!(folders["read_folder"].as_str().unwrap().ends_with("read"), "{folders}");
    assert_eq!(replies[1]["result"]["isError"], false);
}
