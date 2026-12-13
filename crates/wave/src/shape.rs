//! Waveform shapes (`ShapeKind::Waveform`): the WaveJSON payload lives in the User cell
//! `User.ldWaveJSON` (so it persists in files, is scriptable as a cell and travels to VSDX as a
//! User row). The renderer lays it out in the shape box; the transitions are the shape's named
//! connection points. Ported from lDiagrams objects/WaveShape.

use crate::layout::{WaveLayout, WaveStyle, layout_wave, natural_wave_size};
use crate::model::{WaveDiagram, default_wave_diagram, parse_wave_json, to_wave_json};
use crate::render::{
    WavePrim, WavePrimKind, WaveRole, WaveScene, build_wave_scene, path_bounds, rect_outline, wave_connection_points,
};
use diagcraft_model::kurbo::{Affine, BezPath, PathEl, Point, Rect, Size, Vec2};
use diagcraft_model::text::PT_TO_MM;
use diagcraft_model::{Color, Document, GeomRowType, GeometryRow, GeometrySection, Shape, ShapeKind, names};

/// The cell holding the WaveJSON source.
pub const WAVE_JSON_CELL: &str = "User.ldWaveJSON";

pub fn is_waveform(s: &Shape) -> bool {
    s.kind == ShapeKind::Waveform
}

/// The WaveJSON source of `s` (empty when absent).
pub fn wave_json_of(s: &Shape) -> String {
    s.text_value(WAVE_JSON_CELL)
}

/// The parsed payload; an unparsable payload yields an empty diagram.
pub fn wave_diagram_of(s: &Shape) -> WaveDiagram {
    parse_wave_json(&wave_json_of(s)).unwrap_or_default()
}

/// The style the shape's cells give: line and text colours, background (when filled), line
/// weight, text size.
pub fn wave_style_of(s: &Shape) -> WaveStyle {
    WaveStyle {
        line: s.line_color(),
        text: s.text_color(),
        background: (s.number(names::FILL_PATTERN) != 0.0).then(|| s.fill_color()),
        line_width: s.line_weight().clamp(0.05, 2.0),
        font_mm: (s.char_size() * PT_TO_MM).max(0.5),
        font_family: diagcraft_model::text::format(s).family,
        ..WaveStyle::default()
    }
}

/// The box in shape-local mm: (0, 0, Width, Height).
pub fn wave_local_box(s: &Shape) -> Rect {
    Rect::from_origin_size(Point::ZERO, s.size())
}

/// Shape-local (unscaled mm, y down) to page: flips about the box centre, rotation, pin.
pub fn wave_local_to_page(s: &Shape) -> Affine {
    let sz = s.size();
    let mut t = Affine::translate(s.pin().to_vec2());
    let a = s.angle();
    if a != 0.0 {
        t *= Affine::rotate(a.to_radians());
    }
    t * Affine::scale_non_uniform(if s.flip_x() { -1.0 } else { 1.0 }, if s.flip_y() { -1.0 } else { 1.0 })
        * Affine::translate(Vec2::new(-sz.width / 2.0, -sz.height / 2.0))
}

/// Page to shape-local mm (for hit testing a page point); identity for a degenerate shape.
pub fn wave_page_to_local(s: &Shape) -> Affine {
    let t = wave_local_to_page(s);
    if t.determinant().abs() > 1e-300 { t.inverse() } else { Affine::IDENTITY }
}

/// The layout of the shape's payload in its box.
pub fn wave_layout_of(s: &Shape) -> WaveLayout {
    layout_wave(&wave_diagram_of(s), wave_local_box(s), &wave_style_of(s))
}

/// Everything the shape draws, in shape-local mm: the background (when filled), the diagram, and
/// a dashed frame when there is nothing to show (so the shape stays visible and selectable).
pub fn wave_shape_scene(s: &Shape) -> WaveScene {
    let d = wave_diagram_of(s);
    let style = wave_style_of(s);
    let rect = wave_local_box(s);
    let mut scene = WaveScene::new();
    if let Some(bg) = style.background {
        scene.push(WavePrim {
            path: rect_outline(rect),
            brush: Some(bg),
            role: WaveRole::Other,
            ..WavePrim::default()
        });
    }
    scene.extend(build_wave_scene(&d, &layout_wave(&d, rect, &style), &style));
    if d.signal.is_empty() {
        scene.push(WavePrim {
            path: rect_outline(rect),
            pen: Some(s.line_color()),
            width: 0.0,
            dashed: true,
            role: WaveRole::Other,
            ..WavePrim::default()
        });
    }
    scene
}

/// A new waveform shape centred on `pin`, sized to the diagram's natural size, connection points
/// synced.
pub fn make_waveform_shape(pin: Point, d: &WaveDiagram) -> Shape {
    let mut s = Shape::create(ShapeKind::Waveform, pin, Size::new(80.0, 30.0));
    s.set_value(WAVE_JSON_CELL, to_wave_json(d));
    let size = natural_wave_size(d, &wave_style_of(&s));
    s.set_size(size);
    sync_waveform_shape(&mut s);
    s
}

