//! Per-page cache of connector routes, ported from lDiagrams `src/routing/RouteCache.cpp`.
//!
//! The single source of connector geometry for painting, hit testing and selection.
//!
//! Stability: [`RouteCache::update`] only re-routes a connector when its signature changed: its
//! endpoints, route style or waypoints, the geometry of a shape it is glued to, or an obstacle
//! appearing, moving or disappearing inside its corridor (the previous route's bounds plus margins).
//! Unrelated edits leave its raw route untouched, and re-routes are biased towards the previous
//! channels and the previously used dynamic side (hysteresis), so routes don't flip on small moves.
//!
//! Manual waypoints (cell `User.ldWaypoints`) are hard constraints: the route passes through each of
//! them in order, and only the legs between them are routed (obstacle-avoiding, orthogonal); such
//! routes are never nudged. Schematic junctions and bus entries are point nodes, not obstacles.
//! Nudging and line jumps are recomputed globally (they are cheap) whenever anything changed.

use crate::geometry::route_connector;
use crate::jumps::compute_jumps;
use crate::nudging::{NudgeEnd, NudgeRoute, nudge_routes};
use crate::qt;
use crate::router::{RouteRef, RouteRequest, RouteResult, route_orthogonal, simplify_polyline};
use crate::types::{ConnectorRoute, Dir, Obstacle, Port, RouterOptions, Terminal, axis_dir};
use diagcraft_model::kurbo::{Affine, Point, Rect, Vec2};
use diagcraft_model::{
    Endpoint, GlueMode, Outline, Page, PageId, Shape, ShapeId, connection_point_attachment, connector_waypoints,
    is_routing_point_node, names, parse_waypoints, resolve_endpoint,
};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use web_time::Instant;

/// What the last [`RouteCache::update`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Connectors on the page.
    pub connectors: usize,
    /// Connectors routed again.
    pub rerouted: usize,
    /// Shapes whose geometry changed (added, moved, resized, removed).
    pub changed_shapes: usize,
    /// Total time, ms.
    pub total_ms: f64,
    /// Routing time, ms.
    pub route_ms: f64,
    /// Nudging and jumps time, ms.
    pub finish_ms: f64,
}

/// The routing-relevant geometry of a non-connector shape.
#[derive(Debug)]
struct ShapeGeom {
    outline: Outline,
    /// Connection points on the page (Pinned glue).
    pins: Vec<Point>,
    bounds: Rect,
    local: Rect,
    transform: Affine,
    /// Schematic point node (junction, bus entry): not an obstacle, any direction.
    junction: bool,
    /// Dynamic glue ports, computed on first use.
    dynamic_ports: OnceCell<Vec<Port>>,
}

#[derive(Clone, Copy, Debug, Default)]
struct EndState {
    mode: GlueMode,
    shape: Option<ShapeId>,
    dir: Option<Dir>,
    /// Glued dynamically to an existing shape.
    dynamic: bool,
}

#[derive(Clone, Debug)]
struct Entry {
    ends: [Endpoint; 2],
    style: String,
    /// `User.ldWaypoints` at the last route (signature).
    waypoint_text: String,
    orthogonal: bool,
    /// Has user waypoints: the route is not nudged.
    manual: bool,
    /// Router output before nudging (stable).
    raw: Vec<Point>,
    raw_bounds: Rect,
    /// Obstacle changes inside it trigger a re-route.
    corridor: Rect,
    end_state: [EndState; 2],
    /// Final.
    route: ConnectorRoute,
}

impl Default for Entry {
    fn default() -> Self {
        Entry {
            ends: [Endpoint::default(); 2],
            style: String::new(),
            waypoint_text: String::new(),
            orthogonal: true,
            manual: false,
            raw: Vec::new(),
            raw_bounds: Rect::ZERO,
            corridor: Rect::ZERO,
            end_state: [EndState::default(); 2],
            route: ConnectorRoute::default(),
        }
    }
}

fn is_straight(c: &Shape) -> bool {
    c.text_value(names::ROUTE_STYLE) == "straight"
}

