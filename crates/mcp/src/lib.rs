//! DiagCraft MCP server: the AI tools ([`diagcraft_tools`]) served over JSON-RPC 2.0 on stdio by
//! craft's MCP server machinery (`craft::mcp_server`: framing, lifecycle, tool listing, the check
//! of a call's arguments), on a headless [`Editor`] over a new drawing or one opened from a path.
//!
//! Ported from lDiagrams `src/ai/Mcp` and `Transport` (the stdio transport). File access is
//! confined to the read / write roots, which are mandatory ([`Options::parse`] refuses to start
//! without both): export writes only inside a write root, `--open` reads only inside a read root.
//! The attach mode (driving the running app) comes later through the suite's control channel.

mod options;
mod server;

pub use options::{OPEN_FLAG, Options, READ_ROOT_FLAG, USAGE, WRITE_ROOT_FLAG};
pub use server::{DiagTools, INFO, instructions, open_drawing, serve, serve_stdio};
