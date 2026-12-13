//! Geometry sections: DiagCraft rows (shape-local mm at the reference size, y down) as VSDX rows
//! (shape-local inches at the current size, y up), with `Width*k` / `Height*k` formulas so that the
//! geometry follows a resize in VSDX editors.

use super::sheet::{RawCell, RawRow, RawSection};
use super::util::{MM_PER_INCH, num};
use diagcraft_model::kurbo::{Point, Size, Vec2};
use diagcraft_model::{GeomRowType, GeometryRow, GeometrySection, Shape, ShapeKind};

/// Shape-local mm (reference size, y down) to VSDX shape-local inches (current size, y up).
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub w_in: f64,
    pub h_in: f64,
    /// Current size / reference size.
    pub sx: f64,
    pub sy: f64,
}

impl Frame {
    /// The frame of `s`, with its reference size (the current size when it has none).
    pub fn of(s: &Shape) -> (Frame, Size) {
        let size = s.size();
        let reference = if s.ref_size.width <= 0.0 || s.ref_size.height <= 0.0 { size } else { s.ref_size };
        let k = |cur: f64, r: f64| if r > 1e-9 { cur / r } else { 1.0 };
        let frame = Frame {
            w_in: size.width / MM_PER_INCH,
            h_in: size.height / MM_PER_INCH,
            sx: k(size.width, reference.width),
            sy: k(size.height, reference.height),
        };
        (frame, reference)
    }

    pub fn x(&self, x: f64) -> f64 {
        x * self.sx / MM_PER_INCH
    }

    pub fn y(&self, y: f64) -> f64 {
        self.h_in - y * self.sy / MM_PER_INCH
    }

    /// `Width*k` for a local x in inches; empty for a zero width.
    pub fn rel_x(&self, x_in: f64) -> String {
        if self.w_in > 1e-9 { format!("Width*{}", num(x_in / self.w_in)) } else { String::new() }
    }

    /// `Height*k` for a local y in inches; empty for a zero height.
    pub fn rel_y(&self, y_in: f64) -> String {
        if self.h_in > 1e-9 { format!("Height*{}", num(y_in / self.h_in)) } else { String::new() }
    }

    /// x as a fraction of the width (relative rows).
    fn frac_x(&self, x: f64) -> f64 {
        if self.w_in > 1e-9 { self.x(x) / self.w_in } else { 0.0 }
    }

    fn frac_y(&self, y: f64) -> f64 {
        if self.h_in > 1e-9 { self.y(y) / self.h_in } else { 0.0 }
    }

    fn non_uniform(&self) -> bool {
        (self.sx - self.sy).abs() > 1e-9
    }

    /// Sets cells `cx` / `cy` to the point (x, y) with the row's formulas, else relative ones.
    fn cell_xy(&self, r: &mut RawRow, g: &GeometryRow, (cx, cy): (&str, &str), (x, y): (f64, f64)) {
        let (xi, yi) = (self.x(x), self.y(y));
        let fx = g.formulas.get(cx).cloned().unwrap_or_else(|| self.rel_x(xi));
        let fy = g.formulas.get(cy).cloned().unwrap_or_else(|| self.rel_y(yi));
        r.cells.insert(cx.to_owned(), RawCell::new(num(xi), fx, ""));
        r.cells.insert(cy.to_owned(), RawCell::new(num(yi), fy, ""));
    }
}

/// Axis angle and axis ratio of the ellipse the matrix [a b; c d] maps the unit circle onto
/// (2x2 singular value decomposition).
fn ellipse_axes(a: f64, b: f64, c: f64, d: f64) -> (f64, f64) {
    let (e, f, g, h) = ((a + d) / 2.0, (a - d) / 2.0, (c + b) / 2.0, (c - b) / 2.0);
    let (q, r) = (e.hypot(h), f.hypot(g));
    let (sx, sy) = (q + r, (q - r).abs());
    let angle = (h.atan2(e) + g.atan2(f)) / 2.0;
    (angle, if sy > 1e-12 { sx / sy } else { 1.0 })
}

