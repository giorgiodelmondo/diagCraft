//! Model operations shared by scripting (Rhai) and the AI tool layer (MCP server, in-app
//! assistant).
//!
//! Ported from lDiagrams `src/scripting/Operations` plus the pure helpers its two callers
//! (`src/ai/Tools.cpp`, `src/scripting/Bindings.cpp`) each had a copy of:
//!
//! - [`pins`]: the pins of a shape, pin lookup by name / number / index, pinned endpoints;
//! - [`symbols`]: library symbol placement and catalog search;
//! - [`describe`]: compact JSON descriptions of shapes and pages (ids round-trip through
//!   [`ShapeId::parse`](diagcraft_model::ShapeId::parse));
//! - [`shapes`]: shapes from a kind name and friendly options (style, data, text);
//! - [`connect`]: connectors glued between shapes, pins or free points;
//! - [`lookup`]: pages by index or name, shapes by id, traversal along glued connectors;
//! - [`values`]: JSON <-> cell value conversion and colour parsing;
//! - [`export`]: saving a copy of the drawing by extension;
//! - [`templates`]: the built-in templates, new drawings made of library shapes.
//!
//! Nothing here touches undo: the operations either read the model or return new shapes (and
//! cell lists) for the caller to apply as one undoable step.
//!
//! Units: millimetres, y down, degrees clockwise on screen; page indices are 0-based in the API
//! and 1-based in the JSON (as lDiagrams).

pub mod connect;
pub mod describe;
pub mod export;
pub mod lookup;
pub mod pins;
pub mod shapes;
pub mod stencil;
pub mod symbols;
pub mod templates;
pub mod values;

pub use connect::{ConnectOptions, EndSpec, ShapeEnd, connector, endpoint_for};
pub use describe::{DescribeOptions, describe_page, describe_shape, list_pages};
pub use export::export_document;
pub use lookup::{PageSpec, Traversal, find_page, find_shape, neighbours, traverse};
pub use pins::{PinInfo, pinned_endpoint, pins, resolve_pin};
pub use shapes::{ShapeOptions, ShapeProps, StyleOptions, apply_props, create_shape, label_text, style_cells};
pub use symbols::{PlaceOptions, create_symbol, search_symbols, symbol_label};
pub use values::{cell_value_from_json, cell_value_to_json, data_from_json, parse_color};

/// `v` rounded to two decimals (the precision of the JSON descriptions).
pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// A JSON number, integral values without a fraction (as Qt writes them).
pub(crate) fn num(v: f64) -> serde_json::Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e15 {
        serde_json::Value::from(v as i64)
    } else {
        serde_json::Number::from_f64(v).map_or(serde_json::Value::Null, serde_json::Value::Number)
    }
}

/// [`num`] of [`round2`].
pub(crate) fn num2(v: f64) -> serde_json::Value {
    num(round2(v))
}
