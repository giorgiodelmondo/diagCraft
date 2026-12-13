//! Text formatting of shape text (ShapeSheet Character / Paragraph sections and Text Block cells): the
//! format a shape's cells describe. Ported from lDiagrams core/TextFormat (the layout itself belongs
//! to the renderer).
//!
//! Cells: `CharFont`, `CharSize` (pt), `CharStyle` (1 bold, 2 italic, 4 underline), `HorzAlign`
//! (0 left, 1 centre, 2 right, 3 justify, 4 distributed), `LineSpacing` (multiple of single),
//! `Bullet`, `VerticalAlign` (0 top, 1 middle, 2 bottom), margins in inches (VSDX units, kept raw
//! for the formula engine and the VSDX round trip).

use crate::cell::names;
use crate::shape::Shape;

/// Font family name (absent: the application font).
pub const CHAR_FONT: &str = "CharFont";
pub const HORZ_ALIGN: &str = "HorzAlign";
pub const LINE_SPACING: &str = "LineSpacing";
pub const BULLET: &str = "Bullet";
pub const VERTICAL_ALIGN: &str = "VerticalAlign";
pub const LEFT_MARGIN: &str = "LeftMargin";
pub const RIGHT_MARGIN: &str = "RightMargin";
pub const TOP_MARGIN: &str = "TopMargin";
pub const BOTTOM_MARGIN: &str = "BottomMargin";

/// Text block margin when the shape has no margin cell, mm.
pub const DEFAULT_MARGIN_MM: f64 = 1.0;
/// Millimetres per typographic point.
pub const PT_TO_MM: f64 = 25.4 / 72.0;
/// The prefix of bulleted paragraphs.
pub const BULLET_PREFIX: &str = "• ";
const MM_PER_INCH: f64 = 25.4;

/// Every text formatting cell, for the Format Painter and copy-format helpers.
pub const FORMAT_CELLS: [&str; 9] =
    [CHAR_FONT, HORZ_ALIGN, LINE_SPACING, BULLET, VERTICAL_ALIGN, LEFT_MARGIN, RIGHT_MARGIN, TOP_MARGIN, BOTTOM_MARGIN];

/// Horizontal alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Center,
    Right,
    Justify,
    Distributed,
}

/// Vertical alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}

/// Margins, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margins {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// The format of a shape's text.
#[derive(Clone, Debug, PartialEq)]
pub struct Format {
    /// Empty: the base font's family.
    pub family: String,
    pub size_pt: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub h_align: HAlign,
    pub v_align: VAlign,
    pub line_spacing: f64,
    pub bullet: bool,
    pub margins_mm: Margins,
}

/// The margin `cell` of `s` in mm; [`DEFAULT_MARGIN_MM`] when absent or not a number.
pub fn margin_mm(s: &Shape, cell: &str) -> f64 {
    match s.value(cell) {
        None => DEFAULT_MARGIN_MM,
        Some(v) => v.to_number().map_or(DEFAULT_MARGIN_MM, |inches| (inches * MM_PER_INCH).max(0.0)),
    }
}

/// The text format of `s`.
pub fn format(s: &Shape) -> Format {
    let style = s.number(names::CHAR_STYLE) as i64 & 7;
    let h_align = match s.number_or(HORZ_ALIGN, 1.0).clamp(0.0, 4.0) as i64 {
        0 => HAlign::Left,
        2 => HAlign::Right,
        3 => HAlign::Justify,
        4 => HAlign::Distributed,
        _ => HAlign::Center,
    };
    let v_align = match s.number_or(VERTICAL_ALIGN, 1.0).clamp(0.0, 2.0) as i64 {
        0 => VAlign::Top,
        2 => VAlign::Bottom,
        _ => VAlign::Middle,
    };
    Format {
        family: s.text_value(CHAR_FONT).trim().to_owned(),
        size_pt: s.char_size(),
        bold: style & 1 != 0,
        italic: style & 2 != 0,
        underline: style & 4 != 0,
        h_align,
        v_align,
        line_spacing: s.number_or(LINE_SPACING, 1.0).clamp(0.25, 10.0),
        bullet: s.number(BULLET) != 0.0,
        margins_mm: Margins {
            left: margin_mm(s, LEFT_MARGIN),
            top: margin_mm(s, TOP_MARGIN),
            right: margin_mm(s, RIGHT_MARGIN),
            bottom: margin_mm(s, BOTTOM_MARGIN),
        },
    }
}
