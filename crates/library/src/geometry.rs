//! Symbol geometry: the SVG path subset, solid fills as hatching, the sections and connection
//! points of a symbol instance.

use crate::Error;
use crate::qt_path::{bounding_rect, fill_polygons};
use crate::stroke_font::stroke_text;
use crate::symbol::{Fill, Item, ItemKind, Style, Symbol};
use diagcraft_model::kurbo::{Affine, BezPath, Line, Point, Vec2};
use diagcraft_model::{ConnectionPoint, GeomRowType, GeometryRow, GeometrySection};
use std::collections::HashSet;
use std::f64::consts::PI;

/// Hatch pitch of solid fills, mm: below the default symbol line weight (0.25 mm).
const HATCH_PITCH: f64 = 0.18;

// --- SVG path lexer ----------------------------------------------------------------------------

struct Lexer {
    d: Vec<char>,
    i: usize,
}

impl Lexer {
    fn skip_separators(&mut self) {
        while self.i < self.d.len() && (self.d[self.i].is_whitespace() || self.d[self.i] == ',') {
            self.i += 1;
        }
    }

    fn at_end(&mut self) -> bool {
        self.skip_separators();
        self.i >= self.d.len()
    }

    fn peek_command(&mut self) -> Option<char> {
        self.skip_separators();
        self.d.get(self.i).copied().filter(|c| c.is_alphabetic())
    }

    fn is(&self, i: usize, f: impl Fn(char) -> bool) -> bool {
        self.d.get(i).is_some_and(|&c| f(c))
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_separators();
        let start = self.i;
        if self.is(self.i, |c| c == '-' || c == '+') {
            self.i += 1;
        }
        let (mut digits, mut dot) = (false, false);
        while let Some(&c) = self.d.get(self.i) {
            if c.is_ascii_digit() {
                digits = true;
            } else if c == '.' && !dot {
                dot = true;
            } else {
                break;
            }
            self.i += 1;
        }
        if digits && self.is(self.i, |c| c == 'e' || c == 'E') {
            let mut j = self.i + 1;
            if self.is(j, |c| c == '-' || c == '+') {
                j += 1;
            }
            if self.is(j, |c| c.is_ascii_digit()) {
                self.i = j;
                while self.is(self.i, |c| c.is_ascii_digit()) {
                    self.i += 1;
                }
            }
        }
        if !digits {
            self.i = start;
            return None;
        }
        self.d[start..self.i].iter().collect::<String>().parse().ok()
    }

    /// Arc flags may be written without separators (`a1 1 0 01 2 2`).
    fn flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let f = self.d.get(self.i).copied().filter(|&c| c == '0' || c == '1')?;
        self.i += 1;
        Some(f == '1')
    }
}

fn move_row(p: Point) -> GeometryRow {
    GeometryRow::new(GeomRowType::MoveTo, p.x, p.y)
}

fn line_row(p: Point) -> GeometryRow {
    GeometryRow::new(GeomRowType::LineTo, p.x, p.y)
}

fn vec_angle(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    (ux * vy - uy * vx).atan2(ux * vx + uy * vy)
}

/// An SVG arc from `p0` to `p1`: ArcTo (circular) or EllipticalArcTo.
struct SvgArc {
    rx: f64,
    ry: f64,
    phi_deg: f64,
    large: bool,
    sweep: bool,
}

