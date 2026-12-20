//! Control handles: the rows of a shape's Controls section (VSDX), dragged with the Pointer tool.
//!
//! A row is kept on the shape as `Control.<row>.<cell>` cells in raw VSDX units (the reader and
//! the writer mirror the section; the formula engine reads `Controls.Row_1` and `Controls.X1` as
//! these cells): `X` and `Y` (inches from the shape's bottom-left corner, y up, usually formulas),
//! `XDyn` / `YDyn`, `XCon` / `YCon` (how the handle behaves on each axis), `CanGlue` and `Prompt`
//! (its tip). Geometry formulas refer to them, so moving a handle reshapes the shape: the head of a
//! block arrow, the corner radius of a rounded rectangle, the tail of a callout.
//!
//! [`move_control`] writes a row's `X` and `Y` for a page point, honouring `XCon` / `YCon`:
//! proportional axes become `Width*k` / `Height*k`, offsets from the near, middle or far edge
//! become formulas from that edge, locked axes (and guarded formulas) stay. The session's formula
//! engine then recalculates what depends on them. The editor's [`Editor::control_handles`] lists
//! the handles of the one selected shape (none with `NoCtlHandles` set); dragging one is previewed
//! live and kept as one undo step.

use crate::editor::Gesture;
use crate::{Editor, PointerAt};
use diagcraft_model::kurbo::{Affine, Point, Vec2};
use diagcraft_model::{Cell, CellValue, Page, Shape, ShapeId, format_number};

/// The grab radius of a control handle, device points.
const HANDLE_PX: f64 = 6.5;
/// Millimetres per inch (control cells hold inches).
const MM_PER_INCH: f64 = 25.4;
/// The cell that hides every control handle of a shape when not 0.
pub const NO_CTL_HANDLES: &str = "NoCtlHandles";
/// The undo label of a control handle drag.
pub const MOVE_CONTROL: &str = "Move Control Handle";

/// How a control handle follows one axis (the `XCon` / `YCon` codes 0 to 4; 5 to 9 are the same
/// with the handle hidden).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlBehavior {
    /// Moves in proportion to the shape's width (height) when the shape is resized.
    #[default]
    Proportional,
    /// Cannot be moved along the axis.
    Locked,
    /// Keeps its distance from the left (bottom) edge.
    OffsetMin,
    /// Keeps its distance from the centre.
    OffsetMid,
    /// Keeps its distance from the right (top) edge.
    OffsetMax,
}

impl ControlBehavior {
    /// The behaviour of an `XCon` / `YCon` code and whether the code hides the handle.
    pub fn from_code(code: f64) -> (Self, bool) {
        let code = code.round() as i64;
        let hidden = (5..=9).contains(&code);
        let b = match if hidden { code - 5 } else { code } {
            1 => ControlBehavior::Locked,
            2 => ControlBehavior::OffsetMin,
            3 => ControlBehavior::OffsetMid,
            4 => ControlBehavior::OffsetMax,
            _ => ControlBehavior::Proportional,
        };
        (b, hidden)
    }
}

/// One row of a shape's Controls section.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlRow {
    /// The row's key in the `Control.<row>.<cell>` cells: its name (`Row_1`) or its index.
    pub key: String,
    /// The handle's position, inches from the shape's bottom-left corner, y up.
    pub x: f64,
    pub y: f64,
    pub x_behavior: ControlBehavior,
    pub y_behavior: ControlBehavior,
    /// `XCon` or `YCon` hides the handle.
    pub hidden: bool,
    /// Whether the handle glues to other shapes (kept, not used).
    pub can_glue: bool,
    /// The handle's tip.
    pub prompt: String,
}

impl ControlRow {
    /// Whether the axis cannot move: locked by its behaviour, or its formula is guarded.
    fn locked(&self, s: &Shape, axis: &str) -> bool {
        let behavior = if axis == "X" { self.x_behavior } else { self.y_behavior };
        behavior == ControlBehavior::Locked || guarded(s, &cell_name(&self.key, axis))
    }

    /// Whether neither axis can move.
    pub fn is_fixed(&self, s: &Shape) -> bool {
        self.locked(s, "X") && self.locked(s, "Y")
    }
}

