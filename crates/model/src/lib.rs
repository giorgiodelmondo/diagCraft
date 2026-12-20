//! The DiagCraft document model.
//!
//! Units: millimetres, y down, angles in degrees clockwise on screen. Conversions to other
//! conventions (VSDX inches, y up, radians) live in the interchange crates, never here.
//!
//! Ported from lDiagrams `src/core` (Shape, Page, Document, Perimeter, Anchors, Group, the glue part
//! of Routing). Undo, recalculation and notifications belong to the engine, not to the model.

mod anchors;
mod cell;
mod color;
pub mod data;
mod document;
pub mod drawing;
pub mod geom;
mod glue;
pub mod group;
pub mod layer;
mod page;
pub mod patterns;
pub mod protection;
pub mod runs;
pub mod scale;
mod shape;
pub mod text;

pub use anchors::{AutoAnchor, auto_anchors, has_auto_anchors};
pub use cell::{Cell, CellValue, format_number, names};
pub use color::Color;
pub use document::Document;
pub use geom::Outline;
pub use glue::{
    Resolved, connection_point_attachment, connector_waypoints, format_waypoints, is_junction, is_routing_point_node,
    parse_waypoints, resolve_end, resolve_endpoint,
};
pub use layer::Layer;
pub use page::{Page, PageId};
pub use scale::Unit;
pub use shape::{
    ConnectionPoint, Endpoint, FillHatch, GeomRowType, GeometryRow, GeometrySection, GlueMode, Shape, ShapeId,
    ShapeKind, ShapePaths,
};

pub use kurbo;

/// Opaque data kept from imported files for lossless export, namespaced by format (`vsdx.*`).
/// Binary values are stored as `{"base64": "..."}`.
pub type PassThrough = serde_json::Map<String, serde_json::Value>;

/// A4 landscape, the default page size, in millimetres.
pub const A4_LANDSCAPE: kurbo::Size = kurbo::Size::new(297.0, 210.0);
