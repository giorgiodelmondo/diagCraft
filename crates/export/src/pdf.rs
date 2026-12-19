//! The PDF writer: vector pages through craft's PDF object layer, text in the standard fonts.
//!
//! Each diagram page becomes a PDF page of its size. Fills, strokes (widths, dashes, joins, caps)
//! and arrow heads are PDF paths in millimetres (one `cm` maps the page). Text is real text in the
//! standard-14 fonts (Helvetica, Times or Courier by family, with their bold / italic faces) in
//! WinAnsiEncoding, so it is selectable and searchable; a line with characters that encoding lacks
//! (Greek, CJK, ...) is drawn as glyph outlines from the system fonts instead.

use crate::Error;
use crate::content::Prepared;
use crate::fonts::{LineStyle, outline};
use crate::svg::font_family;
use crate::text::{Laid, Span, encodable, family_kind, lay_out};
use craft::pdf::cos::{Dict, Document, ObjRef, Object, PdfString, SaveOptions, Stream, write_full};
use craft::pdf::fonts::{Std14, win_ansi};
use diagcraft_model::Color;
use diagcraft_model::kurbo::{Affine, BezPath, PathEl, Point, Rect};
use diagcraft_scene::gradient::{Gradient, GradientKind};
use diagcraft_scene::picture::{ImageBlock, Picture};
use diagcraft_scene::{Cap, Join, Prim, Stroke, TextBlock};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

/// Points per millimetre.
pub(crate) const PT_PER_MM: f64 = 72.0 / 25.4;
/// Underline position below the baseline and thickness, in font sizes (Helvetica's metrics).
const UNDERLINE: (f64, f64) = (0.1, 0.05);

/// Document information.
pub(crate) struct Info<'a> {
    pub title: Option<&'a str>,
}

/// A page's content stream and the resources it uses.
#[derive(Default)]
struct Page {
    ops: String,
    fonts: BTreeSet<u8>,
    alphas: BTreeSet<u8>,
    /// The pictures drawn, by key (`/Im<key>`).
    images: BTreeMap<u64, Arc<Picture>>,
    /// The gradients painted, by index (`/Sh<index>`).
    shadings: Vec<Gradient>,
}

/// A number as PDF writes it: at most four decimals, no trailing zeros.
fn n(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.to_owned() }
}

fn face_index(face: Std14) -> u8 {
    face as u8
}

const FACES: [Std14; 12] = [
    Std14::Helvetica,
    Std14::HelveticaBold,
    Std14::HelveticaOblique,
    Std14::HelveticaBoldOblique,
    Std14::TimesRoman,
    Std14::TimesBold,
    Std14::TimesItalic,
    Std14::TimesBoldItalic,
    Std14::Courier,
    Std14::CourierBold,
    Std14::CourierOblique,
    Std14::CourierBoldOblique,
];

impl Page {
    fn op(&mut self, s: &str) {
        self.ops.push_str(s);
        self.ops.push('\n');
    }

    fn color(&mut self, c: Color, stroke: bool) {
        let k = |v: u8| n(f64::from(v) / 255.0);
        let op = if stroke { "RG" } else { "rg" };
        let _ = writeln!(self.ops, "{} {} {} {op}", k(c.r), k(c.g), k(c.b));
    }

    /// Starts a prim drawn in `c`: a saved state with its opacity when it has one.
    fn begin(&mut self, c: Color) {
        self.op("q");
        if c.a < 255 {
            self.alphas.insert(c.a);
            let _ = writeln!(self.ops, "/GA{} gs", c.a);
        }
    }

    fn path(&mut self, path: &BezPath) {
        let mut start = Point::ZERO;
        let mut last = Point::ZERO;
        for el in path.elements() {
            let _ = match *el {
                PathEl::MoveTo(p) => {
                    start = p;
                    last = p;
                    writeln!(self.ops, "{} {} m", n(p.x), n(p.y))
                }
                PathEl::LineTo(p) => {
                    last = p;
                    writeln!(self.ops, "{} {} l", n(p.x), n(p.y))
                }
                PathEl::QuadTo(q, p) => {
                    let a = last + (q - last) * (2.0 / 3.0);
                    let b = p + (q - p) * (2.0 / 3.0);
                    last = p;
                    writeln!(self.ops, "{} {} {} {} {} {} c", n(a.x), n(a.y), n(b.x), n(b.y), n(p.x), n(p.y))
                }
                PathEl::CurveTo(a, b, p) => {
                    last = p;
                    writeln!(self.ops, "{} {} {} {} {} {} c", n(a.x), n(a.y), n(b.x), n(b.y), n(p.x), n(p.y))
                }
                PathEl::ClosePath => {
                    last = start;
                    writeln!(self.ops, "h")
                }
            };
        }
    }

