//! Free drawing shapes (line, polyline, arc and freeform tools) and vertex editing.
//!
//! Drawn shapes are ordinary [`ShapeKind::Path`] shapes with one geometry section in shape-local mm
//! (origin at the top left of the box, y down); the box is the bounding box of the drawn path, so
//! they write to VSDX as plain 2-D shapes (MoveTo / LineTo / ArcTo rows) and read back unchanged.
//! Vertex editing works on any Path shape whose single visible section only contains MoveTo (first
//! row), LineTo and ArcTo rows (see [`is_vertex_editable`]), imported Visio polylines included.
//!
//! All functions work in page millimetres; rotation, flips and a resized box are honoured: the edit
//! is done in the shape's local frame and the box is refitted around the new path without moving
//! the other vertices on the page.
//!
//! Ported from lDiagrams `core/Drawing.cpp` (arrow-head painting lives with the renderer).

use crate::cell::names;
use crate::geom::{bounds_of, distance_to_polyline, distance_to_segment, normalize_angle};
use crate::shape::{GeomRowType, GeometryRow, GeometrySection, Shape, ShapeKind};
use kurbo::{PathEl, Point, Rect, Size, Vec2};
use std::f64::consts::PI;

const EPS: f64 = 1e-6;
/// Flattening tolerance for hit-testing curved segments, mm.
const FLATTEN_TOLERANCE: f64 = 1e-3;

/// Editable form of a drawn section, in shape-local coordinates at the reference size.
#[derive(Clone, Debug, Default)]
struct Model {
    /// Vertices (closed: without the closing duplicate).
    pts: Vec<Point>,
    /// Per segment, 0 = straight.
    bows: Vec<f64>,
    closed: bool,
}

impl Model {
    fn segments(&self) -> usize {
        if self.closed { self.pts.len() } else { self.pts.len().saturating_sub(1) }
    }
    fn seg_start(&self, i: usize) -> Point {
        self.pts[i]
    }
    fn seg_end(&self, i: usize) -> Point {
        self.pts[(i + 1) % self.pts.len()]
    }
    fn bow(&self, i: usize) -> f64 {
        self.bows.get(i).copied().unwrap_or(0.0)
    }
}

fn same_point(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < EPS && (a.y - b.y).abs() < EPS
}

/// The unit normal of the chord `a`->`b` (same convention as ArcTo rows) and the chord length.
fn chord_normal(a: Point, b: Point) -> (Vec2, f64) {
    let d = b - a;
    let l = d.hypot();
    if l < EPS {
        return (Vec2::ZERO, l);
    }
    (Vec2::new(-d.y, d.x) / l, l)
}

fn editable_section(s: &Shape) -> Option<&GeometrySection> {
    if s.kind != ShapeKind::Path || s.is_group() {
        return None;
    }
    if s.number(names::PINS_ONLY) != 0.0 {
        return None;
    }
    let [sec] = s.geometry.as_slice() else {
        return None;
    };
    if sec.no_show || sec.rows.len() < 2 {
        return None;
    }
    for (i, r) in sec.rows.iter().enumerate() {
        if !r.formulas.is_empty() {
            return None;
        }
        let ok = if i == 0 {
            matches!(r.kind, GeomRowType::MoveTo | GeomRowType::LineTo)
        } else {
            matches!(r.kind, GeomRowType::LineTo | GeomRowType::ArcTo)
        };
        if !ok {
            return None;
        }
    }
    Some(sec)
}

fn model_of(sec: &GeometrySection) -> Model {
    let mut m = Model::default();
    for (i, r) in sec.rows.iter().enumerate() {
        m.pts.push(Point::new(r.x, r.y));
        if i > 0 {
            m.bows.push(if r.kind == GeomRowType::ArcTo { r.a } else { 0.0 });
        }
    }
    if m.pts.len() >= 3 && m.pts.first().zip(m.pts.last()).is_some_and(|(&a, &b)| same_point(a, b)) {
        m.pts.pop();
        m.closed = true; // bows: one per segment, the last one closes the shape
    }
    m
}

