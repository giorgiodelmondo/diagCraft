//! Text blocks of every kind (shape text, symbol labels, connector labels): position, moving and
//! Reset Text Position (C++ `textBlockKind`, `shapeTextBlock`, `textBlockMoveCells`,
//! `textBlockResetCells`, `hasManualTextPosition`).
//!
//! Shape text uses the ShapeSheet text block cells `TxtPinX` / `TxtPinY` / `TxtWidth` / `TxtHeight`
//! (raw VSDX values: inches, shape-local, y up from the bottom-left corner, as imported from and
//! written to `.vsdx`). Without them the text is centred in the shape box. A text block moved by
//! hand stores the formulas `Width*k` / `Height*k`, so the text keeps its relative position when
//! the shape is resized (and the formula engine evaluates them like VSDX editors do). Symbol labels use
//! [`cells::TEXT_X`] / [`cells::TEXT_Y`] (+ [`cells::LABEL_PINNED`]); connector labels
//! [`cells::TEXT_OFFSET_X`] / [`cells::TEXT_OFFSET_Y`] relative to the anchor on the routed path.

use crate::cells;
use crate::connector::connector_label_anchor;
use crate::geom::{inverse, ref_scale, round_to};
use crate::symbol::has_symbol_label;
use diagcraft_model::kurbo::{Affine, Point, Size, Vec2};
use diagcraft_model::{Cell, Shape, ShapeKind, format_number};

const MM_PER_INCH: f64 = 25.4;

/// Which kind of text block a shape has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextBlockKind {
    /// No text, or a group / waveform.
    None,
    /// Text inside a 2-D shape (ShapeSheet text block cells).
    ShapeText,
    /// Library symbol label ([`cells::TEXT_X`] etc.).
    SymbolLabel,
    /// Connector text on the routed path.
    ConnectorLabel,
}

/// The kind of text block of `s`.
pub fn text_block_kind(s: &Shape) -> TextBlockKind {
    if s.text.is_empty() || s.is_group() || s.kind == ShapeKind::Waveform {
        TextBlockKind::None
    } else if s.is_connector() {
        TextBlockKind::ConnectorLabel
    } else if has_symbol_label(s) {
        TextBlockKind::SymbolLabel
    } else {
        TextBlockKind::ShapeText
    }
}

/// The text box of a 2-D shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextBlock {
    /// Centre, page mm.
    pub center: Point,
    /// Unrotated text box (mm); shape text: before margins.
    pub size: Size,
    /// Degrees (the shape's rotation: the text stays upright with respect to the shape).
    pub angle: f64,
}

impl TextBlock {
    /// Whether the box has an area.
    pub fn is_valid(&self) -> bool {
        self.size.width > 0.0 && self.size.height > 0.0
    }
}

/// Value of a raw VSDX length cell of `s` in mm, `fallback_mm` when absent. Formulas `Width*k`,
/// `Height*k`, `TxtWidth*k`, `TxtHeight*k` (and the bare names) are evaluated against the current
/// geometry so the result does not depend on a formula engine; anything else uses the stored
/// value (inches).
fn visio_length_mm(s: &Shape, name: &str, fallback_mm: f64, txt: Size) -> f64 {
    let Some(c) = s.cell(name) else { return fallback_mm };
    if let Some((reference, k)) = parse_relative_formula(&c.formula) {
        let base = match reference {
            "Width" => s.size().width,
            "Height" => s.size().height,
            "TxtWidth" => txt.width,
            _ => txt.height,
        };
        return base * k;
    }
    c.value.to_number().map_or(fallback_mm, |inches| inches * MM_PER_INCH)
}

/// Matches `^\s*(Width|Height|TxtWidth|TxtHeight)\s*(?:\*\s*([-+0-9.eE]+))?\s*$` and returns the
/// reference and the factor (1 when absent). `None` when it does not match or the factor is not a
/// number.
fn parse_relative_formula(formula: &str) -> Option<(&'static str, f64)> {
    let f = formula.trim();
    let (reference, rest) = ["TxtWidth", "TxtHeight", "Width", "Height"]
        .into_iter()
        .find_map(|r| f.strip_prefix(r).map(|rest| (r, rest)))?;
    let rest = rest.trim_start();
    if rest.is_empty() {
        return Some((reference, 1.0));
    }
    let number = rest.strip_prefix('*')?.trim_start();
    let end = number
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
        .unwrap_or(number.len());
    if end == 0 || !number[end..].trim().is_empty() {
        return None;
    }
    number[..end].parse::<f64>().ok().map(|k| (reference, k))
}

