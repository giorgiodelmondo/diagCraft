//! The display list of a laid-out diagram: resolution-independent paths and text in shape-local
//! mm, drawn by the scene (`diagcraft-scene`), written as SVG or converted to native shapes (VSDX).
//! Ported from lDiagrams objects/WaveRender (`buildWaveScene`, `waveEdgeGeometry`,
//! `waveTransitions`, `waveSceneToSvg`).

use crate::layout::{WaveLaneGeom, WaveLayout, WaveStyle};
use crate::model::{
    WaveDiagram, WaveEdgeShape, WaveEdgeSpec, WaveSignal, expand_wave, is_bus_char, is_clock_char, parse_edge,
};
use diagcraft_model::kurbo::{BezPath, PathEl, Point, Rect, RoundedRect, Shape as _, Size, Vec2};
use diagcraft_model::{Color, ConnectionPoint};
use std::collections::HashMap;

/// What a primitive is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WavePrimKind {
    #[default]
    Path,
    Text,
}

/// What a primitive draws (for tests, hit testing and export).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaveRole {
    #[default]
    Other,
    Grid,
    Rail,
    Fill,
    Hatch,
    Label,
    Name,
    Group,
    Edge,
    EdgeLabel,
    Marker,
    Region,
    Caption,
    Gap,
}

/// A display list primitive. Paths are filled with `brush` (if any) and stroked with `pen` (if
/// any); text is anchored at `anchor` (vertically centred), aligned by `h_align` (-1 left, 0
/// centre, 1 right) and rotated by `angle` degrees (clockwise) about the anchor.
#[derive(Clone, Debug, PartialEq)]
pub struct WavePrim {
    pub kind: WavePrimKind,
    pub role: WaveRole,
    pub path: BezPath,
    pub pen: Option<Color>,
    pub brush: Option<Color>,
    /// Stroke width, mm.
    pub width: f64,
    pub dashed: bool,
    pub text: String,
    pub anchor: Point,
    pub h_align: i32,
    /// Em height, mm.
    pub size: f64,
    pub bold: bool,
    pub angle: f64,
    pub color: Color,
    /// The text extent, unrotated, relative to the anchor.
    pub text_box: Rect,
}

impl Default for WavePrim {
    fn default() -> Self {
        WavePrim {
            kind: WavePrimKind::Path,
            role: WaveRole::Other,
            path: BezPath::new(),
            pen: None,
            brush: None,
            width: 0.25,
            dashed: false,
            text: String::new(),
            anchor: Point::ZERO,
            h_align: 0,
            size: 2.8,
            bold: false,
            angle: 0.0,
            color: Color::BLACK,
            text_box: Rect::ZERO,
        }
    }
}

impl WavePrim {
    /// The text extent on the (unrotated) layout: `text_box` moved to the anchor.
    pub fn text_rect(&self) -> Rect {
        self.text_box + self.anchor.to_vec2()
    }
}

/// A display list.
pub type WaveScene = Vec<WavePrim>;

/// The fill colour of bus value characters (`=` 2-9); `None` (transparent) for `=` and `2`.
pub fn wave_bus_color(c: char) -> Option<Color> {
    Some(match c {
        '3' => Color::rgb(0xff, 0xf3, 0xb0),
        '4' => Color::rgb(0xff, 0xd8, 0xa8),
        '5' => Color::rgb(0xa5, 0xd8, 0xff),
        '6' => Color::rgb(0xc3, 0xfa, 0xe8),
        '7' => Color::rgb(0xd3, 0xf9, 0xd8),
        '8' => Color::rgb(0xee, 0xbe, 0xfa),
        '9' => Color::rgb(0xff, 0xc9, 0xc9),
        _ => return None,
    })
}

/// `c` with opacity `a` (0..1).
pub fn with_alpha(c: Color, a: f64) -> Color {
    Color { a: (a.clamp(0.0, 1.0) * 255.0).round() as u8, ..c }
}

/// A number as a label: an integer when whole, else 6 significant digits.
pub fn num_label(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        return format!("{}", v.round() as i64);
    }
    crate::json::number_g(v, 6)
}

// --- lane intervals -----------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lv {
    Low,
    High,
    Mid,
    X,
    Bus,
}

#[derive(Clone, Debug)]
struct Iv {
    t0: f64,
    t1: f64,
    kind: Lv,
    ch: char,
    label: String,
    new_data: bool,
    dashed: bool,
    arrow: bool,
    cell: usize,
    half: bool,
    /// A transition leads into this interval.
    has_in: bool,
}

fn two_rail(k: Lv) -> bool {
    matches!(k, Lv::X | Lv::Bus)
}

/// The interval of one (non-clock) wave cell.
fn level_interval(iv: &mut Iv, v: char, start: bool, label: &str) {
    match v {
        _ if is_bus_char(v) => {
            iv.kind = Lv::Bus;
            iv.label = label.to_owned();
            iv.new_data = start;
        }
        '0' | 'l' | 'L' | 'd' => {
            iv.kind = Lv::Low;
            iv.dashed = v == 'd';
            iv.arrow = v == 'L' && start;
        }
        '1' | 'h' | 'H' | 'u' => {
            iv.kind = Lv::High;
            iv.dashed = v == 'u';
            iv.arrow = v == 'H' && start;
        }
        'z' => iv.kind = Lv::Mid,
        _ => {
            iv.kind = Lv::X;
            iv.new_data = false;
        }
    }
}

