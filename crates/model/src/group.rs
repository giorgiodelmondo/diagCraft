//! Groups. A group is a shape of kind `Group`; its members stay ordinary shapes in the page's flat
//! Z order and point to it with the `GroupId` cell (nested groups allowed). The group's box frames
//! them: moving, resizing, rotating or flipping the group transforms every member with it. The group
//! shape itself is neither an obstacle nor a glue target.

use crate::cell::names;
use crate::geom::{bounds_of, map_rect};
use crate::glue::{connector_waypoints, format_waypoints, resolve_endpoint};
use crate::page::Page;
use crate::shape::{GlueMode, Shape, ShapeId};
use kurbo::{Affine, Point, Rect, Size, Vec2};
use std::collections::{HashMap, HashSet};

const EPS: f64 = 1e-9;
/// Guard against cyclic `GroupId` data.
const MAX_DEPTH: usize = 64;

fn norm_deg(a: f64) -> f64 {
    let mut a = a % 360.0;
    if a <= -180.0 {
        a += 360.0;
    }
    if a > 180.0 {
        a -= 360.0;
    }
    a
}

fn clean(v: f64) -> f64 {
    if v.abs() < 1e-9 { 0.0 } else { v }
}

fn parents(page: &Page) -> HashMap<ShapeId, ShapeId> {
    page.shapes.iter().filter_map(|s| s.parent_group_id().map(|g| (s.id, g))).collect()
}

/// The parent group shape of `s` on `page`.
pub fn parent_group<'a>(page: &'a Page, s: &Shape) -> Option<&'a Shape> {
    page.shape(s.parent_group_id()?).filter(|p| p.is_group())
}

/// Members of `group` in Z order: direct members, or every descendant when `recursive`.
pub fn members(page: &Page, group: ShapeId, recursive: bool) -> Vec<ShapeId> {
    if !recursive {
        return page.shapes.iter().filter(|s| s.parent_group_id() == Some(group)).map(|s| s.id).collect();
    }
    with_descendants(page, &[group]).into_iter().filter(|&id| id != group).collect()
}

/// `ids` plus every descendant of the groups among them, without duplicates, in Z order.
pub fn with_descendants(page: &Page, ids: &[ShapeId]) -> Vec<ShapeId> {
    let roots: HashSet<ShapeId> = ids.iter().copied().collect();
    let parents = parents(page);
    page.shapes
        .iter()
        .filter(|s| {
            let mut cur = Some(s.id);
            for _ in 0..MAX_DEPTH {
                let Some(id) = cur else { return false };
                if roots.contains(&id) {
                    return true;
                }
                cur = parents.get(&id).copied();
            }
            false
        })
        .map(|s| s.id)
        .collect()
}

/// The outermost ancestor of `id` below `stop_at` (the shape itself when it is not a member, or when
/// its parent is `stop_at`): what a click on a member selects.
pub fn selectable_ancestor(page: &Page, id: ShapeId, stop_at: Option<ShapeId>) -> ShapeId {
    let mut cur = id;
    for _ in 0..MAX_DEPTH {
        let Some(s) = page.shape(cur) else { return cur };
        match parent_group(page, s) {
            Some(p) if Some(p.id) != stop_at => cur = p.id,
            _ => return cur,
        }
    }
    cur
}

/// Whether `id` is `ancestor` or one of its nested members.
pub fn is_descendant_of(page: &Page, id: ShapeId, ancestor: ShapeId) -> bool {
    let mut cur = Some(id);
    for _ in 0..MAX_DEPTH {
        let Some(c) = cur else { return false };
        if c == ancestor {
            return true;
        }
        cur = page.shape(c).and_then(Shape::parent_group_id);
    }
    false
}

/// The axis-aligned page bounds of a shape: its rotated box, or for connectors the resolved ends and
/// waypoints.
pub fn shape_bounds(page: &Page, s: &Shape) -> Rect {
    if !s.is_connector() {
        return s.box_bounds();
    }
    let ends = [resolve_endpoint(page, s, 0), resolve_endpoint(page, s, 1)];
    bounds_of(ends.into_iter().chain(connector_waypoints(s))).unwrap_or(Rect::ZERO)
}

