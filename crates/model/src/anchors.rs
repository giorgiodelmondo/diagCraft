//! Automatic anchor points: magnetic glue targets on shapes without connection points. Snapping to
//! one produces ordinary Perimeter glue at `t`, so it needs no model concept of its own.
//!
//! - Ellipse: 8 points at 45° steps on the outline.
//! - Rectangle-like: corners and side midpoints.
//! - General outline: every vertex plus the midpoint of each straight segment (collinear runs merged).

use crate::cell::names;
use crate::geom::Outline;
use crate::glue::is_routing_point_node;
use crate::shape::{Shape, ShapeKind};
use kurbo::{PathEl, Point, Vec2};
use std::f64::consts::PI;

/// An automatic anchor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoAnchor {
    /// Page position, on the outline.
    pub point: Point,
    /// Perimeter parameter of `point`.
    pub t: f64,
}

/// Whether `s` exposes auto anchors: not a connector or group, no connection points, not pins-only,
/// not a schematic point node.
pub fn has_auto_anchors(s: &Shape) -> bool {
    !s.is_connector()
        && !s.is_group()
        && s.connections.is_empty()
        && s.number(names::PINS_ONLY) == 0.0
        && !is_routing_point_node(s)
}

#[derive(Clone, Copy)]
struct Segment {
    a: Point,
    b: Point,
    line: bool,
}

/// Segments of the first subpath (curves keep only their end points).
fn first_subpath(path: &kurbo::BezPath) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut cur = Point::ZERO;
    let mut start = Point::ZERO;
    let mut started = false;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if started {
                    break;
                }
                started = true;
                cur = p;
                start = p;
            }
            PathEl::LineTo(p) => {
                out.push(Segment { a: cur, b: p, line: true });
                cur = p;
            }
            PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => {
                out.push(Segment { a: cur, b: p, line: false });
                cur = p;
            }
            PathEl::ClosePath => {}
        }
    }
    if started && (cur - start).hypot() > 1e-9 {
        out.push(Segment { a: cur, b: start, line: true }); // implicit close
    }
    out
}

fn collinear(s: &Segment, n: &Segment) -> bool {
    if !s.line || !n.line {
        return false;
    }
    let d1 = s.b - s.a;
    let d2 = n.b - n.a;
    let (l1, l2) = (d1.hypot(), d2.hypot());
    if l1 < 1e-9 || l2 < 1e-9 {
        return true;
    }
    let cross = d1.cross(d2) / (l1 * l2);
    cross.abs() < 1e-6 && d1.dot(d2) > 0.0
}

/// The anchors of `s`; empty when it has none.
pub fn auto_anchors(s: &Shape) -> Vec<AutoAnchor> {
    if !has_auto_anchors(s) {
        return Vec::new();
    }
    let outline = Outline::new(s.outline());
    if outline.is_empty() {
        return Vec::new();
    }
    let mut points = Vec::new();
    if s.kind == ShapeKind::Ellipse {
        let r = s.local_rect();
        let tr = s.rotation();
        for k in 0..8 {
            let a = f64::from(k) * PI / 4.0;
            points.push(tr * (r.center() + Vec2::new(r.width() / 2.0 * a.cos(), -r.height() / 2.0 * a.sin())));
        }
    } else {
        let segs: Vec<Segment> =
            first_subpath(outline.path()).into_iter().filter(|g| (g.b - g.a).hypot() >= 1e-9).collect();
        let mut merged: Vec<Segment> = Vec::new();
        for g in segs {
            match merged.last_mut() {
                Some(last) if collinear(last, &g) => last.b = g.b,
                _ => merged.push(g),
            }
        }
        if merged.len() > 1
            && let (Some(&last), Some(&first)) = (merged.last(), merged.first())
            && collinear(&last, &first)
        {
            merged[0].a = last.a;
            merged.pop();
        }
        for g in &merged {
            points.push(g.a);
            if g.line {
                points.push(g.a.midpoint(g.b));
            }
        }
    }
    let mut out: Vec<AutoAnchor> = Vec::new();
    for p in points {
        if out.iter().any(|a| (a.point - p).hypot() < 1e-6) {
            continue;
        }
        let (t, _) = outline.nearest_t(p);
        out.push(AutoAnchor { point: outline.point_at(t), t });
    }
    out
}