fn raw_intervals(sig: &WaveSignal) -> Vec<Iv> {
    let (p, ph) = (sig.period_or_1(), sig.phase_or_0());
    let mut raw = Vec::new();
    for (k, c) in expand_wave(sig).iter().enumerate() {
        let t0 = k as f64 * p - ph;
        let t1 = t0 + p;
        let v = c.v;
        let mut iv = Iv {
            t0,
            t1,
            kind: Lv::X,
            ch: v,
            label: String::new(),
            new_data: true,
            dashed: false,
            arrow: false,
            cell: k,
            half: false,
            has_in: false,
        };
        if is_clock_char(v) {
            let tm = (t0 + t1) / 2.0;
            let pos = matches!(v, 'p' | 'P');
            let mut a = iv.clone();
            let mut b = iv;
            a.t1 = tm;
            a.kind = if pos { Lv::High } else { Lv::Low };
            a.arrow = matches!(v, 'P' | 'N');
            b.t0 = tm;
            b.kind = if pos { Lv::Low } else { Lv::High };
            b.half = true;
            raw.push(a);
            raw.push(b);
            continue;
        }
        level_interval(&mut iv, v, c.start, &c.label);
        raw.push(iv);
    }
    raw
}

/// The drawn intervals of a lane: continuations merged, clipped to [0, cycles].
fn lane_intervals(sig: &WaveSignal, cycles: f64) -> Vec<Iv> {
    let mut out: Vec<Iv> = Vec::new();
    for mut iv in raw_intervals(sig) {
        if iv.t1 <= 1e-9 || iv.t0 >= cycles - 1e-9 {
            continue;
        }
        let clipped = iv.t0 < 0.0;
        if clipped {
            iv.t0 = 0.0;
        }
        iv.t1 = iv.t1.min(cycles);
        if !clipped && let Some(last) = out.last_mut() {
            let same = last.kind == iv.kind
                && if two_rail(iv.kind) {
                    iv.kind == Lv::X || (!iv.new_data && last.ch == iv.ch)
                } else {
                    last.dashed == iv.dashed && !iv.arrow
                };
            if same && (last.t1 - iv.t0).abs() < 1e-9 {
                last.t1 = iv.t1;
                continue;
            }
        }
        iv.has_in = !out.is_empty() && !clipped;
        out.push(iv);
    }
    out
}

// --- primitives ---------------------------------------------------------------------------------

/// `path` without line segments to the current point (`QPainterPath::lineTo` drops them, which
/// shows in the exported geometry rows).
fn drop_null_lines(path: BezPath) -> BezPath {
    let mut out = BezPath::new();
    let mut cur: Option<Point> = None;
    let mut start: Option<Point> = None;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                cur = Some(p);
                start = Some(p);
            }
            PathEl::LineTo(p) => {
                if cur.is_some_and(|q| (q - p).hypot() < 1e-9) {
                    continue;
                }
                cur = Some(p);
            }
            PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => cur = Some(p),
            PathEl::ClosePath => cur = start,
        }
        out.push(*el);
    }
    out
}

fn stroke_prim(path: BezPath, c: Color, w: f64, role: WaveRole, dashed: bool) -> WavePrim {
    let path = drop_null_lines(path);
    WavePrim { path, pen: Some(c), width: w, dashed, role, ..WavePrim::default() }
}

fn fill_prim(path: BezPath, c: Color, role: WaveRole) -> WavePrim {
    let path = drop_null_lines(path);
    WavePrim { path, brush: Some(c), width: 0.25, role, ..WavePrim::default() }
}

fn polygon(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    for (i, pt) in points.iter().enumerate() {
        if i == 0 {
            p.move_to(*pt);
        } else {
            p.line_to(*pt);
        }
    }
    p.close_path();
    p
}

/// A rectangle as Qt's `addRect` writes it: move, four lines back to the start.
fn rect_path(r: Rect) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((r.x0, r.y0));
    p.line_to((r.x1, r.y0));
    p.line_to((r.x1, r.y1));
    p.line_to((r.x0, r.y1));
    p.line_to((r.x0, r.y0));
    p.close_path();
    p
}

/// Diagonal (`/`) hatch lines clipped to a convex polygon.
fn hatch(poly: &[Point], spacing: f64) -> BezPath {
    let mut out = BezPath::new();
    if poly.len() < 3 || spacing <= 0.0 {
        return out;
    }
    let (cmin, cmax) =
        poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.x + p.y), hi.max(p.x + p.y)));
    let step = spacing * 2f64.sqrt();
    let mut c = (cmin / step).ceil() * step;
    while c < cmax {
        let mut hits: Vec<Point> = Vec::new();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let (fa, fb) = (a.x + a.y - c, b.x + b.y - c);
            if (fa < 0.0) == (fb < 0.0) || (fa - fb).abs() < 1e-12 {
                continue;
            }
            hits.push(a.lerp(b, fa / (fa - fb)));
        }
        let lo = hits.iter().copied().min_by(|a, b| a.x.total_cmp(&b.x));
        let hi = hits.iter().copied().max_by(|a, b| a.x.total_cmp(&b.x));
        if hits.len() >= 2
            && let (Some(lo), Some(hi)) = (lo, hi)
            && lo.distance(hi) >= 1e-6
        {
            out.move_to(lo);
            out.line_to(hi);
        }
        c += step;
    }
    out
}