/// The sections to write for `s`: its own geometry (Path and Group shapes), else the geometry of
/// The basic VSDX shapes for the built-in kinds, at the reference size.
pub(super) fn model_sections(s: &Shape, reference: Size) -> Vec<GeometrySection> {
    if matches!(s.kind, ShapeKind::Path | ShapeKind::Group) {
        return s.geometry.clone();
    }
    let (w, h) = (reference.width, reference.height);
    let row = |kind, x, y| GeometryRow::new(kind, x, y);
    let rows = match s.kind {
        ShapeKind::Ellipse => {
            vec![GeometryRow::with_abcd(GeomRowType::Ellipse, w / 2.0, h / 2.0, w, h / 2.0, w / 2.0, 0.0)]
        }
        ShapeKind::Diamond => vec![
            row(GeomRowType::MoveTo, w / 2.0, h),
            row(GeomRowType::LineTo, w, h / 2.0),
            row(GeomRowType::LineTo, w / 2.0, 0.0),
            row(GeomRowType::LineTo, 0.0, h / 2.0),
            row(GeomRowType::LineTo, w / 2.0, h),
        ],
        _ => {
            let mut close = row(GeomRowType::LineTo, 0.0, h);
            close.formulas.insert("X".into(), "Geometry1.X1".into());
            close.formulas.insert("Y".into(), "Geometry1.Y1".into());
            vec![
                row(GeomRowType::MoveTo, 0.0, h),
                row(GeomRowType::LineTo, w, h),
                row(GeomRowType::LineTo, w, 0.0),
                row(GeomRowType::LineTo, 0.0, 0.0),
                close,
            ]
        }
    };
    vec![GeometrySection { rows, ..GeometrySection::default() }]
}

fn flag(b: bool) -> RawCell {
    RawCell::value(if b { "1" } else { "0" })
}

/// Section `ix` (Geometry) for `g` in `frame`.
pub(super) fn geometry_section(g: &GeometrySection, ix: usize, frame: &Frame) -> RawSection {
    let mut sec = RawSection::new("Geometry", ix as i64);
    sec.cells.insert("NoFill".into(), flag(g.no_fill));
    sec.cells.insert("NoLine".into(), flag(g.no_line));
    sec.cells.insert("NoShow".into(), flag(g.no_show));
    sec.cells.insert("NoSnap".into(), flag(false));
    sec.cells.insert("NoQuickDrag".into(), flag(false));
    let mut cur = Point::ZERO; // current point (reference coordinates)
    let mut started = false;
    for (i, gr) in g.rows.iter().enumerate() {
        let start = started.then_some(cur);
        cur = Point::new(gr.x, gr.y);
        started = gr.kind != GeomRowType::Ellipse;
        let mut r = RawRow::indexed(i as i64 + 1);
        write_row(&mut r, gr, start, frame);
        sec.rows.push(r);
    }
    sec
}

