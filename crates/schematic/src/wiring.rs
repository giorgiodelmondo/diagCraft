//! Schematic wire editing: wires, buses, T-junctions.
//!
//! T-junction design: a wire end never glues onto another wire directly. Instead the target wire is
//! split at the drop point into two wires that, together with the new wire, are Pinned to a tiny
//! junction node shape (`User.ldNetRole = junction`, one connection point, not a routing obstacle,
//! wires leave it in any direction). Connectivity therefore stays a plain shape/pin graph, it
//! round-trips through every format that keeps glue, and moving the junction drags its wires along.

use crate::cells;
use crate::net_model::NetModel;
use crate::roles::{Role, is_bus, net_role};
use diagcraft_model::geom::distance_to_polyline;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{
    Color, ConnectionPoint, Endpoint, GeomRowType, GeometryRow, GeometrySection, GlueMode, Page, Shape, ShapeId,
    ShapeKind, connector_waypoints, format_waypoints, names, resolve_endpoint,
};
use diagcraft_routing::{RouteCache, RouterOptions};

/// Wire colour.
pub const WIRE_COLOR: Color = Color::rgb(0x1a, 0x6b, 0x3c);
/// Bus colour.
pub const BUS_COLOR: Color = Color::rgb(0x1f, 0x4f, 0x9f);
/// Wire line weight, mm.
pub const WIRE_WEIGHT: f64 = 0.25;
/// Bus line weight, mm.
pub const BUS_WEIGHT: f64 = 0.8;
/// Junction node size, mm (the dot is drawn by the schematic overlay).
pub const JUNCTION_SIZE: f64 = 1.0;
/// A drop this close (mm) to a wire end attaches to that end instead of splitting the wire.
pub const END_TOLERANCE: f64 = 0.5;

/// A new wire (or bus) connector with the schematic style and cells; ends at the origin.
pub fn make_wire(bus: bool) -> Shape {
    let mut w = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    w.set_value(names::END_ARROW, 0);
    w.set_value(names::BEGIN_ARROW, 0);
    w.set_value(names::LINE_COLOR, (if bus { BUS_COLOR } else { WIRE_COLOR }).to_string());
    w.set_value(names::LINE_WEIGHT, if bus { BUS_WEIGHT } else { WIRE_WEIGHT });
    w.set_value(cells::WIRE, 1);
    if bus {
        w.set_value(cells::BUS, 1);
    }
    w
}

/// A junction node centred at `at` (page mm): a small filled dot, one connection point at its
/// centre, `User.ldNetRole = junction`.
pub fn make_junction(at: Point, color: Color) -> Shape {
    let d = JUNCTION_SIZE;
    let mut j = Shape::new(ShapeKind::Path);
    j.set_pin(at);
    j.set_size(Size::new(d, d));
    j.set_value(names::ANGLE, 0.0);
    let r = d / 2.0;
    let row = GeometryRow::with_abcd(GeomRowType::Ellipse, r, r, r + 0.45, r, r, r + 0.45);
    j.geometry = vec![GeometrySection { rows: vec![row], ..GeometrySection::default() }];
    j.ref_size = Size::new(d, d);
    j.connections = vec![ConnectionPoint { pos: Point::new(r, r), kind: 2, ..ConnectionPoint::default() }];
    j.set_value(names::FILL_FOREGND, color.to_string());
    j.set_value(names::FILL_PATTERN, 1);
    j.set_value(names::LINE_COLOR, color.to_string());
    j.set_value(names::LINE_PATTERN, 0);
    j.set_value(names::LINE_WEIGHT, 0.0);
    j.set_value(names::PINS_ONLY, 1);
    j.set_value(names::NET_ROLE, Role::Junction.name());
    j
}

/// One end of a new wire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WireEnd {
    /// Glue target (Pinned to a pin / junction) or a free point.
    pub endpoint: Endpoint,
    /// Attach onto this wire at `endpoint.point` (T-junction).
    pub on_wire: Option<ShapeId>,
    /// The current route of `on_wire` (page mm); empty = computed here.
    pub wire_route: Vec<Point>,
}

