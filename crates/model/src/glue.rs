//! Connector ends: where a glued end sits and which way it leaves; manual waypoints.

use crate::cell::{format_number, names};
use crate::geom::Outline;
use crate::page::Page;
use crate::shape::{Endpoint, GlueMode, Shape};
use kurbo::{Point, Vec2};

/// A resolved connector end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    /// Page position.
    pub point: Point,
    /// Leaving direction (unit) when glued; zero when free.
    pub normal: Vec2,
    /// Whether the end is glued to an existing shape.
    pub glued: bool,
}

fn reference_point(page: &Page, ep: &Endpoint) -> Point {
    let Some(target) = ep.target.and_then(|id| page.shape(id)) else { return ep.point };
    match ep.mode {
        GlueMode::Perimeter => Outline::new(target.outline()).point_at(ep.t),
        GlueMode::Dynamic => target.pin(),
        GlueMode::Pinned => target.connection_point_on_page(ep.pin.unwrap_or(usize::MAX)),
        GlueMode::Free => ep.point,
    }
}

/// Resolves end `which` (0 begin, 1 end) of `connector` on `page`.
pub fn resolve_end(page: &Page, connector: &Shape, which: usize) -> Resolved {
    let ep = &connector.ends[which & 1];
    let free = Resolved { point: ep.point, normal: Vec2::ZERO, glued: false };
    if ep.mode == GlueMode::Free {
        return free;
    }
    let Some(target) = ep.target.and_then(|id| page.shape(id)) else { return free };
    if ep.mode == GlueMode::Pinned {
        let (point, normal, _) = connection_point_attachment(target, ep.pin.unwrap_or(usize::MAX));
        return Resolved { point, normal, glued: true };
    }
    let outline = Outline::new(target.outline());
    let t = if ep.mode == GlueMode::Dynamic {
        outline.nearest_t(reference_point(page, &connector.ends[1 - (which & 1)])).0
    } else {
        ep.t
    };
    Resolved { point: outline.point_at(t), normal: outline.outward_normal(t), glued: true }
}

/// The page position of end `which` of `connector`.
pub fn resolve_endpoint(page: &Page, connector: &Shape, which: usize) -> Point {
    resolve_end(page, connector, which).point
}

/// Page position and leaving direction (unit) of connection point `pin` of `target`: the point's own
/// direction when it has one, else the outward normal of the nearest side of the shape box. The
/// flag is false (and the position the pin) when the index is out of range.
pub fn connection_point_attachment(target: &Shape, pin: usize) -> (Point, Vec2, bool) {
    let cp = target.connections.get(pin);
    let valid = cp.is_some();
    let p = target.connection_point_on_page(pin);
    let m = target.local_to_page();
    let mut d = Vec2::ZERO;
    if let Some(cp) = cp
        && cp.dir.hypot() > 0.0
    {
        d = (m * (cp.pos + cp.dir)) - (m * cp.pos);
    }
    if d.hypot() < 1e-9 {
        // No own direction: leave through the nearest side of the unrotated shape box.
        let r = target.local_rect();
        let rot = target.rotation();
        let q = rot.inverse() * p;
        let (dl, dr) = ((q.x - r.x0).abs(), (r.x1 - q.x).abs());
        let (dt, db) = ((q.y - r.y0).abs(), (r.y1 - q.y).abs());
        let best = dl.min(dr).min(dt).min(db);
        let local = if best == dl {
            Vec2::new(-1.0, 0.0)
        } else if best == dr {
            Vec2::new(1.0, 0.0)
        } else if best == dt {
            Vec2::new(0.0, -1.0)
        } else {
            Vec2::new(0.0, 1.0)
        };
        d = (rot * (p + local)) - (rot * p);
    }
    let len = d.hypot();
    (p, if len > 1e-12 { d / len } else { Vec2::new(1.0, 0.0) }, valid)
}

/// Parses waypoints `x1,y1;x2,y2;...`, skipping malformed entries.
pub fn parse_waypoints(text: &str) -> Vec<Point> {
    text.split(';')
        .filter(|part| !part.is_empty())
        .filter_map(|part| {
            let (x, y) = part.split_once(',')?;
            if y.contains(',') {
                return None;
            }
            let x: f64 = x.trim().parse().ok()?;
            let y: f64 = y.trim().parse().ok()?;
            (x.is_finite() && y.is_finite()).then(|| Point::new(x, y))
        })
        .collect()
}

/// Formats waypoints as `x1,y1;x2,y2;...` with 10 significant digits.
pub fn format_waypoints(points: &[Point]) -> String {
    points.iter().map(|p| format!("{},{}", sig10(p.x), sig10(p.y))).collect::<Vec<_>>().join(";")
}

fn sig10(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return format_number(v);
    }
    let digits = 9 - v.abs().log10().floor() as i32;
    let scale = 10f64.powi(digits);
    format_number((v * scale).round() / scale)
}

/// The manual waypoints of a connector.
pub fn connector_waypoints(connector: &Shape) -> Vec<Point> {
    connector.value(names::WAYPOINTS).map(|v| parse_waypoints(&v.to_text())).unwrap_or_default()
}

/// Whether `s` is a schematic junction node.
pub fn is_junction(s: &Shape) -> bool {
    !s.is_connector() && s.text_value(names::NET_ROLE) == "junction"
}

/// Point-like schematic nodes the router does not treat as obstacles: junctions and bus entries.
pub fn is_routing_point_node(s: &Shape) -> bool {
    !s.is_connector() && matches!(s.text_value(names::NET_ROLE).as_str(), "junction" | "busentry")
}
