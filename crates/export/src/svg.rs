//! The SVG writer: a page scene as a standalone SVG in millimetres.

use crate::content::Prepared;
use crate::text::{Anchor, Laid, Span, lay_out};
use craft::png::{Layout, write_8bit};
use craft::svg::write::{SvgWriter, Tag, num, path_data_fixed};
use diagcraft_model::Color;
use diagcraft_model::kurbo::{BezPath, Rect};
use diagcraft_scene::gradient::{Gradient, GradientKind};
use diagcraft_scene::picture::ImageBlock;
use diagcraft_scene::{Cap, Join, Prim, Stroke, TextBlock};

/// Decimals of coordinates (mm): a micrometre.
const DECIMALS: usize = 3;

/// How the SVG is written.
pub(crate) struct Style<'a> {
    /// The page fill; `None` = transparent.
    pub background: Option<Color>,
    /// The thinnest stroke drawn, mm.
    pub min_stroke: f64,
    /// The document title (the page name).
    pub title: Option<&'a str>,
}

/// A number with at most four decimals and no trailing zeros.
fn short(v: f64) -> String {
    let s = num(v, 4).to_string();
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".to_owned() } else { s.to_owned() }
}

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn alpha(c: Color) -> Option<String> {
    (c.a < 255).then(|| num(f64::from(c.a) / 255.0, 3).to_string())
}

/// `fill` / `stroke` with the colour's opacity.
fn paint<'w>(tag: Tag<'w>, what: &'w str, opacity: &'w str, c: Color) -> Tag<'w> {
    tag.attr(what, hex(c)).attr_opt(opacity, alpha(c))
}

/// The CSS font list of a family: the family, then the faces the standard metrics describe.
pub(crate) fn font_family(family: &str, serif: bool, mono: bool) -> String {
    let fallback = if mono {
        "'Courier New', Courier, monospace"
    } else if serif {
        "'Times New Roman', Times, serif"
    } else {
        "Arial, Helvetica, sans-serif"
    };
    let clean: String = family.chars().filter(|c| !matches!(c, '\'' | '"' | ',' | ';')).collect();
    let clean = clean.trim();
    if clean.is_empty() { fallback.to_owned() } else { format!("'{clean}', {fallback}") }
}

/// Writes the SVG of a prepared page.
pub(crate) fn write(prepared: &Prepared, style: &Style<'_>) -> String {
    let area = prepared.area;
    let mut w = SvgWriter::new();
    w.root()
        .attr("version", "1.1")
        .attr("width", format!("{}mm", num(area.width(), DECIMALS)))
        .attr("height", format!("{}mm", num(area.height(), DECIMALS)))
        .attr(
            "viewBox",
            format!(
                "{} {} {} {}",
                num(area.x0, DECIMALS),
                num(area.y0, DECIMALS),
                num(area.width(), DECIMALS),
                num(area.height(), DECIMALS)
            ),
        )
        .open();
    if let Some(title) = style.title.filter(|t| !t.is_empty()) {
        w.line(1);
        w.tag("title").text(title);
    }
    if let Some(bg) = style.background {
        w.line(1);
        let tag = w
            .tag("rect")
            .attr("x", num(area.x0, DECIMALS))
            .attr("y", num(area.y0, DECIMALS))
            .attr("width", num(area.width(), DECIMALS))
            .attr("height", num(area.height(), DECIMALS));
        paint(tag, "fill", "fill-opacity", bg).empty();
    }
    let mut gradients = 0;
    for item in &prepared.scene.items {
        let link = prepared.links.get(&item.shape);
        if let Some(address) = link {
            w.line(1);
            w.tag("a").attr("href", address).open();
        }
        w.line(1);
        w.tag("g").attr("id", format!("shape-{}", item.shape)).open();
        for prim in &item.prims {
            match prim {
                Prim::Fill { path, color } => fill(&mut w, path, *color),
                Prim::GradientFill { path, gradient } => {
                    gradients += 1;
                    gradient_fill(&mut w, path, gradient, &format!("gradient-{gradients}"));
                }
                Prim::Stroke { path, stroke } => stroke_path(&mut w, path, stroke, style.min_stroke),
                Prim::Text(block) => text(&mut w, block),
                Prim::Image(block) => image(&mut w, block),
            }
        }
        w.line(1);
        w.close();
        if link.is_some() {
            w.line(1);
            w.close();
        }
    }
    w.line(0);
    w.close();
    let mut out = w.finish();
    out.push('\n');
    out
}

