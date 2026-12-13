//! The client side of the Agent Client Protocol (ACP, <https://agentclientprotocol.com>), version 1:
//! JSON-RPC 2.0, one message per line over the agent's stdin / stdout. This module only builds and
//! reads messages; the process is [`crate::process`] and the state [`crate::AcpBackend`], so
//! everything here is plain data, tested without an agent.
//!
//! What DiagCraft says it can do (`clientCapabilities`): no file system and no terminal (the agent
//! reaches the drawing through DiagCraft's MCP server instead), and terminal login, so an agent
//! that needs one describes a command for the person to run rather than asking for a key.

use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The protocol version spoken.
pub const PROTOCOL_VERSION: u64 = 1;
/// JSON-RPC "method not found", the answer to every agent request DiagCraft doesn't serve.
pub const METHOD_NOT_FOUND: i64 = -32601;
/// The error code ACP agents use for "authentication required".
pub const AUTH_REQUIRED: i64 = -32000;

/// The name the chat gives its MCP server: not `diagcraft`, the name a person's own setup would
/// use, so an agent that merges its own MCP servers with the session's can't shadow the bridge
/// with a server of the person's.
pub const BRIDGE_NAME: &str = "diagcraft-app";

/// One request to send.
pub fn request(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

/// One notification to send.
pub fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

/// The answer to one of the agent's requests.
pub fn reply(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// An error answer to one of the agent's requests.
pub fn reply_error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The `initialize` parameters: no file system, no terminal, terminal login.
pub fn initialize_params(version: &str) -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "clientCapabilities": {
            "fs": {"readTextFile": false, "writeTextFile": false},
            "terminal": false,
            "auth": {"terminal": true},
            "_meta": {"terminal-auth": true},
        },
        "clientInfo": {"name": "diagcraft", "title": "DiagCraft", "version": version},
    })
}

/// The MCP server the agent starts to reach the drawing: `diagcraft-cli mcp` in attach mode,
/// pointed at the chat's own connection folder (`--settings-dir`), so its calls reach this window's
/// chat, pass the gate and join the running message's undo step. The token stays in that folder:
/// it never travels through the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpBridge {
    /// `diagcraft-cli`.
    pub cli: PathBuf,
    /// The chat's connection folder (its token, connection file and consent).
    pub link_dir: PathBuf,
}

impl McpBridge {
    /// The command line after the program.
    pub fn args(&self) -> Vec<String> {
        vec![
            "mcp".to_owned(),
            "--settings-dir".to_owned(),
            self.link_dir.to_string_lossy().into_owned(),
            "--when-closed".to_owned(),
            "error".to_owned(),
        ]
    }

    /// The `mcpServers` entry of `session/new` (a stdio server).
    pub fn to_json(&self) -> Value {
        json!({
            "name": BRIDGE_NAME,
            "command": self.cli.to_string_lossy(),
            "args": self.args(),
            "env": [],
        })
    }
}

/// What every session is told about where it is.
pub const SYSTEM_NOTE: &str = "You are running inside DiagCraft, a diagram editor for electrical and electronic \
engineering (schematics, block diagrams, single-line diagrams, wiring), as the user's assistant. The open drawing is \
reachable through the `diagcraft-app` MCP server: use its tools (list_pages, describe_page, search_symbols, \
place_symbol, add_shape, connect, update_shape, screenshot_page, undo, ...) to read and change the drawing the user is \
looking at, and check the result with describe_page or screenshot_page. Coordinates are millimetres, origin top-left, \
y down. Find symbols with search_symbols before placing them. Everything you change while answering one message is \
one undo step for the user. Exporting files waits for the user's approval in the chat. Don't use shell tools and \
don't write files (except your plan, in plan mode): work through the DiagCraft tools. Keep answers short.";

/// The Claude Code adapter's own tools that reach the computer rather than the drawing: turned off
/// for the session (`_meta.claudeCode.options.disallowedTools`), so it works through DiagCraft's.
/// Its write tools ([`CLAUDE_PLAN_TOOLS`]) are not among them in a session for the adapter the
/// chat recognises ([`is_claude_adapter`]): there they ask, so it can write its plan.
pub const CLAUDE_DISALLOWED_TOOLS: &[&str] = &[
    "Bash",
    "BashOutput",
    "KillShell",
    "Read",
    "Glob",
    "Grep",
    "MultiEdit",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
    "Task",
];

/// The Claude Code adapter's tools that write a file. In plan mode it writes its plan to a file in
/// its plan folder ([`PLANS_FOLDER`]) and puts the text in the question that asks the person to
/// approve the plan ([`plan_text`]); without them plan mode fails. They are on only in a session
/// for the adapter the chat recognises, and every call asks (a `permissions.ask` rule in the
/// session's settings): the chat allows a write of a plan file by itself and declines any other.
pub const CLAUDE_PLAN_TOOLS: &[&str] = &["Write", "Edit"];

/// Claude Code's plan folder (its `plansDirectory` setting), inside the agent's working folder,
/// which is DiagCraft's own: not the person's `~/.claude/plans`.
pub const PLANS_FOLDER: &str = "plans";

