//! DiagCraft label layout.
//!
//! Ported from lDiagrams `src/core/Labels.{h,cpp}`: label geometry shared by the canvas, the
//! renderers, the VSDX writer and Auto Size.
//!
//! - Connector text ([`layout_connector_label`]): centred on the routed path (as VSDX editors do, with a
//!   knockout background) and slid along the path so it does not sit on shapes, unless the
//!   connector has a manual offset ([`cells::TEXT_OFFSET_X`] / [`cells::TEXT_OFFSET_Y`]).
//! - Library symbol labels (RefDes / Value text block beside the symbol, [`symbol_label_rect`]) and
//!   the collision avoidance pass that picks a free side for them ([`place_symbol_label`],
//!   [`tidy_symbol_labels`], Arrange > Tidy Labels).
//! - Text blocks of every kind: position ([`shape_text_block`]), moving ([`text_block_move_cells`])
//!   and Reset Text Position ([`text_block_reset_cells`]).
//!
//! Units: page millimetres, y down, degrees. Text extents are estimated from the character count
//! and `CharSize` (no font metrics: works headless and gives the same answer everywhere). Shape text
//! blocks use the ShapeSheet cells `TxtPinX` etc. in raw VSDX units (inches, shape-local, y up), as the
//! formula engine and the `.vsdx` interchange see them.
//!
//! Connector routes are passed in as data ([`Routes`]); this crate does not route. Functions return
//! the cells to write; undo and recalculation belong to the editing engine.

mod connector;
mod geom;
mod symbol;
mod text_block;

pub use connector::{
    ConnectorLabel, connector_label_anchor, layout_connector_label, layout_connector_label_among,
    layout_connector_labels, longest_segment,
};
pub use symbol::{
    LabelContext, LabelMove, has_symbol_label, label_overlap_cost, place_symbol_label, symbol_label_rect,
    tidy_symbol_labels,
};
pub use text_block::{
    TextBlock, TextBlockKind, has_manual_text_position, shape_text_block, text_block_kind, text_block_move_cells,
    text_block_reset_cells,
};

use diagcraft_model::ShapeId;
use diagcraft_model::kurbo::{Point, Size};
use std::collections::HashMap;

/// Routed connector paths (page mm), by connector id.
pub type Routes = HashMap<ShapeId, Vec<Point>>;

/// Label cell names (the C++ `ld::cell` constants of Labels.h).
pub mod cells {
    /// Text block centre x of a library symbol, symbol-local mm at the geometry reference size.
    pub const TEXT_X: &str = "User.ldTxtX";
    /// Text block centre y of a library symbol, symbol-local mm at the geometry reference size.
    pub const TEXT_Y: &str = "User.ldTxtY";
    /// Text block width of a library symbol, mm at the geometry reference size.
    pub const TEXT_W: &str = "User.ldTxtW";
    /// Text block height of a library symbol, mm at the geometry reference size.
    pub const TEXT_H: &str = "User.ldTxtH";
    /// 1 = the label was positioned by the user: Tidy Labels and automatic placement leave it alone.
    pub const LABEL_PINNED: &str = "User.ldLabelPinned";
    /// Connector text offset x (page mm) from its automatic position on the path. When present the
    /// text is placed exactly there (no sliding along the path).
    pub const TEXT_OFFSET_X: &str = "User.ldTxtDX";
    /// Connector text offset y (page mm), see [`TEXT_OFFSET_X`].
    pub const TEXT_OFFSET_Y: &str = "User.ldTxtDY";

    /// ShapeSheet text block pin x (inches, shape-local, from the left).
    pub const TXT_PIN_X: &str = "TxtPinX";
    /// ShapeSheet text block pin y (inches, shape-local, y up from the bottom).
    pub const TXT_PIN_Y: &str = "TxtPinY";
    /// ShapeSheet text block width (inches).
    pub const TXT_WIDTH: &str = "TxtWidth";
    /// ShapeSheet text block height (inches).
    pub const TXT_HEIGHT: &str = "TxtHeight";
    /// ShapeSheet text block local pin x (inches, from the text block's left).
    pub const TXT_LOC_PIN_X: &str = "TxtLocPinX";
    /// ShapeSheet text block local pin y (inches, y up from the text block's bottom).
    pub const TXT_LOC_PIN_Y: &str = "TxtLocPinY";
}

/// Millimetres per typographic point.
const MM_PER_PT: f64 = 25.4 / 72.0;

/// Estimated size (mm) of `text` (multi-line) at `char_size_pt` points, without margins. Zero for
/// empty text.
pub fn estimate_text_size(text: &str, char_size_pt: f64) -> Size {
    if text.is_empty() {
        return Size::ZERO;
    }
    let em = char_size_pt.max(0.5) * MM_PER_PT;
    let mut lines = 0usize;
    let mut longest = 0usize;
    for l in text.split('\n') {
        lines += 1;
        longest = longest.max(l.chars().count());
    }
    Size::new(longest.max(1) as f64 * 0.6 * em, lines as f64 * 1.2 * em)
}
