//! `diagcraft-fake-acp-agent`: a scripted ACP agent for the agent chat's tests and for trying the
//! Assistant panel by hand (`DIAGCRAFT_AGENT_CHAT_COMMAND=<this program>`; build it with
//! `cargo build -p diagcraft-agent-chat --features fake-agent`). It never makes a model
//! request and needs no account.
//!
//! What it does with a message:
//! - streams a thought and a reply that repeats the message's first line (and counts pictures);
//! - `slow`: waits for `session/cancel` (at most 30 s), then ends the message as cancelled;
//! - `ask`: asks a permission question and says which option was picked;
//! - each line `tool:<name> <json arguments>`: calls that tool on the session's first MCP server
//!   (started the first time) and reports it as a tool call;
//! - `exit`: ends at once without answering.
//!
//! Options: `--needs-auth` (sessions answer "Authentication required" until `authenticate`),
//! `--no-images`; `--mcp-echo` makes it an MCP server instead, which answers every tool call with
//! `echo <name> <arguments>`.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

fn send(message: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

fn reply(id: &Value, result: Value) {
    send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
}

fn reply_error(id: &Value, code: i64, message: &str) {
    send(&json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
}

fn update(session: &str, update: Value) {
    send(&json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": session, "update": update}}));
}

fn chunk(session: &str, kind: &str, text: &str) {
    update(session, json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}}));
}

