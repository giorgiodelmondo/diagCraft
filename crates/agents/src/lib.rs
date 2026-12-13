//! Attach mode: an AI agent the person already uses (an MCP client) drives the open DiagCraft
//! window through `diagcraft-cli mcp`, following craft's design (`craft::control::agents`).
//!
//! - Whether agents may use DiagCraft is one app-wide choice, never per drawing ([`allowed`],
//!   [`consent`]): with the suite's `AI-MCP` flag the launcher's switch decides; without it
//!   DiagCraft's own *Let AI Agents Use DiagCraft* ([`AgentPrefs::let_agents_use`]). Allow Agent
//!   Control off ([`AgentSettings::allow_agent_control`]) refuses agents either way.
//! - The choice and craft's [`AgentSettings`] are saved together in [`SETTINGS_FILE`] in the
//!   app's settings folder ([`settings_dir`]), where the app also publishes its connection file.
//! - While agents may connect, the window serves [`WINDOW_METHOD`] on craft's control channel:
//!   params `{"name": tool, "arguments": {...}}`, answered with the tool's MCP `CallToolResult`
//!   ([`serve_tool`]). Each call that changes the drawing is one undo step labelled `Agent: …`.

use craft::control::agents::{
    AgentFolders, AgentSettings, Consent, FOLDERS_TOOL, agents_allowed, folders_answer, launcher_allows, mcp_flag,
};
use craft::platform::autosave::{SettingsMode, recovery_dir};
use diagcraft_engine::Editor;
use diagcraft_library::Catalog;
use diagcraft_tools::{Effect, FileAccess, Roots, ToolOptions, ToolResult, ToolSet, mcp_result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The app id: the launcher's catalog id, the settings folder's name off Windows.
pub const APP_ID: &str = "diagcraft";
/// The product name, in messages and the default agent folder (`Documents/ArtCraft/Agents/DiagCraft`).
pub const APP_NAME: &str = "DiagCraft";
/// The agent settings file in the settings folder.
pub const SETTINGS_FILE: &str = "agents.json";
/// Overrides the settings folder (a test, a second profile); empty is ignored.
pub const CONFIG_DIR_ENV: &str = "DIAGCRAFT_CONFIG_DIR";
/// The control method the open window serves for `diagcraft-cli mcp`.
pub const WINDOW_METHOD: &str = "diagcraft.tool";
/// The undo label prefix of an agent's edits.
pub const LABEL_PREFIX: &str = "Agent";

/// What [`SETTINGS_FILE`] holds: craft's agent settings (camelCase: `allowAgentControl`,
/// `controlPort`, `readRoot`, `writeRoot`, `whenAppClosed`) and DiagCraft's own consent,
/// `letAgentsUseDiagCraft`. Missing keys take the defaults: agents off, craft's defaults otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentPrefs {
    /// *Let AI Agents Use DiagCraft*: the app's own consent, which decides without the `AI-MCP` flag.
    #[serde(rename = "letAgentsUseDiagCraft")]
    pub let_agents_use: bool,
    /// craft's agent settings.
    #[serde(flatten)]
    pub settings: AgentSettings,
}

/// The folder DiagCraft keeps its own files in: [`CONFIG_DIR_ENV`] when set, otherwise the parent
/// of its recovery folder (`%LOCALAPPDATA%\DiagCraft` on Windows, `~/Library/Application
/// Support/DiagCraft` on macOS, `$XDG_STATE_HOME/diagcraft` on Linux). `None` when the system
/// names none.
pub fn settings_dir() -> Option<PathBuf> {
    settings_dir_with(|key| std::env::var_os(key))
}

/// [`settings_dir`] with `env` reading the environment.
pub fn settings_dir_with(env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(dir) = env(CONFIG_DIR_ENV).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let recovery = recovery_dir_with(&env)?;
    recovery.parent().map(Path::to_path_buf)
}

/// The recovery folder of the platform (`<settings>/Recovery`), with `env` reading the
/// environment. On macOS, where craft names no folder of its own, it sits in
/// [`macos_app_support`].
pub fn recovery_dir_with(env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let mac = if cfg!(target_os = "macos") { macos_app_support(&env) } else { None };
    recovery_dir(APP_NAME, APP_ID, mac.as_deref(), SettingsMode::Platform, &env)
}

/// `$HOME/Library/Application Support/DiagCraft`, macOS's folder for the app's own files; `None`
/// without a home.
pub fn macos_app_support(env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let home = env("HOME").filter(|h| !h.is_empty())?;
    Some(PathBuf::from(home).join("Library").join("Application Support").join(APP_NAME))
}