    /// A picture over the unit square `block.transform` maps onto the page. PDF images fill the
    /// unit square bottom row first, so the square is flipped first.
    fn image(&mut self, block: &ImageBlock) {
        let m = block.transform * Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, 1.0]);
        let [a, b, c, d, e, f] = m.as_coeffs();
        let key = block.picture.key;
        self.images.entry(key).or_insert_with(|| block.picture.clone());
        let _ = writeln!(self.ops, "q {} {} {} {} {} {} cm /Im{key} Do Q", n(a), n(b), n(c), n(d), n(e), n(f));
    }

    fn rect(&mut self, r: Rect) {
        let _ = writeln!(self.ops, "{} {} {} {} re", n(r.x0), n(r.y0), n(r.width()), n(r.height()));
    }

    fn fill(&mut self, path: &BezPath, c: Color) {
        if path.elements().is_empty() {
            return;
        }
        self.begin(c);
        self.color(c, false);
        self.path(path);
        self.op("f*\nQ");
    }

    /// A path painted with a gradient: clipped to the path, then shaded. The opacity is the
    /// gradient's middle one (PDF shadings carry no alpha ramp without a soft mask).
    fn gradient_fill(&mut self, path: &BezPath, g: &Gradient) {
        if path.elements().is_empty() {
            return;
        }
        self.begin(g.middle());
        self.path(path);
        self.op("W* n");
        let _ = writeln!(self.ops, "/Sh{} sh\nQ", self.shadings.len());
        self.shadings.push(*g);
    }

    fn stroke(&mut self, path: &BezPath, s: &Stroke, min: f64) {
        if path.elements().is_empty() {
            return;
        }
        let width = s.width.max(min);
        self.begin(s.color);
        self.color(s.color, true);
        let join = if s.join == Join::Round { 1 } else { 0 };
        let cap = if s.cap == Cap::Round { 1 } else { 0 };
        let dash: Vec<String> = s.dash.iter().map(|d| n(d * width)).collect();
        let _ = writeln!(self.ops, "{} w {join} j {cap} J 4 M [{}] 0 d", n(width), dash.join(" "));
        self.path(path);
        self.op("S\nQ");
    }

    fn text(&mut self, block: &TextBlock) {
        let Some(laid) = lay_out(block) else {
            return;
        };
        let (sin, cos) = laid.angle.to_radians().sin_cos();
        self.op("q");
        let _ = writeln!(
            self.ops,
            "{} {} {} {} {} {} cm",
            n(cos),
            n(sin),
            n(-sin),
            n(cos),
            n(laid.origin.x),
            n(laid.origin.y)
        );
        if let (Some(r), Some(c)) = (laid.knockout, block.knockout) {
            self.begin(c);
            self.color(c, false);
            self.rect(r);
            self.op("f\nQ");
        }
        self.begin(block.color);
        self.color(block.color, false);
        for line in laid.lines.iter().filter(|l| !l.text.trim().is_empty()) {
            let left = laid.anchor.left(line.x, line.width);
            if !line.spans.is_empty() {
                self.spans(block, &line.spans, left, line.baseline);
                continue;
            }
            if encodable(&line.text) {
                self.text_line(&laid, &line.text, left, line.baseline);
            } else {
                self.outlined_line(block, &laid, &line.text, left, line.baseline);
            }
            if block.format.underline {
                let (dy, h) = UNDERLINE;
                self.rect(Rect::new(
                    left,
                    line.baseline + dy * laid.size,
                    left + line.width,
                    line.baseline + (dy + h) * laid.size,
                ));
                self.op("f");
            }
        }
        self.op("Q\nQ");
    }

    /// A line in parts formatted apart, from `left`.
    fn spans(&mut self, block: &TextBlock, spans: &[Span], left: f64, baseline: f64) {
        let mut x = left;
        for span in spans {
            let color = span.color.unwrap_or(block.color);
            if span.color.is_some() {
                self.begin(color);
                self.color(color, false);
            }
            if encodable(&span.text) {
                self.text_run(span.face, span.size, &span.text, x, baseline);
            } else {
                let (serif, mono) = family_kind(span.face);
                let family = font_family(&block.format.family, serif, mono);
                let style = LineStyle { family: &family, size: span.size, bold: span.bold, italic: span.italic };
                if let Some(glyphs) = outline(&span.text, &style) {
                    self.path(&(Affine::translate((x, baseline)) * glyphs));
                    self.op("f");
                }
            }
            if span.underline {
                let (dy, h) = UNDERLINE;
                self.rect(Rect::new(x, baseline + dy * span.size, x + span.width, baseline + (dy + h) * span.size));
                self.op("f");
            }
            if span.color.is_some() {
                self.op("Q");
            }
            x += span.width;
        }
    }

    fn text_line(&mut self, laid: &Laid, text: &str, left: f64, baseline: f64) {
        self.text_run(laid.face, laid.size, text, left, baseline);
    }

    fn text_run(&mut self, face: Std14, size: f64, text: &str, left: f64, baseline: f64) {
        let index = face_index(face);
        self.fonts.insert(index);
        let mut s = String::with_capacity(text.len() + 2);
        s.push('(');
        for b in win_ansi(text) {
            match b {
                b'(' | b')' | b'\\' => {
                    s.push('\\');
                    s.push(char::from(b));
                }
                0x20..=0x7e => s.push(char::from(b)),
                _ => {
                    let _ = write!(s, "\\{b:03o}");
                }
            }
        }
        s.push(')');
        let size = n(size);
        let _ = writeln!(self.ops, "BT /F{index} 1 Tf {size} 0 0 -{size} {} {} Tm {s} Tj ET", n(left), n(baseline));
    }

    fn outlined_line(&mut self, block: &TextBlock, laid: &Laid, text: &str, left: f64, baseline: f64) {
        let (serif, mono) = family_kind(laid.face);
        let family = font_family(&block.format.family, serif, mono);
        let style =
            LineStyle { family: &family, size: laid.size, bold: block.format.bold, italic: block.format.italic };
        if let Some(glyphs) = outline(text, &style) {
            self.path(&(Affine::translate((left, baseline)) * glyphs));
            self.op("f");
        }
    }
}

