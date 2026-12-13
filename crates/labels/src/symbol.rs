//! Library symbol labels (RefDes / Value text block beside the symbol) and the collision avoidance
//! that picks a free side for them (C++ `hasSymbolLabel` ... `tidySymbolLabels`).

use crate::geom::{contains, inverse, overlap_area, polyline_length_in, ref_scale, rotated_box};
use crate::{Routes, cells, estimate_text_size};
use diagcraft_model::kurbo::{Point, Rect, Size};
use diagcraft_model::{Page, Shape, ShapeId};
use std::collections::HashSet;

/// Cost per mm of connector route inside a label.
const ROUTE_WEIGHT: f64 = 4.0;

/// Whether `s` has a symbol label: not a connector, text not empty and the text block cells
/// ([`cells::TEXT_W`], [`cells::TEXT_H`]) present.
pub fn has_symbol_label(s: &Shape) -> bool {
    !s.is_connector() && !s.text.is_empty() && s.has_cell(cells::TEXT_W) && s.has_cell(cells::TEXT_H)
}

/// Page rectangle of `s`'s label if its text block were (x, y, w, h) in local reference mm: the
/// block grown to the estimated text extent, rotated with the shape.
fn label_rect_for(s: &Shape, x: f64, y: f64, w: f64, h: f64) -> Rect {
    let k = ref_scale(s);
    let c = s.local_to_page() * Point::new(x, y);
    let est = estimate_text_size(&s.text, s.char_size());
    let size = Size::new((w * k.width).max(est.width), (h * k.height).max(est.height));
    rotated_box(c, size, s.angle())
}

/// Page-space bounding rectangle of the symbol's label: the text block, grown to the estimated
/// text extent (text that does not fit is drawn centred beyond the block). `None` without a label.
pub fn symbol_label_rect(s: &Shape) -> Option<Rect> {
    if !has_symbol_label(s) {
        return None;
    }
    Some(label_rect_for(
        s,
        s.number(cells::TEXT_X),
        s.number(cells::TEXT_Y),
        s.number(cells::TEXT_W),
        s.number(cells::TEXT_H),
    ))
}

/// What a label placement is measured against, besides the page's shapes.
#[derive(Clone, Copy, Debug)]
pub struct LabelContext<'a> {
    /// Connector routes; connectors without one are ignored.
    pub routes: &'a Routes,
    /// Label rectangles placed earlier in the same pass.
    pub extra_labels: &'a [Rect],
    /// Shapes whose current label is not an obstacle (already replaced by `extra_labels`).
    pub skip_labels_of: Option<&'a HashSet<ShapeId>>,
}

impl<'a> LabelContext<'a> {
    /// A context with `routes` only.
    pub fn new(routes: &'a Routes) -> Self {
        LabelContext { routes, extra_labels: &[], skip_labels_of: None }
    }

    fn skips(&self, id: ShapeId) -> bool {
        self.skip_labels_of.is_some_and(|s| s.contains(&id))
    }
}

/// Overlap cost of a label rectangle on `page`: area overlapping other shapes' boxes and labels
/// (mm^2) plus 4 x the length of connector routes running through it. `self_id`'s own label is not
/// an obstacle (its body is).
pub fn label_overlap_cost(page: &Page, rect: Rect, self_id: ShapeId, ctx: &LabelContext<'_>) -> f64 {
    let mut cost = 0.0;
    for s in &page.shapes {
        if s.is_connector() {
            if let Some(route) = ctx.routes.get(&s.id) {
                cost += ROUTE_WEIGHT * polyline_length_in(rect, route);
            }
            continue;
        }
        cost += overlap_area(rect, s.box_bounds());
        if s.id != self_id
            && !ctx.skips(s.id)
            && let Some(l) = symbol_label_rect(s)
        {
            cost += overlap_area(rect, l);
        }
    }
    cost + ctx.extra_labels.iter().map(|&r| overlap_area(rect, r)).sum::<f64>()
}

/// A new text block for a symbol label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelMove {
    /// The symbol.
    pub shape: ShapeId,
    /// New [`cells::TEXT_X`] (symbol-local mm at the reference size).
    pub x: f64,
    /// New [`cells::TEXT_Y`].
    pub y: f64,
    /// New [`cells::TEXT_W`].
    pub w: f64,
    /// New [`cells::TEXT_H`].
    pub h: f64,
}