/// The settings saved in `dir`; the defaults when there are none. A file that cannot be read or
/// parsed counts as none (agents stay off) and is logged.
pub fn load(dir: &Path) -> AgentPrefs {
    let path = dir.join(SETTINGS_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::warn!("{}: {e}", path.display());
            AgentPrefs::default()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => AgentPrefs::default(),
        Err(e) => {
            log::warn!("{}: {e}", path.display());
            AgentPrefs::default()
        }
    }
}

/// Saves `prefs` in `dir` (made if missing), written whole.
pub fn save(dir: &Path, prefs: &AgentPrefs) -> Result<(), String> {
    let path = dir.join(SETTINGS_FILE);
    let shown = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    std::fs::create_dir_all(dir).map_err(|e| shown(&e))?;
    let text = serde_json::to_string_pretty(prefs).map_err(|e| shown(&e))?;
    craft::atomic::atomic_write(&path, text.as_bytes()).map_err(|e| shown(&e))
}

/// Whether agents may use DiagCraft: `agents_allowed(mcp_flag, launcher, own consent)` and Allow
/// Agent Control on.
pub fn allowed(mcp_flag: bool, launcher: bool, prefs: &AgentPrefs) -> bool {
    agents_allowed(mcp_flag, launcher, prefs.let_agents_use) && prefs.settings.allow_agent_control
}

/// The consent `diagcraft-cli mcp` reads before every tool call: the settings saved in `dir` and
/// `agents_allowed(mcp_flag(), launcher_allows("diagcraft"), own consent)`.
pub fn consent(dir: &Path) -> Consent {
    let prefs = load(dir);
    let flag = mcp_flag();
    let launcher = flag && launcher_allows(APP_ID);
    Consent::new(agents_allowed(flag, launcher, prefs.let_agents_use), prefs.settings)
}

/// The folders as read / write roots; a folder that does not exist is an error.
pub fn folder_roots(folders: &AgentFolders) -> Result<Roots, String> {
    let read: Vec<PathBuf> = folders.read.iter().cloned().collect();
    let write: Vec<PathBuf> = folders.write.iter().cloned().collect();
    Roots::new(&read, &write).map_err(|e| e.to_string())
}

/// The folders of a session given as read roots and a write root (the first of each is shown).
pub fn folders_of(read: &[PathBuf], write: Option<&Path>) -> AgentFolders {
    let mut folders = AgentFolders::default();
    folders.read = read.first().cloned();
    folders.write = write.map(Path::to_path_buf);
    folders
}

/// The tools an agent uses, with files only inside `roots` and undo steps labelled `Agent: …`.
pub fn agent_toolset(catalog: Arc<Catalog>, roots: Roots) -> ToolSet {
    ToolSet::with_options(
        catalog,
        ToolOptions { files: FileAccess::Roots(roots), label_prefix: LABEL_PREFIX.to_owned() },
    )
}

/// The [`WINDOW_METHOD`] params of a call of tool `name`.
pub fn tool_params(name: &str, arguments: &Value) -> Value {
    json!({ "name": name, "arguments": arguments })
}

/// What [`serve_tool`] answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Served {
    /// The tool's MCP `CallToolResult` (a failed tool is `isError: true`).
    pub result: Value,
    /// The call changed the drawing.
    pub changed: bool,
}

/// Serves one [`WINDOW_METHOD`] request on `editor`: [`FOLDERS_TOOL`] answers `folders`, any
/// other name runs that tool of `tools`. While `busy` names a reason (the in-app assistant is
/// working, a gesture is under way) only tools that just look run; the others are refused with it.
/// `Err` is the control reply's error: malformed params or the refusal.
pub fn serve_tool(
    tools: &ToolSet,
    editor: &mut Editor,
    folders: &AgentFolders,
    params: &Value,
    busy: Option<&str>,
) -> Result<Served, String> {
    let name =
        params.get("name").and_then(Value::as_str).ok_or_else(|| format!("{WINDOW_METHOD} needs the tool's `name`"))?;
    let arguments = params.get("arguments").unwrap_or(&Value::Null);
    if name == FOLDERS_TOOL {
        let answer = ToolResult { data: folders_answer(folders), image: None, changed: false };
        return Ok(Served { result: answer.mcp_result(), changed: false });
    }
    let looks_only = tools.find(name).is_none_or(|t| t.effect == Effect::ReadOnly);
    if let Some(reason) = busy.filter(|_| !looks_only) {
        return Err(format!("{APP_NAME} is busy: {reason}. Try again in a moment."));
    }
    let outcome = tools.call(editor, name, arguments);
    let changed = outcome.as_ref().is_ok_and(|r| r.changed);
    Ok(Served { result: mcp_result(&outcome), changed })
}