/// The agent is Claude Code's ACP adapter, the one agent whose own tools DiagCraft turns off or
/// limits: its program (or the package `npx` starts) is `claude-agent-acp` or the older
/// `claude-code-acp`.
pub fn is_claude_adapter(argv: &[String]) -> bool {
    argv.iter().any(|arg| {
        let name = arg.rsplit(['/', '\\']).next().unwrap_or(arg);
        name.starts_with("claude-agent-acp") || name.starts_with("claude-code-acp")
    })
}

/// The file a permission question would write, when it asks for one of Claude Code's write tools
/// ([`CLAUDE_PLAN_TOOLS`]) as the Claude adapter forms such a question: `Write <path>` or
/// `Edit <path>` of kind `edit` with a `rawInput.file_path`. An MCP tool's question never counts.
/// The path is kept even when it isn't absolute, so the chat declines such a write.
pub fn write_path(call: &Value) -> Option<PathBuf> {
    if call.pointer("/_meta/claudeCode/mcpServer").is_some() || call.get("kind")?.as_str()? != "edit" {
        return None;
    }
    let title = call.get("title")?.as_str()?;
    if !CLAUDE_PLAN_TOOLS.iter().any(|tool| title.strip_prefix(tool).is_some_and(|rest| rest.starts_with(' '))) {
        return None;
    }
    Some(PathBuf::from(call.pointer("/rawInput/file_path")?.as_str()?))
}

/// The most of a plan a question shows, in characters.
pub const MAX_PLAN: usize = 20_000;

/// The plan a question asks the person to approve: Claude Code puts the text of its plan file in
/// `rawInput.plan` of its "approve the plan" question (kind `switch_mode`). Blank is `None`; a
/// longer plan than [`MAX_PLAN`] is cut there.
pub fn plan_text(call: &Value) -> Option<String> {
    if call.get("kind").and_then(Value::as_str) != Some("switch_mode") {
        return None;
    }
    let plan = call.pointer("/rawInput/plan")?.as_str()?.trim();
    if plan.is_empty() {
        return None;
    }
    let mut text: String = plan.chars().take(MAX_PLAN).collect();
    if text.len() < plan.len() {
        text.push('…');
    }
    Some(text)
}

/// `path` is a plan file in the plan folder `plans`: an absolute path to a Markdown file right in
/// it, never a link. A plan being revised must really be in the folder; a new one must not exist
/// yet. The folder must exist.
pub fn is_plan_file(plans: &Path, path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let (Ok(plans), Some(folder), Some(name)) = (std::fs::canonicalize(plans), path.parent(), path.file_name()) else {
        return false;
    };
    let markdown = Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("md"));
    let in_folder = std::fs::canonicalize(folder).is_ok_and(|folder| folder == plans);
    let stays = match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            meta.is_file() && std::fs::canonicalize(path).is_ok_and(|real| real.parent() == Some(plans.as_path()))
        }
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    markdown && in_folder && stays
}

/// The Claude Code adapter's settings for a session (`_meta.claudeCode.options.settings`): every
/// call of its write tools asks the chat, and plans go in [`PLANS_FOLDER`].
fn claude_settings() -> Value {
    json!({"permissions": {"ask": CLAUDE_PLAN_TOOLS}, "plansDirectory": PLANS_FOLDER})
}

/// The Claude Code adapter's built-in tools the session has (`_meta.claudeCode.options.tools`):
/// only these, so a tool a later Claude Code adds stays off. `ExitPlanMode` is how the agent leaves
/// the plan mode its mode picker offers; it only asks.
pub const CLAUDE_TOOLS: &[&str] = &["ExitPlanMode"];

/// The agent offers ACP's `systemPrompt` field on its sessions.
fn takes_standard_note(init: &Value) -> bool {
    init.pointer("/agentCapabilities/sessionCapabilities/systemPrompt").is_some_and(|offer| !offer.is_null())
}

/// The `session/new` parameters. `init` is the agent's `initialize` reply: the standard
/// `systemPrompt` field only goes to an agent that offers it; the Claude adapter reads its own
/// `_meta.systemPrompt`. Claude Code's own shell, file and web tools are off, and only the MCP
/// servers given here are used (`strictMcpConfig`), not the person's own. `claude`: the agent was
/// recognised as Claude Code's adapter ([`is_claude_adapter`]), so its write tools are on, behind
/// the ask rule, for its plan.
pub fn session_new_params(cwd: &Path, bridge: Option<&McpBridge>, init: &Value, note: &str, claude: bool) -> Value {
    let servers: Vec<Value> = bridge.map(McpBridge::to_json).into_iter().collect();
    let (tools, off): (Vec<&str>, Vec<&str>) = if claude {
        (CLAUDE_TOOLS.iter().chain(CLAUDE_PLAN_TOOLS).copied().collect(), CLAUDE_DISALLOWED_TOOLS.to_vec())
    } else {
        (CLAUDE_TOOLS.to_vec(), CLAUDE_DISALLOWED_TOOLS.iter().chain(CLAUDE_PLAN_TOOLS).copied().collect())
    };
    let meta = json!({
        "systemPrompt": {"append": note},
        "claudeCode": {"options": {
            "allowDangerouslySkipPermissions": false,
            "disallowedTools": off,
            "tools": tools,
            "settings": claude_settings(),
            "strictMcpConfig": true,
        }},
    });
    let mut params = json!({
        "cwd": cwd.to_string_lossy(),
        "mcpServers": servers,
        "_meta": meta,
    });
    if takes_standard_note(init)
        && let Some(params) = params.as_object_mut()
    {
        params.insert("systemPrompt".into(), json!({"mode": "append", "content": [{"type": "text", "text": note}]}));
    }
    params
}