/// [`make_waveform_shape`] with the default diagram (clock, data bus, enable).
pub fn make_default_waveform_shape(pin: Point) -> Shape {
    make_waveform_shape(pin, &default_wave_diagram())
}

/// Recomputes the transition connection points for the current payload and size (reference size
/// = current size). Returns whether anything changed. Call it after the payload or the size
/// changed (lDiagrams syncs every waveform on every document change).
pub fn sync_waveform_shape(s: &mut Shape) -> bool {
    if !is_waveform(s) {
        return false;
    }
    let cps = wave_connection_points(&wave_diagram_of(s), &wave_layout_of(s));
    let changed = cps != s.connections || s.ref_size != s.size();
    if changed {
        s.connections = cps;
        s.ref_size = s.size();
    }
    changed
}

/// Syncs every waveform shape of every page of `doc` (the readers keep the stored connection
/// points as they are: call it after opening a drawing). Pages hold their shapes flat, group
/// members included. Returns how many shapes changed.
pub fn sync_document_waveforms(doc: &mut Document) -> usize {
    doc.pages.iter_mut().flat_map(|p| p.shapes.iter_mut()).map(sync_waveform_shape).filter(|&c| c).count()
}

/// Sets the payload (canonical text of `d`) and syncs; returns whether the text changed.
pub fn set_wave_diagram(s: &mut Shape, d: &WaveDiagram) -> bool {
    set_wave_json(s, &to_wave_json(d))
}

/// Sets the payload text as is and syncs; returns whether the text changed.
pub fn set_wave_json(s: &mut Shape, json: &str) -> bool {
    let changed = wave_json_of(s) != json || !s.has_cell(WAVE_JSON_CELL);
    if changed {
        s.set_value(WAVE_JSON_CELL, json);
    }
    sync_waveform_shape(s);
    changed
}

// --- export shapes ------------------------------------------------------------------------------

/// A native-shape rendition of one part of a waveform (VSDX group children), in waveform-local mm
/// (0..W, 0..H, y down): `Path` shapes carry geometry with line / fill styling, `Text` shapes the
/// labels.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveExportShape {
    pub shape: Shape,
    /// -1 left, 0 centre, 1 right.
    pub h_align: i32,
    pub bold: bool,
}

/// `c` composed over white (VSDX colours have no alpha). The renderer's alphas are hundredths
/// (0.12, 0.45, ...): the alpha is snapped back to the hundredth its byte came from and the mix
/// is done in 16-bit channels like Qt's `QColor::fromRgbF(...).name()`, so the colours match
/// lDiagrams exactly.
pub fn opaque_on_white(c: Color) -> Color {
    if c.a == 255 {
        return c;
    }
    let a = (f64::from(c.a) / 255.0 * 100.0).round() / 100.0;
    let mix = |v: u8| {
        let v16 = ((f64::from(v) / 255.0 * a + (1.0 - a)) * 65535.0).round().clamp(0.0, 65535.0) as u32;
        // qt_div_257: 16-bit channel to 8-bit
        ((v16 - (v16 >> 8) + 0x80) >> 8).min(255) as u8
    };
    Color::rgb(mix(c.r), mix(c.g), mix(c.b))
}

fn flush_section(sec: &mut GeometrySection, fill: bool, line: bool, out: &mut Vec<GeometrySection>) {
    let mut done = std::mem::take(sec);
    if done.rows.len() >= 2 {
        let closed = done.is_closed();
        done.no_fill = !fill || !closed;
        done.no_line = !line;
        out.push(done);
    }
}

/// Path subpaths as geometry sections, relative to `origin`; a close adds the line back to the
/// subpath start (as Qt's `closeSubpath`).
fn append_sections(path: &BezPath, origin: Point, fill: bool, line: bool) -> Vec<GeometrySection> {
    let mut out = Vec::new();
    let mut sec = GeometrySection::default();
    let (mut start, mut cur) = (Point::ZERO, Point::ZERO);
    let local = |p: Point| p - origin.to_vec2();
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                flush_section(&mut sec, fill, line, &mut out);
                let q = local(p);
                sec.rows.push(GeometryRow::new(GeomRowType::MoveTo, q.x, q.y));
                (start, cur) = (p, p);
            }
            PathEl::LineTo(p) => {
                let q = local(p);
                sec.rows.push(GeometryRow::new(GeomRowType::LineTo, q.x, q.y));
                cur = p;
            }
            PathEl::QuadTo(c, p) => {
                // as a cubic
                let (c1, c2) = (cur.lerp(c, 2.0 / 3.0), p.lerp(c, 2.0 / 3.0));
                let (a, b, q) = (local(c1), local(c2), local(p));
                sec.rows.push(GeometryRow::with_abcd(GeomRowType::CubicTo, q.x, q.y, a.x, a.y, b.x, b.y));
                cur = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                let (a, b, q) = (local(c1), local(c2), local(p));
                sec.rows.push(GeometryRow::with_abcd(GeomRowType::CubicTo, q.x, q.y, a.x, a.y, b.x, b.y));
                cur = p;
            }
            PathEl::ClosePath => {
                if cur.distance(start) > 1e-12 {
                    let q = local(start);
                    sec.rows.push(GeometryRow::new(GeomRowType::LineTo, q.x, q.y));
                }
                cur = start;
            }
        }
    }
    flush_section(&mut sec, fill, line, &mut out);
    out
}