/// A port for a border point: leaves perpendicular to the (axis-quantised) border normal, with the
/// stub reaching the shape's inflated bounding box.
fn make_port(p: Point, normal: Vec2, bounds: Rect, margin: f64) -> Port {
    let d = axis_dir(normal).or_else(|| axis_dir(p - bounds.center())).unwrap_or(Dir::East);
    let infl = qt::inflate(bounds, margin);
    let mut s = p;
    match d {
        Dir::East => s.x = infl.x1.max(p.x + margin),
        Dir::West => s.x = infl.x0.min(p.x - margin),
        Dir::South => s.y = infl.y1.max(p.y + margin),
        Dir::North => s.y = infl.y0.min(p.y - margin),
    }
    Port { point: p, stub_end: s, dir: Some(d), cost: (s.x - p.x).abs() + (s.y - p.y).abs() }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// Removes duplicates, collinear vertices and reversals ("spikes": a leg arriving at a waypoint
/// along the line the next leg leaves on, in the opposite direction).
pub(crate) fn remove_spikes(input: &[Point]) -> Vec<Point> {
    let mut out = simplify_polyline(input);
    let mut again = true;
    while again && out.len() > 2 {
        again = false;
        let spike = (1..out.len() - 1).find(|&i| {
            let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
            ((b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)).abs() < 1e-9
        });
        if let Some(i) = spike {
            out.remove(i);
            again = true;
            out = simplify_polyline(&out);
        }
    }
    out
}

fn segment_crosses_interior(a: Point, b: Point, r: Rect) -> bool {
    let inner = Rect::new(r.x0 + 0.05, r.y0 + 0.05, r.x1 - 0.05, r.y1 - 0.05);
    if inner.width() <= 0.0 || inner.height() <= 0.0 {
        return false;
    }
    let seg = Rect::from_points(a, b);
    seg.x1 > inner.x0 && seg.x0 < inner.x1 && seg.y1 > inner.y0 && seg.y0 < inner.y1
}

/// The start of the stretched chain for port `p` sliding `a` along segment a-b; `None` when the
/// port cannot leave in line with that segment.
fn stretch_start(p: &Port, a: Point, b: Point) -> Option<Point> {
    let vertical = (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() > 1e-9;
    let horizontal = (a.y - b.y).abs() < 1e-9 && (a.x - b.x).abs() > 1e-9;
    let s = match p.dir {
        _ if !vertical && !horizontal => return None,
        None if vertical => Point::new(a.x, p.point.y),
        None => Point::new(p.point.x, a.y),
        Some(d) if d.is_horizontal() => vertical.then(|| Point::new(a.x, p.point.y))?,
        Some(_) => horizontal.then(|| Point::new(p.point.x, a.y))?,
    };
    // Behind the end?
    match p.dir {
        Some(d) if (s - p.point).dot(d.vector()) < 0.5 => None,
        _ => Some(s),
    }
}

/// Manual route end adaptation (VSDX editors keep user segments and stretch the end ones): connects
/// port `p` straight to the waypoint chain by sliding `w[k]` along the segment `w[k]` -> `w[k+1]`
/// until it is in line with the port (k = 0, or 1 dropping the corner next to the end when a
/// dynamic end changed side). The new first leg must leave along the port direction and the chain
/// must not cross the attached shape. Returns the cost and the adapted chain.
fn stretch_end(p: &Port, shape_bounds: Option<Rect>, w: &[Point], may_drop_corner: bool) -> Option<(f64, Vec<Point>)> {
    let mut best: Option<(f64, Vec<Point>)> = None;
    let last_k = if may_drop_corner { 1 } else { 0 };
    for k in (0..=last_k).take_while(|&k| k + 1 < w.len()) {
        let (a, b) = (w[k], w[k + 1]);
        let Some(s) = stretch_start(p, a, b) else { continue };
        let mut chain = vec![s];
        chain.extend_from_slice(&w[k + 1..]);
        let crosses = shape_bounds
            .filter(|r| !qt::is_null(*r))
            .is_some_and(|r| chain.windows(2).any(|c| segment_crosses_interior(c[0], c[1], r)));
        if crosses {
            continue;
        }
        let cost = p.cost + (s.x - a.x).abs() + (s.y - a.y).abs() + 40.0 * k as f64;
        if best.as_ref().is_none_or(|(b, _)| cost < *b) {
            best = Some((cost, chain));
        }
    }
    best
}

/// The best stretch of terminal `t` onto `chain`: (port index, adapted chain).
fn stretch_terminal(t: &Terminal, chain: &[Point], reversed: bool) -> Option<(usize, Vec<Point>)> {
    let mut chain = chain.to_vec();
    if reversed {
        chain.reverse();
    }
    let mut best: Option<(f64, usize, Vec<Point>)> = None;
    for (i, port) in t.ports.iter().enumerate() {
        if let Some((cost, c)) = stretch_end(port, t.shape_bounds, &chain, t.ports.len() > 1)
            && best.as_ref().is_none_or(|(b, _, _)| cost < *b)
        {
            best = Some((cost, i, c));
        }
    }
    let (_, i, mut c) = best?;
    if reversed {
        c.reverse();
    }
    Some((i, c))
}

/// The routing state shared by cached and transient routes.
struct Ctx<'a> {
    opt: &'a RouterOptions,
    geoms: &'a HashMap<ShapeId, ShapeGeom>,
    obstacles: &'a [Obstacle],
}

impl Ctx<'_> {
    fn dynamic_ports<'g>(&self, g: &'g ShapeGeom) -> &'g [Port] {
        g.dynamic_ports.get_or_init(|| {
            let r = g.local;
            let c = r.center();
            let mids = [Point::new(c.x, r.y0), Point::new(r.x1, c.y), Point::new(c.x, r.y1), Point::new(r.x0, c.y)];
            let mut ports: Vec<Port> = Vec::new();
            for m in mids {
                let t = g.outline.nearest_t(g.transform * m).0;
                // nearest_t is iterative: snap to a micron grid so that aligned ports line up exactly.
                let exact = g.outline.point_at(t);
                let p0 = Point::new((exact.x * 1e6).round() / 1e6, (exact.y * 1e6).round() / 1e6);
                let p = make_port(p0, g.outline.outward_normal(t), g.bounds, self.opt.margin);
                if !ports.iter().any(|q| q.dir == p.dir) {
                    ports.push(p);
                }
            }
            ports
        })
    }

    fn make_terminal(&self, page: &Page, c: &Shape, which: usize, previous_dir: Option<Dir>) -> Terminal {
        let ep = &c.ends[which];
        let geom = if ep.mode == GlueMode::Free { None } else { ep.target.and_then(|t| self.geoms.get(&t)) };
        let Some(g) = geom.filter(|g| !g.outline.is_empty()) else {
            return Terminal { ports: vec![Port::free(ep.point)], ..Terminal::default() };
        };
        let target = ep.target.and_then(|id| page.shape(id));
        let pin = ep.pin.unwrap_or(usize::MAX);
        let mut t = Terminal { shape: ep.target, shape_bounds: Some(g.bounds), ports: Vec::new() };
        if g.junction {
            // Schematic junction: a point node, wires may leave it in any direction without a stub.
            let p = match target {
                Some(s) if ep.mode == GlueMode::Pinned => s.connection_point_on_page(pin),
                Some(s) => s.pin(),
                None => ep.point,
            };
            t.ports.push(Port::free(p));
            return t;
        }
        match ep.mode {
            GlueMode::Pinned => {
                // Connection point: leave along the point's direction (or the nearest box side's normal).
                let (p, d) = match target {
                    Some(s) => {
                        let (p, d, _) = connection_point_attachment(s, pin);
                        (p, d)
                    }
                    None => (ep.point, Vec2::new(1.0, 0.0)),
                };
                t.ports.push(make_port(p, d, g.bounds, self.opt.margin));
            }
            GlueMode::Perimeter => {
                let (p, n) = (g.outline.point_at(ep.t), g.outline.outward_normal(ep.t));
                t.ports.push(make_port(p, n, g.bounds, self.opt.margin));
            }
            _ => {
                t.ports = self.dynamic_ports(g).to_vec();
                if let Some(prev) = previous_dir {
                    for p in t.ports.iter_mut().filter(|p| p.dir != Some(prev)) {
                        p.cost += self.opt.side_switch_penalty;
                    }
                }
            }
        }
        t
    }

    fn request<'r>(
        &'r self,
        source: Terminal,
        target: Terminal,
        previous: &'r [Point],
        others: &'r [RouteRef<'r>],
    ) -> RouteRequest<'r> {
        RouteRequest { source, target, obstacles: self.obstacles, previous, others }
    }

    /// An orthogonal route through the waypoints (each leg routed freely); `None` if a leg fails.
    fn route_through_waypoints(
        &self,
        source: &Terminal,
        target: &Terminal,
        waypoints: &[Point],
        previous: &[Point],
        others: &[RouteRef<'_>],
    ) -> Option<RouteResult> {
        // 1. Stretch the end legs onto the manual chain where possible (each end: best port wins).
        let mut waypoints = waypoints.to_vec();
        let mut fixed_port: [Option<usize>; 2] = [None, None];
        for (which, t) in [source, target].into_iter().enumerate() {
            if waypoints.len() < 2 {
                continue;
            }
            if let Some((i, chain)) = stretch_terminal(t, &waypoints, which == 1) {
                fixed_port[which] = Some(i);
                waypoints = chain;
            }
        }

        let mut stops: Vec<Terminal> = Vec::with_capacity(waypoints.len() + 2);
        stops.push(source.clone());
        stops.extend(waypoints.iter().map(|&w| Terminal { ports: vec![Port::free(w)], ..Terminal::default() }));
        stops.push(target.clone());

        let mut pts: Vec<Point> = Vec::new();
        let (mut source_port, mut target_port, mut cost) = (None, None, 0.0);
        for k in 0..stops.len() - 1 {
            let (first, last) = (k == 0, k + 2 == stops.len());
            if (first && fixed_port[0].is_some()) || (last && fixed_port[1].is_some()) {
                // Stretched end: a straight leg along the port direction.
                let a = match (first, fixed_port[0]) {
                    (true, Some(i)) => source.ports[i].point,
                    _ => stops[k].ports[0].point,
                };
                let b = match (last, fixed_port[1]) {
                    (true, Some(i)) => target.ports[i].point,
                    _ => stops[k + 1].ports[0].point,
                };
                if first {
                    source_port = fixed_port[0];
                }
                if last {
                    target_port = fixed_port[1];
                }
                cost += (b.x - a.x).abs() + (b.y - a.y).abs();
                if pts.is_empty() {
                    pts.push(a);
                }
                pts.push(b);
                continue;
            }
            let req = self.request(stops[k].clone(), stops[k + 1].clone(), previous, others);
            let leg = route_orthogonal(&req, self.opt).filter(|leg| !leg.points.is_empty())?;
            if first {
                source_port = Some(leg.source_port);
            }
            if last {
                target_port = Some(leg.target_port);
            }
            cost += leg.cost;
            let skip = usize::from(!pts.is_empty());
            pts.extend_from_slice(&leg.points[skip..]);
        }
        let points = remove_spikes(&pts);
        match (source_port, target_port) {
            (Some(source_port), Some(target_port)) if points.len() >= 2 => {
                Some(RouteResult { points, source_port, target_port, cost })
            }
            _ => None,
        }
    }

    /// Routes `c` into `e` (the orthogonal router, then the fallbacks).
    fn route_entry(&self, page: &Page, c: &Shape, e: &mut Entry, others: &[RouteRef<'_>]) {
        e.ends = c.ends;
        e.style = c.text_value(names::ROUTE_STYLE);
        e.orthogonal = !is_straight(c);
        e.waypoint_text = c.text_value(names::WAYPOINTS);
        let waypoints = parse_waypoints(&e.waypoint_text);
        let was_manual = e.manual;
        e.manual = e.orthogonal && !waypoints.is_empty();
        // Back to automatic (Reset Route, undo of a segment drag): route afresh, without hysteresis
        // towards the manual channels, so the connector gets its default route again.
        if was_manual && !e.manual {
            e.raw.clear();
            for st in &mut e.end_state {
                st.dir = None;
            }
        }
        for (st, ep) in e.end_state.iter_mut().zip(&c.ends) {
            let glued = ep.mode != GlueMode::Free && ep.target.is_some_and(|t| self.geoms.contains_key(&t));
            st.mode = ep.mode;
            st.shape = if glued { ep.target } else { None };
            st.dynamic = glued && ep.mode == GlueMode::Dynamic;
            if !glued {
                st.dir = None;
            }
        }

        let routed = e.orthogonal && self.route_orthogonal_entry(page, c, e, &waypoints, others);
        if !routed {
            e.raw = if e.manual { manual_fallback(page, c, &waypoints) } else { route_connector(page, c) };
            for st in &mut e.end_state {
                st.dir = None;
                st.dynamic = false;
            }
        }

        e.raw_bounds = qt::bounding_rect(&e.raw);
        let mut corridor = e.raw_bounds;
        for st in &e.end_state {
            if let Some(g) = st.shape.and_then(|id| self.geoms.get(&id)) {
                corridor = qt::united(corridor, g.bounds);
            }
        }
        e.corridor = qt::inflate(corridor, 2.0 * self.opt.margin + self.opt.nudge_pitch);
    }

    /// The obstacle-avoiding route of an orthogonal entry; false when none was found.
    fn route_orthogonal_entry(
        &self,
        page: &Page,
        c: &Shape,
        e: &mut Entry,
        waypoints: &[Point],
        others: &[RouteRef<'_>],
    ) -> bool {
        let prev_dir = |st: &EndState| if st.dynamic { st.dir } else { None };
        let source = self.make_terminal(page, c, 0, prev_dir(&e.end_state[0]));
        let target = self.make_terminal(page, c, 1, prev_dir(&e.end_state[1]));
        // Waypoints a shape now covers, or a route through them that crosses a shape or doubles
        // back, are dropped: the connector takes its automatic route until it is routed by hand again.
        let covered =
            waypoints.iter().any(|w| self.obstacles.iter().any(|o| segment_crosses_interior(*w, *w, o.bounds)));
        let manual = if e.manual && !covered {
            self.route_through_waypoints(&source, &target, waypoints, &e.raw, others)
                .filter(|r| self.is_clean(&r.points, [source.shape, target.shape]))
        } else {
            None
        };
        let r = match manual {
            Some(r) => Some(r),
            None => {
                let previous: &[Point] = if e.manual { &[] } else { &e.raw };
                route_orthogonal(&self.request(source.clone(), target.clone(), previous, others), self.opt)
            }
        };
        let Some(r) = r else { return false };
        e.end_state[0].dir = source.ports[r.source_port].dir;
        e.end_state[1].dir = target.ports[r.target_port].dir;
        e.raw = r.points;
        true
    }
}

impl Ctx<'_> {
    /// Whether `route` neither doubles back nor runs through a shape (its end segments may start
    /// inside the shape they are glued to: a symbol's pins lie within its box).
    fn is_clean(&self, route: &[Point], ends: [Option<ShapeId>; 2]) -> bool {
        let last = route.len().saturating_sub(2);
        route.windows(3).all(|w| {
            let (u, v) = (w[1] - w[0], w[2] - w[1]);
            (u.x * v.y - u.y * v.x).abs() > 1e-9 || u.dot(v) >= 0.0
        }) && route.windows(2).enumerate().all(|(i, w)| {
            self.obstacles.iter().all(|o| {
                let own = (i == 0 && ends[0] == Some(o.id)) || (i == last && ends[1] == Some(o.id));
                own || !segment_crosses_interior(w[0], w[1], o.bounds)
            })
        })
    }
}

/// A manual route whose legs found no obstacle-free route: plain L legs through the waypoints.
fn manual_fallback(page: &Page, c: &Shape, waypoints: &[Point]) -> Vec<Point> {
    let mut pts = vec![resolve_endpoint(page, c, 0)];
    pts.extend_from_slice(waypoints);
    pts.push(resolve_endpoint(page, c, 1));
    let mut ortho = Vec::with_capacity(pts.len() * 2);
    for (k, &p) in pts.iter().enumerate() {
        if k > 0 && p.x != pts[k - 1].x && p.y != pts[k - 1].y {
            ortho.push(Point::new(p.x, pts[k - 1].y));
        }
        ortho.push(p);
    }
    simplify_polyline(&ortho)
}

/// What changed on the page since the last update.
struct Changes<'p> {
    dirty: Vec<Rect>,
    changed: HashSet<ShapeId>,
    connectors: Vec<&'p Shape>,
}