fn fill(w: &mut SvgWriter, path: &BezPath, color: Color) {
    if path.elements().is_empty() {
        return;
    }
    w.line(2);
    let tag = w.tag("path").attr("d", path_data_fixed(path, DECIMALS)).attr("fill-rule", "evenodd");
    paint(tag, "fill", "fill-opacity", color).empty();
}

/// A gradient (user-space coordinates) followed by the path it paints.
fn gradient_fill(w: &mut SvgWriter, path: &BezPath, g: &Gradient, id: &str) {
    if path.elements().is_empty() {
        return;
    }
    let d = |v: f64| num(v, DECIMALS);
    w.line(2);
    let tag = match g.kind {
        GradientKind::Linear { start, end } => w
            .tag("linearGradient")
            .attr("x1", d(start.x))
            .attr("y1", d(start.y))
            .attr("x2", d(end.x))
            .attr("y2", d(end.y)),
        GradientKind::Radial { center, radius } => {
            w.tag("radialGradient").attr("cx", d(center.x)).attr("cy", d(center.y)).attr("r", d(radius))
        }
    };
    tag.attr("id", id).attr("gradientUnits", "userSpaceOnUse").open();
    for (offset, c) in [("0", g.from), ("1", g.to)] {
        w.line(3);
        let stop = w.tag("stop").attr("offset", offset);
        paint(stop, "stop-color", "stop-opacity", c).empty();
    }
    w.line(2);
    w.close();
    w.line(2);
    w.tag("path")
        .attr("d", path_data_fixed(path, DECIMALS))
        .attr("fill-rule", "evenodd")
        .attr("fill", format!("url(#{id})"))
        .empty();
}

fn stroke_path(w: &mut SvgWriter, path: &BezPath, stroke: &Stroke, min: f64) {
    if path.elements().is_empty() {
        return;
    }
    let width = stroke.width.max(min);
    w.line(2);
    let mut tag = w.tag("path").attr("d", path_data_fixed(path, DECIMALS)).attr("fill", "none");
    tag = paint(tag, "stroke", "stroke-opacity", stroke.color).attr("stroke-width", num(width, DECIMALS));
    tag = match stroke.join {
        Join::Miter => tag.attr("stroke-linejoin", "miter").attr("stroke-miterlimit", "4"),
        Join::Round => tag.attr("stroke-linejoin", "round"),
    };
    tag = tag.attr("stroke-linecap", if stroke.cap == Cap::Round { "round" } else { "butt" });
    if !stroke.dash.is_empty() {
        let dashes: Vec<String> = stroke.dash.iter().map(|d| num(d * width, DECIMALS).to_string()).collect();
        tag = tag.attr("stroke-dasharray", dashes.join(" "));
    }
    tag.empty();
}

/// A picture as an `<image>` over the unit square mapped onto its box, its data inline: PNG, JPEG
/// and GIF pictures as they are, others as PNG.
fn image(w: &mut SvgWriter, block: &ImageBlock) {
    let p = &block.picture;
    let (mime, bytes) = match p.format.as_str() {
        "png" | "jpeg" | "gif" => (format!("image/{}", p.format), p.bytes.clone()),
        _ => {
            let mut png = Vec::new();
            if write_8bit(&mut png, p.width, p.height, Layout::Rgba, &p.rgba).is_err() {
                return;
            }
            ("image/png".to_owned(), png)
        }
    };
    let data = {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    };
    let c = block.transform.as_coeffs().map(|v| num(v, 6));
    w.line(2);
    w.tag("image")
        .attr("x", "0")
        .attr("y", "0")
        .attr("width", "1")
        .attr("height", "1")
        .attr("preserveAspectRatio", "none")
        .attr("transform", format!("matrix({} {} {} {} {} {})", c[0], c[1], c[2], c[3], c[4], c[5]))
        .attr("href", format!("data:{mime};base64,{data}"))
        .empty();
}

