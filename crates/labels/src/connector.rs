//! Connector text on its routed path (C++ `connectorLabelAnchor`, `layoutConnectorLabel`).

use crate::cells;
use crate::estimate_text_size;
use crate::geom::{grown, intersects, overlap_area};
use crate::symbol::{has_symbol_label, symbol_label_rect};
use diagcraft_model::geom::bounds_of;
use diagcraft_model::kurbo::{Point, Rect, Size, Vec2};
use diagcraft_model::{Page, Shape, ShapeId, is_junction};
use std::collections::HashMap;

/// Knockout padding of connector text (mm), horizontal.
const PAD_X: f64 = 0.8;
/// Knockout padding of connector text (mm), vertical.
const PAD_Y: f64 = 0.35;
/// Room between a label moved beside its line and the line (mm).
const GAP: f64 = 0.6;

/// Index of the longest segment of `route` (the first one on ties); `None` with fewer than two
/// points.
pub fn longest_segment(route: &[Point]) -> Option<usize> {
    let mut best = None;
    let mut best_len = -1.0;
    for (i, w) in route.windows(2).enumerate() {
        let len = (w[1] - w[0]).hypot();
        if len > best_len + 1e-9 {
            best_len = len;
            best = Some(i);
        }
    }
    best
}

/// Centre of the longest segment of `route` (VSDX editors put connector text at the path's midpoint; the
/// longest segment keeps it away from the short stubs at the ends). A single point is its own
/// anchor; `None` for an empty route.
pub fn connector_label_anchor(route: &[Point]) -> Option<Point> {
    match longest_segment(route) {
        Some(i) => Some(route[i].midpoint(route[i + 1])),
        None => route.first().copied(),
    }
}

/// The layout of a connector's text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnectorLabel {
    /// Text centre (page mm).
    pub center: Point,
    /// Knockout / text rectangle (page mm), including a small padding.
    pub rect: Rect,
}

/// Layout of a connector's text on its routed path. With `page`, the label slides along the path
/// to avoid other shapes and symbol labels (unless the connector has a manual offset,
/// [`cells::TEXT_OFFSET_X`] / [`cells::TEXT_OFFSET_Y`]). `None` when the connector has no text or
/// the route has fewer than two points.
pub fn layout_connector_label(connector: &Shape, route: &[Point], page: Option<&Page>) -> Option<ConnectorLabel> {
    layout_connector_label_among(connector, route, page, &[])
}

/// The labels of every connector of `page` with text, in page order: each one also keeps off the
/// labels placed before it, so two transitions between the same shapes do not print one label on
/// the other. `route_of` gives a connector's route.
pub fn layout_connector_labels(
    page: &Page,
    route_of: &dyn Fn(&Shape) -> Vec<Point>,
) -> HashMap<ShapeId, ConnectorLabel> {
    let mut out = HashMap::new();
    let mut placed = Vec::new();
    for c in page.shapes.iter().filter(|s| s.is_connector() && !s.text.is_empty()) {
        if let Some(label) = layout_connector_label_among(c, &route_of(c), Some(page), &placed) {
            placed.push(label.rect);
            out.insert(c.id, label);
        }
    }
    out
}

/// [`layout_connector_label`] keeping off the label rectangles `placed` as well.
pub fn layout_connector_label_among(
    connector: &Shape,
    route: &[Point],
    page: Option<&Page>,
    placed: &[Rect],
) -> Option<ConnectorLabel> {
    if connector.text.is_empty() || route.len() < 2 {
        return None;
    }
    let est = estimate_text_size(&connector.text, connector.char_size());
    let size = Size::new(est.width + 2.0 * PAD_X, est.height + 2.0 * PAD_Y);
    let seg = longest_segment(route)?;
    let anchor = route[seg].midpoint(route[seg + 1]);
    if connector.has_cell(cells::TEXT_OFFSET_X) || connector.has_cell(cells::TEXT_OFFSET_Y) {
        let center = Point::new(
            anchor.x + connector.number(cells::TEXT_OFFSET_X),
            anchor.y + connector.number(cells::TEXT_OFFSET_Y),
        );
        return Some(ConnectorLabel { center, rect: Rect::from_center_size(center, size) });
    }
    let label = ConnectorLabel { center: anchor, rect: Rect::from_center_size(anchor, size) };
    let mut obstacles = page.map_or_else(Vec::new, |page| obstacles_near(page, connector, route, size));
    obstacles.extend_from_slice(placed);
    let slid = slide_along(route, seg, size, &obstacles, label);
    Some(beside(route[seg], route[seg + 1], size, &obstacles, slid))
}

