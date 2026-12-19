//! The routing cases of lDiagrams `tests/test_manualroute.cpp`: segment drag geometry, manual routes
//! surviving moves of attached shapes, Reset Route, nudging leaving manual segments alone.
//!
//! `resetRouteUndoRedo` drives the waypoint cell directly instead of through the undo stack (the
//! routing assertions are unchanged); `nativeAndVsdxRoundTrip` (file I/O) is not ported here.

use crate::common::{
    add_connector, add_rect, bounds, dynamic_on, move_shapes, near, near_pt, p, perimeter_at, route_of as cached,
};
use diagcraft_model::kurbo::{Point, Rect, Vec2};
use diagcraft_model::{Page, ShapeId, format_waypoints, names};
use diagcraft_routing::{RouteCache, SegmentDragOptions, move_route_segment, route_interior_points};

fn route_of(cache: &mut RouteCache, pg: &Page, c: ShapeId) -> Vec<Point> {
    cache.update(pg);
    cached(cache, c)
}

fn orthogonal(r: &[Point]) -> bool {
    r.windows(2).all(|w| (w[0].x - w[1].x).abs() <= 1e-6 || (w[0].y - w[1].y).abs() <= 1e-6) && r.len() >= 2
}

/// Index of a vertical segment at x (spanning at least `min_len`).
fn vertical_at(r: &[Point], x: f64, min_len: f64) -> Option<usize> {
    r.windows(2).position(|w| near(w[0].x, x) && near(w[1].x, x) && (w[1].y - w[0].y).abs() >= min_len)
}
fn horizontal_at(r: &[Point], y: f64, min_len: f64) -> Option<usize> {
    r.windows(2).position(|w| near(w[0].y, y) && near(w[1].y, y) && (w[1].x - w[0].x).abs() >= min_len)
}

fn crosses_interior(r: &[Point], rect: Rect) -> bool {
    let inner = Rect::new(rect.x0 + 0.1, rect.y0 + 0.1, rect.x1 - 0.1, rect.y1 - 0.1);
    r.windows(2).any(|w| {
        let seg = Rect::from_points(w[0], w[1]);
        seg.x1 > inner.x0 && seg.x0 < inner.x1 && seg.y1 > inner.y0 && seg.y0 < inner.y1
    })
}

fn move_seg(route: &[Point], seg: usize, coord: f64) -> Vec<Point> {
    move_route_segment(route, seg, coord, &SegmentDragOptions::default())
}

fn set_waypoints(pg: &mut Page, c: ShapeId, route: &[Point]) {
    pg.shape_mut(c).unwrap().set_value(names::WAYPOINTS, format_waypoints(&route_interior_points(route)));
}

/// A (left) -> B (right, lower): perimeter glue on facing sides, so the auto route is a Z with one
/// vertical middle segment.
struct Scene {
    pg: Page,
    a: ShapeId,
    b: ShapeId,
    c: ShapeId,
}

impl Scene {
    fn new() -> Self {
        let mut pg = Page::default();
        let a = add_rect(&mut pg, p(20.0, 20.0), (20.0, 10.0));
        let b = add_rect(&mut pg, p(120.0, 60.0), (20.0, 10.0));
        let (ea, eb) = (perimeter_at(&pg, a, p(30.0, 20.0)), perimeter_at(&pg, b, p(110.0, 60.0)));
        let c = add_connector(&mut pg, ea, eb);
        Scene { pg, a, b, c }
    }
    /// Drags segment `seg` of the current drawn route onto `coord` (what the canvas does).
    fn drag(&mut self, cache: &mut RouteCache, seg: usize, coord: f64) {
        let route = move_seg(&route_of(cache, &self.pg, self.c), seg, coord);
        set_waypoints(&mut self.pg, self.c, &route);
    }
    fn route(&self, cache: &mut RouteCache) -> Vec<Point> {
        route_of(cache, &self.pg, self.c)
    }
}