/// Candidate label centres around `body` for a `pw` x `ph` label, in order of preference: sides
/// (below, above, right, left), corners, shifted variants, farther out.
fn candidates(body: Rect, pw: f64, ph: f64) -> [Point; 20] {
    const GAP: f64 = 1.0;
    let c = body.center();
    let below = body.y1 + GAP + ph / 2.0;
    let above = body.y0 - GAP - ph / 2.0;
    let right = body.x1 + GAP + pw / 2.0;
    let left = body.x0 - GAP - pw / 2.0;
    let dx = body.width() / 2.0;
    let dy = body.height() / 2.0;
    let p = Point::new;
    [
        p(c.x, below),
        p(c.x, above),
        p(right, c.y),
        p(left, c.y),
        p(right, below),
        p(left, below),
        p(right, above),
        p(left, above),
        p(c.x + dx, below),
        p(c.x - dx, below),
        p(c.x + dx, above),
        p(c.x - dx, above),
        p(right, c.y + dy),
        p(right, c.y - dy),
        p(left, c.y + dy),
        p(left, c.y - dy),
        p(c.x, below + ph),
        p(c.x, above - ph),
        p(right + pw / 2.0, c.y),
        p(left - pw / 2.0, c.y),
    ]
}

/// Best text block for one symbol: candidates below, above, right, left, the four corners and
/// shifted variants; the current position is kept when it is already free, and labels whose
/// centre is inside the body stay inside. `None` = keep as is. `force`: ignore
/// [`cells::LABEL_PINNED`] and always pick the best candidate (Reset Text Position).
pub fn place_symbol_label(page: &Page, s: &Shape, ctx: &LabelContext<'_>, force: bool) -> Option<LabelMove> {
    if !has_symbol_label(s) || (!force && s.number(cells::LABEL_PINNED) != 0.0) {
        return None;
    }
    let body = s.box_bounds();
    let current = symbol_label_rect(s)?;
    if !force && contains(body, current.center()) {
        return None;
    }
    let cost_now = if force { f64::INFINITY } else { label_overlap_cost(page, current, s.id, ctx) };
    if cost_now <= 1e-6 {
        return None;
    }

    let est = estimate_text_size(&s.text, s.char_size());
    let frame = Size::new(est.width + 2.0, est.height + 1.0); // text frame (unrotated), page mm
    let ext = rotated_box(Point::ZERO, frame, s.angle());
    let (pw, ph) = (ext.width(), ext.height());
    let mut best = cost_now;
    let mut best_center = None;
    for (i, c) in candidates(body, pw, ph).into_iter().enumerate() {
        let r = Rect::from_center_size(c, Size::new(pw, ph));
        let cost = label_overlap_cost(page, r, s.id, ctx) + 0.05 * i as f64;
        if cost < best - 1e-6 {
            best = cost;
            best_center = Some(c);
        }
    }
    let local = inverse(s.local_to_page()) * best_center?;
    let k = ref_scale(s);
    Some(LabelMove {
        shape: s.id,
        x: local.x,
        y: local.y,
        w: frame.width / k.width.max(1e-9),
        h: frame.height / k.height.max(1e-9),
    })
}

/// Tidy pass over the page (or only the shapes in `only`, if not empty): every symbol label not
/// flagged [`cells::LABEL_PINNED`] is moved to its least overlapping candidate. Labels are placed
/// in Z order, each seeing the ones placed before it. Returns the moves (empty = nothing to do).
pub fn tidy_symbol_labels(page: &Page, routes: &Routes, only: &[ShapeId]) -> Vec<LabelMove> {
    let filter: HashSet<ShapeId> = only.iter().copied().collect();
    let mut moves = Vec::new();
    let mut placed: Vec<Rect> = Vec::new();
    let mut done: HashSet<ShapeId> = HashSet::new();
    for s in &page.shapes {
        if !has_symbol_label(s) || (!filter.is_empty() && !filter.contains(&s.id)) {
            continue;
        }
        let ctx = LabelContext { routes, extra_labels: &placed, skip_labels_of: Some(&done) };
        let rect = match place_symbol_label(page, s, &ctx, false) {
            Some(m) => {
                moves.push(m);
                label_rect_for(s, m.x, m.y, m.w, m.h)
            }
            None => symbol_label_rect(s).unwrap_or_default(),
        };
        placed.push(rect);
        done.insert(s.id);
    }
    moves
}
