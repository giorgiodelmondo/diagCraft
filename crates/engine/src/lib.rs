//! DiagCraft editing engine.
//!
//! - [`edit`]: the Edit and Arrange operations as plain functions on a page;
//! - [`controls`]: control handles (the Controls section of VSDX shapes) and moving them;
//! - [`pages`]: page commands;
//! - [`Session`]: the document being edited, with snapshot undo/redo and live previews;
//! - [`Editor`]: the page shown, the selection and the Pointer tool's gestures;
//!   vertex editing of drawn shapes is in [`VertexHandle`] and the `vertex_*` methods;
//! - [`wave::WaveEdit`]: the in-place waveform editor's selection, gestures and operations;
//! - [`CommandRegistry`]: every command once, searchable by the command palette.
//!
//! No UI: the canvas, scripts, the MCP server and the assistant all drive the same functions.

pub mod autoconnect;
pub mod boolean;
pub mod commands;
mod connect;
pub mod containers;
pub mod controls;
pub mod datalink;
pub mod edit;
mod editor;
pub mod find;
mod formulas;
pub mod glue;
pub mod guides;
mod layers;
pub mod layout;
pub mod ops;
pub mod pages;
mod protection;
mod router;
mod segments;
mod session;
mod textblock;
pub mod themes;
pub mod transform;
mod vertex;
pub mod wave;

pub use commands::{CommandRegistry, CommandSpec, Match};
pub use editor::{Editor, Mods, PointerAt};
pub use segments::SegmentHandle;
pub use session::{ExtraBounds, Session};
pub use vertex::VertexHandle;