/// The content stream of one prepared page.
fn page_content(prepared: &Prepared, background: Option<Color>, min_stroke: f64) -> Page {
    let area = prepared.area;
    let mut page = Page::default();
    let k = PT_PER_MM;
    let _ = writeln!(page.ops, "{} 0 0 {} {} {} cm", n(k), n(-k), n(-area.x0 * k), n(area.y1 * k));
    page.rect(area);
    page.op("W n");
    if let Some(bg) = background {
        page.begin(bg);
        page.color(bg, false);
        page.rect(area);
        page.op("f\nQ");
    }
    for item in &prepared.scene.items {
        for prim in &item.prims {
            match prim {
                Prim::Fill { path, color } => page.fill(path, *color),
                Prim::GradientFill { path, gradient } => page.gradient_fill(path, gradient),
                Prim::Stroke { path, stroke } => page.stroke(path, stroke, min_stroke),
                Prim::Text(block) => page.text(block),
                Prim::Image(block) => page.image(block),
            }
        }
    }
    page
}

fn name(s: &str) -> Object {
    Object::name(s)
}

fn key(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

fn font_object(face: Std14) -> Dict {
    let mut d = Dict::new();
    d.set(key("Type"), name("Font"));
    d.set(key("Subtype"), name("Type1"));
    d.set(key("BaseFont"), name(face.base_font()));
    d.set(key("Encoding"), name("WinAnsiEncoding"));
    d
}

/// The resources of a page: its fonts (shared objects) and opacity states.
/// An axial or radial shading between the gradient's two colours, extended past both ends.
fn shading(g: &Gradient) -> Dict {
    let rgb = |c: Color| Object::Array([c.r, c.g, c.b].map(|v| Object::Real(f64::from(v) / 255.0)).to_vec());
    let mut f = Dict::new();
    f.set(key("FunctionType"), Object::Int(2));
    f.set(key("Domain"), Object::Array(vec![Object::Int(0), Object::Int(1)]));
    f.set(key("C0"), rgb(g.from));
    f.set(key("C1"), rgb(g.to));
    f.set(key("N"), Object::Int(1));
    let (kind, coords) = match g.kind {
        GradientKind::Linear { start, end } => (2, vec![start.x, start.y, end.x, end.y]),
        GradientKind::Radial { center, radius } => (3, vec![center.x, center.y, 0.0, center.x, center.y, radius]),
    };
    let mut d = Dict::new();
    d.set(key("ShadingType"), Object::Int(kind));
    d.set(key("ColorSpace"), name("DeviceRGB"));
    d.set(key("Coords"), Object::Array(coords.into_iter().map(Object::Real).collect()));
    d.set(key("Function"), Object::Dict(f));
    d.set(key("Extend"), Object::Array(vec![Object::Bool(true), Object::Bool(true)]));
    d
}

/// A picture as an image XObject: RGB samples, with a soft mask when any pixel is not opaque.
fn image_object(doc: &mut Document, picture: &Picture) -> ObjRef {
    let pixels = picture.rgba.as_chunks::<4>().0;
    let rgb: Vec<u8> = pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let image_dict = |space: &str| {
        let mut d = Dict::new();
        d.set(key("Type"), name("XObject"));
        d.set(key("Subtype"), name("Image"));
        d.set(key("Width"), Object::Int(i64::from(picture.width)));
        d.set(key("Height"), Object::Int(i64::from(picture.height)));
        d.set(key("ColorSpace"), name(space));
        d.set(key("BitsPerComponent"), Object::Int(8));
        d
    };
    let mut dict = image_dict("DeviceRGB");
    if pixels.iter().any(|p| p[3] < 255) {
        let alpha: Vec<u8> = pixels.iter().map(|p| p[3]).collect();
        let mask = doc.add(Object::Stream(Stream::flate(image_dict("DeviceGray"), &alpha)));
        dict.set(key("SMask"), Object::Ref(mask));
    }
    doc.add(Object::Stream(Stream::flate(dict, &rgb)))
}

fn resources(page: &Page, fonts: &BTreeMap<u8, ObjRef>, images: &BTreeMap<u64, ObjRef>) -> Dict {
    let mut res = Dict::new();
    if !page.images.is_empty() {
        let mut x = Dict::new();
        for k in page.images.keys() {
            if let Some(r) = images.get(k) {
                x.set(key(&format!("Im{k}")), Object::Ref(*r));
            }
        }
        res.set(key("XObject"), Object::Dict(x));
    }
    if !page.fonts.is_empty() {
        let mut f = Dict::new();
        for index in &page.fonts {
            if let Some(r) = fonts.get(index) {
                f.set(key(&format!("F{index}")), Object::Ref(*r));
            }
        }
        res.set(key("Font"), Object::Dict(f));
    }
    if !page.shadings.is_empty() {
        let mut sh = Dict::new();
        for (i, g) in page.shadings.iter().enumerate() {
            sh.set(key(&format!("Sh{i}")), Object::Dict(shading(g)));
        }
        res.set(key("Shading"), Object::Dict(sh));
    }
    if !page.alphas.is_empty() {
        let mut gs = Dict::new();
        for a in &page.alphas {
            let mut d = Dict::new();
            d.set(key("Type"), name("ExtGState"));
            d.set(key("ca"), Object::Real(f64::from(*a) / 255.0));
            d.set(key("CA"), Object::Real(f64::from(*a) / 255.0));
            gs.set(key(&format!("GA{a}")), Object::Dict(d));
        }
        res.set(key("ExtGState"), Object::Dict(gs));
    }
    res
}

/// Writes the prepared pages as one PDF.
pub(crate) fn write(pages: &[Prepared], background: Option<Color>, info: &Info<'_>) -> Result<Vec<u8>, Error> {
    let mut doc = Document::new_empty();
    let pdf_err = |what: &str| Error::Pdf(what.to_owned());
    let root = doc.root().ok_or_else(|| pdf_err("no catalog"))?;
    let pages_ref =
        doc.get(root).as_dict().and_then(|d| d.reference(b"Pages")).ok_or_else(|| pdf_err("no page tree"))?;
    let contents: Vec<Page> = pages.iter().map(|p| page_content(p, background, 0.1)).collect();
    let used: BTreeSet<u8> = contents.iter().flat_map(|p| p.fonts.iter().copied()).collect();
    let mut fonts = BTreeMap::new();
    for face in FACES.into_iter().filter(|f| used.contains(&face_index(*f))) {
        fonts.insert(face_index(face), doc.add(Object::Dict(font_object(face))));
    }
    let mut images = BTreeMap::new();
    for (k, picture) in contents.iter().flat_map(|p| &p.images) {
        if !images.contains_key(k) {
            images.insert(*k, image_object(&mut doc, picture));
        }
    }
    let mut kids = Vec::new();
    for (prepared, content) in pages.iter().zip(&contents) {
        let stream = doc.add(Object::Stream(Stream::flate(Dict::new(), content.ops.as_bytes())));
        let a = prepared.area;
        let mut page = Dict::new();
        page.set(key("Type"), name("Page"));
        page.set(key("Parent"), Object::Ref(pages_ref));
        page.set(
            key("MediaBox"),
            Object::Array(vec![
                Object::Int(0),
                Object::Int(0),
                Object::Real(a.width() * PT_PER_MM),
                Object::Real(a.height() * PT_PER_MM),
            ]),
        );
        page.set(key("Resources"), Object::Dict(resources(content, &fonts, &images)));
        page.set(key("Contents"), Object::Ref(stream));
        kids.push(Object::Ref(doc.add(Object::Dict(page))));
    }
    let count = kids.len() as i64;
    doc.update_dict(pages_ref, |d| {
        d.set(key("Kids"), Object::Array(kids));
        d.set(key("Count"), Object::Int(count));
    })
    .map_err(|e| Error::Pdf(e.to_string()))?;
    let mut meta = Dict::new();
    meta.set(key("Producer"), Object::String(PdfString::text("DiagCraft")));
    meta.set(key("Creator"), Object::String(PdfString::text("DiagCraft")));
    if let Some(title) = info.title.filter(|t| !t.is_empty()) {
        meta.set(key("Title"), Object::String(PdfString::text(title)));
    }
    let meta = doc.add(Object::Dict(meta));
    doc.trailer_mut().set(key("Info"), Object::Ref(meta));
    write_full(&doc, &SaveOptions::default()).map_err(|e| Error::Pdf(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use diagcraft_scene::gradient::{Gradient, GradientKind};

    #[test]
    fn gradients_are_shaded_inside_their_path() {
        let mut page = Page::default();
        let path = diagcraft_model::kurbo::Shape::to_path(&Rect::new(0.0, 0.0, 10.0, 10.0), 0.1);
        let kind = GradientKind::Linear { start: Point::new(0.0, 0.0), end: Point::new(10.0, 0.0) };
        page.gradient_fill(&path, &Gradient { kind, from: Color::rgb(255, 0, 0), to: Color::rgb(0, 0, 255) });
        assert!(page.ops.contains("W* n") && page.ops.contains("/Sh0 sh"), "{}", page.ops);
        let res = resources(&page, &BTreeMap::new(), &BTreeMap::new());
        let Some(Object::Dict(shadings)) = res.get(b"Shading") else { panic!("no shading resources") };
        let Some(Object::Dict(sh)) = shadings.get(b"Sh0") else { panic!("no Sh0") };
        assert!(matches!(sh.get(b"ShadingType"), Some(Object::Int(2))));
    }

    #[test]
    fn character_runs_take_their_own_face_and_colour() {
        use diagcraft_model::runs::{BOLD, CharFormat, Run};
        let mut s = diagcraft_model::Shape::create(
            diagcraft_model::ShapeKind::Rectangle,
            Point::ZERO,
            diagcraft_model::kurbo::Size::new(80.0, 20.0),
        );
        s.set_value(diagcraft_model::names::CHAR_SIZE, 12.0);
        let format = diagcraft_model::text::format(&s);
        let run = |start, end, style, color| Run { start, end, format: CharFormat { style, color, size_pt: None } };
        let block = TextBlock {
            center: Point::new(50.0, 50.0),
            angle_deg: 0.0,
            size: diagcraft_model::kurbo::Size::new(80.0, 20.0),
            text: "plain bold red".into(),
            format,
            color: Color::BLACK,
            knockout: None,
            runs: vec![run(6, 10, BOLD, None), run(11, 14, 0, Some(Color::rgb(255, 0, 0)))],
        };
        let mut page = Page::default();
        page.text(&block);
        assert!(page.ops.contains("(plain ) Tj") && page.ops.contains("(bold) Tj"), "{}", page.ops);
        assert_eq!(page.fonts.len(), 2, "regular and bold faces");
        assert!(page.ops.contains("1 0 0 rg"), "{}", page.ops);
    }
}