fn write_row(r: &mut RawRow, gr: &GeometryRow, start: Option<Point>, frame: &Frame) {
    let xy = (gr.x, gr.y);
    match gr.kind {
        GeomRowType::MoveTo | GeomRowType::LineTo => {
            r.t = if gr.kind == GeomRowType::MoveTo { "MoveTo" } else { "LineTo" }.into();
            frame.cell_xy(r, gr, ("X", "Y"), xy);
        }
        GeomRowType::ArcTo => arc_to(r, gr, start, frame),
        GeomRowType::EllipticalArcTo => elliptical_arc_to(r, gr, frame),
        GeomRowType::Ellipse => {
            r.t = "Ellipse".into();
            frame.cell_xy(r, gr, ("X", "Y"), xy);
            frame.cell_xy(r, gr, ("A", "B"), (gr.a, gr.b));
            frame.cell_xy(r, gr, ("C", "D"), (gr.c, gr.d));
        }
        GeomRowType::CubicTo | GeomRowType::QuadTo => {
            let cubic = gr.kind == GeomRowType::CubicTo;
            r.t = if cubic { "RelCubBezTo" } else { "RelQuadBezTo" }.into();
            let mut put = |n: &str, v: f64| {
                r.cells.insert(n.to_owned(), RawCell::value(num(v)));
            };
            put("X", frame.frac_x(gr.x));
            put("Y", frame.frac_y(gr.y));
            put("A", frame.frac_x(gr.a));
            put("B", frame.frac_y(gr.b));
            if cubic {
                put("C", frame.frac_x(gr.c));
                put("D", frame.frac_y(gr.d));
            }
        }
        GeomRowType::PolylineTo => {
            r.t = "PolylineTo".into();
            frame.cell_xy(r, gr, ("X", "Y"), xy);
            let mut args = vec!["0".to_owned(), "0".to_owned()];
            for p in &gr.points {
                args.push(num(frame.frac_x(p.x)));
                args.push(num(frame.frac_y(p.y)));
            }
            let poly = format!("POLYLINE({})", args.join(", "));
            r.cells.insert("A".into(), RawCell::new(poly.clone(), poly, "POLYLINE"));
        }
    }
}

fn arc_to(r: &mut RawRow, gr: &GeometryRow, start: Option<Point>, frame: &Frame) {
    let end = Point::new(gr.x, gr.y);
    if let Some(start) = start {
        let chord = end - start;
        let len = chord.hypot();
        if frame.non_uniform() && len > 1e-9 && gr.a.abs() > 1e-9 && gr.formulas.is_empty() {
            // A circular arc scaled non-uniformly is elliptical: write it exactly.
            r.t = "EllipticalArcTo".into();
            frame.cell_xy(r, gr, ("X", "Y"), (gr.x, gr.y));
            let mid = start.midpoint(end) + gr.a * Vec2::new(-chord.y, chord.x) / len;
            frame.cell_xy(r, &GeometryRow::new(GeomRowType::LineTo, 0.0, 0.0), ("A", "B"), (mid.x, mid.y));
            r.cells.insert("C".into(), RawCell::value("0"));
            r.cells.insert("D".into(), RawCell::value(num(frame.sx / frame.sy)));
            return;
        }
    }
    r.t = "ArcTo".into();
    frame.cell_xy(r, gr, ("X", "Y"), (gr.x, gr.y));
    let bow = gr.a * (frame.sx * frame.sy).abs().sqrt() / MM_PER_INCH;
    r.cells.insert("A".into(), RawCell::new(num(bow), gr.formulas.get("A").cloned().unwrap_or_default(), ""));
}

fn elliptical_arc_to(r: &mut RawRow, gr: &GeometryRow, frame: &Frame) {
    r.t = "EllipticalArcTo".into();
    frame.cell_xy(r, gr, ("X", "Y"), (gr.x, gr.y));
    frame.cell_xy(r, gr, ("A", "B"), (gr.a, gr.b));
    // Axis angle and ratio after the (possibly non-uniform) scaling, y flipped to VSDX.
    let ratio = if gr.d.abs() < 1e-12 { 1.0 } else { gr.d };
    let (cc, ss) = (gr.c.cos(), gr.c.sin());
    let (sx, sy) = (frame.sx, frame.sy);
    let (angle, ratio) = if frame.non_uniform() {
        ellipse_axes(sx * cc * ratio, -sx * ss, sy * ss * ratio, sy * cc)
    } else {
        (gr.c, ratio)
    };
    let formula = |n: &str| gr.formulas.get(n).cloned().unwrap_or_default();
    r.cells.insert("C".into(), RawCell::new(num(-angle), formula("C"), ""));
    r.cells.insert("D".into(), RawCell::new(num(ratio), formula("D"), ""));
}