fn arc_row(p0: Point, arc: &SvgArc, p1: Point) -> GeometryRow {
    let (mut rx, mut ry) = (arc.rx.abs(), arc.ry.abs());
    if rx < 1e-9 || ry < 1e-9 || (p1 - p0).hypot() < 1e-9 {
        return line_row(p1);
    }
    let phi = arc.phi_deg * PI / 180.0;
    let (cphi, sphi) = (phi.cos(), phi.sin());
    let dx = (p0.x - p1.x) / 2.0;
    let dy = (p0.y - p1.y) / 2.0;
    let x1 = cphi * dx + sphi * dy;
    let y1 = -sphi * dx + cphi * dy;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut coef = if den > 0.0 { (num / den).max(0.0).sqrt() } else { 0.0 };
    if arc.large == arc.sweep {
        coef = -coef;
    }
    let cxp = coef * rx * y1 / ry;
    let cyp = -coef * ry * x1 / rx;
    let cx = cphi * cxp - sphi * cyp + (p0.x + p1.x) / 2.0;
    let cy = sphi * cxp + cphi * cyp + (p0.y + p1.y) / 2.0;
    let t1 = vec_angle(1.0, 0.0, (x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut dt = vec_angle((x1 - cxp) / rx, (y1 - cyp) / ry, (-x1 - cxp) / rx, (-y1 - cyp) / ry);
    if !arc.sweep && dt > 0.0 {
        dt -= 2.0 * PI;
    }
    if arc.sweep && dt < 0.0 {
        dt += 2.0 * PI;
    }
    let tm = t1 + dt / 2.0;
    let mid =
        Point::new(cx + rx * cphi * tm.cos() - ry * sphi * tm.sin(), cy + rx * sphi * tm.cos() + ry * cphi * tm.sin());
    if (rx - ry).abs() < 1e-9 {
        // Circular: the bow is the signed distance of the arc midpoint from the chord.
        let chord_mid = p0.midpoint(p1);
        let d = p1 - p0;
        let len = d.hypot();
        let n = Vec2::new(-d.y / len, d.x / len);
        let mut row = GeometryRow::new(GeomRowType::ArcTo, p1.x, p1.y);
        row.a = (mid - chord_mid).dot(n);
        row
    } else {
        GeometryRow::with_abcd(GeomRowType::EllipticalArcTo, p1.x, p1.y, mid.x, mid.y, phi, rx / ry)
    }
}

/// Parser state: the section being built and the current and subpath start points.
struct PathState<'a> {
    out: &'a mut Vec<GeometrySection>,
    sec: GeometrySection,
    cur: Point,
    start: Point,
}

impl PathState<'_> {
    fn flush(&mut self) {
        let sec = std::mem::take(&mut self.sec);
        if sec.rows.len() >= 2 {
            self.out.push(sec);
        }
    }

    fn ensure_started(&mut self) {
        if self.sec.rows.is_empty() {
            self.sec.rows.push(move_row(self.cur));
            self.start = self.cur;
        }
    }

    fn push(&mut self, row: GeometryRow) {
        self.cur = Point::new(row.x, row.y);
        self.sec.rows.push(row);
    }
}

fn point(lx: &mut Lexer, rel: bool, cur: Point) -> Option<Point> {
    let x = lx.number()?;
    let y = lx.number()?;
    Some(if rel { cur + Vec2::new(x, y) } else { Point::new(x, y) })
}