fn arrow_head(path: &mut BezPath, tip: Point, from: Point, size: f64) {
    let d = tip - from;
    let len = d.hypot();
    if len < 1e-9 {
        return;
    }
    let d = d / len;
    let n = Vec2::new(-d.y, d.x);
    let base = tip - d * size;
    path.move_to(tip);
    path.line_to(base + n * size * 0.38);
    path.line_to(base - n * size * 0.38);
    path.close_path();
}

/// What the scene builder works with.
struct Ctx<'a> {
    l: &'a WaveLayout,
    style: &'a WaveStyle,
    f: f64,
    lw: f64,
    gap_fill: Color,
}

impl Ctx<'_> {
    fn text(&self, text: &str, anchor: Point, h_align: i32, size: f64, color: Color, role: WaveRole) -> WavePrim {
        let mut p = WavePrim {
            kind: WavePrimKind::Text,
            role,
            text: text.to_owned(),
            anchor,
            h_align,
            size,
            color,
            ..WavePrim::default()
        };
        self.set_text_box(&mut p);
        p
    }

    fn set_text_box(&self, p: &mut WavePrim) {
        let w = self.style.text_width(&p.text, p.size, p.bold);
        let x0 = match p.h_align {
            a if a < 0 => 0.0,
            a if a > 0 => -w,
            _ => -w / 2.0,
        };
        p.text_box = Rect::new(x0, -p.size * 0.62, x0 + w, p.size * 0.62);
    }

    fn bold(&self, mut p: WavePrim) -> WavePrim {
        p.bold = true;
        self.set_text_box(&mut p);
        p
    }

    /// `text` shortened with an ellipsis to fit `width`; empty when nothing fits.
    fn elide(&self, text: &str, width: f64, size: f64) -> String {
        if self.style.text_width(text, size, false) <= width {
            return text.to_owned();
        }
        let mut t: Vec<char> = text.chars().collect();
        while t.pop().is_some() {
            let candidate: String = t.iter().chain(std::iter::once(&'\u{2026}')).collect();
            if self.style.text_width(&candidate, size, false) <= width {
                return if t.is_empty() { String::new() } else { candidate };
            }
        }
        String::new()
    }
}

fn region_prims(c: &Ctx<'_>, d: &WaveDiagram, scene: &mut WaveScene) {
    let l = c.l;
    for r in &d.regions {
        let (x0, x1) = (l.x_at(r.from.min(r.to)), l.x_at(r.from.max(r.to)));
        let col = Color::parse(&r.color).unwrap_or(c.style.edge);
        scene.push(fill_prim(
            rect_path(Rect::new(x0, l.lanes_top, x1, l.lanes_bottom)),
            with_alpha(col, 0.12),
            WaveRole::Region,
        ));
        if !r.label.is_empty() {
            let at = Point::new((x0 + x1) / 2.0, l.lanes_top + c.f * 0.6);
            scene.push(c.text(&r.label, at, 0, c.f * 0.8, col, WaveRole::Region));
        }
    }
}

fn grid_prims(c: &Ctx<'_>, scene: &mut WaveScene) {
    let l = c.l;
    if l.lanes.is_empty() {
        return;
    }
    let mut grid = BezPath::new();
    let every = ((c.f * 0.9 / l.cycle_w.max(1e-6)).ceil() as usize).max(1);
    let last = (l.cycles + 1e-9).floor() as usize;
    for k in (0..=last).step_by(every) {
        let x = l.x_at(k as f64);
        grid.move_to((x, l.lanes_top));
        grid.line_to((x, l.lanes_bottom));
    }
    scene.push(stroke_prim(grid, with_alpha(c.style.line, 0.16), c.lw * 0.6, WaveRole::Grid, true));
}

fn tick_prims(c: &Ctx<'_>, start: f64, every: f64, y: f64, scene: &mut WaveScene) {
    let l = c.l;
    let step = if every > 0.0 { every } else { 1.0 };
    let skip =
        ((c.style.text_width("00", c.f * 0.85, false) * 1.4 / (l.cycle_w * step).max(1e-6)).ceil() as usize).max(1);
    let mut k = 0.0;
    let mut i = 0;
    while k <= l.cycles + 1e-9 {
        if i % skip == 0 {
            let color = with_alpha(c.style.text, 0.65);
            scene.push(c.text(
                &num_label(start + k),
                Point::new(l.x_at(k), y),
                0,
                c.f * 0.85,
                color,
                WaveRole::Caption,
            ));
        }
        k += step;
        i += 1;
    }
}

