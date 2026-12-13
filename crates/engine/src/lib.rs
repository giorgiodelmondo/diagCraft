//! DiagCraft editing engine.
//!
//! - [`edit`]: the Edit and Arrange operations as plain functions on a page;
//! - [`pages`]: page commands;
//! - [`Session`]: the document being edited, with snapshot undo/redo;
//! - [`CommandRegistry`]: every command once, searchable by the command palette.
//!
//! No UI: the canvas, scripts, the MCP server and the assistant all drive the same functions.

pub mod commands;
pub mod edit;
pub mod pages;
mod session;

pub use commands::{CommandRegistry, CommandSpec, Match};
pub use session::{ExtraBounds, Session};