/// A wire to add.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WireSpec {
    pub ends: [WireEnd; 2],
    /// User-placed bends (page mm), see `User.ldWaypoints`.
    pub waypoints: Vec<Point>,
    pub bus: bool,
    /// Optional `User.ldNet` hint for the new wire (see [`net_hint_for`]).
    pub net_hint: String,
}

impl WireSpec {
    /// A wire from `a` to `b` (no T-junctions).
    pub fn between(a: Endpoint, b: Endpoint) -> Self {
        WireSpec {
            ends: [WireEnd { endpoint: a, ..WireEnd::default() }, WireEnd { endpoint: b, ..WireEnd::default() }],
            ..WireSpec::default()
        }
    }

    /// Whether the wire would be a point: two free ends at the same place, no waypoints, no wire
    /// to attach to (the wire tool drops it).
    pub fn is_degenerate(&self) -> bool {
        let [a, b] = &self.ends;
        a.endpoint.mode == GlueMode::Free
            && b.endpoint.mode == GlueMode::Free
            && a.on_wire.is_none()
            && b.on_wire.is_none()
            && self.waypoints.is_empty()
            && (a.endpoint.point - b.endpoint.point).hypot() < 1e-6
    }
}

/// The automatic name of the net a new (non-bus) wire extends, to store as its hint: the first
/// end on a wire or pin of an unnamed net. After [`add_wire`] and a model update, a wire without a
/// hint takes the name of its own net when that is automatic (the editor sets `User.ldNet`).
pub fn net_hint_for(nets: &NetModel, page: usize, spec: &WireSpec) -> Option<String> {
    if spec.bus {
        return None;
    }
    spec.ends.iter().find_map(|e| {
        let net = match e.on_wire {
            Some(w) => nets.net_of_wire(page, w),
            None if e.endpoint.mode == GlueMode::Pinned => {
                e.endpoint.target.zip(e.endpoint.pin).and_then(|(t, p)| nets.net_of_pin(page, t, p))
            }
            None => None,
        };
        net.filter(|n| !n.named).map(|n| n.name.clone())
    })
}

/// The nearest point of `route` to `p` and its arc-length position along the route.
pub fn nearest_on_route(route: &[Point], p: Point) -> (Point, f64) {
    let Some(&first) = route.first() else { return (p, 0.0) };
    let (mut best, mut best_d, mut best_arc, mut acc) = (first, f64::INFINITY, 0.0, 0.0);
    for w in route.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let len2 = ab.dot(ab);
        let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
        let q = a + ab * t;
        let d = (p - q).hypot();
        if d < best_d - 1e-12 {
            best_d = d;
            best = q;
            best_arc = acc + len2.sqrt() * t;
        }
        acc += len2.sqrt();
    }
    (best, best_arc)
}

fn route_cache(page: &Page) -> RouteCache {
    let mut cache = RouteCache::new(RouterOptions::default());
    cache.update(page);
    cache
}

fn route_in(cache: &RouteCache, page: &Page, wire: ShapeId) -> Vec<Point> {
    if let Some(r) = cache.route(wire).filter(|r| r.points.len() >= 2) {
        return r.points.clone();
    }
    page.shape(wire).map_or_else(Vec::new, |s| vec![resolve_endpoint(page, s, 0), resolve_endpoint(page, s, 1)])
}

/// The current route of `wire` (routed with the default router options), or its straight ends.
pub fn current_route(page: &Page, wire: ShapeId) -> Vec<Point> {
    route_in(&route_cache(page), page, wire)
}

fn pinned_to(target: &Shape, pin: usize) -> Endpoint {
    Endpoint {
        mode: GlueMode::Pinned,
        target: Some(target.id),
        t: 0.0,
        point: target.connection_point_on_page(pin),
        pin: Some(pin),
    }
}

fn set_waypoints(s: &mut Shape, wps: &[Point]) {
    if wps.is_empty() {
        s.remove_cell(names::WAYPOINTS);
    } else {
        s.set_value(names::WAYPOINTS, format_waypoints(wps));
    }
}