fn top_of(g: &WaveLaneGeom, k: Lv) -> f64 {
    match k {
        Lv::Low => g.y_low,
        Lv::Mid => g.y_mid,
        _ => g.y_high,
    }
}

fn bottom_of(g: &WaveLaneGeom, k: Lv) -> f64 {
    match k {
        Lv::High => g.y_high,
        Lv::Mid => g.y_mid,
        _ => g.y_low,
    }
}

/// The primitives of one lane, gathered then emitted fills, rails, arrows, labels.
struct LaneDraw<'a> {
    c: &'a Ctx<'a>,
    g: &'a WaveLaneGeom,
    ivs: Vec<Iv>,
    s_t: f64,
    solid: BezPath,
    dashed: BezPath,
    arrows: BezPath,
    fills: Vec<WavePrim>,
    labels: Vec<WavePrim>,
}

impl LaneDraw<'_> {
    /// The incoming slope of interval `i` (cycles).
    fn s_in(&self, i: usize) -> f64 {
        let b = &self.ivs[i];
        if b.has_in { self.s_t.min((b.t1 - b.t0) * 0.95) } else { 0.0 }
    }

    fn rails(&mut self, i: usize) {
        let (l, g) = (self.c.l, self.g);
        let b = &self.ivs[i];
        let a = if b.has_in { Some(&self.ivs[i - 1]) } else { None };
        let cross = a.is_some_and(|a| two_rail(a.kind) && two_rail(b.kind));
        let (x0, xs, x1) = (l.x_at(b.t0), l.x_at(b.t0 + self.s_in(i)), l.x_at(b.t1));
        let (uy0, ly0) = match a {
            Some(a) if cross => (bottom_of(g, a.kind), top_of(g, a.kind)),
            Some(a) => (top_of(g, a.kind), bottom_of(g, a.kind)),
            None => (top_of(g, b.kind), bottom_of(g, b.kind)),
        };
        let rail = if b.dashed { &mut self.dashed } else { &mut self.solid };
        rail.move_to((x0, uy0));
        rail.line_to((xs, top_of(g, b.kind)));
        rail.line_to((x1, top_of(g, b.kind)));
        if two_rail(b.kind) {
            rail.move_to((x0, ly0));
            rail.line_to((xs, bottom_of(g, b.kind)));
            rail.line_to((x1, bottom_of(g, b.kind)));
        } else if a.is_some_and(|a| two_rail(a.kind)) {
            rail.move_to((x0, ly0));
            rail.line_to((xs, bottom_of(g, b.kind)));
        }
        if b.arrow
            && let Some(a) = a
        {
            let up = top_of(g, b.kind) < top_of(g, a.kind);
            let c = Point::new((x0 + xs) / 2.0, g.y_mid);
            let sz = (self.c.f * 0.55).min((g.y_low - g.y_high) * 0.6);
            let (tip, from) = if up { (-sz / 2.0, sz) } else { (sz / 2.0, -sz) };
            arrow_head(&mut self.arrows, c + Vec2::new(0.0, tip), c + Vec2::new(0.0, from), sz);
        }
    }

    /// The filled body between the rails of a two-rail interval, closed by the neighbouring
    /// transitions, and its bus label.
    fn body(&mut self, i: usize) {
        let (l, g, ctx) = (self.c.l, self.g, self.c);
        let b = &self.ivs[i];
        if !two_rail(b.kind) {
            return;
        }
        let a = if b.has_in { Some(&self.ivs[i - 1]) } else { None };
        let next = self.ivs.get(i + 1).filter(|n| n.has_in);
        let cross = a.is_some_and(|a| two_rail(a.kind));
        let s_in = self.s_in(i);
        let (x0, xs, x1) = (l.x_at(b.t0), l.x_at(b.t0 + s_in), l.x_at(b.t1));
        let mut poly = Vec::new();
        match a {
            _ if cross => poly.push(Point::new(l.x_at(b.t0 + s_in / 2.0), g.y_mid)),
            Some(a) => poly.push(Point::new(x0, top_of(g, a.kind))),
            None => poly.extend([Point::new(x0, g.y_low), Point::new(x0, g.y_high)]),
        }
        poly.extend([Point::new(xs, g.y_high), Point::new(x1, g.y_high)]);
        let mut xr = x1;
        if let Some(n) = next {
            let s_out = self.s_t.min((n.t1 - n.t0) * 0.95);
            if two_rail(n.kind) {
                xr = l.x_at(b.t1 + s_out / 2.0);
                poly.push(Point::new(xr, g.y_mid));
            } else {
                xr = l.x_at(b.t1 + s_out);
                poly.push(Point::new(xr, top_of(g, n.kind)));
            }
        }
        poly.extend([Point::new(x1, g.y_low), Point::new(xs, g.y_low)]);
        if b.kind == Lv::X {
            let h = hatch(&poly, (g.y_low - g.y_high) / 3.2);
            self.fills.push(stroke_prim(h, with_alpha(ctx.style.line, 0.45), ctx.lw * 0.6, WaveRole::Hatch, false));
        } else if let Some(bc) = wave_bus_color(b.ch) {
            self.fills.push(fill_prim(polygon(&poly), bc, WaveRole::Fill));
        }
        if b.kind == Lv::Bus && !b.label.is_empty() {
            let xl = if cross { l.x_at(b.t0 + s_in / 2.0) } else { x0 };
            let avail = (xr - xl) - ctx.f * 0.3;
            let ts = (ctx.f * 0.92).min((g.y_low - g.y_high) * 0.8);
            let t = ctx.elide(&b.label, avail, ts);
            if !t.is_empty() {
                let at = Point::new((xl + xr) / 2.0, g.y_mid);
                self.labels.push(ctx.text(&t, at, 0, ts, ctx.style.text, WaveRole::Label));
            }
        }
    }

    fn emit(self, scene: &mut WaveScene) {
        let (style, lw) = (self.c.style, self.c.lw);
        scene.extend(self.fills);
        scene.push(stroke_prim(self.solid, style.line, lw, WaveRole::Rail, false));
        if !self.dashed.is_empty() {
            scene.push(stroke_prim(self.dashed, style.line, lw, WaveRole::Rail, true));
        }
        if !self.arrows.is_empty() {
            scene.push(fill_prim(self.arrows, style.line, WaveRole::Rail));
        }
        scene.extend(self.labels);
    }
}