/// Per-page cache of connector routes (see the module documentation).
///
/// ```
/// use diagcraft_model::{Page, Shape};
/// use diagcraft_model::kurbo::Point;
/// use diagcraft_routing::{RouteCache, RouterOptions};
///
/// let page = Page::default();
/// let mut cache = RouteCache::new(RouterOptions::default());
/// cache.update(&page);
/// // A scene route provider (`diagcraft_scene::Routes`).
/// let routes: &dyn Fn(&Page, &Shape) -> Vec<Point> = &|page, c| cache.points(page, c);
/// # let _ = routes;
/// ```
#[derive(Debug, Default)]
pub struct RouteCache {
    opt: RouterOptions,
    page_id: Option<PageId>,
    geoms: HashMap<ShapeId, ShapeGeom>,
    obstacles: Vec<Obstacle>,
    entries: HashMap<ShapeId, Entry>,
    /// Connectors in Z order at the last update.
    order: Vec<ShapeId>,
    stats: Stats,
}

impl RouteCache {
    /// An empty cache.
    pub fn new(options: RouterOptions) -> Self {
        RouteCache { opt: options, ..RouteCache::default() }
    }

    /// The router options.
    pub fn options(&self) -> &RouterOptions {
        &self.opt
    }

    /// Sets the router options; forces a full re-route on the next update.
    pub fn set_options(&mut self, options: RouterOptions) {
        self.opt = options;
        self.clear();
    }