/// The `session/prompt` parameters.
pub fn prompt_params(session: &str, parts: &[crate::backend::PromptPart]) -> Value {
    json!({"sessionId": session, "prompt": crate::backend::content_blocks(parts)})
}

/// Whether a permission question is about a tool of the chat's own MCP server, whose calls
/// DiagCraft's gate checks. The test is strict: the whole title is the tool's name as the Claude
/// adapter forms it (`mcp__diagcraft-app__place_symbol`), one word with no room for a command line
/// or a path, and the kind is `other` (an MCP tool's) or not given. Anything else goes through the
/// person's policy.
pub fn is_bridge_tool(title: &str, kind: Option<&str>) -> bool {
    let tool = title.strip_prefix("mcp__").and_then(|t| t.strip_prefix(BRIDGE_NAME)).and_then(|t| t.strip_prefix("__"));
    let named = tool
        .is_some_and(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'));
    named && matches!(kind, None | Some("other"))
}

/// One value of a select option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigChoice {
    pub value: String,
    pub name: String,
    pub description: String,
    pub group: Option<String>,
}

/// An ACP select option (a model, a mode, a reasoning effort, ...): ids and categories are the
/// agent's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigOption {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub current_value: String,
    pub options: Vec<ConfigChoice>,
}

/// What a `configOptions` field held.
#[derive(Debug, PartialEq, Eq)]
pub enum ConfigParse {
    Absent,
    Invalid,
    Snapshot(Vec<ConfigOption>),
}

fn text_of(v: &Value, key: &str, max: usize) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(|s| s.chars().take(max).collect())
}

/// One choice of a select, when it has a usable value not seen before.
fn choice(c: &Value, group: Option<&String>, values: &mut HashSet<String>) -> Option<ConfigChoice> {
    let value = c.get("value").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 256)?;
    if !values.insert(value.to_owned()) {
        return None;
    }
    Some(ConfigChoice {
        value: value.into(),
        name: text_of(c, "name", 256).unwrap_or_else(|| value.to_owned()),
        description: text_of(c, "description", 1024).unwrap_or_default(),
        group: group.cloned(),
    })
}

/// The choices of a select, flat or grouped, at most 128.
fn choices(raw: &[Value]) -> Vec<ConfigChoice> {
    let mut out = Vec::new();
    let mut values = HashSet::new();
    for item in raw.iter().take(128) {
        if let Some(grouped) = item.get("options").and_then(Value::as_array) {
            let group = text_of(item, "name", 256).or_else(|| text_of(item, "group", 256));
            out.extend(grouped.iter().take(128).filter_map(|c| choice(c, group.as_ref(), &mut values)));
        } else {
            out.extend(choice(item, None, &mut values));
        }
    }
    out.truncate(128);
    out
}

/// One select option; `Err` when the option is malformed, `Ok(None)` when it isn't a select.
fn config_option(x: &Value) -> Result<Option<ConfigOption>, ()> {
    match x.get("type").and_then(Value::as_str) {
        Some("select") => {}
        Some(_) => return Ok(None),
        None => return Err(()),
    }
    let id = x.get("id").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 256).ok_or(())?;
    let current = x.get("currentValue").and_then(Value::as_str).filter(|s| s.len() <= 256).ok_or(())?;
    let raw = x.get("options").and_then(Value::as_array).ok_or(())?;
    let options = choices(raw);
    if options.is_empty() {
        return Err(());
    }
    Ok(Some(ConfigOption {
        id: id.into(),
        name: text_of(x, "name", 256).unwrap_or_else(|| id.to_owned()),
        description: text_of(x, "description", 1024).unwrap_or_default(),
        category: text_of(x, "category", 128).unwrap_or_default(),
        current_value: current.into(),
        options,
    }))
}

/// The select options of a session reply or update, as a bounded snapshot that replaces the last.
pub fn config_options(v: &Value) -> ConfigParse {
    let Some(raw) = v.get("configOptions") else { return ConfigParse::Absent };
    let Some(list) = raw.as_array() else { return ConfigParse::Invalid };
    let mut out = Vec::new();
    let mut ids = HashSet::new();
    for x in list.iter().take(64) {
        match config_option(x) {
            Ok(Some(option)) => {
                if ids.insert(option.id.clone()) {
                    out.push(option);
                }
            }
            Ok(None) => {}
            Err(()) => return ConfigParse::Invalid,
        }
    }
    ConfigParse::Snapshot(out)
}