#[test]
fn move_segment_geometry() {
    let z = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 20.0), p(30.0, 20.0)];
    // interior vertical segment: neighbours stretch, endpoints stay
    let r = move_seg(&z, 1, 18.0);
    assert_eq!(r, vec![p(0.0, 0.0), p(18.0, 0.0), p(18.0, 20.0), p(30.0, 20.0)]);
    // clamped: the glued end segment keeps direction and min_end
    let r = move_seg(&z, 1, -5.0);
    assert_eq!(r[1].x, 1.0);
    let free_ends = SegmentDragOptions { glued: [false, false], ..SegmentDragOptions::default() };
    let r = move_route_segment(&z, 1, -5.0, &free_ends);
    assert_eq!(r[1].x, -5.0);
    // end segment: a jog is inserted, the endpoint stays
    let r = move_seg(&z, 0, 4.0);
    assert_eq!(r[0], p(0.0, 0.0));
    assert_eq!(r.len(), 6);
    assert!(orthogonal(&r));
    assert!(horizontal_at(&r, 4.0, 1.0).is_some());
    // a straight two-point route becomes a U (jogs at both ends)
    let r = move_seg(&[p(0.0, 0.0), p(30.0, 0.0)], 0, -10.0);
    assert_eq!(r.len(), 6);
    assert_eq!(r[0], p(0.0, 0.0));
    assert_eq!(*r.last().unwrap(), p(30.0, 0.0));
    assert!(orthogonal(&r));
    assert!(horizontal_at(&r, -10.0, 10.0).is_some());
    // no move = same route
    assert_eq!(move_seg(&z, 2, 20.0), z.to_vec());
}

#[test]
fn drag_middle_segment() {
    let mut s = Scene::new();
    let mut cache = RouteCache::default();
    let before = s.route(&mut cache);
    assert!(orthogonal(&before));
    let mid = (1..before.len().saturating_sub(2)).rfind(|&i| near(before[i].x, before[i + 1].x));
    let mid = mid.expect("auto route has an interior vertical segment");
    s.drag(&mut cache, mid, 50.0);
    let after = s.route(&mut cache);
    assert!(orthogonal(&after));
    assert!(vertical_at(&after, 50.0, 30.0).is_some());
    assert!(near_pt(after[0], before[0]));
    assert!(near_pt(*after.last().unwrap(), *before.last().unwrap()));
    assert_eq!(after.len(), 4);
}

#[test]
fn attached_shape_move_keeps_segment() {
    let mut s = Scene::new();
    let mut cache = RouteCache::default();
    let before = s.route(&mut cache);
    s.drag(&mut cache, 1, 50.0);
    s.route(&mut cache);
    // B moves down and right: the manual vertical segment stays at x = 50, the ends follow
    move_shapes(&mut s.pg, &[s.b], Vec2::new(15.0, 12.0));
    let r = s.route(&mut cache);
    assert!(orthogonal(&r));
    assert!(vertical_at(&r, 50.0, 10.0).is_some());
    assert!(near_pt(*r.last().unwrap(), *before.last().unwrap() + Vec2::new(15.0, 12.0)));
    assert!(near_pt(r[0], before[0]));
    // A moves up: same
    move_shapes(&mut s.pg, &[s.a], Vec2::new(0.0, -8.0));
    let r = s.route(&mut cache);
    assert!(orthogonal(&r));
    assert!(vertical_at(&r, 50.0, 10.0).is_some());
    assert!(near_pt(r[0], before[0] + Vec2::new(0.0, -8.0)));
    assert_eq!(r.len(), 4); // still a clean Z: the end segments stretched
}

