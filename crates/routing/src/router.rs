//! Obstacle-avoiding orthogonal routing, ported from lDiagrams `src/routing/OrthogonalRouter.cpp`.
//!
//! Builds a sparse orthogonal visibility graph (the Hanan grid of the inflated obstacle edges, the
//! port stub ends, the endpoint mid-lines and the previous route's channels) inside a search window
//! around the endpoints and runs A* over (node, heading) states with costs for length, bends,
//! crossings and leaving the previous route's channels. All candidate ports of both terminals are
//! searched at once, so dynamic glue picks the side giving the cheapest route.

use crate::qt;
use crate::types::{Dir, Obstacle, RouterOptions, Terminal};
use diagcraft_model::kurbo::{Point, Rect};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

const COORD_EPS: f64 = 1e-6;
const MAX_GRID_NODES: usize = 600_000;

/// Another connector's route, used to discourage crossings.
#[derive(Clone, Copy, Debug)]
pub struct RouteRef<'a> {
    /// The route; empty when it should be ignored.
    pub points: &'a [Point],
    /// Its bounding box.
    pub bounds: Rect,
}

/// What to route.
#[derive(Clone, Debug)]
pub struct RouteRequest<'a> {
    /// The start.
    pub source: Terminal,
    /// The end.
    pub target: Terminal,
    /// Every obstacle on the page (the router picks the relevant ones).
    pub obstacles: &'a [Obstacle],
    /// The last raw route of this connector (hysteresis); may be empty.
    pub previous: &'a [Point],
    /// Other connectors' routes (crossing penalty); may be empty.
    pub others: &'a [RouteRef<'a>],
}

/// A found route.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RouteResult {
    /// Simplified orthogonal polyline from the source port point to the target port point.
    pub points: Vec<Point>,
    /// The source port used.
    pub source_port: usize,
    /// The target port used.
    pub target_port: usize,
    /// The search cost.
    pub cost: f64,
}

fn strictly_inside(r: Rect, p: Point) -> bool {
    p.x > r.x0 + COORD_EPS && p.x < r.x1 - COORD_EPS && p.y > r.y0 + COORD_EPS && p.y < r.y1 - COORD_EPS
}

fn sort_unique(v: &mut Vec<f64>) {
    v.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::with_capacity(v.len());
    for &c in v.iter() {
        if out.last().is_none_or(|&last| c - last > COORD_EPS) {
            out.push(c);
        }
    }
    *v = out;
}

fn index_of(v: &[f64], c: f64) -> Option<usize> {
    let i = v.partition_point(|&x| x < c - COORD_EPS);
    (i < v.len() && (v[i] - c).abs() <= COORD_EPS).then_some(i)
}
/// First index with `v[i] >= c` (within tolerance).
fn first_at_least(v: &[f64], c: f64) -> isize {
    v.partition_point(|&x| x < c - COORD_EPS) as isize
}
/// Last index with `v[i] <= c` (within tolerance).
fn last_at_most(v: &[f64], c: f64) -> isize {
    v.partition_point(|&x| x <= c + COORD_EPS) as isize - 1
}
/// First index with `v[i] > c` (strictly, beyond tolerance).
fn first_above(v: &[f64], c: f64) -> isize {
    v.partition_point(|&x| x <= c + COORD_EPS) as isize
}
/// Last index with `v[i] < c` (strictly, beyond tolerance).
fn last_below(v: &[f64], c: f64) -> isize {
    v.partition_point(|&x| x < c - COORD_EPS) as isize - 1
}

/// Sparse orthogonal visibility graph on a Hanan grid. Horizontal edge (i,j)-(i+1,j) has index
/// `i + j * (nx - 1)`; vertical edge (i,j)-(i,j+1) has index `i + j * nx`.
#[derive(Default)]
struct Grid {
    xs: Vec<f64>,
    ys: Vec<f64>,
    nx: isize,
    ny: isize,
    node_blocked: Vec<bool>,
    h_blocked: Vec<bool>,
    v_blocked: Vec<bool>,
    h_prev: Vec<bool>,
    v_prev: Vec<bool>,
    h_cross: Vec<u16>,
    v_cross: Vec<u16>,
}

impl Grid {
    fn node(&self, i: isize, j: isize) -> usize {
        (j * self.nx + i) as usize
    }
    fn h_edge(&self, i: isize, j: isize) -> usize {
        (i + j * (self.nx - 1)) as usize
    }
    fn v_edge(&self, i: isize, j: isize) -> usize {
        (i + j * self.nx) as usize
    }