/// `session/set_config_option` parameters.
pub fn set_config_option_params(session: &str, id: &str, value: &str) -> Value {
    json!({"sessionId": session, "configId": id, "value": value})
}

/// The agent's modes in a `session/new` reply: the current one and each `(id, name)`.
pub fn modes(session: &Value) -> Option<(String, Vec<(String, String)>)> {
    let m = session.get("modes")?;
    let current = m.get("currentModeId").and_then(Value::as_str).unwrap_or("").to_owned();
    let available: Vec<(String, String)> = m
        .get("availableModes")?
        .as_array()?
        .iter()
        .take(16)
        .filter_map(|x| {
            let id = x.get("id")?.as_str()?.to_owned();
            let name = x.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned();
            Some((id, name))
        })
        .collect();
    (!available.is_empty()).then_some((current, available))
}

/// One model an agent offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

/// The agent's models in a `session/new` reply (`models`: `currentModelId` and
/// `availableModels: [{modelId, name, description?}]`). `None` when it reports none.
pub fn models(session: &Value) -> Option<(String, Vec<ModelInfo>)> {
    let m = session.get("models")?;
    let current = m.get("currentModelId").and_then(Value::as_str).unwrap_or("").to_owned();
    let available: Vec<ModelInfo> = m
        .get("availableModels")?
        .as_array()?
        .iter()
        .take(200)
        .filter_map(|x| {
            let id = x.get("modelId").or_else(|| x.get("id"))?.as_str()?.to_owned();
            let name = x.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).unwrap_or(&id).to_owned();
            let description = x.get("description").and_then(Value::as_str).unwrap_or("").to_owned();
            Some(ModelInfo { id, name, description })
        })
        .collect();
    (!available.is_empty()).then_some((current, available))
}

/// Whether the agent takes pictures in a message (`agentCapabilities.promptCapabilities.image`).
pub fn takes_images(init: &Value) -> bool {
    init.pointer("/agentCapabilities/promptCapabilities/image").and_then(Value::as_bool).unwrap_or(false)
}

/// One way to sign in that the agent offers (`authMethods` in its `initialize` reply).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthMethod {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: AuthKind,
}

/// How the person signs in. DiagCraft never takes a key or a password itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthKind {
    /// The agent signs in by itself when asked (`authenticate`), e.g. by opening a browser.
    Agent,
    /// The person runs the agent's own login in a terminal: `command` (or the agent's own
    /// command) with `args`.
    Terminal { args: Vec<String>, command: Option<(String, Vec<String>)> },
    /// The agent reads a key from an environment variable the person sets themselves.
    EnvVar { vars: Vec<String> },
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().take(64).filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}

fn auth_kind(m: &Value) -> AuthKind {
    match m.get("type").and_then(Value::as_str) {
        Some("terminal") => {
            let meta = m.get("_meta").and_then(|x| x.get("terminal-auth"));
            let command = meta.and_then(|t| Some((t.get("command")?.as_str()?.to_owned(), strings(t.get("args")))));
            AuthKind::Terminal { args: strings(m.get("args")), command }
        }
        Some("env_var") => AuthKind::EnvVar {
            vars: m
                .get("vars")
                .and_then(Value::as_array)
                .map(|v| {
                    v.iter().take(16).filter_map(|x| x.get("name").and_then(Value::as_str).map(str::to_owned)).collect()
                })
                .unwrap_or_default(),
        },
        // A key the agent would take from the client: DiagCraft never handles keys, so this
        // becomes "set it in your environment".
        _ => match m.pointer("/_meta/api-key") {
            Some(key) => {
                let provider = key.get("provider").and_then(Value::as_str).unwrap_or("agent");
                AuthKind::EnvVar { vars: vec![format!("{}_API_KEY", provider.to_ascii_uppercase())] }
            }
            None => AuthKind::Agent,
        },
    }
}

/// The sign-in methods of an `initialize` reply, at most 32.
pub fn auth_methods(init: &Value) -> Vec<AuthMethod> {
    let Some(list) = init.get("authMethods").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .take(32)
        .filter_map(|m| {
            let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
            let id = s("id");
            (!id.is_empty()).then(|| AuthMethod {
                id,
                name: s("name"),
                description: s("description"),
                kind: auth_kind(m),
            })
        })
        .collect()
}

/// The command a terminal sign-in method asks the person to run, given the agent's own command.
pub fn login_command(method: &AuthMethod, agent: &[String]) -> Option<String> {
    let AuthKind::Terminal { args, command } = &method.kind else { return None };
    let mut words: Vec<String> = match command {
        Some((program, extra)) => std::iter::once(program.clone()).chain(extra.iter().cloned()).collect(),
        None => agent.to_vec(),
    };
    words.extend(args.iter().cloned());
    let quoted: Vec<String> =
        words.iter().map(|w| if w.contains(char::is_whitespace) { format!("\"{w}\"") } else { w.clone() }).collect();
    (!quoted.is_empty()).then(|| quoted.join(" "))
}

