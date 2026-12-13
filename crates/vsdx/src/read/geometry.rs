//! Geometry sections and connection points: Visio rows (local inches, y up) to model rows (local
//! mm at the reference size, y down), and the recognisers of plain rectangles and ellipses.

use super::Reader;
use crate::sheet::{RawRow, RawSection, RawShape};
use crate::units::{MM_PER_INCH, clean};
use diagcraft_model::kurbo::{Point, Vec2};
use diagcraft_model::{ConnectionPoint, GeomRowType, GeometryRow, GeometrySection};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Most numbers read from one `POLYLINE(...)` / `NURBS(...)` value.
const MAX_FUNCTION_ARGS: usize = 200_000;
/// Most control points of one NURBS row.
const MAX_NURBS_POINTS: usize = 16_384;
/// Most points one NURBS row is flattened to.
const MAX_NURBS_SAMPLES: usize = 65_536;
/// Most rows per geometry section and sections per shape.
const MAX_ROWS: usize = 100_000;
const MAX_SECTIONS: usize = 1_000;

/// The numbers inside `POLYLINE(...)`, `NURBS(...)` or `RGB(...)` values (0 for a part that is not a
/// number).
pub(super) fn function_args(text: &str) -> Vec<f64> {
    let (Some(open), Some(close)) = (text.find('('), text.rfind(')')) else { return Vec::new() };
    if close <= open {
        return Vec::new();
    }
    text[open + 1..close]
        .split(',')
        .take(MAX_FUNCTION_ARGS)
        .map(|p| p.trim().parse::<f64>().ok().filter(|d| d.is_finite()).unwrap_or(0.0))
        .collect()
}

/// A rational B-spline: control points, weights, knots and degree.
struct Nurbs {
    points: Vec<Point>,
    weights: Vec<f64>,
    knots: Vec<f64>,
    degree: usize,
}

impl Nurbs {
    /// The knot span of `u` (as lDiagrams: the last span starting at or before `u`).
    fn span(&self, u: f64, sorted: bool) -> usize {
        let (p, n) = (self.degree, self.points.len() - 1);
        if sorted {
            // knots[p+1..=n] that are <= u
            let tail = self.knots.get(p + 1..=n).unwrap_or_default();
            return p + tail.partition_point(|k| *k <= u);
        }
        let mut k = p;
        while k < n && self.knots.get(k + 1).is_some_and(|x| u >= *x) {
            k += 1;
        }
        k
    }

    /// The point at `u` (de Boor in homogeneous coordinates).
    fn eval(&self, u: f64, sorted: bool) -> Point {
        let p = self.degree;
        let k = self.span(u, sorted);
        let knot = |i: usize| self.knots.get(i).copied().unwrap_or(0.0);
        let mut d: Vec<(f64, f64, f64)> = (0..=p)
            .map(|j| {
                let i = j + k - p;
                let (pt, w) =
                    (self.points.get(i).copied().unwrap_or_default(), self.weights.get(i).copied().unwrap_or(1.0));
                (pt.x * w, pt.y * w, w)
            })
            .collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let lo = knot(j + k - p);
                let hi = knot(j + 1 + k - r);
                let a = if hi - lo < 1e-12 { 0.0 } else { (u - lo) / (hi - lo) };
                let (dm, dj) = (d[j - 1], d[j]);
                d[j] = ((1.0 - a) * dm.0 + a * dj.0, (1.0 - a) * dm.1 + a * dj.1, (1.0 - a) * dm.2 + a * dj.2);
            }
        }
        let r = d[p];
        if r.2.abs() < 1e-12 { Point::new(r.0, r.1) } else { Point::new(r.0 / r.2, r.1 / r.2) }
    }
}

/// Formulas that express nothing beyond the proportional scaling the model applies anyway
/// (`Width*k`, `Height*k`, constants, copies of another row's coordinate): not stored.
fn is_trivial_formula(f: &str) -> bool {
    static RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
            r"^\s*(?:(?:Width|Height)(?:\s*\*\s*[-+]?[0-9.]+(?:E[-+]?\d+)?)?|[-+]?[0-9.]+(?:E[-+]?\d+)?|Geometry\d+\.[XY]\d+|[-+]?[0-9.]+(?:E[-+]?\d+)?\s*\*\s*(?:Width|Height))\s*$",
        )
        .ok()
    });
    diagcraft_formula::is_literal_formula(f) || RE.as_ref().is_some_and(|re| re.is_match(f))
}

