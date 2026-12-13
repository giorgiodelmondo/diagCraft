//! DiagCraft's AI tool layer: one set of tool definitions (name, description, JSON schema,
//! handler) for the MCP server, the in-app assistant and the running app.
//!
//! Ported from lDiagrams `src/ai/Tools`, `Schema` and `Render`, without the RF wording and
//! without `run_lua` (scripting is DiagCraft's own crate). The operations come from
//! [`diagcraft_ops`]; tools run against the engine's headless [`Editor`](diagcraft_engine::Editor):
//!
//! - [`ToolSet::list`] gives the definitions sorted by name, as Messages API tools
//!   ([`ToolSet::anthropic_tools`]) or MCP tools ([`ToolSet::mcp_tools`]);
//! - [`ToolSet::call`] validates the arguments against the tool's schema and runs it: a call that
//!   changes the drawing is one undo step, a failed call leaves the drawing unchanged;
//! - a [`Turn`] groups several calls (an assistant turn) into one undo step
//!   ([`ToolSet::call_in_turn`]);
//! - [`ToolResult`] / [`ToolError`] carry the JSON the model reads (`{"ok": true, ...}` /
//!   `{"ok": false, "error": {code, message}}`), an optional PNG (screenshot_page) and the content
//!   blocks for MCP and the Messages API;
//! - file paths (export) go through [`FileAccess`]: denied, inside read / write roots
//!   (`craft::mcp::roots`, the MCP server), or unrestricted (the assistant).
//!
//! Units: millimetres, origin top-left, y down; page indices are 1-based in the JSON.

mod args;
mod connect;
mod defs;
mod edit;
mod read;
mod render;
mod result;
pub mod schema;
mod session;
mod toolset;
mod turn;

pub use craft::mcp::roots::{Access, AccessError, Roots};
pub use render::{DEFAULT_MAX_PIXELS, render_page};
pub use result::{Block, ErrorCode, Image, ToolError, ToolResult, base64, mcp_result};
pub use toolset::{Effect, FileAccess, ToolOptions, ToolSet, ToolSpec};
pub use turn::{Turn, TurnChanges};