    /// Forgets everything (e.g. on a page switch).
    pub fn clear(&mut self) {
        self.page_id = None;
        self.geoms.clear();
        self.obstacles.clear();
        self.entries.clear();
        self.order.clear();
    }

    /// What the last [`update`](Self::update) did.
    pub fn last_stats(&self) -> &Stats {
        &self.stats
    }

    /// The final route of a connector known at the last [`update`](Self::update).
    pub fn route(&self, connector: ShapeId) -> Option<&ConnectorRoute> {
        self.entries.get(&connector).map(|e| &e.route)
    }

    /// The route of `connector`: the cached one, else a transient one. Usable as a
    /// `diagcraft_scene::Routes` provider: `&|page, c| cache.points(page, c)`.
    pub fn points(&self, page: &Page, connector: &Shape) -> Vec<Point> {
        match self.route(connector.id) {
            Some(r) => r.points.clone(),
            None => self.route_transient(page, connector),
        }
    }

    /// A one-off route for a connector that is not (or not yet) on the page, e.g. a preview while
    /// drawing. Uses the obstacles of the last update; nothing is cached.
    pub fn route_transient(&self, page: &Page, connector: &Shape) -> Vec<Point> {
        if is_straight(connector) {
            return route_connector(page, connector);
        }
        let ctx = Ctx { opt: &self.opt, geoms: &self.geoms, obstacles: &self.obstacles };
        let source = ctx.make_terminal(page, connector, 0, None);
        let target = ctx.make_terminal(page, connector, 1, None);
        let waypoints = connector_waypoints(connector);
        let r = if waypoints.is_empty() {
            route_orthogonal(&ctx.request(source, target, &[], &[]), &self.opt)
        } else {
            ctx.route_through_waypoints(&source, &target, &waypoints, &[], &[])
        };
        r.map_or_else(|| route_connector(page, connector), |r| r.points)
    }

