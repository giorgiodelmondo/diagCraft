//! DiagCraft export: pages of a drawing as SVG, PDF and PNG.
//!
//! Every format draws the page's [`diagcraft_scene`] (the display list the canvas paints) with the
//! router's connector routes and line jumps ([`Content`]), so exports match the screen.
//!
//! * [`page_svg`]: a standalone SVG in millimetres (`width`/`height` in mm, `viewBox` in page mm):
//!   the page background, fills, strokes with their dashes, joins and caps, arrow heads, and text as
//!   `<text>` (family, size, bold, italic, underline, alignment, rotation, one `<tspan>` per line,
//!   a knockout rectangle behind connector labels). One `<g id="shape-…">` per shape.
//! * [`pages_pdf`]: one PDF page per diagram page at its size, vector, text in the standard fonts
//!   (selectable); see the `pdf` module.
//! * [`page_png`]: the SVG drawn by resvg at a resolution, text from the system fonts.
//! * [`export_file`]: by extension; several pages give `<stem>-<n>.svg` / `.png` (n from 1, the
//!   page number), or one `.pdf` with all of them (as lDiagrams' File > Export).
//!
//! Text layout (wrapping, bullets, alignment, line spacing, margins) follows lDiagrams'
//! core/TextFormat and is shared by the three formats; widths come from the standard font metrics
//! (Helvetica / Times / Courier, which Arial / Times New Roman / Courier New match).

mod content;
mod fonts;
mod pdf;
mod png;
mod svg;
mod text;

pub use content::Content;
pub use fonts::{font_database, font_families};

use diagcraft_model::kurbo::{Rect, Size};
use diagcraft_model::{Color, Document, Page};
use std::path::{Path, PathBuf};

/// Export failures.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the document has no page {0}")]
    NoPage(usize),
    #[error("no pages to export")]
    NoPages,
    #[error("PDF export failed: {0}")]
    Pdf(String),
    #[error("drawing the page failed: {0}")]
    Render(String),
    #[error("PNG encoding failed: {0}")]
    Png(String),
    #[error("JPEG encoding failed: {0}")]
    Encode(String),
    #[error("unsupported export format '{0}' (supported: .svg, .png, .jpg, .pdf, .html)")]
    Format(String),
    #[error("cannot write {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// The thinnest stroke of the vector formats, mm (lDiagrams' minimum pen).
const MIN_STROKE_MM: f64 = 0.1;

/// SVG options.
#[derive(Clone, Copy, Debug)]
pub struct SvgOptions<'a> {
    /// The page colour: the background, open arrow heads, connector label knockouts.
    pub background: Color,
    /// Leave the background unpainted.
    pub transparent: bool,
    /// Write the page name as the SVG `<title>`.
    pub title: bool,
    pub content: Content<'a>,
}

impl Default for SvgOptions<'_> {
    fn default() -> Self {
        SvgOptions { background: Color::WHITE, transparent: false, title: true, content: Content::default() }
    }
}

/// PNG options.
#[derive(Clone, Copy, Debug)]
pub struct PngOptions<'a> {
    /// Resolution, pixels per inch (lDiagrams exported at 200).
    pub dpi: f64,
    /// The page colour: the background, open arrow heads, connector label knockouts.
    pub background: Color,
    /// Leave the background transparent (an RGBA image).
    pub transparent: bool,
    pub content: Content<'a>,
}

impl Default for PngOptions<'_> {
    fn default() -> Self {
        PngOptions { dpi: 200.0, background: Color::WHITE, transparent: false, content: Content::default() }
    }
}

/// PDF options.
#[derive(Clone, Debug)]
pub struct PdfOptions<'a> {
    /// The page colour: the background, open arrow heads, connector label knockouts.
    pub background: Color,
    /// Leave the paper unpainted.
    pub transparent: bool,
    /// The document title (PDF information).
    pub title: Option<String>,
    /// Applied to every page (a route cache only to the page it names).
    pub content: Content<'a>,
}

impl Default for PdfOptions<'_> {
    fn default() -> Self {
        PdfOptions { background: Color::WHITE, transparent: false, title: None, content: Content::default() }
    }
}