/// Copies the non-trivial formulas of `cells` of a raw row.
fn keep_formulas(r: &RawRow, cells: &[&str], formulas: &mut BTreeMap<String, String>) {
    for c in cells {
        if let Some(rc) = r.cell(c)
            && !is_trivial_formula(&rc.f)
        {
            formulas.insert((*c).to_owned(), rc.f.clone());
        }
    }
}

/// The text of a function-valued cell (`V`, else `F`).
fn function_text(r: &RawRow, cell: &str) -> String {
    r.cell(cell).map(|c| if c.v.is_empty() { c.f.clone() } else { c.v.clone() }).unwrap_or_default()
}

/// Converts the rows of one section; `w`, `h` are the shape size in inches.
struct RowConverter<'a> {
    reader: &'a Reader,
    w: f64,
    h: f64,
    /// The current point, Visio local inches.
    cur: Point,
}

impl RowConverter<'_> {
    /// Visio local inches (y up) to model local mm (y down).
    fn local(&self, x: f64, y: f64) -> Point {
        Point::new(x * MM_PER_INCH, (self.h - y) * MM_PER_INCH)
    }

    fn rel(&self, x: f64, y: f64) -> Point {
        Point::new(x * self.w, y * self.h)
    }

    /// One row; `None` for rows that are skipped.
    fn row(&mut self, r: &RawRow) -> Option<GeometryRow> {
        let n = |c: &str| r.number(c, 0.0);
        let (x, y, a, b, c, d) = (n("X"), n("Y"), n("A"), n("B"), n("C"), n("D"));
        let mut row = GeometryRow::new(GeomRowType::LineTo, 0.0, 0.0);
        let mut end = Point::new(x, y);
        let t = r.t.as_str();
        match t {
            "MoveTo" | "RelMoveTo" | "LineTo" | "RelLineTo" => {
                row.kind = if t.ends_with("MoveTo") { GeomRowType::MoveTo } else { GeomRowType::LineTo };
                if t.starts_with("Rel") {
                    end = self.rel(x, y);
                }
            }
            "ArcTo" => {
                row.kind = GeomRowType::ArcTo;
                row.a = a * MM_PER_INCH;
            }
            "EllipticalArcTo" | "RelEllipticalArcTo" => {
                row.kind = GeomRowType::EllipticalArcTo;
                let mut ctrl = Point::new(a, b);
                if t.starts_with("Rel") {
                    end = self.rel(x, y);
                    ctrl = self.rel(a, b);
                }
                let p = self.local(ctrl.x, ctrl.y);
                (row.a, row.b, row.c, row.d) = (p.x, p.y, -c, d);
            }
            "Ellipse" => {
                row.kind = GeomRowType::Ellipse;
                let (p1, p2) = (self.local(a, b), self.local(c, d));
                (row.a, row.b, row.c, row.d) = (p1.x, p1.y, p2.x, p2.y);
            }
            "RelCubBezTo" => {
                row.kind = GeomRowType::CubicTo;
                end = self.rel(x, y);
                let (c1, c2) = (self.rel(a, b), self.rel(c, d));
                let (c1, c2) = (self.local(c1.x, c1.y), self.local(c2.x, c2.y));
                (row.a, row.b, row.c, row.d) = (c1.x, c1.y, c2.x, c2.y);
            }
            "RelQuadBezTo" => {
                row.kind = GeomRowType::QuadTo;
                end = self.rel(x, y);
                let c1 = self.rel(a, b);
                let c1 = self.local(c1.x, c1.y);
                (row.a, row.b) = (c1.x, c1.y);
            }
            "PolylineTo" => {
                row.kind = GeomRowType::PolylineTo;
                row.points = self.polyline(r);
            }
            "NURBSTo" => {
                row.kind = GeomRowType::PolylineTo;
                row.points = self.nurbs(r, end, [a, b, c, d]);
            }
            "SplineStart" | "SplineKnot" => {
                row.kind = GeomRowType::LineTo;
                self.reader
                    .warn("Legacy spline geometry (SplineStart/SplineKnot) is approximated by straight segments.");
            }
            "InfiniteLine" => {
                self.reader.warn("Infinite lines are not supported and were skipped.");
                return None;
            }
            _ => {
                if !t.is_empty() {
                    self.reader.warn(format!("Unsupported geometry row type \"{t}\" was skipped."));
                }
                return None;
            }
        }
        // Formulas of absolute rows (relative rows hold fractions of the size).
        match t {
            "MoveTo" | "LineTo" | "PolylineTo" => keep_formulas(r, &["X", "Y"], &mut row.formulas),
            "ArcTo" => keep_formulas(r, &["X", "Y", "A"], &mut row.formulas),
            "EllipticalArcTo" | "Ellipse" => keep_formulas(r, &["X", "Y", "A", "B", "C", "D"], &mut row.formulas),
            _ => {}
        }
        let e = self.local(end.x, end.y);
        (row.x, row.y) = (e.x, e.y);
        self.cur = end;
        if row.kind == GeomRowType::Ellipse {
            let centre = self.local(x, y);
            (row.x, row.y) = (centre.x, centre.y);
        }
        Some(row)
    }

    /// `POLYLINE(xType, yType, x1, y1, ...)` vertices (absolute or fractions of the size).
    fn polyline(&self, r: &RawRow) -> Vec<Point> {
        let args = function_args(&function_text(r, "A"));
        let [x_abs, y_abs, rest @ ..] = args.as_slice() else { return Vec::new() };
        let (x_abs, y_abs) = (*x_abs != 0.0, *y_abs != 0.0);
        rest.as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                let x = if x_abs { p[0] } else { p[0] * self.w };
                let y = if y_abs { p[1] } else { p[1] * self.h };
                self.local(x, y)
            })
            .collect()
    }

    /// `NURBS(knotLast, degree, xType, yType, x1, y1, knot1, weight1, ...)` flattened. `abcd` are
    /// the row's A (second-to-last knot), B (last weight), C (first knot) and D (first weight).
    fn nurbs(&self, r: &RawRow, end: Point, abcd: [f64; 4]) -> Vec<Point> {
        let args = function_args(&function_text(r, "E"));
        let [knot_last, degree, x_type, y_type, rest @ ..] = args.as_slice() else {
            self.reader.warn("A NURBS curve without control data was drawn as a straight line.");
            return Vec::new();
        };
        let [a, b, c, d] = abcd;
        let w1 = |v: f64| if v == 0.0 { 1.0 } else { v };
        let degree = (*degree as i64).clamp(1, 10) as usize;
        let (x_abs, y_abs) = (*x_type != 0.0, *y_type != 0.0);
        let mut s = Nurbs { points: vec![self.cur], weights: vec![w1(d)], knots: vec![c], degree };
        for q in rest.as_chunks::<4>().0.iter().take(MAX_NURBS_POINTS) {
            s.points
                .push(Point::new(if x_abs { q[0] } else { q[0] * self.w }, if y_abs { q[1] } else { q[1] * self.h }));
            s.knots.push(q[2]);
            s.weights.push(w1(q[3]));
        }
        s.points.push(end);
        s.weights.push(w1(b));
        s.knots.push(a);
        s.knots.push(*knot_last);
        let need = s.points.len() + degree + 1;
        s.knots.resize(need, *knot_last);
        let p = degree.min(s.points.len() - 1);
        if p < 1 {
            return Vec::new();
        }
        s.degree = p;
        let sorted = s.knots.windows(2).all(|k| k[0] <= k[1]);
        let (u0, u1) = (s.knots[p], s.knots[s.points.len()]);
        let samples = (16 * s.points.len()).clamp(32, MAX_NURBS_SAMPLES);
        (1..samples)
            .map(|i| {
                let q = s.eval(u0 + (u1 - u0) * i as f64 / samples as f64, sorted);
                self.local(q.x, q.y)
            })
            .collect()
    }
}