fn segment_row(end: Point, bow: f64) -> GeometryRow {
    if bow.abs() > EPS {
        GeometryRow { a: bow, ..GeometryRow::new(GeomRowType::ArcTo, end.x, end.y) }
    } else {
        GeometryRow::new(GeomRowType::LineTo, end.x, end.y)
    }
}

fn rows_of(m: &Model) -> Vec<GeometryRow> {
    let Some(&first) = m.pts.first() else {
        return Vec::new();
    };
    let mut rows = vec![GeometryRow::new(GeomRowType::MoveTo, first.x, first.y)];
    for i in 0..m.segments() {
        rows.push(segment_row(m.seg_end(i), m.bow(i)));
    }
    rows
}

fn scale_of(size: f64, reference: f64) -> f64 {
    if reference > EPS { size / reference } else { 1.0 }
}

fn path_bounds(sec: &GeometrySection) -> Rect {
    kurbo::Shape::bounding_box(&sec.path())
}

/// Replaces the drawn section of `s` with `m` (local reference coordinates) and refits the box
/// around the new path so that unchanged vertices stay where they are on the page.
fn apply_model(s: &mut Shape, m: &Model) {
    let Some(mut sec) = s.geometry.first().cloned() else {
        return;
    };
    sec.rows = rows_of(m);
    if m.closed {
        sec.no_fill = false;
    }
    let b = path_bounds(&sec);
    let l2p = s.local_to_page();
    let mut reference = s.ref_size;
    if (reference.width <= 0.0 || reference.height <= 0.0) && reference.width <= EPS && reference.height <= EPS {
        reference = s.size();
    }
    let size = s.size();
    let sx = scale_of(size.width, reference.width);
    let sy = scale_of(size.height, reference.height);
    let pin = l2p * b.center();
    let shift = Vec2::new(-b.x0, -b.y0);
    for r in &mut sec.rows {
        r.x += shift.x;
        r.y += shift.y;
    }
    for cp in &mut s.connections {
        cp.pos += shift;
    }
    s.geometry = vec![sec];
    s.ref_size = b.size();
    s.set_size(Size::new(b.width() * sx, b.height() * sy));
    s.set_pin(pin);
}

/// Builds a Path shape whose box is the bounding box of `m` (page coordinates).
fn shape_of(m: &Model, line: bool) -> Shape {
    let mut sec = GeometrySection { rows: rows_of(m), no_fill: !m.closed, ..GeometrySection::default() };
    let b = path_bounds(&sec);
    for r in &mut sec.rows {
        r.x -= b.x0;
        r.y -= b.y0;
    }
    let mut s = Shape::create(ShapeKind::Path, b.center(), b.size());
    s.geometry = vec![sec];
    s.ref_size = b.size();
    if line {
        // Open drawings: lines, no fill.
        s.set_value(names::FILL_PATTERN, 0);
        s.set_value(names::LINE_COLOR, "#1f2937");
    }
    s.set_value(names::BEGIN_ARROW, 0);
    s.set_value(names::END_ARROW, 0);
    s
}

struct Circle {
    c: Point,
    r: f64,
    /// Angle of the start point.
    a0: f64,
    /// Signed sweep, start -> end through the midpoint.
    sweep: f64,
}

impl Circle {
    fn at(&self, angle: f64) -> Point {
        self.c + self.r * Vec2::new(angle.cos(), angle.sin())
    }
}