/// [`export_file`] options.
#[derive(Clone, Debug)]
pub struct ExportOptions<'a> {
    /// PNG and JPEG resolution, pixels per inch.
    pub dpi: f64,
    /// JPEG quality, 1 to 100.
    pub quality: u8,
    pub background: Color,
    pub transparent: bool,
    /// PDF title; SVGs carry their page names.
    pub title: Option<String>,
    pub content: Content<'a>,
}

impl Default for ExportOptions<'_> {
    fn default() -> Self {
        ExportOptions {
            dpi: 200.0,
            quality: JPEG_QUALITY,
            background: Color::WHITE,
            transparent: false,
            title: None,
            content: Content::default(),
        }
    }
}

fn page(doc: &Document, index: usize) -> Result<&Page> {
    doc.pages.get(index).ok_or(Error::NoPage(index))
}

fn svg_of(doc: &Document, index: usize, options: &SvgOptions<'_>, min_stroke: f64) -> String {
    let page = &doc.pages[index];
    let prepared = content::prepare(doc, index, &options.content, options.background);
    let style = svg::Style {
        background: (!options.transparent).then_some(options.background),
        min_stroke,
        title: options.title.then_some(page.name.as_str()),
    };
    svg::write(&prepared, &style)
}

/// The SVG of page `page_index`; an empty string when there is no such page.
pub fn page_svg(doc: &Document, page_index: usize, options: &SvgOptions<'_>) -> String {
    if page_index < doc.pages.len() { svg_of(doc, page_index, options, MIN_STROKE_MM) } else { String::new() }
}

/// A PDF of `pages` (page indices, in order), one PDF page per diagram page at its size.
pub fn pages_pdf(doc: &Document, pages: &[usize], options: &PdfOptions<'_>) -> Result<Vec<u8>> {
    if pages.is_empty() {
        return Err(Error::NoPages);
    }
    let prepared = pages
        .iter()
        .map(|&i| page(doc, i).map(|_| content::prepare(doc, i, &options.content, options.background)))
        .collect::<Result<Vec<_>>>()?;
    let background = (!options.transparent).then_some(options.background);
    pdf::write(&prepared, background, &pdf::Info { title: options.title.as_deref() })
}

/// The sheets that tile a page of `page` size (mm) on paper of `paper` size, at full size: rows
/// then columns, each sheet's rectangle on the page. Neighbouring sheets share `overlap` mm, so the
/// prints can be trimmed and taped together.
pub fn tiles(page: Size, paper: Size, overlap: f64) -> Vec<Rect> {
    let count = |page: f64, paper: f64| {
        let step = (paper - overlap).max(1.0);
        if page <= paper + 1e-6 { 1 } else { ((page - overlap) / step).ceil().max(1.0) as usize }
    };
    let (cols, rows) = (count(page.width, paper.width), count(page.height, paper.height));
    let step = Size::new((paper.width - overlap).max(1.0), (paper.height - overlap).max(1.0));
    let mut out = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let at = (col as f64 * step.width, row as f64 * step.height);
            out.push(Rect::new(at.0, at.1, at.0 + paper.width, at.1 + paper.height));
        }
    }
    out
}

/// A PDF of `pages` printed at full size on sheets of `paper` size (mm): each page split into the
/// [`tiles`] that cover it, one PDF page per sheet.
pub fn tiled_pdf(
    doc: &Document,
    pages: &[usize],
    paper: Size,
    overlap: f64,
    options: &PdfOptions<'_>,
) -> Result<Vec<u8>> {
    if pages.is_empty() {
        return Err(Error::NoPages);
    }
    let mut prepared = Vec::new();
    for &i in pages {
        page(doc, i)?;
        let whole = content::prepare(doc, i, &options.content, options.background);
        for area in tiles(whole.area.size(), paper, overlap) {
            let area = area + whole.area.origin().to_vec2();
            let mut scene = whole.scene.clone();
            scene.items.retain(|item| item.bounds.overlaps(area) || area.contains_rect(item.bounds));
            prepared.push(content::Prepared { area, scene, links: Default::default() });
        }
    }
    let background = (!options.transparent).then_some(options.background);
    pdf::write(&prepared, background, &pdf::Info { title: options.title.as_deref() })
}