fn text(w: &mut SvgWriter, block: &TextBlock) {
    let Some(laid) = lay_out(block) else {
        return;
    };
    w.line(2);
    let mut transform = format!("translate({} {})", num(laid.origin.x, DECIMALS), num(laid.origin.y, DECIMALS));
    if laid.angle != 0.0 {
        transform.push_str(&format!(" rotate({})", short(laid.angle)));
    }
    w.tag("g").attr("transform", transform).open();
    if let (Some(rect), Some(color)) = (laid.knockout, block.knockout) {
        knockout(w, rect, color);
    }
    text_element(w, block, &laid);
    w.line(2);
    w.close();
}

fn knockout(w: &mut SvgWriter, r: Rect, color: Color) {
    w.line(3);
    let tag = w
        .tag("rect")
        .attr("x", num(r.x0, DECIMALS))
        .attr("y", num(r.y0, DECIMALS))
        .attr("width", num(r.width(), DECIMALS))
        .attr("height", num(r.height(), DECIMALS));
    paint(tag, "fill", "fill-opacity", color).empty();
}

fn text_element(w: &mut SvgWriter, block: &TextBlock, laid: &Laid) {
    let f = &block.format;
    let (serif, mono) = crate::text::family_kind(laid.face);
    w.line(3);
    let mut tag = w
        .tag("text")
        .attr("xml:space", "preserve")
        .attr("font-family", font_family(&f.family, serif, mono))
        .attr("font-size", num(laid.size, DECIMALS));
    if f.bold {
        tag = tag.attr("font-weight", "bold");
    }
    if f.italic {
        tag = tag.attr("font-style", "italic");
    }
    if f.underline {
        tag = tag.attr("text-decoration", "underline");
    }
    tag = paint(tag, "fill", "fill-opacity", block.color);
    tag = match laid.anchor {
        Anchor::Start => tag,
        Anchor::Middle => tag.attr("text-anchor", "middle"),
        Anchor::End => tag.attr("text-anchor", "end"),
    };
    tag.open();
    for line in laid.lines.iter().filter(|l| !l.text.trim().is_empty()) {
        let tag = w.tag("tspan").attr("x", num(line.x, DECIMALS)).attr("y", num(line.baseline, DECIMALS));
        if line.spans.is_empty() {
            tag.text(&line.text);
            continue;
        }
        tag.open();
        for span in &line.spans {
            span_element(w, f, laid, span);
        }
        w.close();
    }
    w.close();
}

/// A part of a line in its own format: only what differs from the block's format is written.
fn span_element(w: &mut SvgWriter, f: &diagcraft_model::text::Format, laid: &Laid, span: &Span) {
    let mut tag = w.tag("tspan");
    if span.bold != f.bold {
        tag = tag.attr("font-weight", if span.bold { "bold" } else { "normal" });
    }
    if span.italic != f.italic {
        tag = tag.attr("font-style", if span.italic { "italic" } else { "normal" });
    }
    if span.underline != f.underline {
        tag = tag.attr("text-decoration", if span.underline { "underline" } else { "none" });
    }
    if (span.size - laid.size).abs() > 1e-9 {
        tag = tag.attr("font-size", num(span.size, DECIMALS));
    }
    if let Some(c) = span.color {
        tag = paint(tag, "fill", "fill-opacity", c);
    }
    tag.text(&span.text);
}
