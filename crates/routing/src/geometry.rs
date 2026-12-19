//! Route geometry helpers, ported from lDiagrams `src/core/Routing.cpp`: the placeholder stub + Z
//! router used as a fallback, and manual segment dragging ("move a connector segment" of VSDX editors).
//!
//! A dragged orthogonal route is stored as its interior vertices in the connector's waypoint cell
//! (`User.ldWaypoints`); the router then keeps those segments and only adapts the end legs to the
//! glued shapes (see [`crate::RouteCache`]).

use diagcraft_model::geom::simplify_polyline;
use diagcraft_model::kurbo::{BezPath, Point, Vec2};
use diagcraft_model::{Page, Shape, names, resolve_end};

pub use diagcraft_model::geom::distance_to_polyline;

/// The `curved` route style: routed like `orthogonal`, drawn as a smooth curve.
pub const CURVED: &str = "curved";

/// Whether `connector` is drawn as a curve.
pub fn is_curved(connector: &Shape) -> bool {
    connector.text_value(names::ROUTE_STYLE) == CURVED
}

/// The smooth curve of a curved connector along `route`: it leaves the first point and reaches
/// the last one along the end segments, and passes through the midpoint of every inner segment
/// (a clamped quadratic B-spline), so the ends keep their direction and the segments stay where
/// they can be dragged.
pub fn curved_path(route: &[Point]) -> BezPath {
    let pts = simplify_polyline(route);
    let mut path = BezPath::new();
    let Some((first, rest)) = pts.split_first() else { return path };
    path.move_to(*first);
    let n = pts.len();
    if n < 3 {
        rest.iter().for_each(|p| path.line_to(*p));
        return path;
    }
    for i in 1..n - 1 {
        let to = if i == n - 2 { pts[n - 1] } else { pts[i].midpoint(pts[i + 1]) };
        path.quad_to(pts[i], to);
    }
    path
}

/// [`curved_path`] as a polyline (for hit-testing and bounds), within `tolerance` mm.
pub fn curved_points(route: &[Point], tolerance: f64) -> Vec<Point> {
    let mut out = Vec::new();
    diagcraft_model::kurbo::flatten(curved_path(route), tolerance, |el| match el {
        diagcraft_model::kurbo::PathEl::MoveTo(p) | diagcraft_model::kurbo::PathEl::LineTo(p) => out.push(p),
        _ => {}
    });
    out
}

/// Options of [`move_route_segment`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SegmentDragOptions {
    /// Stub kept at an end when its end segment is dragged (mm, at most a third of the segment).
    pub jog: f64,
    /// A glued end segment never gets shorter than this nor reverses (mm).
    pub min_end: f64,
    /// Which ends are attached to a shape (clamping applies to those).
    pub glued: [bool; 2],
}

impl Default for SegmentDragOptions {
    fn default() -> Self {
        SegmentDragOptions { jog: 6.0, min_end: 1.0, glued: [true, true] }
    }
}

/// Removes duplicate vertices and vertices lying on the line through their neighbours (also
/// reversals).
pub fn simplify_orthogonal(route: &[Point]) -> Vec<Point> {
    crate::cache::remove_spikes(route)
}

/// The interior vertices of a route: the manual waypoints that reproduce it.
pub fn route_interior_points(route: &[Point]) -> Vec<Point> {
    if route.len() <= 2 { Vec::new() } else { route[1..route.len() - 1].to_vec() }
}

fn axis_normal(n: Vec2) -> Vec2 {
    if n.x.abs() >= n.y.abs() {
        Vec2::new(if n.x >= 0.0 { 1.0 } else { -1.0 }, 0.0)
    } else {
        Vec2::new(0.0, if n.y >= 0.0 { 1.0 } else { -1.0 })
    }
}