/// A PNG of page `page_index` at `options.dpi` (each side at most 12000 pixels: larger pages are
/// scaled down to fit).
pub fn page_png(doc: &Document, page_index: usize, options: &PngOptions<'_>) -> Result<Vec<u8>> {
    let (svg, px) = raster_svg(doc, page_index, options)?;
    png::render(&svg, px, !options.transparent && options.background.a == 255)
}

/// The JPEG quality unless asked for another.
pub const JPEG_QUALITY: u8 = 90;

/// The JPEG of page `page_index` at `quality` (1 to 100): as [`page_png`] draws it, on the
/// background colour (a JPEG has no transparency), its resolution stored in the file.
pub fn page_jpeg(doc: &Document, page_index: usize, options: &PngOptions<'_>, quality: u8) -> Result<Vec<u8>> {
    let opaque = PngOptions { transparent: false, background: Color { a: 255, ..options.background }, ..*options };
    let (width, height, rgba) = page_rgba(doc, page_index, &opaque)?;
    let dpi = if options.dpi.is_finite() && options.dpi > 0.0 { options.dpi.round().min(65535.0) as u16 } else { 200 };
    // JFIF 1.02, density in dots per inch
    let [hi, lo] = dpi.to_be_bytes();
    let app0 = vec![b'J', b'F', b'I', b'F', 0, 1, 2, 1, hi, lo, hi, lo, 0, 0];
    craft::jpeg::encode_baseline(
        &rgba,
        width as usize,
        height as usize,
        4,
        quality.clamp(1, 100),
        craft::jpeg::ChromaSubsampling::S444,
        &[(0xE0, app0)],
    )
    .map_err(|e| Error::Encode(e.to_string()))
}

/// One HTML file showing `pages`: the document title, links to the pages, and each page as an
/// inline SVG scaled to the window, its shapes' hyperlinks clickable.
pub fn pages_html(doc: &Document, pages: &[usize], options: &SvgOptions<'_>, title: &str) -> Result<String> {
    let mut sections = String::new();
    let mut nav = String::new();
    for (n, &index) in pages.iter().enumerate() {
        let name = &page(doc, index)?.name;
        let svg = svg_of(doc, index, &SvgOptions { title: false, ..*options }, MIN_STROKE_MM);
        // the SVG goes inline: without its XML declaration
        let svg = svg
            .trim_start()
            .strip_prefix("<?xml")
            .and_then(|rest| rest.split_once("?>"))
            .map_or(svg.as_str(), |(_, s)| s);
        nav.push_str(&format!("<li><a href=\"#page-{}\">{}</a></li>", n + 1, html_text(name)));
        sections.push_str(&format!(
            "<section id=\"page-{}\">\n<h2>{}</h2>\n<div class=\"page\">{}</div>\n</section>\n",
            n + 1,
            html_text(name),
            svg.trim()
        ));
    }
    let nav = if pages.len() > 1 { format!("<nav><ol>{nav}</ol></nav>\n") } else { String::new() };
    Ok(format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"generator\" content=\"DiagCraft\">\n<title>{title}</title>\n<style>\n{HTML_STYLE}</style>\n</head>\n<body>\n<h1>{title}</h1>\n{nav}{sections}</body>\n</html>\n",
        title = html_text(title),
    ))
}

const HTML_STYLE: &str =
    "body { font-family: system-ui, sans-serif; margin: 2rem; background: #f4f4f5; color: #1f2329; }
nav ol { padding-left: 1.5rem; }
section { margin: 2rem 0; }
.page { background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, 0.2); display: inline-block; max-width: 100%; }
.page svg { display: block; max-width: 100%; height: auto; }
";

/// `text` escaped for HTML text and attribute values.
fn html_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Page `page_index` drawn as [`page_png`] draws it, as straight RGBA pixels: `(width, height,
/// pixels)`, row by row (previews and thumbnails).
pub fn page_rgba(doc: &Document, page_index: usize, options: &PngOptions<'_>) -> Result<(u32, u32, Vec<u8>)> {
    let (svg, px) = raster_svg(doc, page_index, options)?;
    Ok((px.0, px.1, png::draw_rgba(&svg, px)?))
}