/// A control handle shown on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlHandle {
    pub shape: ShapeId,
    /// The row's key (see [`ControlRow::key`]).
    pub row: String,
    /// Page millimetres.
    pub point: Point,
    /// The tip; empty when the row has none.
    pub prompt: String,
}

fn cell_name(key: &str, field: &str) -> String {
    format!("Control.{key}.{field}")
}

fn guarded(s: &Shape, name: &str) -> bool {
    s.cell(name).is_some_and(|c| c.formula.trim_start().to_ascii_uppercase().starts_with("GUARD("))
}

/// The rows of the shape's Controls section that have a position, in row order (`Row_2` before
/// `Row_10`).
pub fn control_rows(s: &Shape) -> Vec<ControlRow> {
    let mut keys: Vec<&str> = s
        .cells
        .keys()
        .filter_map(|k| k.strip_prefix("Control.")?.strip_suffix(".X"))
        .filter(|k| !k.contains('.'))
        .collect();
    keys.sort_by_key(|k| {
        let digits = k.trim_start_matches(|c: char| !c.is_ascii_digit());
        (digits.parse::<u64>().unwrap_or(u64::MAX), k.to_string())
    });
    keys.into_iter()
        .filter(|k| s.has_cell(&cell_name(k, "Y")))
        .map(|k| {
            let num = |f: &str, fallback: f64| s.number_or(&cell_name(k, f), fallback);
            let (x_behavior, x_hidden) = ControlBehavior::from_code(num("XCon", 0.0));
            let (y_behavior, y_hidden) = ControlBehavior::from_code(num("YCon", 0.0));
            ControlRow {
                key: k.to_owned(),
                x: num("X", 0.0),
                y: num("Y", 0.0),
                x_behavior,
                y_behavior,
                hidden: x_hidden || y_hidden,
                can_glue: num("CanGlue", 0.0) != 0.0,
                prompt: s.text_value(&cell_name(k, "Prompt")).trim().to_owned(),
            }
        })
        .collect()
}

/// Whether the shape shows control handles at all: a 2-D shape without `NoCtlHandles`.
pub fn shows_control_handles(s: &Shape) -> bool {
    !s.is_connector() && s.number(NO_CTL_HANDLES) == 0.0
}

/// Maps the shape's box (mm from its top-left corner at the current size, y down) to the page.
fn box_to_page(s: &Shape) -> Affine {
    let size = s.size();
    let flip = |f: bool| if f { -1.0 } else { 1.0 };
    Affine::translate(s.pin().to_vec2())
        * Affine::rotate(s.angle().to_radians())
        * Affine::scale_non_uniform(flip(s.flip_x()), flip(s.flip_y()))
        * Affine::translate(Vec2::new(-size.width / 2.0, -size.height / 2.0))
}

/// The page position of a control row.
pub fn control_point(s: &Shape, row: &ControlRow) -> Point {
    let h = s.size().height;
    box_to_page(s) * Point::new(row.x * MM_PER_INCH, h - row.y * MM_PER_INCH)
}

/// The handles the shape shows: its rows, less hidden ones and ones locked on both axes.
pub fn control_handles(s: &Shape) -> Vec<ControlHandle> {
    if !shows_control_handles(s) {
        return Vec::new();
    }
    control_rows(s)
        .into_iter()
        .filter(|r| !r.hidden && !r.is_fixed(s))
        .map(|r| ControlHandle { shape: s.id, point: control_point(s, &r), prompt: r.prompt, row: r.key })
        .collect()
}

/// A number for a formula: at most six decimals, no trailing zeros.
fn fmt(v: f64) -> String {
    format_number((v * 1e6).round() / 1e6)
}

/// `base` plus `d` inches as a formula (`Width-0.25 in`).
fn offset_formula(base: &str, d: f64) -> String {
    let d = (d * 1e6).round() / 1e6;
    if d == 0.0 {
        return base.to_owned();
    }
    format!("{base}{}{} in", if d < 0.0 { "-" } else { "+" }, fmt(d.abs()))
}

