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
    /// document at the gesture's start).
    pub fn preview_transform(&mut self, from: &Quad, to: &Quad) {
        let Some(t) = quad_transform(from, to) else { return };
        let ids = self.selection.clone();
        let index = self.page;
        self.session.preview(|doc| {
            if let Some(page) = doc.pages.get_mut(index) {
                edit::transform(page, &ids, t);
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