fn gap_prims(c: &Ctx<'_>, li: usize, scene: &mut WaveScene) {
    let (l, g) = (c.l, &c.l.lanes[li]);
    let sig = &g.signal;
    for (k, cell) in expand_wave(sig).iter().enumerate() {
        if !cell.gap {
            continue;
        }
        let t = l.cell_t0(li, k as i64) + sig.period_or_1() / 2.0;
        if t <= 0.0 || t >= l.cycles {
            continue;
        }
        let x = l.x_at(t);
        let w = (l.cycle_w * sig.period_or_1() * 0.22).min(c.f * 0.45);
        let sk = l.lane_h * 0.12;
        let (y0, y1) = (g.y_high - (g.y_low - g.y_high) * 0.2, g.y_low + (g.y_low - g.y_high) * 0.2);
        let band = [
            Point::new(x - w / 2.0 + sk, y0),
            Point::new(x + w / 2.0 + sk, y0),
            Point::new(x + w / 2.0 - sk, y1),
            Point::new(x - w / 2.0 - sk, y1),
        ];
        scene.push(fill_prim(polygon(&band), c.gap_fill, WaveRole::Gap));
        let mut edges = BezPath::new();
        edges.move_to(band[0]);
        edges.line_to(band[3]);
        edges.move_to(band[1]);
        edges.line_to(band[2]);
        scene.push(stroke_prim(edges, c.style.line, c.lw, WaveRole::Gap, false));
    }
}

fn lane_prims(c: &Ctx<'_>, li: usize, scene: &mut WaveScene) {
    let (l, g) = (c.l, &c.l.lanes[li]);
    let sig = &g.signal;
    if !sig.name.is_empty() {
        scene.push(c.text(&sig.name, Point::new(l.name_x, g.y_mid), -1, c.f, c.style.text, WaveRole::Name));
    }
    if sig.wave.is_empty() {
        return;
    }
    let s_t = if l.cycle_w > 0.0 { l.slope_mm / l.cycle_w } else { 0.0 };
    let mut draw = LaneDraw {
        c,
        g,
        ivs: lane_intervals(sig, l.cycles),
        s_t,
        solid: BezPath::new(),
        dashed: BezPath::new(),
        arrows: BezPath::new(),
        fills: Vec::new(),
        labels: Vec::new(),
    };
    for i in 0..draw.ivs.len() {
        draw.rails(i);
        draw.body(i);
    }
    draw.emit(scene);
    gap_prims(c, li, scene);
}

fn group_prims(c: &Ctx<'_>, scene: &mut WaveScene) {
    let l = c.l;
    for g in &l.groups {
        if g.last_lane.is_none() {
            continue;
        }
        let inset = l.lane_h * 0.12;
        let bx = g.x + l.group_col_w * 0.78;
        let tick = c.f * 0.35;
        let mut b = BezPath::new();
        b.move_to((bx + tick, g.top + inset));
        b.line_to((bx, g.top + inset));
        b.line_to((bx, g.bottom - inset));
        b.line_to((bx + tick, g.bottom - inset));
        scene.push(stroke_prim(b, with_alpha(c.style.line, 0.7), c.lw, WaveRole::Group, false));
        if !g.label.is_empty() {
            let avail = g.bottom - g.top - 2.0 * inset;
            let t = c.elide(&g.label, avail, c.f * 0.9);
            if !t.is_empty() {
                let at = Point::new(g.x + l.group_col_w * 0.36, (g.top + g.bottom) / 2.0);
                let mut p = c.bold(c.text(&t, at, 0, c.f * 0.9, c.style.text, WaveRole::Group));
                p.angle = -90.0;
                scene.push(p);
            }
        }
    }
}