    fn allocate(&mut self) {
        self.nx = self.xs.len() as isize;
        self.ny = self.ys.len() as isize;
        let nodes = self.xs.len() * self.ys.len();
        let h_edges = self.xs.len().saturating_sub(1) * self.ys.len();
        let v_edges = self.xs.len() * self.ys.len().saturating_sub(1);
        self.node_blocked = vec![false; nodes];
        self.h_blocked = vec![false; h_edges];
        self.v_blocked = vec![false; v_edges];
        self.h_prev = vec![false; h_edges];
        self.v_prev = vec![false; v_edges];
        self.h_cross = vec![0; h_edges];
        self.v_cross = vec![0; v_edges];
    }

    fn block_rect(&mut self, r: Rect) {
        let (ia, ib) = (first_at_least(&self.xs, r.x0), last_at_most(&self.xs, r.x1));
        let (ja, jb) = (first_at_least(&self.ys, r.y0), last_at_most(&self.ys, r.y1));
        let (isa, isb) = (first_above(&self.xs, r.x0), last_below(&self.xs, r.x1));
        let (jsa, jsb) = (first_above(&self.ys, r.y0), last_below(&self.ys, r.y1));
        for j in jsa..=jsb {
            for i in ia..ib {
                let e = self.h_edge(i, j);
                self.h_blocked[e] = true;
            }
            for i in isa..=isb {
                let n = self.node(i, j);
                self.node_blocked[n] = true;
            }
        }
        for i in isa..=isb {
            for j in ja..jb {
                let e = self.v_edge(i, j);
                self.v_blocked[e] = true;
            }
        }
    }

    /// Marks edges running along (within `tol` of) segment a-b as "previous channel".
    fn mark_previous(&mut self, a: Point, b: Point, tol: f64) {
        if (a.y - b.y).abs() <= COORD_EPS {
            let (i0, i1) = (first_at_least(&self.xs, a.x.min(b.x)), last_at_most(&self.xs, a.x.max(b.x)));
            let (j0, j1) = (first_at_least(&self.ys, a.y - tol), last_at_most(&self.ys, a.y + tol));
            for j in j0..=j1 {
                for i in i0..i1 {
                    let e = self.h_edge(i, j);
                    self.h_prev[e] = true;
                }
            }
        } else if (a.x - b.x).abs() <= COORD_EPS {
            let (j0, j1) = (first_at_least(&self.ys, a.y.min(b.y)), last_at_most(&self.ys, a.y.max(b.y)));
            let (i0, i1) = (first_at_least(&self.xs, a.x - tol), last_at_most(&self.xs, a.x + tol));
            for i in i0..=i1 {
                for j in j0..j1 {
                    let e = self.v_edge(i, j);
                    self.v_prev[e] = true;
                }
            }
        }
    }

    /// Counts crossings of grid edges with another connector's segment a-b.
    fn mark_crossing(&mut self, a: Point, b: Point) {
        if (a.x - b.x).abs() <= COORD_EPS {
            // Vertical: crosses horizontal edges.
            let i = last_at_most(&self.xs, a.x);
            if i < 0 || i >= self.nx - 1 {
                return;
            }
            for j in first_above(&self.ys, a.y.min(b.y))..=last_below(&self.ys, a.y.max(b.y)) {
                let e = self.h_edge(i, j);
                self.h_cross[e] = self.h_cross[e].saturating_add(1);
            }
        } else if (a.y - b.y).abs() <= COORD_EPS {
            // Horizontal: crosses vertical edges.
            let j = last_at_most(&self.ys, a.y);
            if j < 0 || j >= self.ny - 1 {
                return;
            }
            for i in first_above(&self.xs, a.x.min(b.x))..=last_below(&self.xs, a.x.max(b.x)) {
                let e = self.v_edge(i, j);
                self.v_cross[e] = self.v_cross[e].saturating_add(1);
            }
        }
    }
}

/// Obstacle rectangles for this request: inflated by the margin, softened to the bare shape bounds
/// where a port's stub end would otherwise be swallowed (shapes closer than 2 × margin), and dropped
/// when even the bare bounds contain a stub end (overlapping shapes, containers).
fn effective_obstacles(req: &RouteRequest<'_>, margin: f64) -> Vec<Rect> {
    let probes: Vec<Point> = req.source.ports.iter().chain(&req.target.ports).map(|p| p.stub_end).collect();
    let mut out = Vec::with_capacity(req.obstacles.len());
    'obstacles: for o in req.obstacles {
        let mut r = qt::inflate(o.bounds, margin);
        for &p in &probes {
            if !strictly_inside(r, p) {
                continue;
            }
            if strictly_inside(o.bounds, p) {
                continue 'obstacles;
            }
            r = o.bounds;
        }
        out.push(r);
    }
    out
}