fn circle_through(p1: Point, p2: Point, p3: Point) -> Option<(Point, f64)> {
    let d = 2.0 * (p1.x * (p2.y - p3.y) + p2.x * (p3.y - p1.y) + p3.x * (p1.y - p2.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let s1 = p1.to_vec2().hypot2();
    let s2 = p2.to_vec2().hypot2();
    let s3 = p3.to_vec2().hypot2();
    let c = Point::new(
        (s1 * (p2.y - p3.y) + s2 * (p3.y - p1.y) + s3 * (p1.y - p2.y)) / d,
        (s1 * (p3.x - p2.x) + s2 * (p1.x - p3.x) + s3 * (p2.x - p1.x)) / d,
    );
    Some((c, (p1 - c).hypot()))
}

fn arc_circle(s: Point, e: Point, bow: f64) -> Option<Circle> {
    if bow.abs() < EPS {
        return None;
    }
    let m = arc_midpoint(s, e, bow);
    let (c, r) = circle_through(s, m, e)?;
    let t1 = (s.y - c.y).atan2(s.x - c.x);
    let t2 = (m.y - c.y).atan2(m.x - c.x);
    let t3 = (e.y - c.y).atan2(e.x - c.x);
    let total = normalize_angle(t3 - t1);
    let to_mid = normalize_angle(t2 - t1);
    let sweep = if to_mid <= total { total } else { total - 2.0 * PI };
    Some(Circle { c, r, a0: t1, sweep })
}

/// Segment `i` of the model as a page polyline (curves flattened).
fn segment_polyline(s: &Shape, m: &Model, i: usize) -> Vec<Point> {
    let start = m.seg_start(i);
    let sec = GeometrySection {
        rows: vec![GeometryRow::new(GeomRowType::MoveTo, start.x, start.y), segment_row(m.seg_end(i), m.bow(i))],
        ..GeometrySection::default()
    };
    let path = s.local_to_page() * sec.path();
    let mut out: Vec<Point> = Vec::new();
    let mut done = false;
    kurbo::flatten(path.iter(), FLATTEN_TOLERANCE, |el| {
        if done {
            return;
        }
        match el {
            PathEl::MoveTo(p) => {
                if out.is_empty() {
                    out.push(p);
                } else {
                    done = true; // first subpath only
                }
            }
            PathEl::LineTo(p) => out.push(p),
            PathEl::ClosePath => {
                if let Some(&first) = out.first() {
                    out.push(first);
                }
            }
            PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => out.push(p),
        }
    });
    out
}

fn editable(s: &Shape) -> Option<Model> {
    let m = model_of(editable_section(s)?);
    (m.pts.len() >= 2).then_some(m)
}

fn to_local(s: &Shape, page: Point) -> Option<Point> {
    let t = s.local_to_page();
    if t.determinant().abs() <= 1e-12 {
        return None;
    }
    Some(t.inverse() * page)
}

/// The point of `poly` nearest to `p`.
fn nearest_on_polyline(poly: &[Point], p: Point) -> Option<Point> {
    let mut best: Option<(f64, Point)> = None;
    for w in poly.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let l2 = ab.hypot2();
        let t = if l2 < 1e-18 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
        let q = a + t * ab;
        let dq = (q - p).hypot();
        if best.is_none_or(|(bd, _)| dq < bd) {
            best = Some((dq, q));
        }
    }
    best.map(|(_, q)| q)
}

// --- creation --------------------------------------------------------------------------------

/// A straight line from `a` to `b`: an open, unfilled Path shape (dark grey line, no arrows) whose
/// box is the bounding box of the line.
pub fn make_line(a: Point, b: Point) -> Shape {
    let m = Model { pts: vec![a, b], bows: vec![0.0], closed: false };
    shape_of(&m, true)
}

/// A polyline through `points` (consecutive duplicates dropped). With `closed` and at least three
/// distinct vertices the closing segment is added and the shape is a filled polygon with the default
/// shape style; otherwise it is an open, unfilled line. `None` when fewer than two distinct points
/// remain.
pub fn make_polyline(points: &[Point], closed: bool) -> Option<Shape> {
    let mut m = Model::default();
    for &p in points {
        if m.pts.last().is_none_or(|&last| !same_point(last, p)) {
            m.pts.push(p);
        }
    }
    if closed && m.pts.len() >= 2 && m.pts.first().zip(m.pts.last()).is_some_and(|(&a, &b)| same_point(a, b)) {
        m.pts.pop();
    }
    if m.pts.len() < 2 {
        return None;
    }
    m.closed = closed && m.pts.len() >= 3;
    m.bows = vec![0.0; m.segments()];
    Some(shape_of(&m, !m.closed))
}

/// A circular arc from `a` to `b`. `bow` (mm) is the signed distance of the arc midpoint from the
/// chord midpoint (the ArcTo "A" cell; > 0 bulges to the left of a->b on screen, i.e. the arc runs
/// counter-clockwise). An open, unfilled line; `None` when `a` and `b` coincide.
pub fn make_arc(a: Point, b: Point, bow: f64) -> Option<Shape> {
    if same_point(a, b) {
        return None;
    }
    let m = Model { pts: vec![a, b], bows: vec![bow], closed: false };
    Some(shape_of(&m, true))
}

/// A freehand stroke, lightly smoothed (see [`smooth`], two passes) and simplified (see
/// [`simplify`], `tolerance` mm) into a polyline. A stroke of at least four simplified points that
/// ends near its start (within 2 mm or 8 % of its extent, whichever is larger) becomes a closed
/// polygon. `None` for fewer than two points. The usual tolerance is 0.5 mm.
pub fn make_freeform(stroke: &[Point], tolerance: f64) -> Option<Shape> {
    let (&first, &last) = stroke.first().zip(stroke.last())?;
    if stroke.len() < 2 {
        return None;
    }
    let mut pts = simplify(&smooth(stroke, 2), tolerance);
    let br = bounds_of(stroke.iter().copied()).unwrap_or(Rect::ZERO);
    let extent = br.width().max(br.height());
    let mut closed = false;
    if pts.len() >= 4 && (last - first).hypot() < 2.0_f64.max(extent * 0.08) {
        closed = true;
        pts.pop(); // the end snaps onto the start
    }
    make_polyline(&pts, closed)
}

/// The bow of the arc from `a` to `b` passing through `through` (signed, see [`make_arc`]); 0 when
/// the chord is degenerate or `through` lies on the chord's line.
pub fn bow_through(a: Point, b: Point, through: Point) -> f64 {
    let (n, len) = chord_normal(a, b);
    if len < EPS {
        return 0.0;
    }
    let mid = a.midpoint(b);
    let side = (through - mid).dot(n);
    if side.abs() < EPS {
        return 0.0;
    }
    let Some((c, r)) = circle_through(a, through, b) else {
        return 0.0;
    };
    let d = (c - mid).dot(n); // signed offset of the centre along the normal
    if side > 0.0 { d + r } else { d - r }
}

/// The midpoint of the arc from `a` to `b` with `bow` (inverse of [`bow_through`] for the midpoint).
pub fn arc_midpoint(a: Point, b: Point, bow: f64) -> Point {
    a.midpoint(b) + bow * chord_normal(a, b).0
}

/// The constrained end point of a line drawn from `from` towards `to`: the direction snaps to the
/// nearest multiple of 45 degrees and `to` is projected onto it (keeping the cursor's distance
/// along that direction). Horizontal and vertical results keep `from`'s y or x exactly.
pub fn constrain_angle(from: Point, to: Point) -> Point {
    let d = to - from;
    if d.hypot() < EPS {
        return to;
    }
    let step = PI / 4.0;
    let a = (d.y.atan2(d.x) / step).round() * step;
    let dir = Vec2::new(a.cos(), a.sin());
    let mut out = from + dir * d.dot(dir);
    if dir.x.abs() < 1e-9 {
        out.x = from.x;
    }
    if dir.y.abs() < 1e-9 {
        out.y = from.y;
    }
    out
}

/// Ramer-Douglas-Peucker simplification: drops points closer than `tolerance` to the simplified
/// polyline. The first and last points are always kept.
pub fn simplify(points: &[Point], tolerance: f64) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((i0, i1)) = stack.pop() {
        let mut best = -1.0;
        let mut at = None;
        for (k, &p) in points.iter().enumerate().take(i1).skip(i0 + 1) {
            let dd = distance_to_segment(p, points[i0], points[i1]);
            if dd > best {
                best = dd;
                at = Some(k);
            }
        }
        if let Some(at) = at
            && best > tolerance
        {
            keep[at] = true;
            stack.push((i0, at));
            stack.push((at, i1));
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Moving-average smoothing (weights 1-2-1) applied `passes` times; the end points are kept and
/// polylines of two points or fewer are returned unchanged. The usual number of passes is 2.
pub fn smooth(points: &[Point], passes: usize) -> Vec<Point> {
    let mut cur = points.to_vec();
    for _ in 0..passes {
        if cur.len() <= 2 {
            break;
        }
        let mut next = cur.clone();
        for i in 1..cur.len() - 1 {
            next[i] = ((cur[i - 1].to_vec2() + 2.0 * cur[i].to_vec2() + cur[i + 1].to_vec2()) / 4.0).to_point();
        }
        cur = next;
    }
    cur
}

// --- vertex editing ----------------------------------------------------------------------------

/// Whether the vertices of `s` can be edited: a non-group Path shape (not a pins-only symbol) with
/// exactly one visible section of at least two rows, starting with MoveTo or LineTo and followed by
/// LineTo and ArcTo rows only, none of them driven by formulas.
pub fn is_vertex_editable(s: &Shape) -> bool {
    editable_section(s).is_some()
}

/// Whether `s` is vertex-editable and its section is closed (a polygon: at least three vertices and
/// the last row ends on the first point).
pub fn is_closed_path(s: &Shape) -> bool {
    editable(s).is_some_and(|m| m.closed)
}

/// The vertices of an editable shape in page mm; for closed shapes the closing duplicate of the
/// first vertex is not listed. Empty when the shape is not editable.
pub fn vertices(s: &Shape) -> Vec<Point> {
    let Some(m) = editable(s) else {
        return Vec::new();
    };
    let t = s.local_to_page();
    m.pts.iter().map(|&p| t * p).collect()
}

/// The bow handles of an editable shape: one per arc segment, at the arc midpoint in page mm,
/// together with the index of that segment (segment `i` runs from vertex `i` to vertex `i + 1`,
/// wrapping for closed shapes). Both lists are empty when the shape is not editable.
pub fn bow_handles(s: &Shape) -> (Vec<Point>, Vec<usize>) {
    let mut points = Vec::new();
    let mut segments = Vec::new();
    let Some(m) = editable(s) else {
        return (points, segments);
    };
    let t = s.local_to_page();
    for i in 0..m.segments() {
        let bow = m.bow(i);
        if bow.abs() < EPS {
            continue;
        }
        points.push(t * arc_midpoint(m.seg_start(i), m.seg_end(i), bow));
        segments.push(i);
    }
    (points, segments)
}

/// The number of segments of an editable shape (vertices - 1 for open shapes, vertices for closed
/// ones); 0 when the shape is not editable.
pub fn segment_count(s: &Shape) -> usize {
    editable(s).map_or(0, |m| m.segments())
}

/// The segment nearest to `page` within `tolerance` (mm), with the nearest point on it (page mm).
/// On ties the later segment wins. `None` when no segment is close enough or the shape is not
/// editable.
pub fn segment_at(s: &Shape, page: Point, tolerance: f64) -> Option<(usize, Point)> {
    let m = editable(s)?;
    let mut best: Option<(usize, Point)> = None;
    let mut best_d = tolerance;
    for i in 0..m.segments() {
        let poly = segment_polyline(s, &m, i);
        if poly.len() < 2 {
            continue;
        }
        let d = distance_to_polyline(&poly, page);
        if d <= best_d {
            best_d = d;
            if let Some(foot) = nearest_on_polyline(&poly, page) {
                best = Some((i, foot));
            }
        }
    }
    best
}

/// Moves vertex `vertex` to `page` (page mm); the other vertices stay where they are on the page and
/// the box is refitted. `false` when the shape is not editable, the vertex does not exist, the page
/// point cannot be mapped to the shape (degenerate box) or the vertex is already there.
pub fn move_vertex(s: &mut Shape, vertex: usize, page: Point) -> bool {
    let Some(mut m) = editable(s) else {
        return false;
    };
    if vertex >= m.pts.len() {
        return false;
    }
    let Some(q) = to_local(s, page) else {
        return false;
    };
    if same_point(m.pts[vertex], q) {
        return false;
    }
    m.pts[vertex] = q;
    apply_model(s, &m);
    true
}

/// Inserts a vertex at `page` (page mm), splitting segment `segment`. A straight segment becomes two
/// straight segments; an arc is split at the point of its circle nearest to `page` (at its middle
/// when that point is off the arc) into two arcs of the same circle. `false` when the shape is not
/// editable, the segment does not exist, the point cannot be mapped or it coincides with an end of
/// the segment.
pub fn insert_vertex(s: &mut Shape, segment: usize, page: Point) -> bool {
    let Some(mut m) = editable(s) else {
        return false;
    };
    if segment >= m.segments() {
        return false;
    }
    let Some(mut q) = to_local(s, page) else {
        return false;
    };
    let (a, b) = (m.seg_start(segment), m.seg_end(segment));
    if same_point(a, q) || same_point(b, q) {
        return false;
    }
    let mut bow1 = 0.0;
    let mut bow2 = 0.0;
    if let Some(c) = arc_circle(a, b, m.bow(segment)) {
        // Split the arc at the point of the circle nearest to q: two arcs of the same circle.
        let mut tq = normalize_angle((q.y - c.c.y).atan2(q.x - c.c.x) - c.a0);
        if c.sweep < 0.0 {
            tq -= 2.0 * PI; // measured along the sweep direction
        }
        if tq.abs() > c.sweep.abs() {
            tq = c.sweep / 2.0; // off the arc: split in the middle
        }
        q = c.at(c.a0 + tq);
        bow1 = bow_through(a, q, c.at(c.a0 + tq / 2.0));
        bow2 = bow_through(q, b, c.at(c.a0 + (tq + c.sweep) / 2.0));
    }
    m.pts.insert(segment + 1, q);
    m.bows[segment] = bow1;
    m.bows.insert(segment + 1, bow2);
    apply_model(s, &m);
    true
}

/// Removes vertex `vertex`; the two segments meeting there become one straight segment (removing an
/// end vertex of an open shape just drops its segment). Open shapes keep at least two vertices,
/// closed ones three. `false` when nothing was removed.
pub fn remove_vertex(s: &mut Shape, vertex: usize) -> bool {
    let Some(mut m) = editable(s) else {
        return false;
    };
    if vertex >= m.pts.len() || m.pts.len() <= if m.closed { 3 } else { 2 } {
        return false;
    }
    m.pts.remove(vertex);
    if m.closed {
        let n = m.bows.len();
        let before = (vertex + n - 1) % n;
        m.bows[before] = 0.0;
        m.bows.remove(vertex);
    } else if vertex == 0 {
        m.bows.remove(0);
    } else if vertex == m.bows.len() {
        m.bows.pop();
    } else {
        m.bows[vertex - 1] = 0.0;
        m.bows.remove(vertex);
    }
    apply_model(s, &m);
    true
}

/// Bow handle drag: the midpoint of segment `segment` follows `page` projected onto the chord's
/// perpendicular. A straight segment becomes an arc; a bow under 1 % of the chord snaps back to a
/// straight segment; the bow is limited to four chord lengths either way. `false` when the shape is
/// not editable, the segment does not exist or is degenerate, the point cannot be mapped or the bow
/// does not change.
pub fn set_segment_bow(s: &mut Shape, segment: usize, page: Point) -> bool {
    let Some(mut m) = editable(s) else {
        return false;
    };
    if segment >= m.segments() {
        return false;
    }
    let Some(q) = to_local(s, page) else {
        return false;
    };
    let (a, b) = (m.seg_start(segment), m.seg_end(segment));
    let (n, len) = chord_normal(a, b);
    if len < EPS {
        return false;
    }
    let mut bow = (q - a.midpoint(b)).dot(n);
    if bow.abs() < len * 0.01 {
        bow = 0.0; // nearly straight: snap to a straight segment
    }
    bow = bow.clamp(-len * 4.0, len * 4.0);
    if (bow - m.bow(segment)).abs() < EPS {
        return false;
    }
    m.bows[segment] = bow;
    apply_model(s, &m);
    true
}
