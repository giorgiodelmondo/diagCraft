//! Channel separation, ported from lDiagrams `src/routing/Nudging.cpp`.
//!
//! Parallel overlapping segments of different routes that share a channel (same coordinate) are
//! spread apart at `nudge_pitch`, ordered so that the routes do not cross where they leave the
//! channel. The spread is limited by the free space to the nearest obstacles. Ends glued with fixed
//! attachments never move; dynamic ends on the same side fan out.

use crate::types::{Dir, Obstacle, RouterOptions, segment_dir};
use diagcraft_model::kurbo::{BezPath, Point, Rect, Shape as _};

const EPS: f64 = 1e-6;
const BIG: f64 = 1e9;
const MIN_PITCH: f64 = 0.3;

/// One end of a route, for nudging.
#[derive(Clone, Copy, Debug, Default)]
pub struct NudgeEnd<'a> {
    /// The end may slide along the attached side (dynamic glue): the terminal segment can be
    /// spread like any other segment, and the end point is re-projected onto `outline`.
    pub movable: bool,
    /// Leaving direction of the terminal segment.
    pub dir: Option<Dir>,
    /// Glued shape outline (movable ends only).
    pub outline: Option<&'a BezPath>,
    /// Bounds of the glued shape.
    pub shape_bounds: Rect,
}

/// A route to nudge.
#[derive(Clone, Debug, Default)]
pub struct NudgeRoute<'a> {
    /// In: the raw orthogonal route; out: the nudged route.
    pub points: Vec<Point>,
    /// Begin and end.
    pub ends: [NudgeEnd<'a>; 2],
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    route: usize,
    /// `points[index]` -> `points[index + 1]`.
    index: usize,
    vertical: bool,
    coord: f64,
    lo: f64,
    hi: f64,
    fixed: bool,
    min_off: f64,
    max_off: f64,
    offset: f64,
}

/// Cursor walking a polyline vertex by vertex in a given direction.
#[derive(Clone, Copy)]
struct Cursor<'p> {
    pts: &'p [Point],
    /// Index of the vertex ahead.
    next: isize,
    /// +1 or -1.
    step: isize,
}

impl Cursor<'_> {
    fn at(&self) -> Point {
        self.pts[self.next as usize]
    }
    fn dir_after(&self) -> Option<Dir> {
        let k = self.next + self.step;
        if k < 0 || k >= self.pts.len() as isize {
            return None;
        }
        segment_dir(self.at(), self.pts[k as usize])
    }
}

/// Which side B must lie on when the first route leaving the shared line turns `t`.
fn side_from_turn(t: Option<Dir>, d: Dir, a_first: bool) -> i32 {
    let Some(t) = t else { return 0 };
    if t == d || t == d.opposite() {
        return 0;
    }
    let first_left = t == d.left();
    let b_left = if a_first { !first_left } else { first_left };
    if b_left { 1 } else { -1 }
}

/// Walks routes A and B (which share the line of segments `ka` / `kb`) along A's direction
/// (forward) or against it until they separate. +1 if B must lie to the left of A (relative to the
/// walking direction) to avoid a crossing, -1 for right, 0 if undetermined.
fn walk_side(a: &[Point], ka: usize, b: &[Point], kb: usize, forward: bool) -> i32 {
    let (Some(da), Some(db)) = (segment_dir(a[ka], a[ka + 1]), segment_dir(b[kb], b[kb + 1])) else { return 0 };
    let mut d = if forward { da } else { da.opposite() };
    let (ka, kb) = (ka as isize, kb as isize);
    let mut ca = if forward { Cursor { pts: a, next: ka + 1, step: 1 } } else { Cursor { pts: a, next: ka, step: -1 } };
    let mut cb = if db == d { Cursor { pts: b, next: kb + 1, step: 1 } } else { Cursor { pts: b, next: kb, step: -1 } };

    for _ in 0..64 {
        let dv = d.vector();
        let pa = ca.at().to_vec2().dot(dv);
        let pb = cb.at().to_vec2().dot(dv);
        if (pa - pb).abs() > EPS {
            // The route whose vertex comes first leaves the shared line there.
            let a_first = pa < pb;
            return side_from_turn(if a_first { ca.dir_after() } else { cb.dir_after() }, d, a_first);
        }
        let (Some(ta), Some(tb)) = (ca.dir_after(), cb.dir_after()) else { return 0 };
        if ta == tb {
            // Turning together: relative sides are preserved.
            ca.next += ca.step;
            cb.next += cb.step;
            d = ta;
            continue;
        }
        if ta == d || tb == d || ta == d.opposite() || tb == d.opposite() {
            return 0;
        }
        return if tb == d.left() { 1 } else { -1 };
    }
    0
}

