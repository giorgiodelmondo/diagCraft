//! The selection's transform box: the handles resize and rotate the selection through the box's
//! four corners. One selected shape gets its own (rotated) box; several get their page bounds. A
//! drag is a live preview from the press, committed as one undo step.

use crate::{Editor, edit};
use diagcraft_model::kurbo::{Affine, Point, Rect, Size};
use diagcraft_model::{CellValue, group};

/// A box's corners, clockwise from the top left.
pub type Quad = [Point; 4];

/// A box below this area (mm²) has no handles: a straight line has no height to resize.
const MIN_AREA: f64 = 1e-6;

/// The corners of `r`, clockwise from the top left.
pub fn rect_quad(r: Rect) -> Quad {
    [Point::new(r.x0, r.y0), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)]
}

/// The box of a shape with this pin, size and angle (degrees, clockwise on screen).
pub fn box_quad(pin: Point, size: Size, angle_deg: f64) -> Quad {
    let turn = Affine::rotate_about(angle_deg.to_radians(), pin);
    rect_quad(Rect::from_center_size(pin, size)).map(|p| turn * p)
}

/// The affine map of the unit square onto the parallelogram of `q` (corners 0, 1 and 3).
pub fn quad_frame(q: &Quad) -> Affine {
    let (u, v) = (q[1] - q[0], q[3] - q[0]);
    Affine::new([u.x, u.y, v.x, v.y, q[0].x, q[0].y])
}

/// Whether `q` is an upright box: its sides run along the axes.
fn upright(q: &Quad) -> bool {
    const EPS: f64 = 1e-9;
    let same = |a: f64, b: f64| (a - b).abs() < EPS;
    (same(q[0].y, q[1].y) && same(q[1].x, q[2].x) && same(q[2].y, q[3].y) && same(q[3].x, q[0].x))
        || (same(q[0].x, q[1].x) && same(q[1].y, q[2].y) && same(q[2].x, q[3].x) && same(q[3].y, q[0].y))
}

/// `to` with the sides that moved from `from` on the grid of `step` mm, when both are upright boxes
/// (a resize). A side that would meet the one across stays where `to` has it. Any other box (a
/// turn, a skew) comes back as it is.
pub fn grid_box(from: &Quad, to: &Quad, step: f64) -> Quad {
    if step <= 0.0 || !upright(from) || !upright(to) {
        return *to;
    }
    let bounds = |q: &Quad| q.iter().skip(1).fold(Rect::from_points(q[0], q[0]), |r, p| r.union_pt(*p));
    let (was, now) = (bounds(from), bounds(to));
    let moved = |a: f64, b: f64| (a - b).abs() > 1e-9;
    let on_grid = |v: f64| (v / step).round() * step;
    // One axis: its low and high sides, each moved onto the grid if it moved.
    let axis = |(was0, was1): (f64, f64), (lo, hi): (f64, f64)| {
        let a = if moved(lo, was0) { on_grid(lo) } else { lo };
        let b = if moved(hi, was1) { on_grid(hi) } else { hi };
        if b - a > 1e-9 { (a, b) } else { (lo, hi) }
    };
    let (x0, x1) = axis((was.x0, was.x1), (now.x0, now.x1));
    let (y0, y1) = axis((was.y0, was.y1), (now.y0, now.y1));
    let side = |v: f64, lo: f64, hi: f64, (to_lo, to_hi): (f64, f64)| {
        if (v - lo).abs() <= (v - hi).abs() { to_lo } else { to_hi }
    };
    to.map(|p| Point::new(side(p.x, now.x0, now.x1, (x0, x1)), side(p.y, now.y0, now.y1, (y0, y1))))
}

/// The page transform that takes box `from` to box `to`; `None` when either is degenerate.
pub fn quad_transform(from: &Quad, to: &Quad) -> Option<Affine> {
    let (f, t) = (quad_frame(from), quad_frame(to));
    if f.determinant().abs() < MIN_AREA || t.determinant().abs() < MIN_AREA {
        return None;
    }
    Some(t * f.inverse())
}

impl Editor {
    /// The selection's box: one 2-D shape's rotated box, or the page bounds of several. `None`
    /// without 2-D shapes or for a box with no area.
    pub fn selection_box(&self) -> Option<Quad> {
        let page = self.page()?;
        let items: Vec<_> =
            self.selection.iter().filter_map(|id| page.shape(*id)).filter(|s| !s.is_connector()).collect();
        let quad = match items.as_slice() {
            [] => return None,
            [s] => {
                let m = s.rotation();
                rect_quad(s.local_rect()).map(|p| m * p)
            }
            _ => {
                let ids: Vec<_> = items.iter().map(|s| s.id).collect();
                rect_quad(group::shapes_bounds(page, &ids)?)
            }
        };
        (quad_frame(&quad).determinant().abs() >= MIN_AREA).then_some(quad)
    }

    /// Shows the selection transformed as its box goes from `from` to `to` (a live preview from the
    /// document at the gesture's start). A transform the protection of a selected shape forbids
    /// (a locked width, height, aspect, angle or place) shows the selection as it was.
    pub fn preview_transform(&mut self, from: &Quad, to: &Quad) {
        let Some(t) = quad_transform(from, to) else { return };
        let ids = self.selection.clone();
        let index = self.page;
        self.session.preview(|doc| {
            if let Some(page) = doc.pages.get_mut(index) {
                edit::unless_protected(page, &ids, |page| edit::transform(page, &ids, t));
            }
        });
    }

    /// Shows a cell of the selection set to `value` (a live preview: a colour being picked).
    pub fn preview_cell(&mut self, name: &str, value: Option<CellValue>) {
        let ids = self.selection.clone();
        let index = self.page;
        self.session.preview(|doc| {
            if let Some(page) = doc.pages.get_mut(index) {
                edit::set_cell(page, &ids, name, value);
            }
        });
    }

    /// Ends a live preview (a transform, a cell) as one undo step labelled `label`; whether
    /// anything changed.
    pub fn commit_preview(&mut self, label: &str) -> bool {
        self.session.commit_preview(label)
    }

    /// Ends a live preview restoring the document.
    pub fn cancel_preview(&mut self) {
        self.session.cancel_preview();
    }

    /// Moves, sizes and turns the one selected shape to this pin, size and angle, as one step.
    pub fn set_selection_box(&mut self, pin: Point, size: Size, angle_deg: f64) -> bool {
        let Some(from) = self.selection_box() else { return false };
        let size = Size::new(size.width.max(0.01), size.height.max(0.01));
        self.transform_selection("Size & Position", &from, &box_quad(pin, size, angle_deg))
    }

    /// Transforms the selection from box `from` to box `to` as one step.
    pub fn transform_selection(&mut self, label: &str, from: &Quad, to: &Quad) -> bool {
        self.preview_transform(from, to);
        self.commit_preview(label)
    }
}
