//! Routes stay clean while a glued shape moves: they never double back on themselves, and manual
//! waypoints that a moved shape covers give way to the automatic route instead of running through
//! the shape.

use crate::common::*;
use diagcraft_model::kurbo::{Point, Rect};
use diagcraft_model::{Endpoint, Page, ShapeId, format_waypoints, names};
use diagcraft_routing::{
    RouteCache, RouterOptions, SegmentDragOptions, move_route_segment, route_interior_points, simplify_orthogonal,
};

/// The vertex where `r` turns straight back along itself.
fn doubles_back(r: &[Point]) -> Option<usize> {
    (1..r.len().saturating_sub(1)).find(|&i| {
        let (u, v) = (r[i] - r[i - 1], r[i + 1] - r[i]);
        (u.x * v.y - u.y * v.x).abs() < 1e-6 && u.dot(v) < 0.0
    })
}

/// Whether a segment of `r` other than its end ones runs through `b`.
fn runs_through(r: &[Point], b: Rect) -> bool {
    let n = r.len().saturating_sub(1);
    r.windows(2).enumerate().any(|(i, w)| i != 0 && i + 1 != n && crosses_interior(w[0], w[1], b))
}

fn moved(page: &mut Page, id: ShapeId, to: Point) {
    page.shape_mut(id).unwrap().set_pin(to);
}

fn bottom(page: &Page, id: ShapeId) -> Endpoint {
    let b = bounds(page, id);
    perimeter_at(page, id, p(b.center().x, b.y1))
}

/// Drags the second shape along a serpentine over a grid, updating the cache as a drag does, and
/// counts the routes that double back or run through a shape. `manual`: a segment of the first
/// route is dragged by hand first.
fn sweep(manual: bool, ends: impl Fn(&Page, ShapeId, ShapeId) -> [Endpoint; 2]) -> usize {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (60.0, 40.0));
    let b = add_rect(&mut page, p(150.0, 150.0), (60.0, 30.0));
    let [ea, eb] = ends(&page, a, b);
    let c = add_connector(&mut page, ea, eb);
    let mut cache = RouteCache::new(RouterOptions::default());
    cache.update(&page);
    if manual {
        let r = simplify_orthogonal(&route_of(&cache, c));
        let k = r.len() / 2 - 1;
        let horizontal = (r[k].y - r[k + 1].y).abs() < 1e-9;
        let coord = if horizontal { r[k].y + 12.0 } else { r[k].x + 12.0 };
        let opt = SegmentDragOptions { jog: 10.0, min_end: 5.0, glued: [true, true] };
        let dragged = move_route_segment(&r, k, coord, &opt);
        page.shape_mut(c).unwrap().set_value(names::WAYPOINTS, format_waypoints(&route_interior_points(&dragged)));
        cache.update(&page);
    }
    let mut bad = 0;
    for j in 0..30 {
        for i in 0..30 {
            let i = if j % 2 == 0 { i } else { 29 - i };
            moved(&mut page, b, p(-60.0 + f64::from(i) * 8.0, -40.0 + f64::from(j) * 8.0));
            cache.update(&page);
            // shapes on top of each other leave no clean route
            if bounds(&page, a).inflate(12.0, 12.0).intersect(bounds(&page, b)).area() > 0.0 {
                continue;
            }
            let r = route_of(&cache, c);
            if doubles_back(&r).is_some() || runs_through(&r, bounds(&page, a)) || runs_through(&r, bounds(&page, b)) {
                bad += 1;
            }
        }
    }
    bad
}

#[test]
fn routes_stay_clean_while_a_glued_shape_moves() {
    for manual in [false, true] {
        assert_eq!(sweep(manual, |pg, a, b| [bottom(pg, a), bottom(pg, b)]), 0, "perimeter, manual {manual}");
        assert_eq!(sweep(manual, |_, a, b| [dynamic_on(a), dynamic_on(b)]), 0, "dynamic, manual {manual}");
        assert_eq!(sweep(manual, |pg, a, b| [dynamic_on(a), bottom(pg, b)]), 0, "mixed, manual {manual}");
    }
}

#[test]
fn waypoints_a_moved_shape_covers_give_way_to_the_automatic_route() {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (60.0, 40.0));
    let b = add_rect(&mut page, p(150.0, 150.0), (60.0, 30.0));
    let (ea, eb) = (bottom(&page, a), bottom(&page, b));
    let c = add_connector(&mut page, ea, eb);
    page.shape_mut(c).unwrap().set_value(names::WAYPOINTS, format_waypoints(&[p(50.0, 180.0), p(150.0, 180.0)]));
    let mut cache = RouteCache::new(RouterOptions::default());
    cache.update(&page);
    // the waypoints hold while nothing covers them
    assert!(route_of(&cache, c).iter().any(|q| near_pt(*q, p(50.0, 180.0))));
    for x in [40.0, 60.0, 140.0, 160.0] {
        moved(&mut page, b, p(x, 185.0));
        cache.update(&page);
        let r = route_of(&cache, c);
        assert!(axis_aligned(&r), "b at x {x}: {r:?}");
        assert_eq!(doubles_back(&r), None, "b at x {x}: {r:?}");
        assert!(!runs_through(&r, bounds(&page, b)), "b at x {x}: {r:?}");
    }
}