/// An open-list entry; ordered so that `BinaryHeap` pops the smallest `f`, ties to the newest.
#[derive(Clone, Copy)]
struct QueueItem {
    f: f64,
    seq: u64,
    state: usize,
    /// `Some`: a completed route ending at this target port.
    final_port: Option<usize>,
}

impl PartialEq for QueueItem {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for QueueItem {}
impl PartialOrd for QueueItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for QueueItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.total_cmp(&self.f).then(self.seq.cmp(&other.seq))
    }
}

const NO_PARENT: u32 = u32::MAX;
const NO_PORT: u8 = u8::MAX;

/// Search state, reused between searches on a thread.
#[derive(Default)]
struct SearchSpace {
    g: Vec<f64>,
    parent: Vec<u32>,
    source_port: Vec<u8>,
    closed: Vec<bool>,
}

impl SearchSpace {
    fn reset(&mut self, states: usize) {
        self.g.clear();
        self.g.resize(states, f64::INFINITY);
        self.parent.clear();
        self.parent.resize(states, NO_PARENT);
        self.source_port.clear();
        self.source_port.resize(states, NO_PORT);
        self.closed.clear();
        self.closed.resize(states, false);
    }
}

thread_local! {
    static SEARCH_SPACE: RefCell<SearchSpace> = RefCell::new(SearchSpace::default());
}

/// The grid of a request inside `region`, with the obstacles (`None`: too many nodes).
fn build_grid(req: &RouteRequest<'_>, region: Rect, obstacles: &[Rect]) -> Option<Grid> {
    let mut grid = Grid::default();
    let in_x = |x: f64| x >= region.x0 - COORD_EPS && x <= region.x1 + COORD_EPS;
    let in_y = |y: f64| y >= region.y0 - COORD_EPS && y <= region.y1 + COORD_EPS;
    let mut xs = vec![region.x0, region.x1];
    let mut ys = vec![region.y0, region.y1];
    let local: Vec<Rect> = obstacles.iter().copied().filter(|r| qt::intersects(*r, region)).collect();
    for r in &local {
        xs.extend([r.x0, r.x1]);
        ys.extend([r.y0, r.y1]);
    }
    for s in &req.source.ports {
        xs.push(s.stub_end.x);
        ys.push(s.stub_end.y);
        for t in &req.target.ports {
            xs.push((s.stub_end.x + t.stub_end.x) / 2.0);
            ys.push((s.stub_end.y + t.stub_end.y) / 2.0);
        }
    }
    for t in &req.target.ports {
        xs.push(t.stub_end.x);
        ys.push(t.stub_end.y);
    }
    for p in req.previous {
        xs.push(p.x);
        ys.push(p.y);
    }
    grid.xs = xs.into_iter().filter(|&x| in_x(x)).collect();
    grid.ys = ys.into_iter().filter(|&y| in_y(y)).collect();
    sort_unique(&mut grid.xs);
    sort_unique(&mut grid.ys);
    if grid.xs.len() * grid.ys.len() > MAX_GRID_NODES {
        return None;
    }
    grid.allocate();
    for r in local {
        grid.block_rect(r);
    }
    Some(grid)
}

/// A* over (node, heading) states of a grid.
struct Search<'r, 'a> {
    req: &'r RouteRequest<'a>,
    opt: &'r RouterOptions,
    grid: Grid,
    /// (node, target port index) of reachable target ports.
    targets: Vec<(usize, usize)>,
    off_route: f64,
    open: BinaryHeap<QueueItem>,
    seq: u64,
}

impl Search<'_, '_> {
    fn heuristic(&self, node: usize) -> f64 {
        let nx = self.grid.nx as usize;
        let (x, y) = (self.grid.xs[node % nx], self.grid.ys[node / nx]);
        self.req
            .target
            .ports
            .iter()
            .map(|p| (x - p.stub_end.x).abs() + (y - p.stub_end.y).abs())
            .fold(f64::INFINITY, f64::min)
    }

    fn push(&mut self, f: f64, state: usize, final_port: Option<usize>) {
        self.seq += 1;
        self.open.push(QueueItem { f, seq: self.seq, state, final_port });
    }

    fn relax(&mut self, ss: &mut SearchSpace, state: usize, g: f64, parent: u32, src_port: u8) {
        if g >= ss.g[state] - 1e-12 {
            return;
        }
        ss.g[state] = g;
        ss.parent[state] = parent;
        ss.source_port[state] = src_port;
        let f = g + self.heuristic(state / 4);
        self.push(f, state, None);
    }

