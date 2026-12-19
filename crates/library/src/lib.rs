//! DiagCraft symbol libraries.
//!
//! Ported from lDiagrams `src/library` (Symbol, Geometry, StrokeFont, Catalog, Factory):
//! - [`Symbol`]s with drawing items, pins and IEC / ANSI variants, read and written in the lDiagrams
//!   library JSON format ([`symbol_from_json`], [`symbol_to_json`], [`validate_symbol`]);
//! - their geometry as model sections and connection points ([`symbol_sections`],
//!   [`symbol_connection_points`]), with the SVG path subset and the single-stroke font;
//! - the [`Catalog`] of library directories with ranked search and parametric symbols, whose
//!   generators run in `diagcraft-symgen` (`generators.rhai` of a library);
//! - placing instances ([`create_instances`]) and switching the document style ([`switch_style`]).
//!
//! Units: millimetres, y down, degrees clockwise on screen.

mod catalog;
mod factory;
mod geometry;
pub mod my_shapes;
mod qt_path;
mod search;
pub mod stroke_font;
mod symbol;

pub use catalog::{Catalog, GENERATORS_FILE, SearchHit, StencilMaster, sanitize_id};
pub use factory::{
    DOCUMENT_STYLE_KEY, apply_symbol_geometry, cells, create_instances, document_style, instance_symbol, instantiate,
    instantiate_master, master_bounds, net_role_for_symbol, next_ref_des, params_from_cell, params_to_cell,
    set_document_style, switch_style,
};
pub use geometry::{hatch, item_sections, parse_svg_path, pin_point_name, symbol_connection_points, symbol_sections};
pub use search::{expand_synonyms, search_score};
pub use symbol::{
    Align, Category, Fill, Item, ItemKind, Library, LibraryKind, Pin, PinType, Style, Symbol, TextItem,
    symbol_from_json, symbol_to_json, validate_symbol,
};

/// Why a library, symbol or instance cannot be built.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file could not be read.
    #[error("{0}")]
    Io(String),
    /// A file is not valid JSON.
    #[error("{0}")]
    Json(String),
    /// A symbol entry is invalid.
    #[error("{0}")]
    Symbol(String),
    /// An SVG path does not parse.
    #[error("{0}")]
    Path(String),
    /// A parametric symbol could not be generated.
    #[error("{0}")]
    Generator(String),
    /// The page does not exist.
    #[error("{0}")]
    Page(String),
}
