//! Shared test helpers (the anonymous namespaces of the C++ tests).

use diagcraft_model::kurbo::{Point, Rect, Size, Vec2};
use diagcraft_model::{
    Endpoint, GlueMode, Outline, Page, Shape, ShapeId, ShapeKind, connector_waypoints, format_waypoints, names,
    resolve_endpoint,
};
use diagcraft_routing::{JumpPolicy, RouteCache, compute_jumps};

pub const EPS: f64 = 1e-6;

pub fn near(a: f64, b: f64) -> bool {
    near_eps(a, b, 1e-3)
}
pub fn near_eps(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}
pub fn near_pt(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}
pub fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

pub fn add_shape(page: &mut Page, center: Point, size: (f64, f64), kind: ShapeKind) -> ShapeId {
    page.insert(Shape::create(kind, center, Size::new(size.0, size.1)), None)
}
pub fn add_rect(page: &mut Page, center: Point, size: (f64, f64)) -> ShapeId {
    add_shape(page, center, size, ShapeKind::Rectangle)
}

pub fn outline(page: &Page, id: ShapeId) -> Outline {
    Outline::new(page.shape(id).unwrap().outline())
}
pub fn bounds(page: &Page, id: ShapeId) -> Rect {
    outline(page, id).bounds()
}

/// Perimeter endpoint at the border point nearest to `at`.
pub fn perimeter_at(page: &Page, id: ShapeId, at: Point) -> Endpoint {
    Endpoint {
        mode: GlueMode::Perimeter,
        target: Some(id),
        t: outline(page, id).nearest_t(at).0,
        ..Endpoint::default()
    }
}
pub fn dynamic_on(id: ShapeId) -> Endpoint {
    Endpoint { mode: GlueMode::Dynamic, target: Some(id), ..Endpoint::default() }
}
pub fn free_at(at: Point) -> Endpoint {
    Endpoint::free(at)
}

pub fn add_connector(page: &mut Page, a: Endpoint, b: Endpoint) -> ShapeId {
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    c.ends = [a, b];
    page.insert(c, None)
}

pub fn route_of(cache: &RouteCache, c: ShapeId) -> Vec<Point> {
    cache.route(c).map(|r| r.points.clone()).unwrap_or_default()
}

pub fn axis_aligned(r: &[Point]) -> bool {
    r.windows(2).all(|w| near_eps(w[0].x, w[1].x, EPS) || near_eps(w[0].y, w[1].y, EPS))
}

/// Whether the axis-aligned segment a-b passes through the open interior of `rect`.
pub fn crosses_interior(a: Point, b: Point, rect: Rect) -> bool {
    let inner = Rect::new(rect.x0 + 0.01, rect.y0 + 0.01, rect.x1 - 0.01, rect.y1 - 0.01);
    if inner.width() <= 0.0 || inner.height() <= 0.0 {
        return false;
    }
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    x0 < inner.x1 && x1 > inner.x0 && y0 < inner.y1 && y1 > inner.y0
}

pub fn avoids_obstacles(page: &Page, conn: ShapeId, r: &[Point]) -> bool {
    let c = page.shape(conn).unwrap();
    page.shapes.iter().filter(|s| !s.is_connector() && c.ends.iter().all(|e| e.target != Some(s.id))).all(|s| {
        let b = Outline::new(s.outline()).bounds();
        r.windows(2).all(|w| !crosses_interior(w[0], w[1], b))
    })
}

/// The number of crossings between the given routes.
pub fn count_crossings(routes: &[&[Point]]) -> usize {
    let refs: Vec<Option<&[Point]>> = routes.iter().map(|r| Some(*r)).collect();
    compute_jumps(&refs, JumpPolicy::AllHorizontal, 0.0).iter().map(Vec::len).sum()
}

/// lDiagrams `moveShapes` for plain shapes and connectors (no groups), as the engine has it: moves
/// the shapes and lets manual waypoints follow.
pub fn move_shapes(page: &mut Page, ids: &[ShapeId], delta: Vec2) {
    let moved = |id: ShapeId| ids.contains(&id);
    let mut waypoint_moves: Vec<(ShapeId, Vec<Point>)> = Vec::new();
    for c in page.shapes.iter().filter(|s| s.is_connector() && s.has_cell(names::WAYPOINTS)) {
        let mut wps = connector_waypoints(c);
        if wps.is_empty() {
            continue;
        }
        let self_moved = moved(c.id);
        let end_moved: [bool; 2] = std::array::from_fn(|w| {
            let ep = &c.ends[w];
            let target_moved = ep.target.is_some_and(moved);
            if self_moved {
                ep.mode == GlueMode::Free || target_moved
            } else {
                ep.mode != GlueMode::Free && target_moved
            }
        });
        if self_moved || (end_moved[0] && end_moved[1]) {
            for p in &mut wps {
                *p += delta;
            }
        } else if end_moved[0] || end_moved[1] {
            let w = if end_moved[0] { 0 } else { 1 };
            let end = resolve_endpoint(page, c, w);
            let i = if w == 0 { 0 } else { wps.len() - 1 };
            let wp = &mut wps[i];
            let same_y = (end.y - wp.y).abs() < 1e-6;
            let same_x = (end.x - wp.x).abs() < 1e-6;
            if same_y {
                wp.y += delta.y;
            }
            if same_x {
                wp.x += delta.x;
            }
            if !same_x && !same_y {
                continue;
            }
        } else {
            continue;
        }
        waypoint_moves.push((c.id, wps));
    }
    for (id, wps) in waypoint_moves {
        page.shape_mut(id).unwrap().set_value(names::WAYPOINTS, format_waypoints(&wps));
    }
    for &id in ids {
        let s = page.shape_mut(id).unwrap();
        if s.is_connector() {
            for e in s.ends.iter_mut().filter(|e| e.mode == GlueMode::Free) {
                e.point += delta;
            }
        } else {
            let pin = s.pin() + delta;
            s.set_pin(pin);
        }
    }
}