/// An MCP server the agent started (the session's first `mcpServers` entry).
struct Mcp {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Mcp {
    fn start(server: &Value) -> Result<Mcp, String> {
        let command = server.get("command").and_then(Value::as_str).ok_or("the MCP server has no command")?;
        let args: Vec<String> = server
            .get("args")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let mut cmd = Command::new(command);
        cmd.args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        for var in server.get("env").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(name), Some(value)) =
                (var.get("name").and_then(Value::as_str), var.get("value").and_then(Value::as_str))
            {
                cmd.env(name, value);
            }
        }
        let mut child = cmd.spawn().map_err(|e| format!("{command}: {e}"))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err("no pipes to the MCP server".into());
        };
        let mut mcp = Mcp { child, stdin, stdout: BufReader::new(stdout), next_id: 0 };
        let init = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "fake-acp-agent", "version": "1"}});
        mcp.call("initialize", init)?;
        mcp.write(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(mcp)
    }

    fn write(&mut self, message: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{message}").and_then(|()| self.stdin.flush()).map_err(|e| e.to_string())
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        loop {
            let mut line = String::new();
            if self.stdout.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                return Err("the MCP server ended".into());
            }
            let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
            if msg.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = msg.get("error") {
                return Err(error.get("message").and_then(Value::as_str).unwrap_or("error").to_owned());
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Agent {
    lines: std::io::Lines<std::io::StdinLock<'static>>,
    needs_auth: bool,
    images: bool,
    sessions: u32,
    servers: Vec<Value>,
    mcp: Option<Mcp>,
    asked: u64,
}

impl Agent {
    fn next(&mut self) -> Option<Value> {
        loop {
            let line = self.lines.next()?.ok()?;
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                return Some(v);
            }
        }
    }

    fn initialize(&self, id: &Value) {
        reply(
            id,
            json!({
                "protocolVersion": 1,
                "agentInfo": {"name": "fake-acp-agent", "title": "Fake Agent", "version": env!("CARGO_PKG_VERSION")},
                "agentCapabilities": {"promptCapabilities": {"image": self.images}},
                "authMethods": [
                    {"id": "fake-terminal", "name": "Fake terminal login", "type": "terminal", "args": ["--login"]},
                    {"id": "fake-agent", "name": "Fake browser login"},
                ],
            }),
        );
    }

    fn session_new(&mut self, id: &Value, params: &Value) {
        if self.needs_auth {
            reply_error(id, -32000, "Authentication required");
            return;
        }
        self.sessions += 1;
        self.servers = params.get("mcpServers").and_then(Value::as_array).cloned().unwrap_or_default();
        self.mcp = None;
        reply(
            id,
            json!({
                "sessionId": format!("fake-{}", self.sessions),
                "modes": {"currentModeId": "default", "availableModes": [{"id": "default", "name": "Default"}, {"id": "plan", "name": "Plan"}]},
                "models": {"currentModelId": "fake-small", "availableModels": [{"modelId": "fake-small", "name": "Fake Small"}, {"modelId": "fake-large", "name": "Fake Large"}]},
            }),
        );
    }

    fn wait_for_cancel(&mut self) -> bool {
        let until = Instant::now() + Duration::from_secs(30);
        while Instant::now() < until {
            let Some(msg) = self.next() else { return false };
            if msg.get("method").and_then(Value::as_str) == Some("session/cancel") {
                return true;
            }
        }
        false
    }

    fn ask(&mut self, session: &str) -> String {
        self.asked += 1;
        let id = 9000 + self.asked;
        send(&json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": {
            "sessionId": session,
            "toolCall": {"toolCallId": format!("ask-{id}"), "title": "Run the fake check", "kind": "execute"},
            "options": [
                {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
                {"optionId": "no", "name": "Reject", "kind": "reject_once"},
            ],
        }}));
        while let Some(msg) = self.next() {
            if msg.get("id").and_then(Value::as_u64) == Some(id) && msg.get("method").is_none() {
                return msg
                    .pointer("/result/outcome/optionId")
                    .and_then(Value::as_str)
                    .unwrap_or("cancelled")
                    .to_owned();
            }
        }
        "no answer".into()
    }

    fn tool(&mut self, session: &str, line: &str) {
        let spec = line.trim().trim_start_matches("tool:");
        let (name, args) = spec.split_once(' ').unwrap_or((spec, "{}"));
        let call = format!("call-{name}-{}", self.asked);
        self.asked += 1;
        update(
            session,
            json!({"sessionUpdate": "tool_call", "toolCallId": call, "title": format!("mcp__diagcraft-app__{name}"), "kind": "other", "status": "pending"}),
        );
        let result = serde_json::from_str::<Value>(args.trim()).map_err(|e| e.to_string()).and_then(|arguments| {
            if self.mcp.is_none() {
                let server = self.servers.first().cloned().ok_or("no MCP server in this session")?;
                self.mcp = Some(Mcp::start(&server)?);
            }
            let mcp = self.mcp.as_mut().ok_or("no MCP server")?;
            mcp.call("tools/call", json!({"name": name, "arguments": arguments}))
        });
        let (status, text) = match result {
            Ok(v) => {
                let failed = v.get("isError").and_then(Value::as_bool).unwrap_or(false);
                let text = v.pointer("/content/0/text").and_then(Value::as_str).unwrap_or("").to_owned();
                (if failed { "failed" } else { "completed" }, text)
            }
            Err(e) => ("failed", e),
        };
        update(
            session,
            json!({"sessionUpdate": "tool_call_update", "toolCallId": call, "status": status,
            "content": [{"type": "content", "content": {"type": "text", "text": text}}]}),
        );
        chunk(session, "agent_message_chunk", &format!("Tool {name} {status}.\n"));
    }

    fn prompt(&mut self, id: &Value, params: &Value) {
        let session = params.get("sessionId").and_then(Value::as_str).unwrap_or("").to_owned();
        let blocks = params.get("prompt").and_then(Value::as_array).cloned().unwrap_or_default();
        let text = blocks.first().and_then(|b| b.get("text")).and_then(Value::as_str).unwrap_or("").to_owned();
        let pictures = blocks.iter().filter(|b| b.get("type").and_then(Value::as_str) == Some("image")).count();
        if text.contains("exit") {
            std::process::exit(3);
        }
        chunk(&session, "agent_thought_chunk", "Reading the message.");
        if text.contains("slow") {
            let reason = if self.wait_for_cancel() { "cancelled" } else { "end_turn" };
            reply(id, json!({"stopReason": reason}));
            return;
        }
        if text.contains("ask") {
            let picked = self.ask(&session);
            chunk(&session, "agent_message_chunk", &format!("You picked {picked}.\n"));
        }
        for line in text.lines().filter(|l| l.trim_start().starts_with("tool:")) {
            self.tool(&session, line);
        }
        let first = text.lines().next().unwrap_or("");
        chunk(&session, "agent_message_chunk", "**Fake agent** here. ");
        chunk(&session, "agent_message_chunk", &format!("You said: {first} ({pictures} picture(s))"));
        reply(id, json!({"stopReason": "end_turn"}));
    }

    fn run(&mut self) {
        while let Some(msg) = self.next() {
            let method = msg.get("method").and_then(Value::as_str).unwrap_or("").to_owned();
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let Some(id) = msg.get("id").cloned() else { continue };
            match method.as_str() {
                "initialize" => self.initialize(&id),
                "session/new" => self.session_new(&id, &params),
                "authenticate" => {
                    self.needs_auth = false;
                    reply(&id, json!({}));
                }
                "session/set_mode" | "session/set_model" => reply(&id, json!({})),
                "session/prompt" => self.prompt(&id, &params),
                "" => {}
                other => reply_error(&id, -32601, &format!("the fake agent does not serve {other}")),
            }
        }
    }
}

/// `--mcp-echo`: an MCP server that answers every tool call with its name and arguments.
fn mcp_echo() {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        match msg.get("method").and_then(Value::as_str) {
            Some("initialize") => reply(
                &id,
                json!({"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "echo", "version": "1"}}),
            ),
            Some("tools/call") => {
                let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
                let args = msg.pointer("/params/arguments").cloned().unwrap_or(Value::Null);
                reply(
                    &id,
                    json!({"content": [{"type": "text", "text": format!("echo {name} {args}")}], "isError": false}),
                );
            }
            _ => reply(&id, json!({})),
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        let _ = writeln!(std::io::stdout(), "fake-acp-agent {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.first().is_some_and(|a| a == "mcp") || args.iter().any(|a| a == "--mcp-echo") {
        mcp_echo();
        return;
    }
    let mut agent = Agent {
        lines: std::io::stdin().lock().lines(),
        needs_auth: args.iter().any(|a| a == "--needs-auth"),
        images: !args.iter().any(|a| a == "--no-images"),
        sessions: 0,
        servers: Vec::new(),
        mcp: None,
        asked: 0,
    };
    agent.run();
}
