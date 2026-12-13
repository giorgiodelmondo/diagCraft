//! Path bounds and fill polygons computed as Qt's `QPainterPath` computes them, so that hatching
//! matches lDiagrams exactly.

use diagcraft_model::kurbo::{BezPath, PathEl, Point, Rect};

/// Qt's default Bézier flattening threshold.
const FLATTEN_THRESHOLD: f64 = 0.5;

/// Appends the flattened cubic `p` (start excluded) to `poly` (Qt `QBezier::addToPolygon`).
fn add_cubic(p: [Point; 4], poly: &mut Vec<Point>) {
    let mut stack: Vec<([Point; 4], i32)> = vec![(p, 9)];
    while let Some(&(b, level)) = stack.last() {
        let (x4x1, y4y1) = (b[3].x - b[0].x, b[3].y - b[0].y);
        let mut l = x4x1.abs() + y4y1.abs();
        let d = if l > 1.0 {
            (x4x1 * (b[0].y - b[1].y) - y4y1 * (b[0].x - b[1].x)).abs()
                + (x4x1 * (b[0].y - b[2].y) - y4y1 * (b[0].x - b[2].x)).abs()
        } else {
            l = 1.0;
            (b[0].x - b[1].x).abs() + (b[0].y - b[1].y).abs() + (b[0].x - b[2].x).abs() + (b[0].y - b[2].y).abs()
        };
        if d < FLATTEN_THRESHOLD * l || level == 0 {
            poly.push(b[3]);
            stack.pop();
        } else {
            let (first, second) = split(b);
            let top = stack.len() - 1;
            stack[top] = (second, level - 1);
            stack.push((first, level - 1));
        }
    }
}

/// De Casteljau halves, computed as Qt's `QBezier::split`.
fn split(b: [Point; 4]) -> ([Point; 4], [Point; 4]) {
    let half = |f: fn(Point) -> f64| {
        let (v1, v2, v3, v4) = (f(b[0]), f(b[1]), f(b[2]), f(b[3]));
        let c = (v2 + v3) * 0.5;
        let a2 = (v1 + v2) * 0.5;
        let b3 = (v3 + v4) * 0.5;
        let a3 = (a2 + c) * 0.5;
        let b2 = (b3 + c) * 0.5;
        let m = (a3 + b2) * 0.5;
        ([v1, a2, a3, m], [m, b2, b3, v4])
    };
    let (xa, xb) = half(|p| p.x);
    let (ya, yb) = half(|p| p.y);
    let pts = |x: [f64; 4], y: [f64; 4]| std::array::from_fn(|i| Point::new(x[i], y[i]));
    (pts(xa, ya), pts(xb, yb))
}

/// The flattened subpaths (Qt `toSubpathPolygons`): closed subpaths end at their start.
fn subpath_polygons(path: &BezPath) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    let mut cur: Vec<Point> = Vec::new();
    let mut last = Point::ZERO;
    let mut start = Point::ZERO;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if cur.len() > 1 {
                    out.push(std::mem::take(&mut cur));
                }
                cur.clear();
                cur.push(p);
                start = p;
                last = p;
            }
            PathEl::LineTo(p) => {
                cur.push(p);
                last = p;
            }
            PathEl::QuadTo(c, p) => {
                let c1 = Point::new((last.x + 2.0 * c.x) / 3.0, (last.y + 2.0 * c.y) / 3.0);
                let c2 = Point::new((p.x + 2.0 * c.x) / 3.0, (p.y + 2.0 * c.y) / 3.0);
                add_cubic([last, c1, c2, p], &mut cur);
                last = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                add_cubic([last, c1, c2, p], &mut cur);
                last = p;
            }
            PathEl::ClosePath => {
                // Qt snaps a nearly closed subpath onto its start, else adds the closing line.
                if (last - start).hypot() < 1e-9 {
                    if let Some(p) = cur.last_mut() {
                        *p = start;
                    }
                } else {
                    cur.push(start);
                }
                last = start;
            }
        }
    }
    if cur.len() > 1 {
        out.push(cur);
    }
    out
}