    fn is_target(&self, node: usize) -> bool {
        self.targets.iter().any(|&(n, _)| n == node)
    }

    fn seed(&mut self, ss: &mut SearchSpace) {
        for (k, p) in self.req.source.ports.iter().enumerate() {
            let (Some(i), Some(j)) = (index_of(&self.grid.xs, p.stub_end.x), index_of(&self.grid.ys, p.stub_end.y))
            else {
                continue;
            };
            let node = self.grid.node(i as isize, j as isize);
            match p.dir {
                None => {
                    for d in 0..4 {
                        self.relax(ss, node * 4 + d, p.cost, NO_PARENT, k as u8);
                    }
                }
                Some(d) => self.relax(ss, node * 4 + d.index(), p.cost, NO_PARENT, k as u8),
            }
        }
    }

    fn reconstruct(&self, ss: &SearchSpace, item: QueueItem, target_port: usize) -> RouteResult {
        let nx = self.grid.nx as usize;
        let mut nodes = Vec::new();
        let mut s = item.state as u32;
        while s != NO_PARENT {
            nodes.push(s as usize / 4);
            s = ss.parent[s as usize];
        }
        nodes.reverse();
        let src_port = ss.source_port[item.state] as usize;
        let mut pts = Vec::with_capacity(nodes.len() + 2);
        pts.push(self.req.source.ports[src_port].point);
        pts.extend(nodes.iter().map(|&n| Point::new(self.grid.xs[n % nx], self.grid.ys[n / nx])));
        pts.push(self.req.target.ports[target_port].point);
        RouteResult { points: simplify_polyline(&pts), source_port: src_port, target_port, cost: item.f }
    }

    /// Queues the completions of a route at `node` into the target ports there.
    fn complete(&mut self, state: usize, g: f64) {
        let (node, dir) = (state / 4, Dir::from_index(state % 4));
        let ports: Vec<usize> = self.targets.iter().filter(|&&(n, _)| n == node).map(|&(_, k)| k).collect();
        for k in ports {
            let p = self.req.target.ports[k];
            let penalty = match p.dir {
                Some(pd) if dir == pd => 2.0 * self.opt.bend_penalty,
                Some(pd) if dir != pd.opposite() => self.opt.bend_penalty,
                _ => 0.0,
            };
            self.push(g + penalty + p.cost, state, Some(k));
        }
    }

    /// The cost of the grid step from (i, j) heading `nd`, and the node reached; `None` if blocked.
    fn step(&self, i: isize, j: isize, nd: Dir) -> Option<(f64, usize)> {
        let (di, dj) = match nd {
            Dir::East => (1, 0),
            Dir::South => (0, 1),
            Dir::West => (-1, 0),
            Dir::North => (0, -1),
        };
        let (ni, nj) = (i + di, j + dj);
        if ni < 0 || nj < 0 || ni >= self.grid.nx || nj >= self.grid.ny {
            return None;
        }
        let g = &self.grid;
        let (len, prev, crossings) = if nd.is_horizontal() {
            let e = g.h_edge(i.min(ni), j);
            if g.h_blocked[e] {
                return None;
            }
            ((g.xs[ni as usize] - g.xs[i as usize]).abs(), g.h_prev[e], g.h_cross[e])
        } else {
            let e = g.v_edge(i, j.min(nj));
            if g.v_blocked[e] {
                return None;
            }
            ((g.ys[nj as usize] - g.ys[j as usize]).abs(), g.v_prev[e], g.v_cross[e])
        };
        let nnode = g.node(ni, nj);
        if g.node_blocked[nnode] && !self.is_target(nnode) {
            return None;
        }
        let cost = len * (if prev { 1.0 } else { self.off_route }) + f64::from(crossings) * self.opt.crossing_penalty;
        Some((cost, nnode))
    }

    fn expand(&mut self, ss: &mut SearchSpace, state: usize) {
        let (node, dir) = (state / 4, Dir::from_index(state % 4));
        let nx = self.grid.nx as usize;
        let (i, j) = ((node % nx) as isize, (node / nx) as isize);
        let g = ss.g[state];
        self.complete(state, g);
        for nd in Dir::ALL {
            if nd == dir.opposite() {
                continue;
            }
            let Some((mut cost, nnode)) = self.step(i, j, nd) else { continue };
            if nd != dir {
                cost += self.opt.bend_penalty;
            }
            let src = ss.source_port[state];
            self.relax(ss, nnode * 4 + nd.index(), g + cost, state as u32, src);
        }
    }

