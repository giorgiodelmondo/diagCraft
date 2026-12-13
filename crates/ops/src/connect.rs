//! Connectors between shapes, pins and free points.

use crate::pins::{pinned_endpoint, resolve_pin};
use crate::shapes::{ShapeProps, apply_props};
use diagcraft_model::geom::wrap;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Endpoint, GlueMode, Outline, Page, Shape, ShapeId, ShapeKind, names};

/// A connector end glued to a shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeEnd {
    pub id: ShapeId,
    /// A pin by name, number or 1-based index ([`resolve_pin`]).
    pub pin: Option<String>,
    /// Glue of a plain shape: `Dynamic` (default; the router picks the side) or `Perimeter` (fixed
    /// at `t`). Shapes that accept pins only (library symbols) always glue to a pin: the given one,
    /// else the nearest free one.
    pub glue: Option<GlueMode>,
    /// Perimeter parameter 0..1 along the outline, clockwise from the top centre; `None` = the point
    /// facing the other end.
    pub t: Option<f64>,
}

impl ShapeEnd {
    /// Glued to `id` with the default glue.
    pub fn new(id: ShapeId) -> Self {
        ShapeEnd { id, pin: None, glue: None, t: None }
    }

    /// Glued to pin `pin` of `id`.
    pub fn pin(id: ShapeId, pin: impl Into<String>) -> Self {
        ShapeEnd { pin: Some(pin.into()), ..ShapeEnd::new(id) }
    }
}

/// One end of a connector.
#[derive(Clone, Debug, PartialEq)]
pub enum EndSpec {
    /// A free end, page mm.
    Point(Point),
    Shape(ShapeEnd),
}

/// Options of [`connector`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConnectOptions {
    /// `orthogonal` (the default of new connectors), `straight`, `curved`, ...
    pub route: Option<String>,
    /// Arrow head at the begin: 0 none, 1 the default head (other values: Visio arrow styles).
    pub begin_arrow: Option<i32>,
    /// Arrow head at the end.
    pub end_arrow: Option<i32>,
    pub props: ShapeProps,
}

/// The shape `end` names on `page`, checked to accept glue.
fn glue_target<'a>(page: &'a Page, end: &ShapeEnd) -> Result<&'a Shape, String> {
    let t = page.shape(end.id).ok_or_else(|| format!("shape {} is not on this page", end.id))?;
    if t.is_connector() {
        return Err("cannot glue to a connector; glue to shapes only".to_owned());
    }
    Ok(t)
}

/// The pins of `id` already holding a pinned connector end.
fn used_pins(page: &Page, id: ShapeId) -> Vec<usize> {
    page.connectors_glued_to(id)
        .flat_map(|c| c.ends.iter())
        .filter(|e| e.mode == GlueMode::Pinned && e.target == Some(id))
        .filter_map(|e| e.pin)
        .collect()
}

/// The pin of `t` nearest to `towards`, preferring pins without a wire.
fn nearest_pin(page: &Page, t: &Shape, towards: Point) -> usize {
    let used = used_pins(page, t.id);
    let nearest = |free_only: bool| {
        (0..t.connections.len())
            .filter(|i| !free_only || !used.contains(i))
            .map(|i| (i, t.connection_point_on_page(i).distance(towards)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    nearest(true).or_else(|| nearest(false)).unwrap_or(0)
}

/// The endpoint `spec` gives on `page`; `towards` is the other end (for the nearest pin and the
/// perimeter point facing it). Also for re-gluing one end of an existing connector.
pub fn endpoint_for(page: &Page, spec: &EndSpec, towards: Point) -> Result<Endpoint, String> {
    let end = match spec {
        EndSpec::Point(p) if p.x.is_finite() && p.y.is_finite() => return Ok(Endpoint::free(*p)),
        EndSpec::Point(_) => return Err("a free end needs finite x and y".to_owned()),
        EndSpec::Shape(end) => end,
    };
    let t = glue_target(page, end)?;
    if let Some(pin) = &end.pin {
        return resolve_pin(t, pin).map(|i| pinned_endpoint(t, i));
    }
    let pins_only = t.number(names::PINS_ONLY) != 0.0 && !t.connections.is_empty();
    if pins_only || (end.glue == Some(GlueMode::Pinned) && !t.connections.is_empty()) {
        return Ok(pinned_endpoint(t, nearest_pin(page, t, towards)));
    }
    let mut ep = Endpoint { target: Some(t.id), ..Endpoint::default() };
    if end.glue == Some(GlueMode::Perimeter) {
        let outline = Outline::new(t.outline());
        ep.mode = GlueMode::Perimeter;
        ep.t = match end.t {
            Some(v) if v.is_finite() => wrap(v),
            Some(_) => return Err("t must be a finite number".to_owned()),
            None => outline.nearest_t(towards).0,
        };
        ep.point = outline.point_at(ep.t);
    } else {
        ep.mode = GlueMode::Dynamic;
        ep.point = t.pin();
    }
    Ok(ep)
}

/// The centre of an end: the shape's pin or the free point.
fn centre_of(page: &Page, spec: &EndSpec) -> Point {
    match spec {
        EndSpec::Point(p) => *p,
        EndSpec::Shape(end) => page.shape(end.id).filter(|s| !s.is_connector()).map_or(Point::ZERO, Shape::pin),
    }
}

/// A new connector on `page` from `from` to `to`. Not inserted: the caller adds it. Errors name the
/// end (`from: …`, `to: …`).
pub fn connector(page: &Page, from: &EndSpec, to: &EndSpec, options: &ConnectOptions) -> Result<Shape, String> {
    let (ca, cb) = (centre_of(page, from), centre_of(page, to));
    let begin = endpoint_for(page, from, cb).map_err(|e| format!("from: {e}"))?;
    let begin_at = if begin.mode == GlueMode::Pinned { begin.point } else { ca };
    let end = endpoint_for(page, to, begin_at).map_err(|e| format!("to: {e}"))?;
    if begin.mode == GlueMode::Pinned
        && end.mode == GlueMode::Pinned
        && begin.target == end.target
        && begin.pin == end.pin
    {
        return Err("both ends are the same pin".to_owned());
    }
    let mid = begin.point.midpoint(end.point);
    let mut c = Shape::create(ShapeKind::Connector, mid, Size::new(begin.point.distance(end.point), 0.0));
    c.ends = [begin, end];
    if let Some(route) = &options.route {
        c.set_value(names::ROUTE_STYLE, route.as_str());
    }
    if let Some(arrow) = options.begin_arrow {
        c.set_value(names::BEGIN_ARROW, arrow);
    }
    if let Some(arrow) = options.end_arrow {
        c.set_value(names::END_ARROW, arrow);
    }
    apply_props(&mut c, &options.props)?;
    Ok(c)
}