/// One drawing command (not M or Z) after its letter; `None` on a syntax error (with the message).
fn drawing_command(lx: &mut Lexer, st: &mut PathState<'_>, up: char, rel: bool) -> Result<(), &'static str> {
    let cur = st.cur;
    match up {
        'L' => {
            let p = point(lx, rel, cur).ok_or("bad lineto")?;
            st.push(line_row(p));
        }
        'H' | 'V' => {
            let v = lx.number().ok_or("bad h/v")?;
            let mut p = cur;
            if up == 'H' {
                p.x = if rel { cur.x + v } else { v };
            } else {
                p.y = if rel { cur.y + v } else { v };
            }
            st.push(line_row(p));
        }
        'C' => {
            let c1 = point(lx, rel, cur).ok_or("bad curveto")?;
            let c2 = point(lx, rel, cur).ok_or("bad curveto")?;
            let p = point(lx, rel, cur).ok_or("bad curveto")?;
            st.push(GeometryRow::with_abcd(GeomRowType::CubicTo, p.x, p.y, c1.x, c1.y, c2.x, c2.y));
        }
        'Q' => {
            let c1 = point(lx, rel, cur).ok_or("bad quadto")?;
            let p = point(lx, rel, cur).ok_or("bad quadto")?;
            let mut row = GeometryRow::new(GeomRowType::QuadTo, p.x, p.y);
            row.a = c1.x;
            row.b = c1.y;
            st.push(row);
        }
        'A' => {
            let mut arc = || {
                let (rx, ry, phi_deg) = (lx.number()?, lx.number()?, lx.number()?);
                let (large, sweep) = (lx.flag()?, lx.flag()?);
                Some((SvgArc { rx, ry, phi_deg, large, sweep }, point(lx, rel, cur)?))
            };
            let (arc, p) = arc().ok_or("bad arc")?;
            st.push(arc_row(cur, &arc, p));
        }
        _ => return Err("unsupported command"),
    }
    Ok(())
}

/// Parses an SVG path subset (`M m L l H h V v C c Q q A a Z z`, implicit repeats, comma or blank
/// separators) into one section per subpath, coordinates as given. Arcs become ArcTo (circular)
/// or EllipticalArcTo rows. On a syntax error the sections parsed so far are kept in `out`.
pub fn parse_svg_path(d: &str, out: &mut Vec<GeometrySection>) -> Result<(), Error> {
    let mut lx = Lexer { d: d.chars().collect(), i: 0 };
    let mut st = PathState { out, sec: GeometrySection::default(), cur: Point::ZERO, start: Point::ZERO };
    let mut cmd = ' ';
    let mut have_cmd = false;
    let head: String = d.chars().take(40).collect();
    let fail = |st: &mut PathState<'_>, msg: String, pos: usize| {
        st.flush();
        Err(Error::Path(format!("path \"{head}\": {msg} at offset {pos}")))
    };
    while !lx.at_end() {
        if let Some(c) = lx.peek_command() {
            lx.i += 1;
            cmd = c;
            have_cmd = true;
        } else if !have_cmd {
            return fail(&mut st, "expected a command".into(), lx.i);
        }
        let rel = cmd.is_lowercase();
        let up = cmd.to_uppercase().next().unwrap_or(cmd);
        match up {
            'Z' => {
                if !st.sec.rows.is_empty() && (st.cur - st.start).hypot() > 1e-9 {
                    st.sec.rows.push(line_row(st.start));
                }
                st.cur = st.start;
                st.flush();
                have_cmd = false;
            }
            'M' => {
                let Some(p) = point(&mut lx, rel, st.cur) else { return fail(&mut st, "bad moveto".into(), lx.i) };
                st.flush();
                st.sec.rows.push(move_row(p));
                st.cur = p;
                st.start = p;
                cmd = if rel { 'l' } else { 'L' }; // implicit lineto after the first pair
            }
            _ => {
                st.ensure_started();
                if let Err(msg) = drawing_command(&mut lx, &mut st, up, rel) {
                    let msg =
                        if msg == "unsupported command" { format!("unsupported command '{cmd}'") } else { msg.into() };
                    return fail(&mut st, msg, lx.i);
                }
            }
        }
    }
    st.flush();
    Ok(())
}

// --- fills -------------------------------------------------------------------------------------