fn bounds(poly: &[Point]) -> Rect {
    let mut r = Rect::new(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in poly {
        r = Rect::new(r.x0.min(p.x), r.y0.min(p.y), r.x1.max(p.x), r.y1.max(p.y));
    }
    r
}

/// Qt `QRectF::intersects`: strict overlap, degenerate rectangles never intersect.
fn intersects(a: Rect, b: Rect) -> bool {
    if a.x0 == a.x1 || b.x0 == b.x1 || a.y0 == a.y1 || b.y0 == b.y1 {
        return false;
    }
    !(a.x0 >= b.x1 || b.x0 >= a.x1 || a.y0 >= b.y1 || b.y0 >= a.y1)
}

/// The fill polygons of `path`: subpaths whose bounds overlap are joined into one polygon.
pub(crate) fn fill_polygons(path: &BezPath) -> Vec<Vec<Point>> {
    let flats = subpath_polygons(path);
    let count = flats.len();
    let rects: Vec<Rect> = flats.iter().map(|p| bounds(p)).collect();
    let mut isects: Vec<Vec<usize>> = vec![Vec::new(); count];
    for j in 0..count {
        if flats[j].len() <= 2 {
            continue;
        }
        for i in 0..count {
            if intersects(rects[j], rects[i]) {
                isects[j].push(i);
            }
        }
    }
    for i in 0..count {
        let mut j = 0;
        while j < isects[i].len() {
            let isect_j = isects[i][j];
            j += 1;
            if isect_j == i {
                continue;
            }
            for k in 0..isects[isect_j].len() {
                let isect_k = isects[isect_j][k];
                if isect_k != i && !isects[i].contains(&isect_k) {
                    isects[i].push(isect_k);
                }
            }
            isects[isect_j].clear();
        }
    }
    let mut polys = Vec::new();
    for list in &isects {
        if list.is_empty() {
            continue;
        }
        let mut build_up: Vec<Point> = Vec::new();
        for &k in list {
            let sub = &flats[k];
            build_up.extend_from_slice(sub);
            let closed = |p: &[Point]| !p.is_empty() && p.first() == p.last();
            if !closed(sub)
                && let Some(&f) = sub.first()
            {
                build_up.push(f);
            }
            if !closed(&build_up)
                && let Some(&f) = build_up.first()
            {
                build_up.push(f);
            }
        }
        polys.push(build_up);
    }
    polys
}

/// A point of the cubic `b` at `t` (Qt `QBezier::pointAt`).
fn point_at(b: &[Point; 4], t: f64) -> Point {
    let m = 1.0 - t;
    let along = |f: fn(&Point) -> f64| {
        let (v1, v2, v3, v4) = (f(&b[0]), f(&b[1]), f(&b[2]), f(&b[3]));
        let (mut a, mut bb) = (v1 * m + v2 * t, v2 * m + v3 * t);
        let c = v3 * m + v4 * t;
        a = a * m + bb * t;
        bb = bb * m + c * t;
        a * m + bb * t
    };
    Point::new(along(|p| p.x), along(|p| p.y))
}

/// Qt `qFuzzyIsNull` for doubles.
fn fuzzy_null(v: f64) -> bool {
    v.abs() <= 1e-12
}

/// Bounds of a cubic (Qt `qt_painterpath_bezier_extrema`): the end points and the points at the
/// roots of the derivative.
fn cubic_bounds(b: &[Point; 4], r: &mut [f64; 4]) {
    let mut check = |t: f64| {
        if (0.0..=1.0).contains(&t) {
            let p = point_at(b, t);
            if p.x < r[0] {
                r[0] = p.x;
            } else if p.x > r[2] {
                r[2] = p.x;
            }
            if p.y < r[1] {
                r[1] = p.y;
            } else if p.y > r[3] {
                r[3] = p.y;
            }
        }
    };
    for f in [|p: &Point| p.x, |p: &Point| p.y] {
        let (v1, v2, v3, v4) = (f(&b[0]), f(&b[1]), f(&b[2]), f(&b[3]));
        let a = -v1 + 3.0 * v2 - 3.0 * v3 + v4;
        let bb = 2.0 * v1 - 4.0 * v2 + 2.0 * v3;
        let c = -v1 + v2;
        if fuzzy_null(a) {
            if !fuzzy_null(bb) {
                check(-c / bb);
            }
        } else {
            let disc = bb * bb - 4.0 * a * c;
            if disc >= 0.0 {
                let root = disc.sqrt();
                let rcp = 1.0 / (2.0 * a);
                check((-bb + root) * rcp);
                check((-bb - root) * rcp);
            }
        }
    }
}

/// The bounding rectangle of `path` (Qt `QPainterPath::boundingRect`).
pub(crate) fn bounding_rect(path: &BezPath) -> Rect {
    let mut r = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let add = |p: Point, r: &mut [f64; 4]| {
        r[0] = r[0].min(p.x);
        r[1] = r[1].min(p.y);
        r[2] = r[2].max(p.x);
        r[3] = r[3].max(p.y);
    };
    let mut last = Point::ZERO;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => {
                add(p, &mut r);
                last = p;
            }
            PathEl::QuadTo(c, p) => {
                let c1 = Point::new((last.x + 2.0 * c.x) / 3.0, (last.y + 2.0 * c.y) / 3.0);
                let c2 = Point::new((p.x + 2.0 * c.x) / 3.0, (p.y + 2.0 * c.y) / 3.0);
                let b = [last, c1, c2, p];
                let mut cr = [last.x.min(p.x), last.y.min(p.y), last.x.max(p.x), last.y.max(p.y)];
                cubic_bounds(&b, &mut cr);
                add(Point::new(cr[0], cr[1]), &mut r);
                add(Point::new(cr[2], cr[3]), &mut r);
                last = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                let b = [last, c1, c2, p];
                let mut cr = [last.x.min(p.x), last.y.min(p.y), last.x.max(p.x), last.y.max(p.y)];
                cubic_bounds(&b, &mut cr);
                add(Point::new(cr[0], cr[1]), &mut r);
                add(Point::new(cr[2], cr[3]), &mut r);
                last = p;
            }
            PathEl::ClosePath => {}
        }
    }
    if r[0] > r[2] { Rect::ZERO } else { Rect::new(r[0], r[1], r[2], r[3]) }
}