/// The cell for `v` inches along an axis of length `size` inches (`Width` or `Height`).
fn axis_cell(behavior: ControlBehavior, v: f64, size: f64, dim: &str) -> Cell {
    let formula = match behavior {
        ControlBehavior::Proportional if size.abs() > 1e-9 => {
            let k = fmt(v / size);
            if k.starts_with('-') { format!("{dim}*({k})") } else { format!("{dim}*{k}") }
        }
        ControlBehavior::OffsetMid => offset_formula(&format!("{dim}*0.5"), v - size / 2.0),
        ControlBehavior::OffsetMax => offset_formula(dim, v - size),
        _ => String::new(),
    };
    Cell::with_formula(CellValue::Number(v), formula)
}

/// Moves control row `key` of shape `id` to page point `to` (its `X` and `Y`, as `XCon` / `YCon`
/// allow). The caller's formula engine recalculates the cells that depend on it. Returns whether
/// the row exists and could move.
pub fn move_control(page: &mut Page, id: ShapeId, key: &str, to: Point) -> bool {
    let Some(s) = page.shape_mut(id) else { return false };
    let Some(row) = control_rows(s).into_iter().find(|r| r.key == key) else { return false };
    // translate, turn and mirror: always invertible
    let local = box_to_page(s).inverse() * to;
    let size = s.size();
    let (w, h) = (size.width / MM_PER_INCH, size.height / MM_PER_INCH);
    let (x, y) = (local.x / MM_PER_INCH, h - local.y / MM_PER_INCH);
    let mut moved = false;
    if !row.locked(s, "X") {
        s.set_cell(cell_name(key, "X"), axis_cell(row.x_behavior, x, w, "Width"));
        moved = true;
    }
    if !row.locked(s, "Y") {
        s.set_cell(cell_name(key, "Y"), axis_cell(row.y_behavior, y, h, "Height"));
        moved = true;
    }
    moved
}

impl Editor {
    /// The control handles of the one selected shape (page mm); none while another gesture than a
    /// control drag runs.
    pub fn control_handles(&self) -> Vec<ControlHandle> {
        let id = match &self.gesture {
            Gesture::Control { id, .. } => *id,
            Gesture::None => match self.selection()[..] {
                [id] => id,
                _ => return Vec::new(),
            },
            _ => return Vec::new(),
        };
        self.page().and_then(|p| p.shape(id)).map(control_handles).unwrap_or_default()
    }

    /// The control handle under `at`.
    pub fn control_handle_at(&self, at: &PointerAt) -> Option<ControlHandle> {
        self.control_handle_near(at.point, HANDLE_PX * at.pixel)
    }

    /// The control handle nearest `p` within `reach` (page mm).
    pub fn control_handle_near(&self, p: Point, reach: f64) -> Option<ControlHandle> {
        self.control_handles()
            .into_iter()
            .filter(|h| (h.point - p).hypot() <= reach)
            .min_by(|a, b| (a.point - p).hypot().total_cmp(&(b.point - p).hypot()))
    }

    /// The control handle being dragged.
    pub fn control_drag(&self) -> Option<(ShapeId, &str)> {
        match &self.gesture {
            Gesture::Control { id, row, .. } => Some((*id, row.as_str())),
            _ => None,
        }
    }

    /// Starts a control handle drag when `at` is on one.
    pub(crate) fn press_control(&mut self, at: PointerAt) -> bool {
        let Some(h) = self.control_handle_at(&at) else { return false };
        self.gesture = Gesture::Control { id: h.shape, row: h.row, start: h.point, press: at.point };
        true
    }

    /// Moves the dragged handle with the pointer (to the grid unless Alt is held).
    pub(crate) fn drag_control(&mut self, at: PointerAt) {
        let Gesture::Control { id, row, start, press } = &self.gesture else { return };
        let (id, row) = (*id, row.clone());
        let mut to = *start + (at.point - *press);
        if let Some(step) = self.grid.filter(|s| *s > 0.0 && !at.mods.alt) {
            to = Point::new((to.x / step).round() * step, (to.y / step).round() * step);
        }
        let index = self.page_index();
        self.session.preview(|doc| {
            if let Some(page) = doc.pages.get_mut(index) {
                move_control(page, id, &row, to);
            }
        });
    }

    pub(crate) fn release_control(&mut self) {
        self.session.commit_preview(MOVE_CONTROL);
    }
}