    /// Brings the cache up to date with `page`: incremental, cheap when nothing changed.
    pub fn update(&mut self, page: &Page) {
        let total = Instant::now();
        self.stats = Stats::default();
        if self.page_id != Some(page.id) {
            self.clear();
            self.page_id = Some(page.id);
        }

        // 1. Obstacle geometry and what changed since the last update.
        let changes = self.scan_shapes(page);

        // 2. Connectors added / removed / reordered.
        let order: Vec<ShapeId> = changes.connectors.iter().map(|c| c.id).collect();
        let topology = order != self.order;
        if topology {
            let present: HashSet<ShapeId> = order.iter().copied().collect();
            self.entries.retain(|id, _| present.contains(id));
            self.order = order;
        }

        // 3. Re-route connectors whose signature changed.
        let route_timer = Instant::now();
        let needs: Vec<bool> = changes.connectors.iter().map(|c| self.needs_reroute(c, &changes)).collect();
        if needs.iter().any(|&n| n) {
            self.reroute(page, &changes.connectors, &needs);
        }
        self.stats.route_ms = ms(route_timer);

        // 4. Nudging and jumps.
        if self.stats.rerouted > 0 || topology || !changes.changed.is_empty() {
            let finish_timer = Instant::now();
            self.finish(&self.order.clone());
            self.stats.finish_ms = ms(finish_timer);
        }

        self.stats.connectors = changes.connectors.len();
        self.stats.changed_shapes = changes.changed.len();
        self.stats.total_ms = ms(total);
    }

