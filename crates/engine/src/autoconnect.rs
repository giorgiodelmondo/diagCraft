//! AutoConnect (the blue arrows around a hovered shape) and "drop a shape on a connector to split it",
//! as plain model functions. Ported from lDiagrams commands/AutoConnect.{h,cpp}.
//!
//!  * AutoConnect: clicking an arrow connects the shape to the nearest aligned shape in that direction
//!    ([`find_neighbor`]) or, when there is none, places a copy of the shape at [`placement_center`]
//!    and connects the two with a dynamic connector ([`make_connector`]).
//!  * Split: a 2-D shape dropped on a connector A -> B splits it into A -> shape and shape -> B
//!    ([`split_connector`]).

use diagcraft_model::geom::{distance_to_polyline, map_rect};
use diagcraft_model::kurbo::{Point, Rect, Size, Vec2};
use diagcraft_model::{Endpoint, GlueMode, Page, Shape, ShapeId, ShapeKind, is_junction, names};
use std::collections::HashMap;

/// A side of a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Right,
    Down,
    Left,
}

impl Direction {
    pub const ALL: [Direction; 4] = [Direction::Up, Direction::Right, Direction::Down, Direction::Left];

    /// The unit vector of the direction, page coordinates (y down).
    pub fn vector(self) -> Vec2 {
        match self {
            Direction::Up => Vec2::new(0.0, -1.0),
            Direction::Right => Vec2::new(1.0, 0.0),
            Direction::Down => Vec2::new(0.0, 1.0),
            Direction::Left => Vec2::new(-1.0, 0.0),
        }
    }
}

/// The gap between the source shape and a new one, mm.
pub const DEFAULT_SPACING: f64 = 20.0;
/// The largest gap to an existing shape that gets connected, mm.
pub const NEIGHBOR_RANGE: f64 = 80.0;

/// Cells a connector's second half does not inherit when it is split: its route and text placement.
const SPLIT_DROPS: [&str; 9] = [
    names::WAYPOINTS,
    "User.ldTxtDX",
    "User.ldTxtDY",
    "TxtPinX",
    "TxtPinY",
    "TxtWidth",
    "TxtHeight",
    "TxtLocPinX",
    "TxtLocPinY",
];

/// A box seen from a direction: its near and far edges along it (growing in it) and its range across.
struct Span {
    near: f64,
    far: f64,
    lo: f64,
    hi: f64,
}

impl Span {
    fn of(r: Rect, d: Direction) -> Span {
        match d {
            Direction::Right => Span { near: r.x0, far: r.x1, lo: r.y0, hi: r.y1 },
            Direction::Left => Span { near: -r.x1, far: -r.x0, lo: r.y0, hi: r.y1 },
            Direction::Down => Span { near: r.y0, far: r.y1, lo: r.x0, hi: r.x1 },
            Direction::Up => Span { near: -r.y1, far: -r.y0, lo: r.x0, hi: r.x1 },
        }
    }

    fn mid(&self) -> f64 {
        (self.lo + self.hi) / 2.0
    }
}

/// The axis-aligned page bounds of a 2-D shape, rotation included.
pub fn shape_box(s: &Shape) -> Rect {
    map_rect(s.rotation(), s.local_rect())
}

fn is_top_level(s: &Shape) -> bool {
    s.parent_group_id().is_none()
}

/// Whether `s` shows AutoConnect arrows, can be connected to and splits connectors: a top-level 2-D
/// shape (no connector, group member, schematic junction, text shape or pins-only symbol).
pub fn is_auto_connectable(s: &Shape) -> bool {
    if s.is_connector() || s.kind == ShapeKind::Text || !is_top_level(s) || is_junction(s) {
        return false;
    }
    if s.number_or(names::PINS_ONLY, 0.0) != 0.0 {
        return false; // electrical pins: wire them
    }
    let size = s.size();
    size.width > 0.0 && size.height > 0.0
}

