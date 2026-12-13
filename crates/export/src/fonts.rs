//! Fonts for drawing text: the system's fonts (once per process) plus a bundled sans-serif
//! fallback, in the font database usvg lays text out with; glyph outlines of a line of text.

use craft::svg::tree::{self, usvg};
use craft::svg::write::{SvgWriter, num};
use diagcraft_model::kurbo::{BezPath, Point};
use std::sync::{Arc, OnceLock};
use usvg::fontdb;

/// The database and the family used when a text names none that is installed.
struct Fonts {
    db: Arc<fontdb::Database>,
    default_family: String,
}

static FONTS: OnceLock<Fonts> = OnceLock::new();

fn fonts() -> &'static Fonts {
    FONTS.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let before = db.len();
        db.load_font_data(epaint_default_fonts::UBUNTU_LIGHT.to_vec());
        let bundled = db.faces().nth(before).and_then(|f| f.families.first()).map(|(name, _)| name.clone());
        let has = |db: &fontdb::Database, family: &str| {
            db.query(&fontdb::Query { families: &[fontdb::Family::Name(family)], ..fontdb::Query::default() }).is_some()
        };
        let default_family =
            if has(&db, "Arial") { "Arial".to_owned() } else { bundled.unwrap_or_else(|| "Arial".to_owned()) };
        if !has(&db, "Arial") {
            db.set_sans_serif_family(default_family.clone());
        }
        Fonts { db: Arc::new(db), default_family }
    })
}

/// The font database exports draw text with: the system fonts and a bundled sans-serif face.
/// Loaded on first use (some tens of milliseconds) and shared.
pub fn font_database() -> Arc<fontdb::Database> {
    fonts().db.clone()
}

/// The families of the installed fonts (and the bundled one), sorted, each once.
pub fn font_families() -> Vec<String> {
    let mut families: Vec<String> =
        fonts().db.faces().filter_map(|f| f.families.first().map(|(name, _)| name.clone())).collect();
    families.sort_by_key(|f| f.to_lowercase());
    families.dedup();
    families
}

/// usvg options with the export font database.
pub(crate) fn svg_options() -> usvg::Options<'static> {
    let f = fonts();
    usvg::Options { fontdb: f.db.clone(), font_family: f.default_family.clone(), ..usvg::Options::default() }
}

/// The style of a line to outline.
pub(crate) struct LineStyle<'a> {
    /// The CSS font list.
    pub family: &'a str,
    /// Font size, mm.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

/// The glyph outlines of `text`, starting at (0, 0) on the baseline, y down, in mm; `None` when
/// no font draws it.
pub(crate) fn outline(text: &str, style: &LineStyle<'_>) -> Option<BezPath> {
    let mut w = SvgWriter::new();
    w.root().attr("width", "100").attr("height", "100").attr("viewBox", "0 0 100 100").open();
    let mut tag = w
        .tag("text")
        .attr("x", "0")
        .attr("y", "0")
        .attr("xml:space", "preserve")
        .attr("font-family", style.family)
        .attr("font-size", num(style.size, 4));
    if style.bold {
        tag = tag.attr("font-weight", "bold");
    }
    if style.italic {
        tag = tag.attr("font-style", "italic");
    }
    tag.text(text);
    let svg = w.finish();
    let parsed = tree::parse(svg.as_bytes(), &tree::Limits::default(), &svg_options()).ok()?;
    let mut out = BezPath::new();
    collect(parsed.root(), &mut out);
    (!out.elements().is_empty()).then_some(out)
}

fn collect(group: &usvg::Group, out: &mut BezPath) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => collect(g, out),
            usvg::Node::Text(t) => collect(t.flattened(), out),
            usvg::Node::Path(p) => {
                if let Some(data) = p.data().clone().transform(p.abs_transform()) {
                    append(&data, out);
                }
            }
            usvg::Node::Image(_) => {}
        }
    }
}

fn append(path: &usvg::tiny_skia_path::Path, out: &mut BezPath) {
    use usvg::tiny_skia_path::PathSegment;
    let pt = |p: usvg::tiny_skia_path::Point| Point::new(f64::from(p.x), f64::from(p.y));
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => out.move_to(pt(p)),
            PathSegment::LineTo(p) => out.line_to(pt(p)),
            PathSegment::QuadTo(a, p) => out.quad_to(pt(a), pt(p)),
            PathSegment::CubicTo(a, b, p) => out.curve_to(pt(a), pt(b), pt(p)),
            PathSegment::Close => out.close_path(),
        }
    }
}