/// The agent's name and version from its `initialize` reply.
pub fn agent_info(init: &Value) -> String {
    let i = init.get("agentInfo");
    let s = |k: &str| i.and_then(|i| i.get(k)).and_then(Value::as_str);
    match (s("title").or(s("name")), s("version")) {
        (Some(n), Some(v)) => format!("{n} {v}"),
        (Some(n), None) => n.to_owned(),
        _ => String::new(),
    }
}

/// A tool call's state as the agent reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

impl ToolStatus {
    pub fn parse(s: &str) -> Option<ToolStatus> {
        Some(match s {
            "pending" => ToolStatus::Pending,
            "in_progress" => ToolStatus::InProgress,
            "completed" => ToolStatus::Completed,
            "failed" => ToolStatus::Failed,
            _ => return None,
        })
    }
}

/// One choice of a permission question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionOption {
    pub id: String,
    pub name: String,
    /// `allow_once`, `allow_always`, `reject_once` or `reject_always`.
    pub kind: String,
}

/// What a message from the agent means.
#[derive(Clone, Debug, PartialEq)]
pub enum Incoming {
    /// The reply to one of DiagCraft's requests.
    Reply { id: u64, result: Result<Value, (i64, String)> },
    /// Text the agent streams (`thought`: its reasoning, shown dimmed).
    Text { thought: bool, text: String },
    /// A new tool call, or news about one.
    Tool { id: String, title: Option<String>, kind: Option<String>, status: Option<ToolStatus>, output: Option<String> },
    /// The agent's plan: each entry with its status.
    Plan { session: String, entries: Vec<(String, String)> },
    /// The agent asks before running a tool call; answered with [`permission_reply`]. `writes`:
    /// the file one of Claude Code's write tools would write ([`write_path`]); `plan`: the plan
    /// it asks the person to approve ([`plan_text`]).
    Permission {
        rpc: Value,
        title: String,
        kind: Option<String>,
        options: Vec<PermissionOption>,
        writes: Option<PathBuf>,
        plan: Option<String>,
    },
    /// What the agent says about its login (an extension the current adapters send).
    AuthStatus(String),
    /// The agent switched to another of its modes.
    ModeChanged(String),
    /// The agent switched to another model.
    ModelChanged(String),
    /// A new snapshot of the session's select options.
    ConfigOptions { session: String, options: Vec<ConfigOption> },
    /// A request DiagCraft doesn't serve (file system, terminal, ...): "method not found".
    Unsupported { rpc: Value, method: String },
    /// Anything else (command lists, usage): nothing to show.
    Ignored,
}

/// The longest text kept from one tool call's output.
pub const MAX_OUTPUT: usize = 2000;

fn content_text(c: &Value) -> Option<String> {
    // A content block, or a tool call content item wrapping one (`{type: "content", content}`).
    let block = if c.get("type").and_then(Value::as_str) == Some("content") { c.get("content")? } else { c };
    match block.get("type").and_then(Value::as_str) {
        Some("text") => block.get("text").and_then(Value::as_str).map(str::to_owned),
        Some("image") => Some("[image]".into()),
        Some("resource_link") => block.get("uri").and_then(Value::as_str).map(|u| format!("[{u}]")),
        Some("diff") => block.get("path").and_then(Value::as_str).map(|p| format!("[diff {p}]")),
        Some("terminal") => Some("[terminal]".into()),
        _ => None,
    }
}

/// `text` cut to at most `max` bytes on a character boundary, with an ellipsis when cut.
pub fn clip(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut cut = max;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…", &text[..cut])
}

fn tool_output(u: &Value) -> Option<String> {
    let parts: Vec<String> = u.get("content")?.as_array()?.iter().take(16).filter_map(content_text).collect();
    (!parts.is_empty()).then(|| clip(&parts.join("\n"), MAX_OUTPUT))
}

