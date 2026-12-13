//! Where a connector end glues when it is dropped at a point: a connection point, an automatic
//! anchor, or anywhere on a shape's outline (snapped to its corners and side midpoints). Ported from
//! lDiagrams ui/Canvas.cpp (`glueHit`, `endpointFor`).

use diagcraft_model::geom::Outline;
use diagcraft_model::kurbo::{Point, Shape as _};
use diagcraft_model::{Endpoint, GlueMode, Page, ShapeId, auto_anchors, has_auto_anchors, names};

/// Screen distances of glue, in device points (converted with [`GlueQuery::pixel`]).
const GLUE_PX: f64 = 10.0;
const SNAP_PX: f64 = 8.0;
const ANCHOR_PX: f64 = 12.0;
/// A pin is caught within this many mm even when zoomed far in.
const MIN_PIN_MM: f64 = 0.6;
/// A snap candidate further than this from the outline is not on it (ellipse corners), mm.
const ON_OUTLINE_MM: f64 = 0.05;

/// A shape a connector end would glue to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlueHit {
    pub target: ShapeId,
    /// Perimeter parameter of the point on the outline.
    pub t: f64,
    /// The glue point, page mm.
    pub point: Point,
    /// Snapped to a pin, an anchor, a corner or a side midpoint.
    pub snapped: bool,
    /// A connection point of the target (Pinned glue).
    pub pin: Option<usize>,
    /// Snapped to an automatic anchor (Perimeter glue at its `t`).
    pub anchor: bool,
}

/// How [`glue_hit`] looks for a target.
#[derive(Clone, Copy, Debug)]
pub struct GlueQuery {
    /// The length of one device point in mm (the zoom).
    pub pixel: f64,
    /// Snap to pins, anchors, corners and midpoints (Alt turns it off).
    pub snap: bool,
    /// Offer the automatic anchors of shapes that have them.
    pub auto_anchors: bool,
    /// A shape never glued to (the connector's other end while drawing it).
    pub exclude: Option<ShapeId>,
}

/// The shape a connector end dropped at `p` glues to, the topmost first; `None` over empty space.
/// Groups are skipped (ends glue to their members), so are connectors.
pub fn glue_hit(page: &Page, p: Point, q: &GlueQuery) -> Option<GlueHit> {
    let tolerance = GLUE_PX * q.pixel;
    for s in page.shapes.iter().rev() {
        if s.is_connector() || s.is_group() || Some(s.id) == q.exclude {
            continue;
        }
        let path = s.outline();
        if !path.bounding_box().inflate(tolerance, tolerance).contains(p) {
            continue;
        }
        // connection points (pins) win over perimeter glue
        let pins_only = s.number_or(names::PINS_ONLY, 0.0) != 0.0;
        if (q.snap || pins_only)
            && let Some(hit) = pin_hit(s, p, (SNAP_PX * q.pixel).max(MIN_PIN_MM))
        {
            return Some(hit);
        }
        if pins_only {
            continue; // electrical pins only: no perimeter glue
        }
        // automatic anchors win over free perimeter glue
        if q.snap
            && q.auto_anchors
            && has_auto_anchors(s)
            && let Some(hit) = anchor_hit(s, p, ANCHOR_PX * q.pixel)
        {
            return Some(hit);
        }
        let outline = Outline::new(path.clone());
        let (t, d) = outline.nearest_t(p);
        if !path.contains(p) && d > tolerance {
            continue;
        }
        let mut hit = GlueHit { target: s.id, t, point: outline.point_at(t), snapped: false, pin: None, anchor: false };
        if q.snap {
            snap_to_box(s, &outline, &mut hit, SNAP_PX * q.pixel);
        }
        return Some(hit);
    }
    None
}

fn pin_hit(s: &diagcraft_model::Shape, p: Point, reach: f64) -> Option<GlueHit> {
    let mut best: Option<(usize, Point)> = None;
    let mut best_d = reach;
    for k in 0..s.connections.len() {
        let cp = s.connection_point_on_page(k);
        let d = (cp - p).hypot();
        if d <= best_d {
            best_d = d;
            best = Some((k, cp));
        }
    }
    best.map(|(k, cp)| GlueHit { target: s.id, t: 0.0, point: cp, snapped: true, pin: Some(k), anchor: false })
}

fn anchor_hit(s: &diagcraft_model::Shape, p: Point, reach: f64) -> Option<GlueHit> {
    let mut best = None;
    let mut best_d = reach;
    for a in auto_anchors(s) {
        let d = (a.point - p).hypot();
        if d <= best_d {
            best_d = d;
            best = Some(GlueHit { target: s.id, t: a.t, point: a.point, snapped: true, pin: None, anchor: true });
        }
    }
    best
}

/// Moves the hit to the nearest corner or side midpoint of the shape's box within `reach` mm,
/// when that point lies on the outline.
fn snap_to_box(s: &diagcraft_model::Shape, outline: &Outline, hit: &mut GlueHit, reach: f64) {
    let r = s.local_rect();
    let m = s.rotation();
    let (cx, cy) = (r.center().x, r.center().y);
    let candidates =
        [(r.x0, r.y0), (cx, r.y0), (r.x1, r.y0), (r.x1, cy), (r.x1, r.y1), (cx, r.y1), (r.x0, r.y1), (r.x0, cy)];
    let projected = hit.point;
    let mut best = reach;
    for (x, y) in candidates {
        let (tc, dc) = outline.nearest_t(m * Point::new(x, y));
        if dc > ON_OUTLINE_MM {
            continue;
        }
        let pc = outline.point_at(tc);
        let d = (pc - projected).hypot();
        if d <= best {
            best = d;
            hit.t = tc;
            hit.point = pc;
            hit.snapped = true;
        }
    }
}

/// The connector end for a drop at `p` on `hit`: free at `p` without one, Pinned on a pin, else
/// Dynamic (`dynamic`: Shift, or an AutoConnect drag) or Perimeter at the hit's point.
pub fn endpoint_for(hit: Option<&GlueHit>, p: Point, dynamic: bool) -> Endpoint {
    let Some(hit) = hit else {
        return Endpoint { mode: GlueMode::Free, target: None, t: 0.0, point: p, pin: None };
    };
    let mode = match hit.pin {
        Some(_) => GlueMode::Pinned,
        None if dynamic => GlueMode::Dynamic,
        None => GlueMode::Perimeter,
    };
    Endpoint {
        mode,
        target: Some(hit.target),
        t: if hit.pin.is_some() { 0.0 } else { hit.t },
        point: hit.point,
        pin: hit.pin,
    }
}