/// The SVG a raster of the page draws, and the raster's pixel size.
fn raster_svg(doc: &Document, page_index: usize, options: &PngOptions<'_>) -> Result<(String, (u32, u32))> {
    page(doc, page_index)?;
    let dpi = if options.dpi.is_finite() && options.dpi > 0.0 { options.dpi } else { 200.0 };
    let prepared = content::prepare(doc, page_index, &options.content, options.background);
    let area = prepared.area;
    let wanted = dpi / 25.4;
    let fit =
        (f64::from(png::MAX_SIDE) / area.width().max(1e-9)).min(f64::from(png::MAX_SIDE) / area.height().max(1e-9));
    let px_per_mm = wanted.min(fit);
    let px = png::pixel_size(area.width(), area.height(), px_per_mm);
    // at least one device pixel, as the canvas
    let min_stroke = MIN_STROKE_MM.max(1.0 / px_per_mm);
    let style =
        svg::Style { background: (!options.transparent).then_some(options.background), min_stroke, title: None };
    Ok((svg::write(&prepared, &style), px))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes).map_err(|source| Error::Io { path: path.to_path_buf(), source })
}

/// The file of page `index` (0-based) when `count` pages go to `path`: `path` itself for one
/// page, else `<stem>-<index + 1>.<ext>` beside it.
pub fn page_file_name(path: &Path, index: usize, count: usize) -> PathBuf {
    if count <= 1 {
        return path.to_path_buf();
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = match path.extension() {
        Some(ext) => format!("{stem}-{}.{}", index + 1, ext.to_string_lossy()),
        None => format!("{stem}-{}", index + 1),
    };
    path.with_file_name(name)
}

/// Exports `pages` to `path` by its extension (`.svg`, `.png`, `.jpg` or `.jpeg`, `.pdf`, `.html`
/// or `.htm`, any case): a PDF or an HTML file holds all the pages; SVG, PNG and JPEG write one file
/// per page ([`page_file_name`]). Returns the files written.
pub fn export_file(doc: &Document, pages: &[usize], path: &Path, options: &ExportOptions<'_>) -> Result<Vec<PathBuf>> {
    if pages.is_empty() {
        return Err(Error::NoPages);
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "pdf" {
        let pdf_options = PdfOptions {
            background: options.background,
            transparent: options.transparent,
            title: options.title.clone(),
            content: options.content,
        };
        write_file(path, &pages_pdf(doc, pages, &pdf_options)?)?;
        return Ok(vec![path.to_path_buf()]);
    }
    if ext == "html" || ext == "htm" {
        let svg_options = SvgOptions {
            background: options.background,
            transparent: options.transparent,
            title: false,
            content: options.content,
        };
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let title = options.title.clone().unwrap_or(stem);
        write_file(path, pages_html(doc, pages, &svg_options, &title)?.as_bytes())?;
        return Ok(vec![path.to_path_buf()]);
    }
    let jpeg = ext == "jpg" || ext == "jpeg";
    if ext != "svg" && ext != "png" && !jpeg {
        return Err(Error::Format(ext));
    }
    let mut written = Vec::with_capacity(pages.len());
    for &index in pages {
        let file = page_file_name(path, index, pages.len());
        let bytes = if ext == "svg" {
            let svg_options = SvgOptions {
                background: options.background,
                transparent: options.transparent,
                title: true,
                content: options.content,
            };
            {
                page(doc, index)?;
                svg_of(doc, index, &svg_options, MIN_STROKE_MM)
            }
            .into_bytes()
        } else {
            let png_options = PngOptions {
                dpi: options.dpi,
                background: options.background,
                transparent: options.transparent,
                content: options.content,
            };
            if jpeg {
                page_jpeg(doc, index, &png_options, options.quality)?
            } else {
                page_png(doc, index, &png_options)?
            }
        };
        write_file(&file, &bytes)?;
        written.push(file);
    }
    Ok(written)
}