/// The nearest auto-connectable shape in direction `d` of `source` that is aligned with it (one box
/// contains the other's centre line across `d`) and at most `range` mm away (gap between the boxes).
pub fn find_neighbor(page: &Page, source: ShapeId, d: Direction, range: f64) -> Option<ShapeId> {
    let a = Span::of(shape_box(page.shape(source)?), d);
    let mut best: Option<(ShapeId, f64, f64)> = None;
    for s in page.shapes.iter().filter(|s| s.id != source && is_auto_connectable(s)) {
        let b = Span::of(shape_box(s), d);
        if b.near < a.far - 1e-6 {
            continue; // not (entirely) ahead
        }
        let gap = b.near - a.far;
        let aligned = (b.lo <= a.mid() && a.mid() <= b.hi) || (a.lo <= b.mid() && b.mid() <= a.hi);
        if gap > range || !aligned {
            continue;
        }
        let off = (b.mid() - a.mid()).abs();
        let better = best.is_none_or(|(_, g, o)| gap < g - 1e-9 || ((gap - g).abs() <= 1e-9 && off < o));
        if better {
            best = Some((s.id, gap, off));
        }
    }
    best.map(|(id, _, _)| id)
}

/// The centre for a new shape of `size` next to `source` in direction `d`, `spacing` mm away and
/// centred on it across `d`; further out, in steps of the size plus the spacing, while that box
/// overlaps a shape (at most 20 steps). `None` without the source.
pub fn placement_center(page: &Page, source: ShapeId, size: Size, d: Direction, spacing: f64) -> Option<Point> {
    let b = shape_box(page.shape(source)?);
    let v = d.vector();
    let horizontal = v.y == 0.0;
    let along = if horizontal { size.width } else { size.height };
    let half = if horizontal { b.width() } else { b.height() } / 2.0;
    let mut c = b.center() + v * (half + spacing + along / 2.0);
    let overlaps = |c: Point| {
        let probe = Rect::from_center_size(c, size).inflate(1.0, 1.0);
        page.shapes.iter().filter(|s| !s.is_connector() && is_top_level(s)).any(|s| touches(shape_box(s), probe))
    };
    for _ in 0..20 {
        if !overlaps(c) {
            break;
        }
        c += v * (along + spacing);
    }
    Some(c)
}

/// Whether two rectangles overlap, touching edges excluded (Qt's `QRectF::intersects`).
fn touches(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

fn dynamic_end(to: &Shape) -> Endpoint {
    Endpoint { mode: GlueMode::Dynamic, target: Some(to.id), t: 0.0, point: to.pin(), pin: None }
}

/// A dynamic connector (the default connector style, Dynamic glue at both ends) from `from` to `to`.
pub fn make_connector(from: &Shape, to: &Shape) -> Shape {
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    c.ends = [dynamic_end(from), dynamic_end(to)];
    c
}

/// The connector whose route (`routes`, page mm) passes within `tolerance` mm of `p`, the nearest
/// winning; connectors glued to `exclude` (a dropped shape) are left out.
pub fn connector_at(
    page: &Page,
    routes: &HashMap<ShapeId, Vec<Point>>,
    p: Point,
    tolerance: f64,
    exclude: Option<ShapeId>,
) -> Option<ShapeId> {
    let mut best = None;
    let mut best_d = tolerance;
    for s in page.shapes.iter().filter(|s| s.is_connector()) {
        if exclude.is_some() && s.ends.iter().any(|e| e.target == exclude) {
            continue;
        }
        let Some(route) = routes.get(&s.id).filter(|r| r.len() >= 2) else { continue };
        let Some(bb) = diagcraft_model::geom::bounds_of(route.iter().copied()) else { continue };
        if !bb.inflate(tolerance, tolerance).contains(p) {
            continue;
        }
        let d = distance_to_polyline(route, p);
        if d <= best_d {
            best_d = d;
            best = Some(s.id);
        }
    }
    best
}

/// Splits `connector` (A -> B) at `shape`: it becomes A -> shape (keeping its id, style, arrows and
/// text; manual waypoints are dropped) and a copy with its style becomes shape -> B (new id, no text,
/// right above it). The ends on `shape` are Dynamic. Returns the second connector's id; `None` when
/// nothing was done (unknown ids, not a connector and a 2-D shape, or already glued to the shape).
pub fn split_connector(page: &mut Page, connector: ShapeId, shape: ShapeId) -> Option<ShapeId> {
    let glued = dynamic_end(page.shape(shape).filter(|s| !s.is_connector())?);
    let c = page.shape(connector).filter(|c| c.is_connector())?;
    if c.ends.iter().any(|e| e.target == Some(shape)) {
        return None;
    }
    let mut second = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    second.cells = c.cells.clone();
    for name in SPLIT_DROPS {
        second.remove_cell(name);
    }
    second.ends = [glued, c.ends[1]];
    let index = page.index_of(connector).map(|i| i + 1);
    let c = page.shape_mut(connector)?;
    c.ends[1] = glued;
    c.remove_cell(names::WAYPOINTS);
    Some(page.insert(second, index))
}
