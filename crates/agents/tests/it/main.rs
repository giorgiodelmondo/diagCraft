//! The agent settings file, the consent decision and the `diagcraft.tool` method.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test helpers fail loudly")]

use craft::control::agents::{AgentSettings, FOLDERS_TOOL, WhenAppClosed};
use diagcraft_agents::{
    AgentPrefs, CONFIG_DIR_ENV, SETTINGS_FILE, WINDOW_METHOD, agent_toolset, allowed, folders_of, load,
    macos_app_support, save, serve_tool, settings_dir_with, tool_params,
};
use diagcraft_engine::{Editor, Session};
use diagcraft_library::Catalog;
use diagcraft_model::Document;
use diagcraft_tools::Roots;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("diagcraft-agents-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn settings_round_trip_in_camel_case() {
    let dir = temp("roundtrip");
    assert_eq!(load(&dir), AgentPrefs::default(), "no file: the defaults");
    assert!(!AgentPrefs::default().let_agents_use, "agents are off until the person lets them in");
    assert!(AgentPrefs::default().settings.allow_agent_control, "craft's defaults otherwise");

    let mut settings = AgentSettings::default();
    settings.control_port = 7878;
    settings.read_root = "C:/in".into();
    settings.when_app_closed = WhenAppClosed::Headless;
    let prefs = AgentPrefs { let_agents_use: true, settings };
    save(&dir, &prefs).unwrap();
    assert_eq!(load(&dir), prefs);

    let saved: Value = serde_json::from_slice(&std::fs::read(dir.join(SETTINGS_FILE)).unwrap()).unwrap();
    let mut keys: Vec<&str> = saved.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["allowAgentControl", "controlPort", "letAgentsUseDiagCraft", "readRoot", "whenAppClosed", "writeRoot"]
    );
    assert_eq!(saved["whenAppClosed"], "headless");

    // Missing keys take the defaults; a damaged file counts as none, so agents stay off.
    std::fs::write(dir.join(SETTINGS_FILE), r#"{"letAgentsUseDiagCraft": true}"#).unwrap();
    let partial = load(&dir);
    assert!(partial.let_agents_use);
    assert_eq!(partial.settings, AgentSettings::default());
    std::fs::write(dir.join(SETTINGS_FILE), "{ not json").unwrap();
    assert_eq!(load(&dir), AgentPrefs::default());
}

#[test]
fn consent_is_one_app_wide_decision() {
    let on = AgentPrefs { let_agents_use: true, ..AgentPrefs::default() };
    let off = AgentPrefs::default();
    // Without the AI-MCP flag DiagCraft's own choice decides; the launcher's list means nothing.
    assert!(allowed(false, false, &on));
    assert!(!allowed(false, true, &off));
    // With the flag only the launcher's switch decides.
    assert!(allowed(true, true, &off));
    assert!(!allowed(true, false, &on));
    // Allow Agent Control off refuses agents either way.
    let mut refused = on.clone();
    refused.settings.allow_agent_control = false;
    assert!(!allowed(false, false, &refused));
    assert!(!allowed(true, true, &refused));
}

#[test]
fn the_settings_folder_can_be_overridden() {
    let env = |vars: &'static [(&'static str, &'static str)]| {
        move |key: &str| vars.iter().find(|(k, _)| *k == key).map(|(_, v)| OsString::from(v))
    };
    assert_eq!(settings_dir_with(env(&[(CONFIG_DIR_ENV, "/custom")])), Some(PathBuf::from("/custom")));
    if cfg!(windows) {
        let local = settings_dir_with(env(&[("LOCALAPPDATA", r"C:\Users\x\AppData\Local")]));
        assert_eq!(local, Some(PathBuf::from(r"C:\Users\x\AppData\Local\DiagCraft")), "beside the recovery folder");
        let empty = settings_dir_with(env(&[(CONFIG_DIR_ENV, ""), ("LOCALAPPDATA", r"C:\L")]));
        assert_eq!(empty, Some(PathBuf::from(r"C:\L\DiagCraft")), "an empty override is ignored");
    }
    let mac = macos_app_support(env(&[("HOME", "/Users/x")]));
    assert_eq!(mac, Some(PathBuf::from("/Users/x/Library/Application Support/DiagCraft")));
    assert_eq!(macos_app_support(env(&[])), None);
    if cfg!(target_os = "macos") {
        assert_eq!(settings_dir_with(env(&[("HOME", "/Users/x")])), mac, "beside the recovery folder");
    }
}

#[test]
fn the_window_method_runs_one_tool_per_undo_step() {
    let dir = temp("serve");
    let folders = folders_of(std::slice::from_ref(&dir), Some(&dir));
    let roots = Roots::new(std::slice::from_ref(&dir), std::slice::from_ref(&dir)).unwrap();
    let tools = agent_toolset(Arc::new(Catalog::default()), roots);
    let mut editor = Editor::new(Session::new(Document::default()));
    assert_eq!(WINDOW_METHOD, "diagcraft.tool");

    let add = tool_params("add_shape", &json!({"kind": "rectangle", "x": 20, "y": 20, "text": "A"}));
    let served = serve_tool(&tools, &mut editor, &folders, &add, None).unwrap();
    assert!(served.changed);
    assert_eq!(served.result["isError"], false);
    assert_eq!(editor.page().unwrap().shapes.len(), 1);
    assert!(editor.session.undo_text().unwrap_or_default().starts_with("Agent: "), "labelled as the agent's edit");
    assert_eq!(editor.session.undo_count(), 1, "one undo step");

    // While busy, edits are refused with the reason; looking still works.
    let refused = serve_tool(&tools, &mut editor, &folders, &add, Some("the Assistant is working")).unwrap_err();
    assert!(refused.contains("the Assistant is working"), "{refused}");
    assert_eq!(editor.page().unwrap().shapes.len(), 1);
    let pages =
        serve_tool(&tools, &mut editor, &folders, &tool_params("list_pages", &json!({})), Some("busy")).unwrap();
    assert_eq!(pages.result["structuredContent"]["pages"][0]["shapes"], 1);

    let answer = serve_tool(&tools, &mut editor, &folders, &tool_params(FOLDERS_TOOL, &Value::Null), None).unwrap();
    assert_eq!(answer.result["structuredContent"]["write_folder"], dir.to_string_lossy().as_ref());
    assert!(!answer.changed);

    let failed = serve_tool(&tools, &mut editor, &folders, &tool_params("no_such_tool", &json!({})), None).unwrap();
    assert_eq!(failed.result["isError"], true);
    assert!(serve_tool(&tools, &mut editor, &folders, &json!({"arguments": {}}), None).is_err(), "no name");
}