/// Hatch segments that fill the closed region of `path` (even-odd) with horizontal lines `pitch`
/// apart, slightly inset: how "solid" fills are drawn with the line colour.
pub fn hatch(path: &BezPath, pitch: f64) -> Vec<Line> {
    let mut out = Vec::new();
    if pitch <= 0.0 {
        return out;
    }
    let polys = fill_polygons(path);
    let b = bounding_rect(path);
    let n = (b.height() / pitch).floor() as i64;
    let y0 = b.y0 + (b.height() - n as f64 * pitch) / 2.0;
    for k in 0..=n {
        let y = y0 + k as f64 * pitch;
        let mut xs = Vec::new();
        for poly in &polys {
            for w in poly.windows(2) {
                let (a, c) = (w[0], w[1]);
                if (a.y <= y && c.y > y) || (c.y <= y && a.y > y) {
                    xs.push(a.x + (y - a.y) * (c.x - a.x) / (c.y - a.y));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.as_chunks::<2>().0 {
            const INSET: f64 = 0.06;
            let (mut x1, mut x2) = (pair[0], pair[1]);
            if x2 - x1 > 2.0 * INSET {
                x1 += INSET;
                x2 -= INSET;
            }
            if x2 - x1 > 1e-6 {
                out.push(Line::new(Point::new(x1, y), Point::new(x2, y)));
            }
        }
    }
    out
}

fn apply_fill(secs: &mut Vec<GeometrySection>, fill: Fill) {
    let mut region = BezPath::new();
    for s in secs.iter_mut() {
        s.no_fill = fill != Fill::Bg;
        if fill == Fill::Solid && s.is_closed() {
            region.extend(s.path());
        }
    }
    // An empty region, or one that is only a move.
    if region.elements().len() <= 1 {
        return;
    }
    let mut h = GeometrySection { no_fill: true, ..GeometrySection::default() };
    for l in hatch(&region, HATCH_PITCH) {
        h.rows.push(move_row(l.p0));
        h.rows.push(line_row(l.p1));
    }
    if !h.rows.is_empty() {
        secs.push(h);
    }
}

/// Rotation by `deg` degrees (clockwise on screen) with exact quarter turns, as Qt computes it.
fn rotate_deg(deg: f64) -> Affine {
    let (s, c) = match deg.rem_euclid(360.0) {
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        0.0 => (0.0, 1.0),
        _ => deg.to_radians().sin_cos(),
    };
    Affine::new([c, s, -s, c, 0.0, 0.0])
}

fn text_section(t: &crate::symbol::TextItem) -> Option<GeometrySection> {
    let mut s = GeometrySection { no_fill: true, ..GeometrySection::default() };
    let rot = Affine::translate(t.at.to_vec2()) * rotate_deg(t.rot) * Affine::translate(-t.at.to_vec2());
    for poly in stroke_text(&t.text, t.at, t.h, t.align) {
        let map = |p: Point| if t.rot != 0.0 { rot * p } else { p };
        let mut pts = poly.into_iter().map(map);
        let Some(first) = pts.next() else { continue };
        s.rows.push(move_row(first));
        s.rows.extend(pts.map(line_row));
    }
    (!s.rows.is_empty()).then_some(s)
}

fn closed_rect_rows(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<GeometryRow> {
    vec![
        move_row(Point::new(x0, y0)),
        line_row(Point::new(x1, y0)),
        line_row(Point::new(x1, y1)),
        line_row(Point::new(x0, y1)),
        line_row(Point::new(x0, y0)),
    ]
}

/// The geometry sections of one drawing item (pin lines not included), and the parse error of a
/// path item (the sections parsed before the error are returned).
pub fn item_sections(item: &Item) -> (Vec<GeometrySection>, Option<String>) {
    let mut secs = Vec::new();
    match &item.kind {
        ItemKind::Path(d) => {
            if let Err(e) = parse_svg_path(d, &mut secs) {
                return (secs, Some(e.to_string()));
            }
            apply_fill(&mut secs, item.fill);
        }
        ItemKind::Circle { c, r } | ItemKind::Dot { c, r } => {
            let row = GeometryRow::with_abcd(GeomRowType::Ellipse, c.x, c.y, c.x + r, c.y, c.x, c.y + r);
            secs.push(GeometrySection { rows: vec![row], ..GeometrySection::default() });
            let fill = if matches!(item.kind, ItemKind::Dot { .. }) { Fill::Solid } else { item.fill };
            apply_fill(&mut secs, fill);
        }
        ItemKind::Rect(r) => {
            secs.push(GeometrySection { rows: closed_rect_rows(r.x0, r.y0, r.x1, r.y1), ..GeometrySection::default() });
            apply_fill(&mut secs, item.fill);
        }
        ItemKind::Text(t) => secs.extend(text_section(t)),
    }
    (secs, None)
}

/// Every section of `s` drawn in `style`: first an invisible box section (the outline for glue,
/// hit testing and routing), then the common items, the style's items, then the pin lines.
pub fn symbol_sections(s: &Symbol, style: Style) -> Vec<GeometrySection> {
    let mut out = vec![GeometrySection {
        no_fill: true,
        no_line: true,
        rows: closed_rect_rows(0.0, 0.0, s.size.width, s.size.height),
        ..GeometrySection::default()
    }];
    for it in s.graphics.iter().chain(s.style_items(style)) {
        out.extend(item_sections(it).0);
    }
    let mut pin_lines = GeometrySection { no_fill: true, ..GeometrySection::default() };
    for p in s.pins.iter().filter(|p| p.length > 0.0) {
        pin_lines.rows.push(move_row(p.pos));
        pin_lines.rows.push(line_row(p.pos - p.dir * p.length));
    }
    if !pin_lines.rows.is_empty() {
        out.push(pin_lines);
    }
    out
}

/// The connection point name of pin `number`: `P<number>`, when the number is an identifier.
pub fn pin_point_name(number: &str) -> Option<String> {
    let ident = !number.is_empty() && number.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ident.then(|| format!("P{number}"))
}

/// The pins as connection points, named `P<number>` when the number is an identifier (and not
/// already used).
pub fn symbol_connection_points(s: &Symbol) -> Vec<ConnectionPoint> {
    let mut used = HashSet::new();
    s.pins
        .iter()
        .map(|p| {
            let name = pin_point_name(&p.number).filter(|n| used.insert(n.clone())).unwrap_or_default();
            ConnectionPoint { pos: p.pos, dir: p.dir, name, ..ConnectionPoint::default() }
        })
        .collect()
}