/// The route without obstacle avoidance: straight for the `straight` route style, else a 5 mm stub
/// out of each glued end joined by a Z or L. The router's fallback when no obstacle-free route
/// exists.
pub fn route_connector(page: &Page, connector: &Shape) -> Vec<Point> {
    let a = resolve_end(page, connector, 0);
    let b = resolve_end(page, connector, 1);
    if connector.text_value(names::ROUTE_STYLE) == "straight" {
        return vec![a.point, b.point];
    }
    const STUB: f64 = 5.0;
    let na = if a.glued { axis_normal(a.normal) } else { Vec2::ZERO };
    let nb = if b.glued { axis_normal(b.normal) } else { Vec2::ZERO };
    let a1 = a.point + na * STUB;
    let b1 = b.point + nb * STUB;
    let start_horiz = if a.glued { na.x != 0.0 } else { (b1.x - a1.x).abs() >= (b1.y - a1.y).abs() };
    let end_horiz = if b.glued { nb.x != 0.0 } else { start_horiz };
    let mut pts = vec![a.point, a1];
    if start_horiz == end_horiz {
        if start_horiz {
            let mx = (a1.x + b1.x) / 2.0;
            pts.extend([Point::new(mx, a1.y), Point::new(mx, b1.y)]);
        } else {
            let my = (a1.y + b1.y) / 2.0;
            pts.extend([Point::new(a1.x, my), Point::new(b1.x, my)]);
        }
    } else {
        pts.push(if start_horiz { Point::new(b1.x, a1.y) } else { Point::new(a1.x, b1.y) });
    }
    pts.extend([b1, b.point]);
    simplify_polyline(&pts)
}

/// Clamps `coord` so that the glued end segment from `end` to `inner` keeps its direction and at
/// least `min_end` length.
fn clamp_end(coord: f64, end: f64, inner: f64, min_end: f64) -> f64 {
    let d = inner - end;
    if d.abs() <= 1e-9 {
        return coord;
    }
    let s = if d > 0.0 { 1.0 } else { -1.0 };
    if (coord - end) * s < min_end { end + s * min_end } else { coord }
}

/// Moves segment `segment` (`route[segment]` -> `route[segment + 1]`) of the orthogonal polyline
/// `route` perpendicular to itself onto `coord` (y for a horizontal segment, x for a vertical
/// one). The adjacent segments stretch; the endpoints never move: dragging an end segment inserts
/// a jog next to the end. A glued end segment keeps its direction and at least `min_end` length
/// (the drag is clamped). Returns the new simplified polyline (the simplified input when the
/// segment is invalid or diagonal).
pub fn move_route_segment(route: &[Point], segment: usize, coord: f64, opt: &SegmentDragOptions) -> Vec<Point> {
    let pts = simplify_polyline(route);
    let n = pts.len();
    let seg = segment;
    if seg + 1 >= n {
        return pts;
    }
    let (a, b) = (pts[seg], pts[seg + 1]);
    let horizontal = (a.y - b.y).abs() < 1e-9 && (a.x - b.x).abs() > 1e-9;
    let vertical = (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() > 1e-9;
    if !horizontal && !vertical {
        return pts;
    }
    let (first, last) = (seg == 0, seg == n - 2);
    let along = |p: Point| if horizontal { p.y } else { p.x }; // the moved axis

    let mut coord = coord;
    if !first && seg == 1 && opt.glued[0] {
        coord = clamp_end(coord, along(pts[0]), along(a), opt.min_end);
    }
    if !last && seg + 1 == n - 2 && opt.glued[1] {
        coord = clamp_end(coord, along(pts[n - 1]), along(b), opt.min_end);
    }

    let len = (b - a).hypot();
    let jog = opt.jog.min(len / 3.0);
    let dir = (b - a) / len;
    let mut out: Vec<Point> = pts[..seg].to_vec();
    let (mut ma, mut mb) = (a, b);
    if first {
        let j = a + dir * jog;
        out.push(a);
        ma = j;
        out.push(j); // stays: the jog goes from here to the moved copy
    }
    if last {
        mb = b - dir * jog;
    }
    let ia = out.len();
    out.extend([ma, mb]);
    if last {
        out.extend([mb, b]);
    }
    out.extend_from_slice(&pts[seg + 2..]);
    for p in &mut out[ia..ia + 2] {
        if horizontal {
            p.y = coord;
        } else {
            p.x = coord;
        }
    }
    simplify_polyline(&out)
}