/// When `label` still covers an obstacle, the spot beside its segment (`a`-`b`), off the line on
/// either side, that covers less; else `label`.
fn beside(a: Point, b: Point, size: Size, obstacles: &[Rect], label: ConnectorLabel) -> ConnectorLabel {
    let cost = |r: Rect| obstacles.iter().map(|&o| overlap_area(r, o)).sum::<f64>();
    let mut best = cost(label.rect);
    if best <= 1e-9 {
        return label;
    }
    let d = b - a;
    let len = d.hypot();
    if len <= 1e-9 {
        return label;
    }
    let n = Vec2::new(-d.y / len, d.x / len);
    // a whole box off the line (clear of a label of its height centred on it), plus a gap
    let reach = n.x.abs() * size.width + n.y.abs() * size.height + GAP;
    let mut out = label;
    for sign in [-1.0, 1.0] {
        let center = label.center + n * (sign * reach);
        let rect = Rect::from_center_size(center, size);
        let c = cost(rect);
        if c < best - 1e-9 {
            best = c;
            out = ConnectorLabel { center, rect };
        }
    }
    out
}

/// Shape boxes and symbol labels near the path. Connectors are not obstacles (the knockout is
/// meant to sit on lines), nor are junction dots.
fn obstacles_near(page: &Page, connector: &Shape, route: &[Point], size: Size) -> Vec<Rect> {
    let Some(bounds) = bounds_of(route.iter().copied()) else { return Vec::new() };
    let reach = grown(bounds, size.width, size.height);
    let mut out = Vec::new();
    for s in &page.shapes {
        if s.is_connector() || s.id == connector.id || is_junction(s) {
            continue;
        }
        let b = s.box_bounds();
        if intersects(b, reach) {
            out.push(b);
        }
        if has_symbol_label(s)
            && let Some(l) = symbol_label_rect(s)
            && intersects(l, reach)
        {
            out.push(l);
        }
    }
    out
}

/// Samples the path on both sides of the anchor, nearest first, and keeps the least covered
/// position (with a slight preference for the middle).
fn slide_along(route: &[Point], seg: usize, size: Size, obstacles: &[Rect], start: ConnectorLabel) -> ConnectorLabel {
    let cost = |r: Rect| obstacles.iter().map(|&o| overlap_area(r, o)).sum::<f64>();
    let mut best = cost(start.rect);
    let mut out = start;
    if best <= 1e-9 || obstacles.is_empty() {
        return out;
    }
    let path = ArcLength::new(route);
    let total = path.total();
    if total <= 1e-9 {
        return out;
    }
    let a = (path.cum[seg] + path.cum[seg + 1]) / 2.0;
    let step = (total / 60.0).max(1.0);
    for k in 1..=120 {
        let mut any = false;
        for sign in [1.0, -1.0] {
            let d = a + sign * f64::from(k) * step;
            if !(0.0..=total).contains(&d) {
                continue;
            }
            any = true;
            let p = path.point_at(d);
            let r = Rect::from_center_size(p, size);
            let c = cost(r) + 0.01 * f64::from(k) * step;
            if c < best - 1e-9 {
                best = c;
                out = ConnectorLabel { center: p, rect: r };
            }
        }
        if !any {
            break;
        }
    }
    out
}

/// Arc-length parametrisation of a polyline (at least two points).
struct ArcLength<'a> {
    route: &'a [Point],
    /// Cumulative length at each vertex.
    cum: Vec<f64>,
}

impl<'a> ArcLength<'a> {
    fn new(route: &'a [Point]) -> Self {
        let mut cum = Vec::with_capacity(route.len());
        cum.push(0.0);
        let mut acc = 0.0;
        for w in route.windows(2) {
            acc += (w[1] - w[0]).hypot();
            cum.push(acc);
        }
        ArcLength { route, cum }
    }

    fn total(&self) -> f64 {
        self.cum.last().copied().unwrap_or(0.0)
    }

    /// The point at arc length `d` (clamped to the path).
    fn point_at(&self, d: f64) -> Point {
        let d = d.clamp(0.0, self.total());
        let upper = self.cum.partition_point(|&c| c <= d);
        let i = upper.saturating_sub(1).min(self.route.len().saturating_sub(2));
        let len = self.cum[i + 1] - self.cum[i];
        let t = if len > 1e-12 { (d - self.cum[i]) / len } else { 0.0 };
        self.route[i].lerp(self.route[i + 1], t)
    }
}