#[test]
fn invalid_segment_reroutes_end() {
    let mut s = Scene::new();
    let mut cache = RouteCache::default();
    s.drag(&mut cache, 1, 50.0);
    s.route(&mut cache);
    // B jumps left of the manual segment: entering B's left side from x = 50 is impossible, so the
    // end is re-routed (orthogonal, glued, not through B) while the route stays valid.
    move_shapes(&mut s.pg, &[s.b], Vec2::new(-80.0, 0.0)); // B centre at x = 40 (box 30..50)
    let r = s.route(&mut cache);
    assert!(orthogonal(&r));
    let b_box = bounds(&s.pg, s.b);
    assert!(near_pt(*r.last().unwrap(), Point::new(b_box.x0, b_box.center().y)));
    assert!(!crosses_interior(&r[..r.len() - 1], b_box));
    assert!(!crosses_interior(&r[1..], bounds(&s.pg, s.a)));
}

#[test]
fn end_segment_drag_inserts_jog() {
    let mut s = Scene::new();
    let mut cache = RouteCache::default();
    let before = s.route(&mut cache);
    s.drag(&mut cache, 0, 30.0); // first (horizontal) segment leaving A at y = 20 dragged down to y = 30
    let r = s.route(&mut cache);
    assert!(orthogonal(&r));
    assert!(near_pt(r[0], before[0]));
    assert!(near(r[1].y, 20.0) && r[1].x > r[0].x); // short stub out of A, perpendicular
    assert!(near(r[2].x, r[1].x) && near(r[2].y, 30.0)); // jog down
    assert!(horizontal_at(&r, 30.0, 5.0).is_some());
    assert!(near_pt(*r.last().unwrap(), *before.last().unwrap()));
}

#[test]
fn dynamic_glue_manual_route() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, p(20.0, 20.0), (20.0, 10.0));
    let b = add_rect(&mut pg, p(120.0, 24.0), (20.0, 10.0));
    let c = add_connector(&mut pg, dynamic_on(a), dynamic_on(b));
    let mut cache = RouteCache::default();
    let r = route_of(&mut cache, &pg, c);
    let interior = 1..r.len().saturating_sub(2);
    // The router may have chosen a vertical exit: then use the interior horizontal segment.
    let seg = interior
        .clone()
        .rfind(|&i| near(r[i].x, r[i + 1].x))
        .or_else(|| interior.clone().rfind(|&i| near(r[i].y, r[i + 1].y)));
    let seg = seg.unwrap_or_else(|| panic!("{r:?}"));
    let vertical = near(r[seg].x, r[seg + 1].x);
    let coord = if vertical { 60.0 } else { 45.0 };
    set_waypoints(&mut pg, c, &move_seg(&r, seg, coord));
    let has_segment = |r: &[Point]| {
        if vertical { vertical_at(r, coord, 2.0).is_some() } else { horizontal_at(r, coord, 2.0).is_some() }
    };
    let r = route_of(&mut cache, &pg, c);
    assert!(orthogonal(&r));
    assert!(has_segment(&r));
    move_shapes(&mut pg, &[b], Vec2::new(10.0, 6.0));
    let r = route_of(&mut cache, &pg, c);
    assert!(orthogonal(&r));
    assert!(has_segment(&r));
    assert!(!crosses_interior(&r[..r.len() - 1], bounds(&pg, b)));
}

/// `resetRouteUndoRedo` without the undo stack: the commands only set or remove the waypoint cell,
/// so the cell edits are applied directly.
#[test]
fn reset_route_undo_redo() {
    let mut s = Scene::new();
    let mut cache = RouteCache::default();
    let auto_route = s.route(&mut cache);
    // segment drag = one cell change on the waypoints
    let wps = format_waypoints(&route_interior_points(&move_seg(&auto_route, 1, 50.0)));
    s.pg.shape_mut(s.c).unwrap().set_value(names::WAYPOINTS, wps.as_str()); // push
    assert!(vertical_at(&s.route(&mut cache), 50.0, 10.0).is_some());
    s.pg.shape_mut(s.c).unwrap().remove_cell(names::WAYPOINTS); // undo
    assert_eq!(s.route(&mut cache), auto_route);
    s.pg.shape_mut(s.c).unwrap().set_value(names::WAYPOINTS, wps.as_str()); // redo
    assert!(vertical_at(&s.route(&mut cache), 50.0, 10.0).is_some());
    // Reset Route removes the waypoints: fully automatic again
    let saved = s.pg.shape_mut(s.c).unwrap().remove_cell(names::WAYPOINTS).unwrap(); // push
    assert!(!s.pg.shape(s.c).unwrap().has_cell(names::WAYPOINTS));
    assert_eq!(s.route(&mut cache), auto_route);
    s.pg.shape_mut(s.c).unwrap().set_cell(names::WAYPOINTS, saved); // undo
    assert!(vertical_at(&s.route(&mut cache), 50.0, 10.0).is_some());
}