/// +1 if segment b should get a larger coordinate than segment a, -1 smaller, 0 don't care.
fn compare_in_channel(routes: &[NudgeRoute<'_>], a: &Seg, b: &Seg) -> i32 {
    let pa = &routes[a.route].points;
    let pb = &routes[b.route].points;
    let mut rel = walk_side(pa, a.index, pb, b.index, true);
    if rel == 0 {
        rel = -walk_side(pa, a.index, pb, b.index, false);
    }
    if rel == 0 {
        return 0;
    }
    let Some(da) = segment_dir(pa[a.index], pa[a.index + 1]) else { return 0 };
    let left = da.left().vector();
    let axis = if a.vertical { left.x } else { left.y };
    if (rel > 0) == (axis > 0.0) { 1 } else { -1 }
}

/// Where the line at `coord` meets the border of a movable end's shape.
fn border_point(end: &NudgeEnd<'_>, coord: f64, vertical_seg: bool) -> Option<Point> {
    let outline = end.outline?;
    let b = end.shape_bounds;
    let mut inside = if vertical_seg { Point::new(coord, b.center().y) } else { Point::new(b.center().x, coord) };
    let mut out = inside;
    match end.dir? {
        Dir::East => out.x = b.x1 + 1.0,
        Dir::West => out.x = b.x0 - 1.0,
        Dir::South => out.y = b.y1 + 1.0,
        Dir::North => out.y = b.y0 - 1.0,
    }
    if !outline.contains(inside) || outline.contains(out) {
        return None;
    }
    for _ in 0..40 {
        let mid = inside.midpoint(out);
        if outline.contains(mid) {
            inside = mid;
        } else {
            out = mid;
        }
    }
    Some(inside.midpoint(out))
}

/// Restricts a terminal segment of a movable end to its side; false if it must stay fixed.
fn limit_to_side(s: &mut Seg, end: &NudgeEnd<'_>, pitch: f64) -> bool {
    let Some(dir) = end.dir.filter(|_| end.movable) else { return false };
    if s.vertical == dir.is_horizontal() {
        return false;
    }
    let b = end.shape_bounds;
    let (lo, hi) = if s.vertical { (b.x0, b.x1) } else { (b.y0, b.y1) };
    let inset = pitch.min((hi - lo) / 4.0);
    s.min_off = s.min_off.max(lo + inset - s.coord);
    s.max_off = s.max_off.min(hi - inset - s.coord);
    s.min_off <= s.max_off
}

fn make_seg(route: usize, index: usize, a: Point, b: Point) -> Option<Seg> {
    let base = Seg {
        route,
        index,
        vertical: false,
        coord: 0.0,
        lo: 0.0,
        hi: 0.0,
        fixed: false,
        min_off: -BIG,
        max_off: BIG,
        offset: 0.0,
    };
    if (a.x - b.x).abs() <= EPS && (a.y - b.y).abs() > EPS {
        Some(Seg { vertical: true, coord: a.x, lo: a.y.min(b.y), hi: a.y.max(b.y), ..base })
    } else if (a.y - b.y).abs() <= EPS && (a.x - b.x).abs() > EPS {
        Some(Seg { coord: a.y, lo: a.x.min(b.x), hi: a.x.max(b.x), ..base })
    } else {
        None // degenerate or diagonal (straight style): never nudged
    }
}

fn collect_segments(routes: &[NudgeRoute<'_>], pitch: f64) -> (Vec<Seg>, Vec<Seg>) {
    let (mut vertical, mut horizontal) = (Vec::new(), Vec::new());
    for (r, route) in routes.iter().enumerate() {
        let pts = &route.points;
        let n = pts.len();
        for k in 0..n.saturating_sub(1) {
            let Some(mut s) = make_seg(r, k, pts[k], pts[k + 1]) else { continue };
            if k == 0 && !limit_to_side(&mut s, &route.ends[0], pitch) {
                s.fixed = true;
            }
            if k + 2 == n && !limit_to_side(&mut s, &route.ends[1], pitch) {
                s.fixed = true;
            }
            if s.vertical { vertical.push(s) } else { horizontal.push(s) }
        }
    }
    (vertical, horizontal)
}

/// The offsets a cluster may move to without coming closer than `clearance` to an obstacle.
fn free_space(segs: &[Seg], cluster: &[usize], obstacles: &[Obstacle], clearance: f64) -> (f64, f64) {
    let first = &segs[cluster[0]];
    let (vertical, c) = (first.vertical, first.coord);
    let lo = cluster.iter().map(|&i| segs[i].lo).fold(BIG, f64::min);
    let hi = cluster.iter().map(|&i| segs[i].hi).fold(-BIG, f64::max);
    let (mut space_lo, mut space_hi) = (BIG, BIG);
    for o in obstacles {
        let r = o.bounds;
        let (o_lo, o_hi) = if vertical { (r.y0, r.y1) } else { (r.x0, r.x1) };
        if o_hi.min(hi) - o_lo.max(lo) <= EPS {
            continue;
        }
        let (c_lo, c_hi) = if vertical { (r.x0, r.x1) } else { (r.y0, r.y1) };
        if c_hi <= c + EPS {
            space_lo = space_lo.min(c - c_hi);
        } else if c_lo >= c - EPS {
            space_hi = space_hi.min(c_lo - c);
        }
    }
    (0.0f64.min(-(space_lo - clearance)), 0.0f64.max(space_hi - clearance))
}

/// The cluster members in channel order (Copeland ranking of the pairwise relations).
fn channel_order(routes: &[NudgeRoute<'_>], segs: &[Seg], cluster: &[usize]) -> Vec<usize> {
    let m = cluster.len();
    let mut score = vec![0usize; m];
    for a in 0..m {
        for b in a + 1..m {
            let rel = compare_in_channel(routes, &segs[cluster[a]], &segs[cluster[b]]);
            if rel > 0 {
                score[b] += 1;
            }
            if rel < 0 {
                score[a] += 1;
            }
        }
    }
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&x, &y| {
        let (sx, sy) = (&segs[cluster[x]], &segs[cluster[y]]);
        score[x].cmp(&score[y]).then(sx.route.cmp(&sy.route)).then(sx.index.cmp(&sy.index))
    });
    order
}

/// Lane offsets: around the shared fixed lane when there is one, else centred and shifted into the
/// free space.
fn lane_offsets(n: usize, fixed_slot: Option<usize>, allowed: (f64, f64), pitch: f64) -> Vec<f64> {
    let (allowed_lo, allowed_hi) = allowed;
    if let Some(fs) = fixed_slot {
        let mut p = pitch;
        if fs > 0 {
            p = p.min(-allowed_lo / fs as f64);
        }
        if fs < n - 1 {
            p = p.min(allowed_hi / (n - 1 - fs) as f64);
        }
        let p = p.max(MIN_PITCH);
        return (0..n).map(|k| (k as f64 - fs as f64) * p).collect();
    }
    let width = allowed_hi - allowed_lo;
    let p = MIN_PITCH.max(pitch.min(width / (n - 1) as f64));
    let mut off: Vec<f64> = (0..n).map(|k| (k as f64 - (n - 1) as f64 / 2.0) * p).collect();
    let (lo, hi) = (off[0], off[n - 1]);
    let shift = if hi - lo > width {
        (allowed_lo + allowed_hi) / 2.0
    } else if lo < allowed_lo {
        allowed_lo - lo
    } else if hi > allowed_hi {
        allowed_hi - hi
    } else {
        0.0
    };
    for o in &mut off {
        *o += shift;
    }
    off
}

fn spread_cluster(
    routes: &[NudgeRoute<'_>],
    segs: &mut [Seg],
    cluster: &[usize],
    obstacles: &[Obstacle],
    opt: &RouterOptions,
) {
    // Lanes: every movable segment gets its own; all fixed segments share one at offset 0.
    let mut lanes: Vec<Vec<usize>> = Vec::new();
    let mut fixed_slot: Option<usize> = None;
    for k in channel_order(routes, segs, cluster) {
        let idx = cluster[k];
        if segs[idx].fixed {
            let slot = *fixed_slot.get_or_insert_with(|| {
                lanes.push(Vec::new());
                lanes.len() - 1
            });
            lanes[slot].push(idx);
        } else {
            lanes.push(vec![idx]);
        }
    }
    let n = lanes.len();
    if n < 2 {
        return;
    }
    let allowed = free_space(segs, cluster, obstacles, opt.margin / 2.0);
    let off = lane_offsets(n, fixed_slot, allowed, opt.nudge_pitch);
    for (lane, &o) in lanes.iter().zip(&off) {
        for &idx in lane {
            let s = &mut segs[idx];
            if !s.fixed {
                s.offset = o.clamp(allowed.0, allowed.1).max(s.min_off).min(s.max_off);
            }
        }
    }
}

fn process_orientation(routes: &[NudgeRoute<'_>], segs: &mut [Seg], obstacles: &[Obstacle], opt: &RouterOptions) {
    let mut idx: Vec<usize> = (0..segs.len()).collect();
    idx.sort_by(|&a, &b| segs[a].coord.total_cmp(&segs[b].coord).then(segs[a].lo.total_cmp(&segs[b].lo)));
    let mut cluster: Vec<usize> = Vec::new();
    let mut cluster_hi = 0.0;
    for k in idx {
        let s = segs[k];
        if let Some(&head) = cluster.first()
            && ((segs[head].coord - s.coord).abs() > EPS || s.lo >= cluster_hi - EPS)
        {
            if cluster.len() >= 2 {
                spread_cluster(routes, segs, &cluster, obstacles, opt);
            }
            cluster.clear();
        }
        if cluster.is_empty() {
            cluster_hi = s.hi;
        }
        cluster.push(k);
        cluster_hi = f64::max(cluster_hi, s.hi);
    }
    if cluster.len() >= 2 {
        spread_cluster(routes, segs, &cluster, obstacles, opt);
    }
}

fn apply_offsets(routes: &mut [NudgeRoute<'_>], segs: &[Seg]) {
    for s in segs {
        if s.offset.abs() < 1e-12 {
            continue;
        }
        let route = &mut routes[s.route];
        let last = route.points.len() - 1;
        let c = s.coord + s.offset;
        // Movable (dynamic) ends slide along the border: re-project the end point first.
        let mut start_pt = None;
        let mut end_pt = None;
        if s.index == 0 {
            let Some(p) = border_point(&route.ends[0], c, s.vertical) else { continue };
            start_pt = Some(p);
        }
        if s.index + 1 == last {
            let Some(p) = border_point(&route.ends[1], c, s.vertical) else { continue };
            end_pt = Some(p);
        }
        for k in [s.index, s.index + 1] {
            if s.vertical {
                route.points[k].x = c;
            } else {
                route.points[k].y = c;
            }
        }
        if let Some(p) = start_pt {
            route.points[0] = p;
        }
        if let Some(p) = end_pt {
            route.points[last] = p;
        }
    }
}

/// Spreads apart parallel segments sharing a channel (see the module documentation).
pub fn nudge_routes(routes: &mut [NudgeRoute<'_>], obstacles: &[Obstacle], opt: &RouterOptions) {
    let (mut vertical, mut horizontal) = collect_segments(routes, opt.nudge_pitch);
    // Both orientations are ordered on the raw routes, then applied together: a vertical move only
    // changes x of its two vertices, a horizontal move only y, so they commute.
    process_orientation(routes, &mut vertical, obstacles, opt);
    process_orientation(routes, &mut horizontal, obstacles, opt);
    apply_offsets(routes, &vertical);
    apply_offsets(routes, &horizontal);
}
