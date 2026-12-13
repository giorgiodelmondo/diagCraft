//! Path building and arc-length parametrisation ("attach anywhere" glue), on kurbo.

use kurbo::{Affine, BezPath, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point, Rect, Vec2};
use std::f64::consts::PI;

/// Tolerance for coincident geometry points, mm.
pub(crate) const GEOM_EPS: f64 = 1e-6;
const ARCLEN_ACCURACY: f64 = 1e-6;

/// Wraps an angle to [0, 2π).
pub(crate) fn normalize_angle(a: f64) -> f64 {
    let a = a % (2.0 * PI);
    if a < 0.0 { a + 2.0 * PI } else { a }
}

/// A path being built, with its current point and subpath start tracked as Qt's QPainterPath does.
#[derive(Default)]
pub(crate) struct PathBuilder {
    pub path: BezPath,
    current: Point,
    sub_start: Point,
    elements_in_sub: usize,
}

impl PathBuilder {
    pub fn current(&self) -> Point {
        self.current
    }
    pub fn move_to(&mut self, p: Point) {
        self.path.move_to(p);
        self.current = p;
        self.sub_start = p;
        self.elements_in_sub = 1;
    }
    pub fn line_to(&mut self, p: Point) {
        self.path.line_to(p);
        self.current = p;
        self.elements_in_sub += 1;
    }
    pub fn quad_to(&mut self, c: Point, p: Point) {
        self.path.quad_to(c, p);
        self.current = p;
        self.elements_in_sub += 1;
    }
    pub fn curve_to(&mut self, c1: Point, c2: Point, p: Point) {
        self.path.curve_to(c1, c2, p);
        self.current = p;
        self.elements_in_sub += 1;
    }
    pub fn close(&mut self) {
        self.path.close_path();
        self.current = self.sub_start;
    }
    /// Closes the subpath when it came back to its start.
    pub fn close_if_back(&mut self) {
        if self.elements_in_sub > 1 && (self.current - self.sub_start).hypot() < GEOM_EPS {
            self.close();
        }
        self.elements_in_sub = 0;
    }

    /// Appends a circular arc (centre `c`, radius `r`, from angle `a0` sweeping `sweep` radians,
    /// parametrised `c + r(cos t, sin t)`) as cubic Béziers, mapping every point through `map`.
    pub fn circle_arc(&mut self, c: Point, r: f64, a0: f64, sweep: f64, map: Affine) {
        let n = ((sweep.abs() / (PI / 2.0) - 1e-9).ceil() as i64).max(1);
        let h = sweep / n as f64;
        let k = 4.0 / 3.0 * (h / 4.0).tan();
        for i in 0..n {
            let s = a0 + i as f64 * h;
            let e = s + h;
            let p0 = c + r * Vec2::new(s.cos(), s.sin());
            let p3 = c + r * Vec2::new(e.cos(), e.sin());
            let c1 = p0 + k * r * Vec2::new(-s.sin(), s.cos());
            let c2 = p3 - k * r * Vec2::new(-e.sin(), e.cos());
            self.curve_to(map * c1, map * c2, map * p3);
        }
    }

    /// Arc from the current point through `mid` to `end`, circular after mapping through
    /// `to_circle`. A straight line when the points are collinear.
    pub fn arc_through(&mut self, mid: Point, end: Point, to_circle: Affine) {
        let start = self.current;
        let det = to_circle.determinant();
        let p1 = to_circle * start;
        let p2 = to_circle * mid;
        let p3 = to_circle * end;
        let d = 2.0 * (p1.x * (p2.y - p3.y) + p2.x * (p3.y - p1.y) + p3.x * (p1.y - p2.y));
        let scale = [p1.x.abs(), p1.y.abs(), p3.x.abs(), p3.y.abs(), 1.0].into_iter().fold(0.0, f64::max);
        if det.abs() < 1e-300 || d.abs() < 1e-9 * scale * scale {
            self.line_to(end);
            return;
        }
        let back = to_circle.inverse();
        let s1 = p1.x * p1.x + p1.y * p1.y;
        let s2 = p2.x * p2.x + p2.y * p2.y;
        let s3 = p3.x * p3.x + p3.y * p3.y;
        let c = Point::new(
            (s1 * (p2.y - p3.y) + s2 * (p3.y - p1.y) + s3 * (p1.y - p2.y)) / d,
            (s1 * (p3.x - p2.x) + s2 * (p1.x - p3.x) + s3 * (p2.x - p1.x)) / d,
        );
        let r = (p1 - c).hypot();
        let t1 = (p1.y - c.y).atan2(p1.x - c.x);
        let t2 = (p2.y - c.y).atan2(p2.x - c.x);
        let t3 = (p3.y - c.y).atan2(p3.x - c.x);
        let mut total = normalize_angle(t3 - t1);
        if total < 1e-12 {
            total = 2.0 * PI; // start == end: full circle
        }
        let to_mid = normalize_angle(t2 - t1);
        let sweep = if to_mid <= total { total } else { total - 2.0 * PI };
        self.circle_arc(c, r, t1, sweep, back);
    }
}

/// An outline with its segments measured, for arc-length queries.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    path: BezPath,
    segments: Vec<PathSeg>,
    /// Cumulative length at the end of each segment.
    ends: Vec<f64>,
}

impl Outline {
    /// Measures `path`.
    pub fn new(path: BezPath) -> Self {
        let segments: Vec<PathSeg> = path.segments().collect();
        let mut ends = Vec::with_capacity(segments.len());
        let mut total = 0.0;
        for seg in &segments {
            total += seg.arclen(ARCLEN_ACCURACY);
            ends.push(total);
        }
        Outline { path, segments, ends }
    }