/// Consecutive path primitives with the same styling, merged into one shape.
#[derive(Default)]
struct Pending {
    path: BezPath,
    pen: Option<Color>,
    brush: Option<Color>,
    width: f64,
    dashed: bool,
    active: bool,
}

impl Pending {
    fn same_style(&self, pr: &WavePrim) -> bool {
        self.pen == pr.pen
            && self.brush == pr.brush
            && (self.width - pr.width).abs() <= 1e-9
            && self.dashed == pr.dashed
    }

    fn flush(&mut self, out: &mut Vec<WaveExportShape>) {
        let p = std::mem::take(self);
        if !p.active || p.path.is_empty() {
            return;
        }
        let grow = p.width.max(0.05);
        let bb = path_bounds(&p.path).inflate(grow, grow);
        let secs = append_sections(&p.path, bb.origin(), p.brush.is_some(), p.pen.is_some());
        if secs.is_empty() {
            return;
        }
        let mut sh = Shape::new(ShapeKind::Path);
        sh.set_pin(bb.center());
        sh.set_size(bb.size());
        sh.set_value(names::ANGLE, 0.0);
        sh.geometry = secs;
        sh.ref_size = bb.size();
        sh.set_value(names::LINE_COLOR, p.pen.map_or(Color::BLACK, opaque_on_white).to_string());
        sh.set_value(names::LINE_WEIGHT, p.width);
        sh.set_value(
            names::LINE_PATTERN,
            if p.pen.is_none() {
                0
            } else if p.dashed {
                2
            } else {
                1
            },
        );
        sh.set_value(names::FILL_FOREGND, p.brush.map_or(Color::WHITE, opaque_on_white).to_string());
        sh.set_value(names::FILL_PATTERN, i32::from(p.brush.is_some()));
        out.push(WaveExportShape { shape: sh, h_align: 0, bold: false });
    }
}

fn text_shape(pr: &WavePrim) -> WaveExportShape {
    let mut sh = Shape::new(ShapeKind::Text);
    let w = pr.text_box.width() * 1.25 + pr.size * 0.4;
    let h = pr.size * 1.6;
    // the box in the text's own frame (anchor at the origin), widened on the free side(s)
    let x0 = match pr.h_align {
        a if a < 0 => 0.0,
        a if a > 0 => -w,
        _ => -w / 2.0,
    };
    let centre = pr.anchor + (Affine::rotate(pr.angle.to_radians()) * Point::new(x0 + w / 2.0, 0.0)).to_vec2();
    sh.set_pin(centre);
    sh.set_size(Size::new(w, h));
    sh.set_value(names::ANGLE, pr.angle);
    sh.set_value(names::FILL_PATTERN, 0);
    sh.set_value(names::LINE_PATTERN, 0);
    sh.set_value(names::LINE_WEIGHT, 0.1);
    sh.set_value(names::CHAR_SIZE, pr.size / PT_TO_MM);
    sh.set_value(names::CHAR_COLOR, opaque_on_white(pr.color).to_string());
    sh.text = pr.text.clone();
    WaveExportShape { shape: sh, h_align: pr.h_align, bold: pr.bold }
}

/// The waveform as native shapes, for export (VSDX group children): one Path shape per run of
/// equally styled paths, one Text shape per label, in drawing order; the background first.
/// Alpha is composed over white. Text shapes carry no alignment / bold cells: see `h_align` and
/// `bold` (the VSDX writer writes them as Paragraph / Character rows, as lDiagrams does).
pub fn waveform_export_shapes(s: &Shape) -> Vec<WaveExportShape> {
    let d = wave_diagram_of(s);
    let style = wave_style_of(s);
    let rect = wave_local_box(s);
    let scene = build_wave_scene(&d, &layout_wave(&d, rect, &style), &style);
    let mut out = Vec::new();
    let mut pend = Pending::default();
    if let Some(bg) = style.background {
        pend = Pending { path: rect_outline(rect), brush: Some(bg), active: true, ..Pending::default() };
        pend.flush(&mut out);
    }
    for pr in &scene {
        if pr.kind == WavePrimKind::Path {
            if pend.active && !pend.same_style(pr) {
                pend.flush(&mut out);
            }
            if !pend.active {
                pend = Pending {
                    pen: pr.pen,
                    brush: pr.brush,
                    width: pr.width,
                    dashed: pr.dashed,
                    active: true,
                    ..Pending::default()
                };
            }
            pend.path.extend(pr.path.elements().iter().copied());
            continue;
        }
        pend.flush(&mut out);
        if !pr.text.is_empty() {
            out.push(text_shape(pr));
        }
    }
    pend.flush(&mut out);
    out
}

/// The Paragraph alignment cell value (`HorzAlign`: 0 left, 1 centre, 2 right) of an export text.
pub fn export_horz_align(h_align: i32) -> i32 {
    match h_align {
        a if a < 0 => 0,
        a if a > 0 => 2,
        _ => 1,
    }
}
