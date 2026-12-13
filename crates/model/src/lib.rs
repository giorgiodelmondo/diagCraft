//! The DiagCraft document model.
//!
//! Units: millimetres, y down, angles in degrees clockwise. Conversions to other conventions
//! (VSDX inches, y up, radians) live in the interchange crates, never here.
//!
//! Status: F0 skeleton. F1 ports the full model of lDiagrams `src/core` (geometry sections,
//! connection points, endpoints and glue, groups, pictures, line styles).

mod cell;
mod document;
mod shape;

pub use cell::{Cell, CellValue};
pub use document::{Document, Page, PageId};
pub use shape::{Shape, ShapeId, ShapeKind};

/// A4 landscape, the default page size of a new document, in millimetres.
pub const A4_LANDSCAPE: [f64; 2] = [297.0, 210.0];