    /// The path.
    pub fn path(&self) -> &BezPath {
        &self.path
    }

    /// Whether the outline has no elements.
    pub fn is_empty(&self) -> bool {
        self.path.elements().is_empty()
    }

    /// The total length.
    pub fn length(&self) -> f64 {
        self.ends.last().copied().unwrap_or(0.0)
    }

    /// The point at arc-length fraction `t` (wrapped to [0, 1)).
    pub fn point_at(&self, t: f64) -> Point {
        let total = self.length();
        if self.segments.is_empty() || total <= 0.0 {
            return self.first_point();
        }
        let target = wrap(t) * total;
        let i = self.ends.partition_point(|&end| end < target).min(self.segments.len() - 1);
        let seg = self.segments[i];
        let start = if i == 0 { 0.0 } else { self.ends[i - 1] };
        let len = self.ends[i] - start;
        if len <= 0.0 {
            return seg.eval(0.0);
        }
        let u = seg.inv_arclen(target - start, ARCLEN_ACCURACY).clamp(0.0, 1.0);
        seg.eval(u)
    }

    fn first_point(&self) -> Point {
        match self.path.elements().first() {
            Some(PathEl::MoveTo(p)) => *p,
            _ => Point::ZERO,
        }
    }

    /// The parameter of the outline point nearest to `p`, and its distance.
    pub fn nearest_t(&self, p: Point) -> (f64, f64) {
        if self.is_empty() {
            return (0.0, 0.0);
        }
        const SAMPLES: usize = 200;
        let dist2 = |t: f64| (self.point_at(t) - p).hypot2();
        let mut best = 0usize;
        let mut best_d = dist2(0.0);
        for i in 1..SAMPLES {
            let d = dist2(i as f64 / SAMPLES as f64);
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        // Ternary refinement around the best sample (unwrapped interval, wrapped on evaluation).
        let mut lo = (best as f64 - 1.0) / SAMPLES as f64;
        let mut hi = (best as f64 + 1.0) / SAMPLES as f64;
        for _ in 0..40 {
            let m1 = lo + (hi - lo) / 3.0;
            let m2 = hi - (hi - lo) / 3.0;
            if dist2(m1) < dist2(m2) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        let t = wrap((lo + hi) / 2.0);
        (t, dist2(t).sqrt())
    }

    /// The unit normal at `t` pointing away from the outline's bounding-box centre.
    pub fn outward_normal(&self, t: f64) -> Vec2 {
        const E: f64 = 1e-3;
        let a = self.point_at(t - E);
        let b = self.point_at(t + E);
        let mut n = Vec2::new(b.y - a.y, -(b.x - a.x));
        let len = n.hypot();
        if len < 1e-12 {
            return Vec2::ZERO;
        }
        n /= len;
        let c = self.bounds().center();
        if n.dot(self.point_at(t) - c) < 0.0 {
            n = -n;
        }
        n
    }

    /// The bounding box.
    pub fn bounds(&self) -> Rect {
        kurbo::Shape::bounding_box(&self.path)
    }
}

/// Wraps a perimeter parameter to [0, 1).
pub fn wrap(t: f64) -> f64 {
    let t = t % 1.0;
    if t < 0.0 { t + 1.0 } else { t }
}

/// The bounding box of the rectangle `r` mapped through `a`.
pub fn map_rect(a: Affine, r: Rect) -> Rect {
    let corners = [
        a * Point::new(r.x0, r.y0),
        a * Point::new(r.x1, r.y0),
        a * Point::new(r.x1, r.y1),
        a * Point::new(r.x0, r.y1),
    ];
    bounds_of(corners).unwrap_or(Rect::ZERO)
}

/// The bounding box of `points`, including degenerate (zero-size) boxes; `None` when empty.
pub fn bounds_of(points: impl IntoIterator<Item = Point>) -> Option<Rect> {
    let mut it = points.into_iter();
    let first = it.next()?;
    Some(it.fold(Rect::from_points(first, first), |r, p| {
        Rect::new(r.x0.min(p.x), r.y0.min(p.y), r.x1.max(p.x), r.y1.max(p.y))
    }))
}

/// The union of two boxes, keeping degenerate (zero-size) ones (unlike `Rect::union` semantics in Qt).
pub fn union(a: Rect, b: Rect) -> Rect {
    Rect::new(a.x0.min(b.x0), a.y0.min(b.y0), a.x1.max(b.x1), a.y1.max(b.y1))
}

/// Drops duplicate vertices and vertices on the line through their neighbours.
pub fn simplify_polyline(input: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(input.len());
    for &p in input {
        if out.last().is_some_and(|last| (*last - p).hypot() < 1e-6) {
            continue;
        }
        out.push(p);
    }
    let mut i = 1;
    while i + 1 < out.len() {
        let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cross.abs() < 1e-9 {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

/// The distance from `p` to the segment `a`–`b`.
pub fn distance_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let len2 = ab.hypot2();
    let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).hypot()
}

/// The distance from `p` to the polyline; infinity when it is empty.
pub fn distance_to_polyline(polyline: &[Point], p: Point) -> f64 {
    match polyline {
        [] => f64::INFINITY,
        [only] => (p - *only).hypot(),
        _ => polyline.windows(2).map(|w| distance_to_segment(p, w[0], w[1])).fold(f64::INFINITY, f64::min),
    }
}