#[test]
fn nudging_ignores_manual_segments() {
    // Two connectors between the same columns share the middle channel: auto routes are nudged
    // apart, manual ones keep exactly the coordinate the user gave them.
    let mut pg = Page::default();
    let a1 = add_rect(&mut pg, p(20.0, 20.0), (20.0, 10.0));
    let a2 = add_rect(&mut pg, p(20.0, 40.0), (20.0, 10.0));
    let b1 = add_rect(&mut pg, p(120.0, 60.0), (20.0, 10.0));
    let b2 = add_rect(&mut pg, p(120.0, 80.0), (20.0, 10.0));
    let (e1a, e1b) = (perimeter_at(&pg, a1, p(30.0, 20.0)), perimeter_at(&pg, b1, p(110.0, 60.0)));
    let (e2a, e2b) = (perimeter_at(&pg, a2, p(30.0, 40.0)), perimeter_at(&pg, b2, p(110.0, 80.0)));
    let c1 = add_connector(&mut pg, e1a, e1b);
    let c2 = add_connector(&mut pg, e2a, e2b);
    let mut cache = RouteCache::default();
    for c in [c1, c2] {
        let r = route_of(&mut cache, &pg, c);
        set_waypoints(&mut pg, c, &move_seg(&r, 1, 70.0));
    }
    assert!(vertical_at(&route_of(&mut cache, &pg, c1), 70.0, 10.0).is_some());
    assert!(vertical_at(&route_of(&mut cache, &pg, c2), 70.0, 10.0).is_some());
    // An automatic connector in the same channel moves aside (nudging still works), the manual ones stay.
    let a3 = add_rect(&mut pg, p(20.0, 60.0), (20.0, 10.0));
    let b3 = add_rect(&mut pg, p(120.0, 100.0), (20.0, 10.0));
    let (e3a, e3b) = (perimeter_at(&pg, a3, p(30.0, 60.0)), perimeter_at(&pg, b3, p(110.0, 100.0)));
    let c3 = add_connector(&mut pg, e3a, e3b);
    route_of(&mut cache, &pg, c3);
    assert!(vertical_at(&route_of(&mut cache, &pg, c1), 70.0, 10.0).is_some());
    assert!(vertical_at(&route_of(&mut cache, &pg, c2), 70.0, 10.0).is_some());
    assert!(orthogonal(&route_of(&mut cache, &pg, c3)));
}

#[test]
fn a_curved_route_keeps_its_ends_and_passes_through_the_inner_midpoints() {
    use diagcraft_model::kurbo::{ParamCurve, PathSeg};
    let route = [Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 20.0), Point::new(30.0, 20.0)];
    let path = diagcraft_routing::curved_path(&route);
    let segs: Vec<PathSeg> = path.segments().collect();
    assert_eq!(segs.len(), 2);
    assert_eq!(segs[0].start(), route[0]);
    assert_eq!(segs[0].end(), Point::new(10.0, 10.0));
    assert_eq!(segs[1].end(), route[3]);
    let flat = diagcraft_routing::curved_points(&route, 0.01);
    assert_eq!((flat[0], flat[flat.len() - 1]), (route[0], route[3]));
    // two points: a straight line
    assert_eq!(diagcraft_routing::curved_path(&route[..2]).segments().count(), 1);
}