fn marker_prims(c: &Ctx<'_>, d: &WaveDiagram, scene: &mut WaveScene) {
    let l = c.l;
    for m in &d.markers {
        let x = l.x_at(m.at);
        let col = Color::parse(&m.color).unwrap_or(Color::rgb(0xdc, 0x26, 0x26));
        let mut p = BezPath::new();
        p.move_to((x, l.lanes_top));
        p.line_to((x, l.lanes_bottom));
        scene.push(stroke_prim(p, col, c.lw * 1.2, WaveRole::Marker, true));
        if !m.label.is_empty() {
            let at = Point::new(x + c.f * 0.2, l.lanes_top + c.f * 0.55);
            scene.push(c.bold(c.text(&m.label, at, -1, c.f * 0.8, col, WaveRole::Marker)));
        }
    }
}

/// Is `r` free of bus value and edge label text?
fn blocked(scene: &WaveScene, r: Rect) -> bool {
    scene.iter().any(|q| {
        q.kind == WavePrimKind::Text
            && matches!(q.role, WaveRole::Label | WaveRole::EdgeLabel)
            && rects_intersect(q.text_rect(), r)
    })
}

/// `QRectF::intersects`: overlapping interiors.
fn rects_intersect(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// An edge label: kept at the edge midpoint when that is free, else moved to the nearest free lane
/// boundary (above / below the lane); when nothing is free, kept at the midpoint and the bus value
/// text under it is dropped.
fn edge_label(c: &Ctx<'_>, label: &str, mid: Point, scene: &mut WaveScene) {
    let l = c.l;
    let ts = c.f * 0.85;
    let w = c.style.text_width(label, ts, false);
    let box_at =
        |y: f64| Rect::new(mid.x - w / 2.0 - ts * 0.25, y - ts * 0.6, mid.x + w / 2.0 + ts * 0.25, y + ts * 0.6);
    let mut at = mid;
    if blocked(scene, box_at(mid.y)) {
        let mut ys: Vec<f64> = l.lanes.iter().flat_map(|g| [g.top, g.bottom]).collect();
        ys.sort_by(|a, b| (a - mid.y).abs().total_cmp(&(b - mid.y).abs()));
        let free =
            ys.into_iter().take_while(|y| (y - mid.y).abs() <= l.lane_h * 1.6).find(|&y| !blocked(scene, box_at(y)));
        match free {
            Some(y) => at.y = y,
            None => {
                let r = box_at(mid.y);
                scene.retain(|q| {
                    !(q.kind == WavePrimKind::Text && q.role == WaveRole::Label && rects_intersect(q.text_rect(), r))
                });
            }
        }
    }
    let bg = RoundedRect::from_rect(box_at(at.y), ts * 0.25).to_path(0.01);
    scene.push(fill_prim(bg, with_alpha(c.gap_fill, 0.92), WaveRole::EdgeLabel));
    scene.push(c.text(label, at, 0, ts, c.style.edge, WaveRole::EdgeLabel));
}

fn edge_prims(c: &Ctx<'_>, d: &WaveDiagram, scene: &mut WaveScene) {
    let asz = (c.f * 0.55).max(c.lw * 4.0);
    for es in &d.edge {
        let e = parse_edge(es);
        let Some(eg) = wave_edge_geometry(c.l, &e) else { continue };
        scene.push(stroke_prim(eg.path.clone(), c.style.edge, c.lw, WaveRole::Edge, false));
        let mut heads = BezPath::new();
        if e.end_arrow {
            arrow_head(&mut heads, eg.to, eg.end_dir, asz);
        }
        if e.start_arrow {
            arrow_head(&mut heads, eg.from, eg.start_dir, asz);
        }
        if !heads.is_empty() {
            scene.push(fill_prim(heads, c.style.edge, WaveRole::Edge));
        }
        if !e.label.is_empty() {
            edge_label(c, &e.label, eg.mid, scene);
        }
    }
}

fn caption_prims(c: &Ctx<'_>, d: &WaveDiagram, scene: &mut WaveScene) {
    let l = c.l;
    let cs = c.style.font_mm.max(0.5) * 1.1;
    let cx = l.rect.center().x;
    for (text, y) in [(&d.head.text, l.head_text_y), (&d.foot.text, l.foot_text_y)] {
        if !text.is_empty() {
            scene.push(c.bold(c.text(text, Point::new(cx, y), 0, cs, c.style.text, WaveRole::Caption)));
        }
    }
}

/// The display list of `d` laid out as `layout`.
pub fn build_wave_scene(d: &WaveDiagram, layout: &WaveLayout, style: &WaveStyle) -> WaveScene {
    let c = Ctx {
        l: layout,
        style,
        f: layout.font_mm,
        lw: style.line_width,
        gap_fill: style.background.unwrap_or(Color::WHITE),
    };
    let mut scene = WaveScene::new();
    region_prims(&c, d, &mut scene);
    grid_prims(&c, &mut scene);
    if let Some(tick) = d.head.tick {
        tick_prims(&c, tick, d.head.every.unwrap_or(1.0), layout.tick_y, &mut scene);
    }
    if let Some(tock) = d.foot.tock {
        tick_prims(&c, tock, d.foot.every.unwrap_or(1.0), layout.tock_y, &mut scene);
    }
    for li in 0..layout.lanes.len() {
        lane_prims(&c, li, &mut scene);
    }
    group_prims(&c, &mut scene);
    marker_prims(&c, d, &mut scene);
    edge_prims(&c, d, &mut scene);
    caption_prims(&c, d, &mut scene);
    scene
}

// --- edges --------------------------------------------------------------------------------------

/// The geometry of an edge annotation between its two nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveEdgeGeom {
    pub path: BezPath,
    pub from: Point,
    pub to: Point,
    /// The points the arrow heads come from.
    pub start_dir: Point,
    pub end_dir: Point,
    /// The label position.
    pub mid: Point,
}