fn permission(params: &Value, id: &Value) -> Incoming {
    let call = params.get("toolCall");
    let title = call.and_then(|c| c.get("title")).and_then(Value::as_str).unwrap_or("").to_owned();
    let kind = call.and_then(|c| c.get("kind")).and_then(Value::as_str).map(str::to_owned);
    let options = params
        .get("options")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(8)
                .filter_map(|o| {
                    Some(PermissionOption {
                        id: o.get("optionId")?.as_str()?.to_owned(),
                        name: o.get("name").and_then(Value::as_str).unwrap_or("").to_owned(),
                        kind: o.get("kind").and_then(Value::as_str).unwrap_or("").to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let writes = call.and_then(write_path);
    let plan = call.and_then(plan_text);
    Incoming::Permission { rpc: id.clone(), title, kind, options, writes, plan }
}

/// Reads one line from the agent; `None` when it isn't JSON-RPC.
pub fn parse(line: &str) -> Option<Incoming> {
    let msg: Value = serde_json::from_str(line.trim()).ok()?;
    let method = msg.get("method").and_then(Value::as_str);
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    match (method, msg.get("id")) {
        (None, Some(id)) => {
            let id = id.as_u64()?;
            let result = match msg.get("error") {
                Some(e) => Err((
                    e.get("code").and_then(Value::as_i64).unwrap_or(0),
                    e.get("message").and_then(Value::as_str).unwrap_or("error").to_owned(),
                )),
                None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
            };
            Some(Incoming::Reply { id, result })
        }
        (Some("session/request_permission"), Some(id)) => Some(permission(&params, id)),
        (Some(m), Some(id)) => Some(Incoming::Unsupported { rpc: id.clone(), method: m.to_owned() }),
        (Some("session/update"), None) => {
            Some(update(params.get("update")?, params.get("sessionId").and_then(Value::as_str).unwrap_or("")))
        }
        (Some("_auth/status_update"), None) => {
            params.pointer("/authStatus/label").and_then(Value::as_str).map(|l| Incoming::AuthStatus(l.to_owned()))
        }
        _ => Some(Incoming::Ignored),
    }
}

fn plan_entries(u: &Value) -> Vec<(String, String)> {
    u.get("entries")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(64)
                .map(|e| {
                    let g = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
                    (g("content"), g("status"))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn update(u: &Value, session: &str) -> Incoming {
    let s = |k: &str| u.get(k).and_then(Value::as_str).map(str::to_owned);
    match u.get("sessionUpdate").and_then(Value::as_str) {
        Some(kind @ ("agent_message_chunk" | "agent_thought_chunk")) => match u.get("content").and_then(content_text) {
            Some(text) => Incoming::Text { thought: kind == "agent_thought_chunk", text },
            None => Incoming::Ignored,
        },
        Some("tool_call" | "tool_call_update") => match s("toolCallId") {
            Some(id) => Incoming::Tool {
                id,
                title: s("title"),
                kind: s("kind"),
                status: u.get("status").and_then(Value::as_str).and_then(ToolStatus::parse),
                output: tool_output(u),
            },
            None => Incoming::Ignored,
        },
        Some("current_mode_update") => {
            s("currentModeId").or_else(|| s("modeId")).map_or(Incoming::Ignored, Incoming::ModeChanged)
        }
        Some("current_model_update") => {
            s("currentModelId").or_else(|| s("modelId")).map_or(Incoming::Ignored, Incoming::ModelChanged)
        }
        Some("config_option_update") => match config_options(u) {
            ConfigParse::Snapshot(options) if !session.is_empty() => {
                Incoming::ConfigOptions { session: session.into(), options }
            }
            _ => Incoming::Ignored,
        },
        Some("plan") if !session.is_empty() => Incoming::Plan { session: session.into(), entries: plan_entries(u) },
        _ => Incoming::Ignored,
    }
}

/// The answer to a permission question: the option picked, or `None` for "cancelled".
pub fn permission_reply(rpc: Value, option: Option<&str>) -> Value {
    let outcome = match option {
        Some(o) => json!({"outcome": "selected", "optionId": o}),
        None => json!({"outcome": "cancelled"}),
    };
    reply(rpc, json!({"outcome": outcome}))
}

/// Splits a command line into the program and its arguments: whitespace separates, double or
/// single quotes group, a backslash before a quote keeps it. No shell runs it.
pub fn split_command(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (_, '\\') if matches!(chars.peek(), Some('"' | '\'')) => {
                cur.extend(chars.next());
                started = true;
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (Some(q), _) if c == q => quote = None,
            (None, c) if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            _ => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_split_like_a_shell_without_one() {
        assert_eq!(
            split_command(r#"node "C:\Program Files\a.js" --x 'y z'"#),
            ["node", r"C:\Program Files\a.js", "--x", "y z"]
        );
        assert_eq!(split_command(r#"a \"b\" """#), ["a", "\"b\"", ""]);
        assert!(split_command("   ").is_empty());
    }

    #[test]
    fn the_session_gets_the_bridge_with_no_token_and_claudes_own_tools_off() {
        let bridge = McpBridge { cli: PathBuf::from("/opt/dc/diagcraft-cli"), link_dir: PathBuf::from("/s/link") };
        let p = session_new_params(Path::new("/w"), Some(&bridge), &json!({}), SYSTEM_NOTE, false);
        let server = &p["mcpServers"][0];
        assert_eq!(server["name"], BRIDGE_NAME);
        assert_eq!(server["command"], "/opt/dc/diagcraft-cli");
        assert_eq!(server["args"], json!(["mcp", "--settings-dir", "/s/link", "--when-closed", "error"]));
        assert_eq!(server["env"], json!([]));
        assert!(!p.to_string().to_lowercase().contains("token"));
        let options = &p["_meta"]["claudeCode"]["options"];
        assert_eq!(options["strictMcpConfig"], true);
        assert_eq!(options["tools"], json!(["ExitPlanMode"]));
        for tool in ["Bash", "Read", "Write", "WebFetch"] {
            assert!(options["disallowedTools"].as_array().unwrap().iter().any(|t| t == tool), "{tool}");
        }
        assert!(p.get("systemPrompt").is_none(), "only to an agent that offers the field");
        let offers = json!({"agentCapabilities": {"sessionCapabilities": {"systemPrompt": {}}}});
        let p = session_new_params(Path::new("/w"), None, &offers, "note", false);
        assert_eq!(p["systemPrompt"]["content"][0]["text"], "note");
        assert_eq!(p["mcpServers"], json!([]));
    }

    #[test]
    fn claudes_adapter_gets_its_write_tools_behind_the_ask_rule() {
        let p = session_new_params(Path::new("/w"), None, &json!({}), "note", true);
        let options = &p["_meta"]["claudeCode"]["options"];
        assert_eq!(options["tools"], json!(["ExitPlanMode", "Write", "Edit"]));
        let off = options["disallowedTools"].as_array().unwrap();
        assert!(!off.iter().any(|t| t == "Write" || t == "Edit"));
        assert!(off.iter().any(|t| t == "Bash") && off.iter().any(|t| t == "Read"));
        assert_eq!(options["settings"]["permissions"]["ask"], json!(["Write", "Edit"]));
        assert_eq!(options["settings"]["plansDirectory"], PLANS_FOLDER);
        let argv = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(is_claude_adapter(&argv(&["npx", "-y", "@zed-industries/claude-code-acp@latest"])));
        assert!(is_claude_adapter(&argv(&[r"C:\tools\claude-agent-acp.cmd"])));
        assert!(!is_claude_adapter(&argv(&["codex-acp"])));
    }

    #[test]
    fn write_questions_and_plans_are_read_from_the_call() {
        let write = json!({"title": "Write /w/plans/a.md", "kind": "edit", "rawInput": {"file_path": "/w/plans/a.md"}});
        assert_eq!(write_path(&write), Some(PathBuf::from("/w/plans/a.md")));
        let mcp = json!({"title": "Write x", "kind": "edit", "rawInput": {"file_path": "/x"},
            "_meta": {"claudeCode": {"mcpServer": "s"}}});
        assert_eq!(write_path(&mcp), None);
        assert_eq!(write_path(&json!({"title": "Writer x", "kind": "edit", "rawInput": {"file_path": "/x"}})), None);
        let approve = json!({"title": "Ready to code?", "kind": "switch_mode", "rawInput": {"plan": "  1. Draw  "}});
        assert_eq!(plan_text(&approve).as_deref(), Some("1. Draw"));
        assert_eq!(plan_text(&json!({"kind": "switch_mode", "rawInput": {"plan": " "}})), None);
        assert_eq!(plan_text(&write), None);
    }

    #[test]
    fn only_markdown_files_right_in_the_plan_folder_are_plans() {
        let root = std::env::temp_dir().join(format!("diagcraft-plans-{}", std::process::id()));
        let plans = root.join(PLANS_FOLDER);
        std::fs::create_dir_all(plans.join("sub")).unwrap();
        assert!(is_plan_file(&plans, &plans.join("new.md")));
        assert!(!is_plan_file(&plans, &plans.join("new.txt")));
        assert!(!is_plan_file(&plans, &plans.join("sub").join("a.md")));
        assert!(!is_plan_file(&plans, &root.join("a.md")));
        assert!(!is_plan_file(&plans, &plans.join("..").join("a.md")));
        assert!(!is_plan_file(&plans, Path::new("plans/a.md")));
        std::fs::write(plans.join("old.md"), "x").unwrap();
        assert!(is_plan_file(&plans, &plans.join("old.md")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_note_names_the_bridge_and_its_tools() {
        assert!(SYSTEM_NOTE.contains(BRIDGE_NAME));
        for tool in ["describe_page", "search_symbols", "place_symbol", "connect"] {
            assert!(SYSTEM_NOTE.contains(tool), "{tool}");
        }
    }

    #[test]
    fn only_the_bridges_exact_tool_names_are_its_tools() {
        assert!(is_bridge_tool("mcp__diagcraft-app__place_symbol", Some("other")));
        assert!(is_bridge_tool("mcp__diagcraft-app__list_pages", None));
        assert!(!is_bridge_tool("mcp__diagcraft-app__place_symbol", Some("execute")));
        assert!(!is_bridge_tool("mcp__diagcraft-app__", None));
        assert!(!is_bridge_tool("mcp__diagcraft-app__rm -rf /", None));
        assert!(!is_bridge_tool("mcp__diagcraft__place_symbol", None));
        assert!(!is_bridge_tool("Run mcp__diagcraft-app__x", None));
    }

    #[test]
    fn auth_methods_of_the_adapters_are_read() {
        let init = json!({"authMethods": [
            {"id": "claude-login", "name": "Claude Subscription", "type": "terminal", "args": ["--cli", "auth", "login"]},
            {"id": "chat-gpt", "name": "ChatGPT"},
            {"id": "key", "name": "Key", "type": "env_var", "vars": [{"name": "OPENAI_API_KEY"}]},
            {"id": "gemini", "name": "Gemini key", "_meta": {"api-key": {"provider": "gemini"}}},
            {"name": "no id"},
        ]});
        let m = auth_methods(&init);
        assert_eq!(m.len(), 4);
        assert_eq!(m[1].kind, AuthKind::Agent);
        assert_eq!(m[2].kind, AuthKind::EnvVar { vars: vec!["OPENAI_API_KEY".into()] });
        assert_eq!(m[3].kind, AuthKind::EnvVar { vars: vec!["GEMINI_API_KEY".into()] });
        let agent = vec![r"C:\npm\claude-agent-acp.cmd".to_owned()];
        assert_eq!(login_command(&m[0], &agent).as_deref(), Some(r"C:\npm\claude-agent-acp.cmd --cli auth login"));
        assert_eq!(login_command(&m[1], &agent), None);
        let own = json!({"authMethods": [{"id": "t", "type": "terminal", "args": ["login"],
            "_meta": {"terminal-auth": {"command": "my agent", "args": ["--x"]}}}]});
        assert_eq!(login_command(&auth_methods(&own)[0], &agent).as_deref(), Some("\"my agent\" --x login"));
    }

    #[test]
    fn updates_permissions_and_replies_are_told_apart() {
        let text = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"hm"}}}}"#;
        assert_eq!(parse(text), Some(Incoming::Text { thought: true, text: "hm".into() }));
        let tool = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"completed","content":[{"type":"content","content":{"type":"text","text":"ok"}}]}}}"#;
        assert_eq!(
            parse(tool),
            Some(Incoming::Tool {
                id: "t1".into(),
                title: None,
                kind: None,
                status: Some(ToolStatus::Completed),
                output: Some("ok".into())
            })
        );
        let ask = r#"{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"toolCall":{"title":"Run","kind":"execute"},"options":[{"optionId":"a","name":"Allow","kind":"allow_once"}]}}"#;
        let Some(Incoming::Permission { rpc, title, kind, options, writes: None, plan: None }) = parse(ask) else {
            panic!("not a question")
        };
        assert_eq!((rpc, title.as_str(), kind.as_deref(), options.len()), (json!(7), "Run", Some("execute"), 1));
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":3,"error":{"code":-32000,"message":"Authentication required"}}"#),
            Some(Incoming::Reply { id: 3, result: Err((AUTH_REQUIRED, "Authentication required".into())) })
        );
        assert!(matches!(
            parse(r#"{"jsonrpc":"2.0","id":4,"method":"fs/read_text_file","params":{}}"#),
            Some(Incoming::Unsupported { .. })
        ));
        assert_eq!(
            parse(
                r#"{"jsonrpc":"2.0","method":"_auth/status_update","params":{"authStatus":{"label":"Not logged in"}}}"#
            ),
            Some(Incoming::AuthStatus("Not logged in".into()))
        );
        assert_eq!(parse("not json"), None);
        assert_eq!(
            permission_reply(json!(7), None)["result"]["outcome"]["outcome"],
            "cancelled",
            "a cancelled question is answered as such"
        );
    }

    #[test]
    fn long_tool_output_is_cut_on_a_character_boundary() {
        let long = "é".repeat(MAX_OUTPUT);
        let cut = clip(&long, MAX_OUTPUT);
        assert!(cut.ends_with('…') && cut.len() <= MAX_OUTPUT + '…'.len_utf8());
    }

    #[test]
    fn the_models_and_modes_of_a_session_reply_are_read() {
        let v = json!({
            "modes": {"currentModeId": "default", "availableModes": [{"id": "default", "name": "Default"}, {"id": "plan"}]},
            "models": {"currentModelId": "m2", "availableModels": [{"modelId": "m1", "name": "One"}, {"modelId": "m2"}]},
        });
        let (mode, modes) = modes(&v).unwrap();
        assert_eq!((mode.as_str(), modes[1].1.as_str()), ("default", "plan"));
        let (model, list) = models(&v).unwrap();
        assert_eq!((model.as_str(), list[0].name.as_str(), list[1].name.as_str()), ("m2", "One", "m2"));
        assert_eq!(super::modes(&json!({})), None);
    }

    #[test]
    fn config_options_parse_flat_and_grouped_selects_and_ignore_unsupported() {
        let v = json!({"configOptions": [
            {"id": "model", "type": "select", "currentValue": "a", "category": "model",
             "options": [{"value": "a", "name": "A"}, {"value": "a"}, {"name": "G", "options": [{"value": "b"}]}]},
            {"id": "flag", "type": "boolean", "currentValue": true},
        ]});
        let ConfigParse::Snapshot(options) = config_options(&v) else { panic!("no snapshot") };
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].options.len(), 2);
        assert_eq!(options[0].options[1].group.as_deref(), Some("G"));
        assert_eq!(config_options(&json!({})), ConfigParse::Absent);
        assert_eq!(config_options(&json!({"configOptions": [{"id": "x"}]})), ConfigParse::Invalid);
    }
}