/// Attaches a junction onto `wire` at `point` and returns the endpoint to glue to it: the wire's
/// own end when the point is within [`END_TOLERANCE`] of a glued end, the wire's free end turned
/// into a junction, or a new junction splitting the wire (user waypoints are shared out between the
/// two halves, which keep the cells of the original; the second half follows the original in Z
/// order). `route` is the wire's current route; empty = computed here. Returns a free endpoint at
/// `point` when `wire` is not a connector of the page.
pub fn attach_to_wire(page: &mut Page, wire: ShapeId, point: Point, route: &[Point]) -> Endpoint {
    let none = Endpoint::free(point);
    let Some(w) = page.shape(wire).filter(|s| s.is_connector()) else { return none };
    let route = if route.len() < 2 { current_route(page, wire) } else { route.to_vec() };
    let (Some(&first), Some(&last)) = (route.first(), route.last()) else { return none };
    let (at, arc) = nearest_on_route(&route, point);
    let color = w.line_color();

    // At an end of the wire: share that end.
    for (e, end_pos) in [(0, first), (1, last)] {
        if (at - end_pos).hypot() > END_TOLERANCE {
            continue;
        }
        let ep = w.ends[e];
        if ep.mode != GlueMode::Free && ep.target.is_some_and(|t| page.shape(t).is_some()) {
            return ep;
        }
        let junction = make_junction(end_pos, color);
        let glued = pinned_to(&junction, 0);
        page.insert(junction, None);
        if let Some(w) = page.shape_mut(wire) {
            w.ends[e] = glued;
        }
        return glued;
    }

    // Split the wire at a new junction.
    let junction = make_junction(at, color);
    let glued = pinned_to(&junction, 0);
    let wps = connector_waypoints(w);
    let (mut head, mut tail) = (Vec::new(), Vec::new());
    for &p in &wps {
        let (_, w_arc) = nearest_on_route(&route, p);
        if w_arc < arc { head.push(p) } else { tail.push(p) }
    }
    let mut piece = Shape::new(ShapeKind::Connector);
    piece.cells = w.cells.clone();
    set_waypoints(&mut piece, &tail);
    piece.ends = [glued, w.ends[1]];
    page.insert(junction, None);
    if let Some(w) = page.shape_mut(wire) {
        if head != wps {
            set_waypoints(w, &head);
        }
        w.ends[1] = glued;
    }
    let index = page.index_of(wire).map(|i| i + 1);
    page.insert(piece, index);
    glued
}

/// The wire nearest to `point` among `on_wire` and the pieces it was split into by the first end
/// (connectors whose begin is Pinned to the same target as `first`), with its route.
fn closest_piece(page: &Page, on_wire: ShapeId, first: &Endpoint, point: Point) -> (ShapeId, Vec<Point>) {
    let cache = route_cache(page);
    let mut best = (on_wire, Vec::new(), f64::INFINITY);
    for s in page.shapes.iter().filter(|s| s.is_connector()) {
        let related = s.id == on_wire
            || (first.mode == GlueMode::Pinned
                && s.ends[0].mode == GlueMode::Pinned
                && s.ends[0].target == first.target);
        if !related {
            continue;
        }
        let r = route_in(&cache, page, s.id);
        let d = distance_to_polyline(&r, point);
        if d < best.2 {
            best = (s.id, r, d);
        }
    }
    (best.0, best.1)
}