/// The geometry of edge `e`; `None` when it is invalid or a node is missing.
pub fn wave_edge_geometry(l: &WaveLayout, e: &WaveEdgeSpec) -> Option<WaveEdgeGeom> {
    if !e.valid {
        return None;
    }
    let (a, b) = (*l.nodes.get(&e.from)?, *l.nodes.get(&e.to)?);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let mut g = WaveEdgeGeom { path: BezPath::new(), from: a, to: b, start_dir: b, end_dir: a, mid: a.midpoint(b) };
    g.path.move_to(a);
    let cubic = |g: &mut WaveEdgeGeom, c1: Point, c2: Point| {
        g.path.curve_to(c1, c2, b);
        g.start_dir = if c1 == a { c2 } else { c1 };
        g.end_dir = if c2 == b { c1 } else { c2 };
        g.mid = (a.to_vec2() * 0.125 + c1.to_vec2() * 0.375 + c2.to_vec2() * 0.375 + b.to_vec2() * 0.125).to_point();
    };
    match e.shape {
        WaveEdgeShape::Spline => cubic(&mut g, a + Vec2::new(0.7 * dx, 0.0), a + Vec2::new(0.3 * dx, dy)),
        WaveEdgeShape::SplineH0 => cubic(&mut g, a + Vec2::new(0.7 * dx, 0.0), b),
        WaveEdgeShape::SplineH1 => cubic(&mut g, a, a + Vec2::new(0.3 * dx, dy)),
        WaveEdgeShape::Hv | WaveEdgeShape::Vh => {
            let corner = if e.shape == WaveEdgeShape::Hv { Point::new(b.x, a.y) } else { Point::new(a.x, b.y) };
            g.path.line_to(corner);
            g.path.line_to(b);
            (g.start_dir, g.end_dir, g.mid) = (corner, corner, corner);
        }
        WaveEdgeShape::Hvh => {
            let mx = (a.x + b.x) / 2.0;
            g.path.line_to((mx, a.y));
            g.path.line_to((mx, b.y));
            g.path.line_to(b);
            g.start_dir = Point::new(mx, a.y);
            g.end_dir = Point::new(mx, b.y);
            g.mid = Point::new(mx, (a.y + b.y) / 2.0);
        }
        WaveEdgeShape::Straight | WaveEdgeShape::Bar => g.path.line_to(b),
    }
    if e.shape == WaveEdgeShape::Bar {
        let dir = b - a;
        let len = dir.hypot();
        if len > 1e-9 {
            let n = Vec2::new(-dir.y, dir.x) / len * (l.font_mm * 0.4);
            g.path.move_to(a + n);
            g.path.line_to(a - n);
            g.path.move_to(b + n);
            g.path.line_to(b - n);
        }
    }
    Some(g)
}

// --- transitions --------------------------------------------------------------------------------

/// A transition of a lane.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveTransition {
    pub lane: usize,
    /// Cycles.
    pub t: f64,
    /// The wave character the transition belongs to.
    pub cell: usize,
    /// A clock edge in the middle of the character.
    pub half: bool,
    /// Local mm: the transition centre at mid-lane.
    pub pos: Point,
    /// Stable name `<signal>@<t>`, e.g. `clk@2.5`.
    pub name: String,
}

/// Every transition of every lane, in lane order.
pub fn wave_transitions(_d: &WaveDiagram, l: &WaveLayout) -> Vec<WaveTransition> {
    let mut out = Vec::new();
    let mut used: HashMap<String, usize> = HashMap::new();
    for (li, g) in l.lanes.iter().enumerate() {
        let sig = &g.signal;
        if sig.wave.is_empty() {
            continue;
        }
        let mut base = sig.name.trim().to_owned();
        if base.is_empty() {
            base = format!("lane{}", li + 1);
        }
        base = base.replace('@', "_");
        let dup = used.get(&base).copied().unwrap_or(0);
        used.insert(base.clone(), dup + 1);
        if dup > 0 {
            base = format!("{base}#{}", dup + 1);
        }
        for iv in lane_intervals(sig, l.cycles).iter().filter(|iv| iv.has_in) {
            out.push(WaveTransition {
                lane: li,
                t: iv.t0,
                cell: iv.cell,
                half: iv.half,
                pos: Point::new(l.x_at(iv.t0) + l.slope_mm / 2.0, g.y_mid),
                name: format!("{base}@{}", num_label(iv.t0)),
            });
        }
    }
    out
}