fn section_flag(sec: &RawSection, name: &str) -> bool {
    sec.cells.get(name).and_then(|c| c.number()).is_some_and(|v| v != 0.0)
}

impl Reader {
    /// The geometry sections of `s`; `w`, `h` are its size in inches.
    pub(super) fn convert_geometry(&self, s: &RawShape, w: f64, h: f64) -> Vec<GeometrySection> {
        let mut out = Vec::new();
        for sec in s.sections_named("Geometry").into_iter().take(MAX_SECTIONS) {
            if sec.del {
                continue;
            }
            let mut g = GeometrySection {
                no_fill: section_flag(sec, "NoFill"),
                no_line: section_flag(sec, "NoLine"),
                no_show: section_flag(sec, "NoShow"),
                rows: Vec::new(),
            };
            let mut conv = RowConverter { reader: self, w, h, cur: Point::ZERO };
            for r in sec.rows.iter().filter(|r| !r.del).take(MAX_ROWS) {
                if let Some(row) = conv.row(r) {
                    g.rows.push(row);
                }
            }
            if !g.rows.is_empty() {
                out.push(g);
            }
        }
        out
    }
}

/// The connection points of `s`; `h` is its height in inches.
pub(super) fn convert_connections(s: &RawShape, h: f64) -> Vec<ConnectionPoint> {
    let Some(sec) = s.section("Connection") else { return Vec::new() };
    sec.rows
        .iter()
        .filter(|r| !r.del)
        .take(MAX_ROWS)
        .map(|r| {
            let mut cp = ConnectionPoint {
                pos: Point::new(clean(r.number("X", 0.0) * MM_PER_INCH), clean((h - r.number("Y", 0.0)) * MM_PER_INCH)),
                dir: Vec2::new(clean(r.number("DirX", 0.0)), clean(-r.number("DirY", 0.0))),
                kind: r.number("Type", 0.0) as i32,
                name: r.n.clone(),
                formulas: BTreeMap::new(),
            };
            keep_formulas(r, &["X", "Y", "DirX", "DirY"], &mut cp.formulas);
            cp
        })
        .collect()
}

