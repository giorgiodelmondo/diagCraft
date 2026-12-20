//! DiagCraft VSDX interchange (the port of lDiagrams `src/io/vsdx`).
//!
//! - [`read`]: `.vsdx`/`.vsdm` drawings, `.vssx`/`.vssm` stencils and `.vstx`/`.vstm` templates
//!   into a [`Document`] (pages, masters with inheritance, style sheets, themes, geometry, groups,
//!   connects, pictures), keeping what the model does not represent as pass-through.
//! - [`write`]: a [`Document`] as a `.vsdx` drawing (parts kept from an imported file written
//!   back) and a document's masters as a `.vssx` stencil.
//!
//! Conversion: inches -> mm, y up -> y down, radians counter-clockwise -> degrees clockwise on
//! screen.

use diagcraft_model::Document;

pub mod read;
pub mod write;

// Low-level modules shared by the reader and the writer (crate-private).
mod opc;
mod sheet;
mod units;

pub use read::StencilMaster;

/// User-row names written by [`write`] so that [`read`] restores DiagCraft glue and page data
/// exactly.
pub mod tags {
    /// On a connector: the perimeter parameter t of its glued begin.
    pub const PERIMETER_BEGIN: &str = "ldPerimBeginT";
    /// On a connector: the perimeter parameter t of its glued end.
    pub const PERIMETER_END: &str = "ldPerimEndT";
    /// On a connector: the 1-based Connection row of a pinned begin.
    pub const PINNED_BEGIN: &str = "ldPinBegin";
    /// On a connector: the 1-based Connection row of a pinned end.
    pub const PINNED_END: &str = "ldPinEnd";
    /// On a glue target: the 1-based indices of the Connection rows generated for glue ("4;5").
    pub const GENERATED_ROWS: &str = "ldGenConnRows";
    /// The DiagCraft shape kind of shapes the format has no equivalent geometry for (Diamond, Text).
    pub const KIND: &str = "ldKind";
    /// On a page: the tables its shape data was linked from (JSON, chunked `ldDataLinks_2`...).
    pub const DATA_LINKS: &str = "ldDataLinks";
    /// On a page: its data graphics (JSON, chunked `ldDataGraphics_2`...).
    pub const DATA_GRAPHICS: &str = "ldDataGraphics";
}

/// Errors reading or writing VSDX files.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file is not a VSDX package (or not one of the supported kinds).
    #[error("{0}")]
    NotVisio(String),
    /// The package is damaged or holds something that cannot be read.
    #[error("{0}")]
    Format(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// A document read from a VSDX file, with the features that could not be represented
/// (de-duplicated, readable).
#[derive(Debug, Default)]
pub struct Imported {
    pub document: Document,
    pub warnings: Vec<String>,
}

/// Whether `path` has one of the VSDX extensions handled here (case-insensitive).
pub fn is_visio_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "vsdx" | "vsdm" | "vssx" | "vssm" | "vstx" | "vstm"))
}