/// Shape-local frame at the current size (y down, origin top-left of the unrotated box) -> page.
fn text_frame(s: &Shape) -> Affine {
    let size = s.size();
    let mut t = Affine::translate(s.pin().to_vec2());
    if s.angle() != 0.0 {
        t *= Affine::rotate(s.angle().to_radians());
    }
    t * Affine::scale_non_uniform(if s.flip_x() { -1.0 } else { 1.0 }, if s.flip_y() { -1.0 } else { 1.0 })
        * Affine::translate(Vec2::new(-size.width / 2.0, -size.height / 2.0))
}

/// The VSDX text box in mm.
struct LocalTextBox {
    w: f64,
    h: f64,
    /// TxtLocPin (mm, y up from the text box's bottom-left).
    loc_x: f64,
    loc_y: f64,
}

fn local_text_box(s: &Shape) -> LocalTextBox {
    let size = s.size();
    let w = visio_length_mm(s, cells::TXT_WIDTH, size.width, Size::ZERO).max(0.0);
    let h = visio_length_mm(s, cells::TXT_HEIGHT, size.height, Size::ZERO).max(0.0);
    let txt = Size::new(w, h);
    LocalTextBox {
        w,
        h,
        loc_x: visio_length_mm(s, cells::TXT_LOC_PIN_X, w / 2.0, txt),
        loc_y: visio_length_mm(s, cells::TXT_LOC_PIN_Y, h / 2.0, txt),
    }
}

/// Text box of a 2-D shape (shape text or symbol label), page mm, also without text (where the
/// in-place editor opens). `None` for connectors.
pub fn shape_text_block(s: &Shape) -> Option<TextBlock> {
    if s.is_connector() {
        return None;
    }
    let angle = s.angle();
    if s.has_cell(cells::TEXT_W) && s.has_cell(cells::TEXT_H) {
        // symbol label (library text block)
        let k = ref_scale(s);
        let center = s.local_to_page() * Point::new(s.number(cells::TEXT_X), s.number(cells::TEXT_Y));
        let size = Size::new(s.number(cells::TEXT_W) * k.width, s.number(cells::TEXT_H) * k.height);
        return Some(TextBlock { center, size, angle });
    }
    let b = local_text_box(s);
    let size = s.size();
    let pin_x = visio_length_mm(s, cells::TXT_PIN_X, size.width / 2.0, Size::ZERO);
    let pin_y = visio_length_mm(s, cells::TXT_PIN_Y, size.height / 2.0, Size::ZERO); // y up
    let cx = pin_x - b.loc_x + b.w / 2.0;
    let cy_up = pin_y - b.loc_y + b.h / 2.0;
    let center = text_frame(s) * Point::new(cx, size.height - cy_up);
    Some(TextBlock { center, size: Size::new(b.w, b.h), angle })
}

/// Cells to write so that the text block centre of `s` moves to `center` (page mm). Connectors
/// need their routed path (the offset is relative to [`connector_label_anchor`]). Symbol labels
/// also get [`cells::LABEL_PINNED`] = 1. Shape text gets `TxtPinX` / `TxtPinY` with `Width*k` /
/// `Height*k` formulas (values in inches). Empty when `s` has no movable text.
pub fn text_block_move_cells(s: &Shape, center: Point, route: &[Point]) -> Vec<(&'static str, Cell)> {
    match text_block_kind(s) {
        TextBlockKind::None => Vec::new(),
        TextBlockKind::ConnectorLabel => {
            let Some(anchor) = connector_label_anchor(route).filter(|_| route.len() >= 2) else {
                return Vec::new();
            };
            let d = center - anchor;
            vec![
                (cells::TEXT_OFFSET_X, Cell::new(round_to(d.x, 3))),
                (cells::TEXT_OFFSET_Y, Cell::new(round_to(d.y, 3))),
            ]
        }
        TextBlockKind::SymbolLabel => {
            let local = inverse(s.local_to_page()) * center;
            vec![
                (cells::TEXT_X, Cell::new(round_to(local.x, 3))),
                (cells::TEXT_Y, Cell::new(round_to(local.y, 3))),
                (cells::LABEL_PINNED, Cell::new(1)),
            ]
        }
        TextBlockKind::ShapeText => shape_text_move_cells(s, center),
    }
}