    fn run(&mut self, ss: &mut SearchSpace) -> Option<RouteResult> {
        self.seed(ss);
        while let Some(item) = self.open.pop() {
            if let Some(port) = item.final_port {
                return Some(self.reconstruct(ss, item, port));
            }
            if ss.closed[item.state] {
                continue;
            }
            ss.closed[item.state] = true;
            self.expand(ss, item.state);
        }
        None
    }
}

fn mark_grid(grid: &mut Grid, req: &RouteRequest<'_>, opt: &RouterOptions, region: Rect) -> bool {
    let use_hysteresis = req.previous.len() >= 2 && opt.hysteresis > 0.0;
    if use_hysteresis {
        for w in req.previous.windows(2) {
            grid.mark_previous(w[0], w[1], opt.channel_tolerance);
        }
    }
    if opt.crossing_penalty > 0.0 {
        for r in req.others.iter().filter(|r| !r.points.is_empty() && qt::intersects(r.bounds, region)) {
            for w in r.points.windows(2) {
                grid.mark_crossing(w[0], w[1]);
            }
        }
    }
    use_hysteresis
}

fn search(req: &RouteRequest<'_>, opt: &RouterOptions, region: Rect, obstacles: &[Rect]) -> Option<RouteResult> {
    let mut grid = build_grid(req, region, obstacles)?;
    let use_hysteresis = mark_grid(&mut grid, req, opt, region);
    let targets: Vec<(usize, usize)> = req
        .target
        .ports
        .iter()
        .enumerate()
        .filter_map(|(k, p)| {
            let i = index_of(&grid.xs, p.stub_end.x)?;
            let j = index_of(&grid.ys, p.stub_end.y)?;
            Some((grid.node(i as isize, j as isize), k))
        })
        .collect();
    if targets.is_empty() {
        return None;
    }
    let states = grid.xs.len() * grid.ys.len() * 4;
    let mut s = Search {
        req,
        opt,
        grid,
        targets,
        off_route: if use_hysteresis { 1.0 + opt.hysteresis } else { 1.0 },
        open: BinaryHeap::new(),
        seq: 0,
    };
    SEARCH_SPACE.with(|cell| match cell.try_borrow_mut() {
        Ok(mut ss) => {
            ss.reset(states);
            s.run(&mut ss)
        }
        Err(_) => {
            let mut ss = SearchSpace::default();
            ss.reset(states);
            s.run(&mut ss)
        }
    })
}

fn terminals_box(req: &RouteRequest<'_>) -> Rect {
    let mut b = Rect::ZERO;
    let mut add = |r: Rect| b = if qt::is_null(b) { r } else { qt::united(b, r) };
    for t in [&req.source, &req.target] {
        for p in &t.ports {
            add(qt::point_rect(p.point));
            add(qt::point_rect(p.stub_end));
        }
        if let Some(sb) = t.shape_bounds.filter(|r| !qt::is_null(*r)) {
            add(sb);
        }
    }
    b
}

/// Removes duplicate and collinear vertices (a vertex within a micron of the segment joining its
/// neighbours, without reversal).
pub fn simplify_polyline(input: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(input.len());
    for &p in input {
        if out.last().is_some_and(|l| (l.x - p.x).abs() < 1e-9 && (l.y - p.y).abs() < 1e-9) {
            continue;
        }
        out.push(p);
    }
    let mut i = 1;
    while i + 1 < out.len() {
        let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
        let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        let ac = (c - a).hypot();
        let dot = (b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y);
        if ac > 0.0 && cross.abs() / ac < 1e-6 && dot >= 0.0 {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

/// Obstacle-avoiding orthogonal route (see the module documentation). `None` when no route exists.
///
/// The search window starts at `region_padding` around the terminals (and the previous route), grows
/// four-fold on failure, and finally covers every obstacle.
pub fn route_orthogonal(req: &RouteRequest<'_>, opt: &RouterOptions) -> Option<RouteResult> {
    if req.source.ports.is_empty() || req.target.ports.is_empty() {
        return None;
    }
    let obstacles = effective_obstacles(req, opt.margin);
    let mut b = terminals_box(req);
    if req.previous.len() >= 2 {
        b = qt::united(b, qt::bounding_rect(req.previous));
    }
    let pad = opt.region_padding.max(2.0 * opt.margin + 1.0);
    for p in [pad, pad * 4.0] {
        if let Some(r) = search(req, opt, qt::inflate(b, p), &obstacles) {
            return Some(r);
        }
    }
    let all = obstacles.iter().fold(b, |acc, r| qt::united(acc, *r));
    search(req, opt, qt::inflate(all, 2.0 * opt.margin + 5.0), &obstacles)
}
