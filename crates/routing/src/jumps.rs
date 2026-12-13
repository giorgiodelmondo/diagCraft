//! Line jumps at connector crossings, ported from lDiagrams `src/routing/LineJumps.cpp`.

use crate::types::{Jump, JumpPolicy};
use diagcraft_model::kurbo::{Arc, BezPath, Point, Vec2};
use std::f64::consts::PI;

const EPS: f64 = 1e-6;
/// Flattening tolerance of the jump arcs, mm.
const ARC_TOLERANCE: f64 = 1e-3;

struct HSeg {
    route: usize,
    index: usize,
    y: f64,
    x0: f64,
    x1: f64,
}

struct VSeg {
    route: usize,
    x: f64,
    y0: f64,
    y1: f64,
}

fn collect(routes: &[Option<&[Point]>]) -> (Vec<HSeg>, Vec<VSeg>) {
    let (mut hs, mut vs) = (Vec::new(), Vec::new());
    for (r, pts) in routes.iter().enumerate() {
        let Some(pts) = pts else { continue };
        for (k, w) in pts.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if (a.y - b.y).abs() <= EPS && (a.x - b.x).abs() > EPS {
                hs.push(HSeg { route: r, index: k, y: a.y, x0: a.x.min(b.x), x1: a.x.max(b.x) });
            } else if (a.x - b.x).abs() <= EPS && (a.y - b.y).abs() > EPS {
                vs.push(VSeg { route: r, x: a.x, y0: a.y.min(b.y), y1: a.y.max(b.y) });
            }
        }
    }
    vs.sort_by(|a, b| a.x.total_cmp(&b.x));
    (hs, vs)
}

/// Sorts the jumps of one route along it and drops duplicates.
fn sort_along(js: &mut Vec<Jump>, pts: &[Point]) {
    js.sort_by(|a, b| {
        a.segment.cmp(&b.segment).then_with(|| {
            let rightwards = pts[a.segment + 1].x >= pts[a.segment].x;
            if rightwards { a.at.total_cmp(&b.at) } else { b.at.total_cmp(&a.at) }
        })
    });
    js.dedup_by(|b, a| a.segment == b.segment && (a.at - b.at).abs() <= EPS);
}

/// Crossings between orthogonal routes, given back to front (Z order; `None` entries take no
/// part). Returns, for each route, the jumps it has to draw, sorted along the route. Only crossings
/// strictly inside both segments and at least `radius` away from the jumping segment's ends count.
pub fn compute_jumps(routes: &[Option<&[Point]>], policy: JumpPolicy, radius: f64) -> Vec<Vec<Jump>> {
    let mut out: Vec<Vec<Jump>> = vec![Vec::new(); routes.len()];
    let (hs, vs) = collect(routes);
    for h in &hs {
        let (from, to) = (h.x0 + radius, h.x1 - radius);
        if from >= to {
            continue;
        }
        let start = vs.partition_point(|v| v.x <= from);
        for v in vs[start..].iter().take_while(|v| v.x < to) {
            if v.route == h.route || !(h.y > v.y0 + EPS && h.y < v.y1 - EPS) {
                continue;
            }
            if policy == JumpPolicy::LaterOnHorizontal && h.route < v.route {
                continue;
            }
            out[h.route].push(Jump { segment: h.index, at: v.x });
        }
    }
    for (js, pts) in out.iter_mut().zip(routes) {
        if let Some(pts) = pts {
            sort_along(js, pts);
        }
    }
    out
}

/// The path of `route` with semicircular jumps (bulging towards -y, up on screen) on its jumping
/// segments. Jumps closer than 2.5 radii are merged into one wider (elliptical) arc.
///
/// This is how lDiagrams painted connectors (`jumpPath` in `Canvas.cpp` and the AI renderer).
pub fn jump_path(route: &[Point], jumps: &[Jump], radius: f64) -> BezPath {
    let mut path = BezPath::new();
    let Some(&first_pt) = route.first() else { return path };
    path.move_to(first_pt);
    let mut j = 0;
    for (k, w) in route.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let sx = if b.x >= a.x { 1.0 } else { -1.0 };
        while j < jumps.len() && jumps[j].segment == k {
            // Merge jumps that are too close for separate arcs.
            let first = jumps[j].at;
            let mut last_at = first;
            j += 1;
            while j < jumps.len() && jumps[j].segment == k && (jumps[j].at - last_at).abs() < 2.5 * radius {
                last_at = jumps[j].at;
                j += 1;
            }
            let (x0, x1) = (first - sx * radius, last_at + sx * radius);
            path.line_to((x0, a.y));
            // From x0 over the top (-y) to x1: angle π -> 3π/2 -> 2π rightwards, 0 -> -π/2 -> -π
            // leftwards (kurbo angles turn clockwise on screen with y down).
            let (start, sweep) = if sx > 0.0 { (PI, PI) } else { (0.0, -PI) };
            let arc =
                Arc::new(Point::new((x0 + x1) / 2.0, a.y), Vec2::new((x1 - x0).abs() / 2.0, radius), start, sweep, 0.0);
            path.extend(arc.append_iter(ARC_TOLERANCE));
        }
        path.line_to(b);
    }
    path
}
