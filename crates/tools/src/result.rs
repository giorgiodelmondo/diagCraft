//! What a tool call returns: a [`ToolResult`] (JSON data, an optional PNG, whether the drawing
//! changed) or a [`ToolError`] (a code and a message the model can act on), and their content
//! blocks for MCP and the Messages API.

use serde_json::{Map, Value, json};
use std::fmt;

/// Why a tool call failed (lDiagrams' error codes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    /// The arguments do not match the schema or make no sense (bad colour, bad pin...).
    InvalidInput,
    /// A page or shape named in the arguments does not exist.
    NotFound,
    /// The operation itself failed (a file could not be written...).
    Failed,
    /// The tool is turned off in this session.
    Disabled,
    /// No tool of that name.
    UnknownTool,
    /// A file path outside the read / write roots.
    Forbidden,
    /// Mutating calls are refused for now (the in-app assistant is busy).
    Busy,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::InvalidInput => "invalid_input",
            ErrorCode::NotFound => "not_found",
            ErrorCode::Failed => "failed",
            ErrorCode::Disabled => "disabled",
            ErrorCode::UnknownTool => "unknown_tool",
            ErrorCode::Forbidden => "forbidden",
            ErrorCode::Busy => "busy",
        }
    }
}

/// A failed tool call. The document is as it was before the call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolError {
    pub code: ErrorCode,
    pub message: String,
}

impl ToolError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        ToolError { code, message: message.into() }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        ToolError::new(ErrorCode::InvalidInput, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        ToolError::new(ErrorCode::NotFound, message)
    }

    pub fn failed(message: impl Into<String>) -> Self {
        ToolError::new(ErrorCode::Failed, message)
    }

    /// `{"ok": false, "error": {"code", "message"}}`.
    pub fn to_json(&self) -> Value {
        json!({ "ok": false, "error": { "code": self.code.as_str(), "message": self.message } })
    }

    /// [`ToolError::to_json`] as compact text: what the model reads.
    pub fn text(&self) -> String {
        self.to_json().to_string()
    }

    /// The MCP `CallToolResult`: one text block, `isError: true`.
    pub fn mcp_result(&self) -> Value {
        json!({ "content": [{ "type": "text", "text": self.text() }], "isError": true })
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for ToolError {}

/// A PNG image a tool returns (screenshot_page).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// One content block of a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Text(String),
    /// Encoded image bytes of `mime_type` (`image/png`).
    Image {
        data: Vec<u8>,
        mime_type: &'static str,
    },
}

impl Block {
    /// The MCP content block (`{"type": "text", "text"}`, `{"type": "image", "data", "mimeType"}`).
    pub fn to_mcp(&self) -> Value {
        match self {
            Block::Text(text) => json!({ "type": "text", "text": text }),
            Block::Image { data, mime_type } => json!({ "type": "image", "data": base64(data), "mimeType": mime_type }),
        }
    }

    /// The Messages API content block of a `tool_result` (`{"type": "text", "text"}`,
    /// `{"type": "image", "source": {"type": "base64", "media_type", "data"}}`).
    pub fn to_anthropic(&self) -> Value {
        match self {
            Block::Text(text) => json!({ "type": "text", "text": text }),
            Block::Image { data, mime_type } => json!({
                "type": "image",
                "source": { "type": "base64", "media_type": mime_type, "data": base64(data) },
            }),
        }
    }
}

/// A successful tool call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolResult {
    /// The structured payload (an object for every tool).
    pub data: Value,
    /// screenshot_page: the rendered page.
    pub image: Option<Image>,
    /// Whether the call changed the drawing (one undo step, or one step of the open turn).
    pub changed: bool,
}

impl ToolResult {
    /// `{"ok": true, ...data}` (a non-object payload goes under `result`).
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("ok".into(), Value::Bool(true));
        match &self.data {
            Value::Object(d) => o.extend(d.iter().map(|(k, v)| (k.clone(), v.clone()))),
            Value::Null => {}
            other => {
                o.insert("result".into(), other.clone());
            }
        }
        Value::Object(o)
    }

    /// [`ToolResult::to_json`] as compact text: what the model reads.
    pub fn text(&self) -> String {
        self.to_json().to_string()
    }

    /// The content blocks: the JSON text, then the image if any.
    pub fn content(&self) -> Vec<Block> {
        let mut out = vec![Block::Text(self.text())];
        if let Some(image) = &self.image {
            out.push(Block::Image { data: image.png.clone(), mime_type: "image/png" });
        }
        out
    }

    /// The MCP `CallToolResult`: the blocks, `isError: false` and the data as
    /// `structuredContent` when it is an object.
    pub fn mcp_result(&self) -> Value {
        let content: Vec<Value> = self.content().iter().map(Block::to_mcp).collect();
        let mut r = json!({ "content": content, "isError": false });
        if self.data.is_object() {
            r["structuredContent"] = self.data.clone();
        }
        r
    }
}

/// The MCP `CallToolResult` of a call's outcome.
pub fn mcp_result(outcome: &Result<ToolResult, ToolError>) -> Value {
    match outcome {
        Ok(r) => r.mcp_result(),
        Err(e) => e.mcp_result(),
    }
}

/// Standard base64 with padding (RFC 4648), as MCP and the Messages API carry images.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = |i: usize| chunk.get(i).copied().map_or(0, u32::from);
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        for (i, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(T[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}