/// Connection points on every transition (local mm, named as the transitions).
pub fn wave_connection_points(d: &WaveDiagram, l: &WaveLayout) -> Vec<ConnectionPoint> {
    wave_transitions(d, l)
        .into_iter()
        .map(|t| ConnectionPoint { pos: t.pos, name: t.name, ..ConnectionPoint::default() })
        .collect()
}

// --- SVG ----------------------------------------------------------------------------------------

fn svg_num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.to_owned() }
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn svg_color(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn svg_alpha(c: Color) -> Option<String> {
    (c.a < 255).then(|| svg_num(f64::from(c.a) / 255.0))
}

fn svg_path_data(path: &BezPath) -> String {
    let mut d = String::new();
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => d.push_str(&format!("M{} {}", svg_num(p.x), svg_num(p.y))),
            PathEl::LineTo(p) => d.push_str(&format!("L{} {}", svg_num(p.x), svg_num(p.y))),
            PathEl::CurveTo(a, b, p) => d.push_str(&format!(
                "C{} {} {} {} {} {}",
                svg_num(a.x),
                svg_num(a.y),
                svg_num(b.x),
                svg_num(b.y),
                svg_num(p.x),
                svg_num(p.y)
            )),
            PathEl::QuadTo(a, p) => {
                d.push_str(&format!("Q{} {} {} {}", svg_num(a.x), svg_num(a.y), svg_num(p.x), svg_num(p.y)));
            }
            PathEl::ClosePath => d.push('Z'),
        }
    }
    d
}

fn svg_path(pr: &WavePrim) -> Option<String> {
    let d = svg_path_data(&pr.path);
    if d.is_empty() {
        return None;
    }
    let mut attrs = format!(" fill=\"{}\"", pr.brush.map_or_else(|| "none".to_owned(), svg_color));
    if let Some(a) = pr.brush.and_then(svg_alpha) {
        attrs.push_str(&format!(" fill-opacity=\"{a}\""));
    }
    if let Some(pen) = pr.pen {
        attrs.push_str(&format!(
            " stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"",
            svg_color(pen),
            svg_num(pr.width)
        ));
        if let Some(a) = svg_alpha(pen) {
            attrs.push_str(&format!(" stroke-opacity=\"{a}\""));
        }
        if pr.dashed {
            let dash = svg_num(pr.width * 3.0);
            attrs.push_str(&format!(" stroke-dasharray=\"{dash} {dash}\""));
        }
    }
    Some(format!("<path d=\"{d}\"{attrs}/>\n"))
}

fn svg_text(pr: &WavePrim, family: &str) -> String {
    let anchor = match pr.h_align {
        a if a < 0 => "start",
        a if a > 0 => "end",
        _ => "middle",
    };
    let (x, y) = (svg_num(pr.anchor.x), svg_num(pr.anchor.y));
    let tf =
        if pr.angle != 0.0 { format!(" transform=\"rotate({} {x} {y})\"", svg_num(pr.angle)) } else { String::new() };
    let mut fill = svg_color(pr.color);
    if let Some(a) = svg_alpha(pr.color) {
        fill.push_str(&format!("\" fill-opacity=\"{a}"));
    }
    let weight = if pr.bold { " font-weight=\"bold\"" } else { "" };
    format!(
        "<text x=\"{x}\" y=\"{y}\" font-family=\"{family}\" font-size=\"{}\"{weight} text-anchor=\"{anchor}\" dominant-baseline=\"central\" fill=\"{fill}\"{tf}>{}</text>\n",
        svg_num(pr.size),
        escape_xml(&pr.text)
    )
}

/// A standalone SVG document of a display list (size in mm, viewBox in mm).
pub fn wave_scene_to_svg(scene: &WaveScene, size_mm: Size, font_family: &str) -> String {
    let (w, h) = (svg_num(size_mm.width), svg_num(size_mm.height));
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n"
    ));
    let family =
        escape_xml(if font_family.is_empty() { "Segoe UI, Helvetica, Arial, sans-serif" } else { font_family });
    for pr in scene {
        match pr.kind {
            WavePrimKind::Path => out.extend(svg_path(pr)),
            WavePrimKind::Text => out.push_str(&svg_text(pr, &family)),
        }
    }
    out.push_str("</svg>\n");
    out
}

/// The SVG of `d` drawn in a box of `size_mm` (with the style's background, if any).
pub fn wave_to_svg(d: &WaveDiagram, size_mm: Size, style: &WaveStyle) -> String {
    let rect = Rect::from_origin_size(Point::ZERO, size_mm);
    let mut scene = WaveScene::new();
    if let Some(bg) = style.background {
        scene.push(fill_prim(rect_path(rect), bg, WaveRole::Other));
    }
    scene.extend(build_wave_scene(d, &crate::layout::layout_wave(d, rect, style), style));
    wave_scene_to_svg(&scene, size_mm, &style.font_family)
}

/// The bounding box of a path (zero for an empty one).
pub(crate) fn path_bounds(p: &BezPath) -> Rect {
    if p.is_empty() { Rect::ZERO } else { p.bounding_box() }
}

pub(crate) fn rect_outline(r: Rect) -> BezPath {
    rect_path(r)
}