/// One unfilled-or-not rectangle section along the box (MoveTo + 4 axis-parallel LineTo).
pub(super) fn is_rectangle(g: &[GeometrySection], w: f64, h: f64) -> bool {
    let [sec] = g else { return false };
    if sec.no_fill || sec.no_line || sec.no_show || sec.rows.len() != 5 || w <= 0.0 || h <= 0.0 {
        return false;
    }
    let eps = 1e-6 * w.max(h);
    let mut corners = 0;
    for (i, r) in sec.rows.iter().enumerate() {
        let want = if i == 0 { GeomRowType::MoveTo } else { GeomRowType::LineTo };
        if r.kind != want {
            return false;
        }
        let on_x = r.x.abs() < eps || (r.x - w).abs() < eps;
        let on_y = r.y.abs() < eps || (r.y - h).abs() < eps;
        if !on_x || !on_y {
            return false;
        }
        if i > 0 {
            let p = &sec.rows[i - 1];
            if (p.x - r.x).abs() > eps && (p.y - r.y).abs() > eps {
                return false; // diagonal
            }
            corners += 1;
        }
    }
    let (a, b) = (&sec.rows[0], &sec.rows[4]);
    corners == 4 && (a.x - b.x).abs() < eps && (a.y - b.y).abs() < eps
}

/// One Ellipse row centred in the box with its axes along the box.
pub(super) fn is_ellipse(g: &[GeometrySection], w: f64, h: f64) -> bool {
    let [sec] = g else { return false };
    if sec.no_fill || sec.no_line || sec.no_show {
        return false;
    }
    let [r] = sec.rows.as_slice() else { return false };
    if r.kind != GeomRowType::Ellipse {
        return false;
    }
    let eps = 1e-6 * w.max(h).max(1.0);
    let centred = (r.x - w / 2.0).abs() < eps && (r.y - h / 2.0).abs() < eps;
    let axis = |px: f64, py: f64| {
        (((px - r.x).abs() - w / 2.0).abs() < eps && (py - r.y).abs() < eps)
            || (((py - r.y).abs() - h / 2.0).abs() < eps && (px - r.x).abs() < eps)
    };
    centred && axis(r.a, r.b) && axis(r.c, r.d)
}

/// Whether every geometry row of `s` is straight (a 1-D shape of these is a connector).
pub(super) fn only_straight(s: &RawShape) -> bool {
    s.sections_named("Geometry")
        .iter()
        .flat_map(|sec| &sec.rows)
        .all(|r| matches!(r.t.as_str(), "MoveTo" | "LineTo" | "RelMoveTo" | "RelLineTo" | "PolylineTo"))
}