    fn scan_shapes<'p>(&mut self, page: &'p Page) -> Changes<'p> {
        let mut ch = Changes { dirty: Vec::new(), changed: HashSet::new(), connectors: Vec::new() };
        let mut seen: HashSet<ShapeId> = HashSet::new();
        self.obstacles.clear();
        for s in &page.shapes {
            if s.is_connector() {
                ch.connectors.push(s);
                continue;
            }
            seen.insert(s.id);
            let outline = s.outline();
            let pins: Vec<Point> = (0..s.connections.len()).map(|k| s.connection_point_on_page(k)).collect();
            let junction = is_routing_point_node(s);
            let old = self.geoms.get(&s.id);
            let same = old.is_some_and(|g| {
                g.outline.path().elements() == outline.elements() && g.pins == pins && g.junction == junction
            });
            if !same {
                let outline = Outline::new(outline);
                let g = ShapeGeom {
                    bounds: outline.bounds(),
                    outline,
                    pins,
                    local: s.local_rect(),
                    transform: s.rotation(),
                    junction,
                    dynamic_ports: OnceCell::new(),
                };
                if let Some(old) = old {
                    ch.dirty.push(old.bounds);
                }
                ch.dirty.push(g.bounds);
                ch.changed.insert(s.id);
                self.geoms.insert(s.id, g);
            }
            // Group shapes only frame their members (obstacles themselves): not an obstacle.
            if let Some(g) = self.geoms.get(&s.id)
                && !g.junction
                && !s.is_group()
                && (g.bounds.width() > 0.0 || g.bounds.height() > 0.0)
            {
                self.obstacles.push(Obstacle { id: s.id, bounds: g.bounds });
            }
        }
        self.geoms.retain(|id, g| {
            let keep = seen.contains(id);
            if !keep {
                ch.dirty.push(g.bounds);
                ch.changed.insert(*id);
            }
            keep
        });
        ch
    }

    fn needs_reroute(&self, c: &Shape, ch: &Changes<'_>) -> bool {
        let Some(e) = self.entries.get(&c.id) else { return true };
        e.ends != c.ends
            || e.style != c.text_value(names::ROUTE_STYLE)
            || e.waypoint_text != c.text_value(names::WAYPOINTS)
            || e.end_state.iter().any(|st| st.shape.is_some_and(|id| ch.changed.contains(&id)))
            // Glued to a shape that (re)appeared.
            || c.ends.iter().any(|ep| ep.mode != GlueMode::Free && ep.target.is_some_and(|t| ch.changed.contains(&t)))
            || ch.dirty.iter().any(|r| qt::intersects(*r, e.corridor))
    }

    fn reroute(&mut self, page: &Page, connectors: &[&Shape], needs: &[bool]) {
        let RouteCache { opt, geoms, obstacles, entries, stats, .. } = self;
        let ctx = Ctx { opt, geoms, obstacles };
        // Other connectors' raw routes (crossing penalty), kept current as routes change.
        let mut others: Vec<(Vec<Point>, Rect)> = connectors
            .iter()
            .map(|c| match entries.get(&c.id) {
                Some(e) if e.raw.len() >= 2 => (e.raw.clone(), e.raw_bounds),
                Some(e) => (Vec::new(), e.raw_bounds),
                None => (Vec::new(), Rect::ZERO),
            })
            .collect();
        for (k, c) in connectors.iter().enumerate() {
            if !needs[k] {
                continue;
            }
            let e = entries.entry(c.id).or_default();
            {
                // A route doesn't cross itself.
                let refs: Vec<RouteRef<'_>> = others
                    .iter()
                    .enumerate()
                    .map(|(i, (p, b))| RouteRef { points: if i == k { &[] } else { p }, bounds: *b })
                    .collect();
                ctx.route_entry(page, c, e, &refs);
            }
            others[k] = (if e.orthogonal { e.raw.clone() } else { Vec::new() }, e.raw_bounds);
            stats.rerouted += 1;
        }
    }

    fn finish(&mut self, order: &[ShapeId]) {
        let RouteCache { opt, geoms, obstacles, entries, .. } = self;
        let mut nudge: Vec<NudgeRoute<'_>> = Vec::new();
        let mut nudge_index: Vec<Option<usize>> = vec![None; order.len()];
        for (k, id) in order.iter().enumerate() {
            let Some(e) = entries.get_mut(id) else { continue };
            e.route.points.clone_from(&e.raw);
            e.route.jumps.clear();
            if !opt.nudging || !e.orthogonal || e.manual || e.raw.len() < 2 {
                continue;
            }
            let mut nr = NudgeRoute { points: e.raw.clone(), ends: [NudgeEnd::default(); 2] };
            for (ne, st) in nr.ends.iter_mut().zip(&e.end_state) {
                ne.dir = st.dir;
                if st.dynamic
                    && st.dir.is_some()
                    && let Some(g) = st.shape.and_then(|id| geoms.get(&id))
                {
                    ne.movable = true;
                    ne.outline = Some(g.outline.path());
                    ne.shape_bounds = g.bounds;
                }
            }
            nudge_index[k] = Some(nudge.len());
            nudge.push(nr);
        }
        if !nudge.is_empty() {
            nudge_routes(&mut nudge, obstacles, opt);
            for (id, ni) in order.iter().zip(&nudge_index) {
                if let (Some(ni), Some(e)) = (ni, entries.get_mut(id)) {
                    e.route.points = std::mem::take(&mut nudge[*ni].points);
                }
            }
        }
        if opt.jumps {
            let jumps = {
                let routes: Vec<Option<&[Point]>> = order
                    .iter()
                    .map(|id| entries.get(id).filter(|e| e.orthogonal).map(|e| e.route.points.as_slice()))
                    .collect();
                compute_jumps(&routes, opt.jump_policy, opt.jump_radius)
            };
            for (id, js) in order.iter().zip(jumps) {
                if let Some(e) = entries.get_mut(id) {
                    e.route.jumps = js;
                }
            }
        }
    }
}