fn shape_text_move_cells(s: &Shape, center: Point) -> Vec<(&'static str, Cell)> {
    let size = s.size();
    if size.width <= 1e-9 || size.height <= 1e-9 {
        return Vec::new();
    }
    let b = local_text_box(s);
    let local = inverse(text_frame(s)) * center; // y down
    let pin_x = local.x + b.loc_x - b.w / 2.0;
    let pin_y = (size.height - local.y) + b.loc_y - b.h / 2.0; // y up
    let kx = round_to(pin_x / size.width, 4);
    let ky = round_to(pin_y / size.height, 4);
    vec![
        (cells::TXT_PIN_X, Cell::with_formula(kx * size.width / MM_PER_INCH, format!("Width*{}", format_number(kx)))),
        (cells::TXT_PIN_Y, Cell::with_formula(ky * size.height / MM_PER_INCH, format!("Height*{}", format_number(ky)))),
    ]
}

/// The cells imported from `.vsdx` (pass-through `vsdx.cells`: a comma-separated string, or an
/// array of names).
fn imported_cells(s: &Shape) -> Vec<String> {
    match s.pass_through.get("vsdx.cells") {
        Some(v) if v.is_string() => {
            v.as_str().unwrap_or_default().split(',').filter(|n| !n.is_empty()).map(str::to_owned).collect()
        }
        Some(v) => v.as_array().into_iter().flatten().filter_map(|n| n.as_str()).map(str::to_owned).collect(),
        None => Vec::new(),
    }
}

/// Cells to change so the text goes back to its automatic position (`None` = remove the cell).
/// Connectors: the offset cells are removed. Symbol labels: [`cells::LABEL_PINNED`] is cleared
/// (the caller re-runs label placement). Shape text: imported ShapeSheet cells go back to the centred
/// default formulas (a VSDX editor would otherwise fall back to the master's value); our own are removed.
pub fn text_block_reset_cells(s: &Shape) -> Vec<(&'static str, Option<Cell>)> {
    if s.is_connector() {
        return [cells::TEXT_OFFSET_X, cells::TEXT_OFFSET_Y]
            .into_iter()
            .filter(|n| s.has_cell(n))
            .map(|n| (n, None))
            .collect();
    }
    if has_symbol_label(s) {
        return if s.has_cell(cells::LABEL_PINNED) { vec![(cells::LABEL_PINNED, None)] } else { Vec::new() };
    }
    let visio = imported_cells(s);
    let size = s.size();
    let defaults = [
        (cells::TXT_PIN_X, Cell::with_formula(size.width / 2.0 / MM_PER_INCH, "Width*0.5")),
        (cells::TXT_PIN_Y, Cell::with_formula(size.height / 2.0 / MM_PER_INCH, "Height*0.5")),
    ];
    let mut out = Vec::new();
    for (name, default) in defaults {
        let Some(cell) = s.cell(name) else { continue };
        if !visio.iter().any(|n| n == name) {
            out.push((name, None));
        } else if cell.formula.replace(' ', "") != default.formula {
            out.push((name, Some(default)));
        }
    }
    out
}

/// Whether the text of `s` was positioned by hand: a connector offset, a pinned symbol label, or
/// shape text away from its default.
pub fn has_manual_text_position(s: &Shape) -> bool {
    if s.is_connector() {
        return s.has_cell(cells::TEXT_OFFSET_X) || s.has_cell(cells::TEXT_OFFSET_Y);
    }
    if has_symbol_label(s) {
        return s.number(cells::LABEL_PINNED) != 0.0;
    }
    !text_block_reset_cells(s).is_empty()
}
