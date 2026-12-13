//! The DiagCraft ShapeSheet formula engine.
//!
//! Ported from lDiagrams `src/formula`: values with units ([`value`]), the ShapeSheet universal-syntax
//! parser ([`parser`]), the evaluator and its function library ([`evaluator`]), the per-page
//! dependency graph with incremental recalculation and cycle detection ([`engine`]) and DrawingML
//! themes for THEMEVAL() ([`theme`]).
//!
//! Formulas see ShapeSheet semantics (inches, radians, y up); the engine converts at the boundary to the
//! model's units (mm, degrees, y down). Pure, no I/O, wasm-safe.

pub mod color;
pub mod engine;
pub mod evaluator;
mod functions;
pub mod parser;
pub mod theme;
pub mod value;

pub use engine::{Diagnostic, Engine, document_theme, theme_context};
pub use evaluator::{EvalContext, evaluate, evaluate_formula, format_value, is_cached_function, is_known_function};
pub use parser::{
    BinaryOp, Node, ParseError, Ref, Sheet, UnaryOp, collect_refs, is_literal_formula, parse, unit_factor,
};
pub use theme::{ColorRef, FillStyle, FontStyle, LineStyle, StyleSet, Theme, ThemeContext, ThemeError, VariationStyle};
pub use value::{Dim, ErrorCode, MM_PER_INCH, PI, Value, ValueType, format_number, value_from_raw};