/// Adds the wire (or bus) described by `spec` to `page`, creating T-junctions where its ends
/// attach onto other wires, and returns the new wire's id.
pub fn add_wire(page: &mut Page, spec: &WireSpec) -> ShapeId {
    let mut ends = [Endpoint::default(); 2];
    for i in 0..2 {
        let we = &spec.ends[i];
        let Some(on_wire) = we.on_wire.filter(|&w| page.shape(w).is_some()) else {
            ends[i] = we.endpoint;
            continue;
        };
        let (target, route) = if i == 1 && spec.ends[0].on_wire == Some(on_wire) {
            // The first end may have split this wire: attach to whichever piece is closest now.
            closest_piece(page, on_wire, &ends[0], we.endpoint.point)
        } else {
            (on_wire, we.wire_route.clone())
        };
        ends[i] = attach_to_wire(page, target, we.endpoint.point, &route);
    }
    let mut wire = make_wire(spec.bus);
    wire.ends = ends;
    if !spec.waypoints.is_empty() {
        wire.set_value(names::WAYPOINTS, format_waypoints(&spec.waypoints));
    }
    if !spec.net_hint.is_empty() {
        wire.set_value(cells::NET_HINT, spec.net_hint.as_str());
    }
    page.insert(wire, None)
}

/// A connector end glued to a junction.
struct Use {
    wire: ShapeId,
    end: usize,
}

fn junction_uses(page: &Page, jid: ShapeId) -> Vec<Use> {
    let mut uses = Vec::new();
    for s in page.shapes.iter().filter(|s| s.is_connector()) {
        for (end, ep) in s.ends.iter().enumerate() {
            if ep.mode != GlueMode::Free && ep.target == Some(jid) {
                uses.push(Use { wire: s.id, end });
            }
        }
    }
    uses
}

/// Whether another (non-connector) shape has a connection point on junction `jid` (e.g. a label
/// dropped on it), which keeps the junction meaningful.
fn shares_pin(page: &Page, jid: ShapeId, jp: Point) -> bool {
    page.shapes
        .iter()
        .filter(|s| !s.is_connector() && s.id != jid)
        .any(|s| (0..s.connections.len()).any(|k| (s.connection_point_on_page(k) - jp).hypot() < 0.01))
}

/// Merges wire `b` into wire `a` across the junction they share (`a` ends `ea`, `b` ends `eb` at
/// it): `a` then runs from its other end to `b`'s other end through both sets of waypoints.
fn merge_wires(page: &mut Page, a: &Use, b: &Use) {
    let (Some(sa), Some(sb)) = (page.shape(a.wire), page.shape(b.wire)) else { return };
    let (a_other, b_other) = (sa.ends[1 - a.end], sb.ends[1 - b.end]);
    let mut wa = connector_waypoints(sa);
    let mut wb = connector_waypoints(sb);
    if a.end == 0 {
        wa.reverse();
    }
    if b.end == 1 {
        wb.reverse();
    }
    wa.extend(wb);
    if let Some(sa) = page.shape_mut(a.wire) {
        sa.ends = [a_other, b_other];
        if wa != connector_waypoints(sa) {
            set_waypoints(sa, &wa);
        }
    }
}

/// Removes junction nodes of the page that only join two wires (merging those wires back into one)
/// or that no wire uses any more. Returns whether anything changed. Call after deleting shapes.
pub fn cleanup_junctions(page: &mut Page) -> bool {
    let junctions: Vec<ShapeId> = page.shapes.iter().filter(|s| net_role(s) == Role::Junction).map(|s| s.id).collect();
    let mut remove: Vec<ShapeId> = Vec::new();
    let mut changed = false;
    for jid in junctions {
        let uses = junction_uses(page, jid);
        if uses.is_empty() {
            remove.push(jid);
            continue;
        }
        let [a, b] = uses.as_slice() else { continue };
        if a.wire == b.wire {
            continue;
        }
        let (Some(sa), Some(sb)) = (page.shape(a.wire), page.shape(b.wire)) else { continue };
        if is_bus(sa) != is_bus(sb) || remove.contains(&a.wire) || remove.contains(&b.wire) {
            continue;
        }
        let Some(jp) = page.shape(jid).map(|j| j.connection_point_on_page(0)) else { continue };
        if shares_pin(page, jid, jp) {
            continue;
        }
        merge_wires(page, a, b);
        changed = true;
        remove.push(b.wire);
        remove.push(jid);
    }
    if !remove.is_empty() {
        page.shapes.retain(|s| !remove.contains(&s.id));
        changed = true;
    }
    changed
}