/// The union of the bounds of `ids`; `None` when none exists.
pub fn shapes_bounds(page: &Page, ids: &[ShapeId]) -> Option<Rect> {
    ids.iter().filter_map(|id| page.shape(*id)).map(|s| shape_bounds(page, s)).reduce(crate::geom::union)
}

/// Applies an affine page transform to one shape: pin mapped, size scaled along the shape's axes,
/// rotation and flips re-derived so the shape keeps its look (a mirror toggles FlipX or FlipY,
/// whichever keeps the angle smallest, so text stays readable). Connectors: free ends and waypoints
/// are mapped. Exact for similarities and axis-aligned scaling; other cases are approximated.
pub fn transform_shape(s: &mut Shape, t: Affine) {
    if s.is_connector() {
        for e in &mut s.ends {
            if e.mode == GlueMode::Free {
                e.point = t * e.point;
            }
        }
        let wps = connector_waypoints(s);
        if !wps.is_empty() {
            let mapped: Vec<Point> = wps.into_iter().map(|p| t * p).collect();
            s.set_value_keep_formula(names::WAYPOINTS, format_waypoints(&mapped));
        }
        return;
    }
    let [m11, m12, m21, m22, _, _] = t.as_coeffs();
    let linear = |v: Vec2| Vec2::new(m11 * v.x + m21 * v.y, m12 * v.x + m22 * v.y);
    let a = s.angle().to_radians();
    let fx = if s.flip_x() { -1.0 } else { 1.0 };
    let fy = if s.flip_y() { -1.0 } else { 1.0 };
    // Page directions of the shape's local axes (flip included), after the transform.
    let du = linear(Vec2::new(a.cos(), a.sin()) * fx);
    let dv = linear(Vec2::new(-a.sin(), a.cos()) * fy);
    let (lu, lv) = (du.hypot(), dv.hypot());
    if lu < EPS || lv < EPS {
        return; // degenerate transform
    }
    // Two decompositions into rotation + flips: keep FlipY (A) or keep FlipX (B); take the one with
    // the smaller angle (a horizontal mirror toggles FlipX at angle 0, a vertical one FlipY).
    let a_a = (-fy * dv.x).atan2(fy * dv.y);
    let sx_a = if a_a.cos() * du.x + a_a.sin() * du.y < 0.0 { -1.0 } else { 1.0 };
    let a_b = (fx * du.y).atan2(fx * du.x);
    let sy_b = if -a_b.sin() * dv.x + a_b.cos() * dv.y < 0.0 { -1.0 } else { 1.0 };
    let (deg_a, deg_b) = (norm_deg(a_a.to_degrees()), norm_deg(a_b.to_degrees()));
    let (angle, nfx, nfy) = if deg_b.abs() + 1e-6 < deg_a.abs() { (deg_b, fx, sy_b) } else { (deg_a, sx_a, fy) };
    // Snap numerical noise (89.99999999 after rotating by 90).
    let mut angle = clean(norm_deg((angle * 1e6).round() / 1e6));
    if angle == -180.0 {
        angle = 180.0;
    }
    let pin = t * s.pin();
    s.set_value_keep_formula(names::PIN_X, pin.x);
    s.set_value_keep_formula(names::PIN_Y, pin.y);
    let size = s.size();
    if (lu - 1.0).abs() > 1e-12 || (lv - 1.0).abs() > 1e-12 {
        s.set_value_keep_formula(names::WIDTH, size.width * lu);
        s.set_value_keep_formula(names::HEIGHT, size.height * lv);
    }
    s.set_value_keep_formula(names::ANGLE, angle);
    if nfx < 0.0 || s.has_cell(names::FLIP_X) {
        s.set_value_keep_formula(names::FLIP_X, i32::from(nfx < 0.0));
    }
    if nfy < 0.0 || s.has_cell(names::FLIP_Y) {
        s.set_value_keep_formula(names::FLIP_Y, i32::from(nfy < 0.0));
    }
}

/// [`transform_shape`] for every listed shape (pass [`with_descendants`] for groups).
pub fn transform_shapes(page: &mut Page, ids: &[ShapeId], t: Affine) {
    for id in ids {
        if let Some(s) = page.shape_mut(*id) {
            transform_shape(s, t);
        }
    }
}

/// The page transform of a box: maps the unit square (0..1, y down) onto it.
pub fn box_frame(pin: Point, size: Size, angle_deg: f64) -> Affine {
    Affine::translate(pin.to_vec2())
        * Affine::rotate(angle_deg.to_radians())
        * Affine::translate(Vec2::new(-size.width / 2.0, -size.height / 2.0))
        * Affine::scale_non_uniform(size.width.max(EPS), size.height.max(EPS))
}

fn set_box(group: &mut Shape, pin: Point, size: Size) {
    group.set_value_keep_formula(names::PIN_X, pin.x);
    group.set_value_keep_formula(names::PIN_Y, pin.y);
    group.set_value_keep_formula(names::WIDTH, size.width);
    group.set_value_keep_formula(names::HEIGHT, size.height);
}

/// Moves and resizes a group to a new box (same angle); every descendant is transformed with it.
pub fn set_group_box(page: &mut Page, group: ShapeId, pin: Point, size: Size) {
    let Some(g) = page.shape(group) else { return };
    let before = box_frame(g.pin(), g.size(), g.angle());
    if before.determinant().abs() < 1e-300 {
        return;
    }
    let after = box_frame(pin, size, g.angle());
    let t = after * before.inverse();
    let members = members(page, group, true);
    transform_shapes(page, &members, t);
    if let Some(g) = page.shape_mut(group) {
        set_box(g, pin, size);
    }
}

/// The box, in the group's rotated frame, that tightly covers its direct members: (pin, size).
pub fn members_box(page: &Page, group: &Shape) -> Option<(Point, Size)> {
    let rot = Affine::rotate(group.angle().to_radians());
    let inv = rot.inverse();
    let mut points: Vec<Point> = Vec::new();
    for id in members(page, group.id, false) {
        let Some(m) = page.shape(id) else { continue };
        if m.is_connector() {
            points.push(resolve_endpoint(page, m, 0));
            points.push(resolve_endpoint(page, m, 1));
            points.extend(connector_waypoints(m));
        } else {
            let r = m.local_rect();
            let mr = m.rotation();
            points.extend(
                [r.origin(), Point::new(r.x1, r.y0), Point::new(r.x1, r.y1), Point::new(r.x0, r.y1)].map(|p| mr * p),
            );
        }
    }
    let b = bounds_of(points.into_iter().map(|p| inv * p))?;
    Some((rot * b.center(), Size::new(b.width().max(0.0), b.height().max(0.0))))
}

/// Refits a group's box to its members. Groups with their own geometry (imported Visio groups that
/// draw) are left alone. Returns whether the box changed.
pub fn fit_group_to_members(page: &mut Page, group: ShapeId) -> bool {
    let Some(g) = page.shape(group) else { return false };
    if !g.is_group() || !g.geometry.is_empty() {
        return false;
    }
    let Some((pin, size)) = members_box(page, g) else { return false };
    const E: f64 = 1e-6;
    let (op, os) = (g.pin(), g.size());
    if (pin.x - op.x).abs() < E
        && (pin.y - op.y).abs() < E
        && (size.width - os.width).abs() < E
        && (size.height - os.height).abs() < E
    {
        return false;
    }
    if let Some(g) = page.shape_mut(group) {
        set_box(g, pin, size);
    }
    true
}

/// The rotated box of `s` as page bounds (helper kept for parity with lDiagrams' `mapRect`).
pub fn rotated_box(s: &Shape) -> Rect {
    map_rect(s.rotation(), s.local_rect())
}
