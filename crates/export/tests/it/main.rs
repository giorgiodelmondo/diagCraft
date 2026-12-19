//! diagcraft-export integration tests.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test helpers fail loudly")]

mod pdf;
mod png;
mod svg;
mod web;

use craft::xml::El;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{
    Document, GeomRowType, GeometryRow, GeometrySection, GlueMode, Page, Shape, ShapeId, ShapeKind, names,
};

/// A one-page document.
pub fn doc_with(page: Page) -> Document {
    let mut doc = Document::empty();
    doc.pages.push(page);
    doc
}

pub fn page() -> Page {
    let mut p = Page::new("Sheet 1");
    p.auto_size = false;
    p
}

pub fn rect(page: &mut Page, pin: (f64, f64), size: (f64, f64)) -> ShapeId {
    page.insert(Shape::create(ShapeKind::Rectangle, Point::new(pin.0, pin.1), Size::new(size.0, size.1)), None)
}

pub fn shape(page: &mut Page, kind: ShapeKind, pin: (f64, f64), size: (f64, f64)) -> ShapeId {
    page.insert(Shape::create(kind, Point::new(pin.0, pin.1), Size::new(size.0, size.1)), None)
}

pub fn connector(page: &mut Page, a: ShapeId, b: ShapeId) -> ShapeId {
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    for (end, target) in c.ends.iter_mut().zip([a, b]) {
        end.mode = GlueMode::Dynamic;
        end.target = Some(target);
    }
    page.insert(c, None)
}

/// A library-style symbol: a closed body (filled) and an open lead (stroked only), 20 × 10 mm.
pub fn symbol(page: &mut Page, pin: (f64, f64)) -> ShapeId {
    let mut s = Shape::create(ShapeKind::Path, Point::new(pin.0, pin.1), Size::new(20.0, 10.0));
    s.ref_size = Size::new(20.0, 10.0);
    let row = |kind, x, y| GeometryRow::new(kind, x, y);
    s.geometry = vec![
        GeometrySection {
            rows: vec![
                row(GeomRowType::MoveTo, 5.0, 0.0),
                row(GeomRowType::LineTo, 15.0, 0.0),
                row(GeomRowType::LineTo, 15.0, 10.0),
                row(GeomRowType::LineTo, 5.0, 10.0),
                row(GeomRowType::LineTo, 5.0, 0.0),
            ],
            ..GeometrySection::default()
        },
        GeometrySection {
            no_fill: true,
            rows: vec![row(GeomRowType::MoveTo, 0.0, 5.0), row(GeomRowType::LineTo, 5.0, 5.0)],
            ..GeometrySection::default()
        },
    ];
    page.insert(s, None)
}

/// The element with `id`.
pub fn by_id<'a>(root: &'a El, id: &str) -> &'a El {
    root.descendants().find(|e| e.attr("id") == Some(id)).unwrap_or_else(|| panic!("no element {id}"))
}

/// The group of a shape.
pub fn group_of(root: &El, id: ShapeId) -> &El {
    by_id(root, &format!("shape-{id}"))
}

/// The numbers of an SVG path's `d`.
pub fn path_numbers(d: &str) -> Vec<f64> {
    d.split(|c: char| c.is_ascii_alphabetic() || c == ' ' || c == ',')
        .filter(|t| !t.is_empty())
        .map(|t| t.parse().unwrap())
        .collect()
}

/// The x / y extent of an SVG path's coordinates (control points included).
pub fn path_extent(d: &str) -> (f64, f64, f64, f64) {
    let n = path_numbers(d);
    let xs = n.iter().step_by(2);
    let ys = n.iter().skip(1).step_by(2);
    let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    (x0, y0, x1, y1)
}

pub fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

pub fn set(page: &mut Page, id: ShapeId, cell: &str, value: impl Into<diagcraft_model::CellValue>) {
    page.shape_mut(id).unwrap().set_value(cell, value);
}

pub fn text(page: &mut Page, id: ShapeId, t: &str) {
    page.shape_mut(id).unwrap().text = t.into();
}

pub const BLACK: &str = "#000000";

/// A busy page: `n` shapes in a grid, chained by connectors with labels and arrows, text in each.
pub fn busy_page(n: usize) -> Page {
    let mut p = page();
    p.size = Size::new(1189.0, 841.0); // A0 landscape
    let cols = 20;
    let mut ids = Vec::new();
    for i in 0..n {
        let (cx, cy) = ((i % cols) as f64 * 58.0 + 30.0, (i / cols) as f64 * 50.0 + 25.0);
        let id = match i % 4 {
            0 => rect(&mut p, (cx, cy), (30.0, 16.0)),
            1 => shape(&mut p, ShapeKind::Ellipse, (cx, cy), (30.0, 16.0)),
            2 => shape(&mut p, ShapeKind::Diamond, (cx, cy), (30.0, 16.0)),
            _ => symbol(&mut p, (cx, cy)),
        };
        text(&mut p, id, &format!("Block {i}\nsecond line"));
        ids.push(id);
    }
    for pair in ids.windows(2).step_by(2) {
        let c = connector(&mut p, pair[0], pair[1]);
        text(&mut p, c, "net");
        set(&mut p, c, names::LINE_PATTERN, if pair[0].0.as_u128() % 2 == 0 { 1 } else { 2 });
    }
    p
}

#[test]
#[ignore = "timings: cargo test -p diagcraft-export --release -- --ignored --nocapture"]
#[allow(clippy::print_stderr)]
fn busy_page_timings() {
    use diagcraft_export::{PdfOptions, PngOptions, SvgOptions, page_png, page_svg, pages_pdf};
    use std::time::Instant;
    let doc = doc_with(busy_page(300));
    let shapes = doc.pages[0].shapes.len();
    // the fonts load once per process
    let t = Instant::now();
    let _ = diagcraft_export::font_database();
    eprintln!("font database: {:?}", t.elapsed());
    let t = Instant::now();
    let svg = page_svg(&doc, 0, &SvgOptions::default());
    eprintln!("{shapes} shapes: SVG {:?} ({} KB)", t.elapsed(), svg.len() / 1024);
    let t = Instant::now();
    let pdf = pages_pdf(&doc, &[0], &PdfOptions::default()).unwrap();
    eprintln!("{shapes} shapes: PDF {:?} ({} KB)", t.elapsed(), pdf.len() / 1024);
    for dpi in [96.0, 200.0] {
        let t = Instant::now();
        let png = page_png(&doc, 0, &PngOptions { dpi, ..PngOptions::default() }).unwrap();
        eprintln!("{shapes} shapes: PNG {dpi} dpi {:?} ({} KB)", t.elapsed(), png.len() / 1024);
    }
    // to look at them: DIAGCRAFT_EXPORT_OUT=<dir>
    if let Some(dir) = std::env::var_os("DIAGCRAFT_EXPORT_OUT") {
        let dir = std::path::PathBuf::from(dir);
        let files = diagcraft_export::export_file(&doc, &[0], &dir.join("busy.svg"), &Default::default()).unwrap();
        let more = diagcraft_export::export_file(&doc, &[0], &dir.join("busy.pdf"), &Default::default()).unwrap();
        let png = diagcraft_export::export_file(&doc, &[0], &dir.join("busy.png"), &Default::default()).unwrap();
        eprintln!("wrote {files:?} {more:?} {png:?}");
    }
}

#[test]
fn export_file_by_extension() {
    use diagcraft_export::{Error, ExportOptions, export_file, page_file_name};
    use std::path::Path;
    let dir = std::env::temp_dir().join(format!("diagcraft-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut doc = doc_with(page());
    let mut second = page();
    second.name = "Second".into();
    let a = rect(&mut second, (50.0, 50.0), (20.0, 10.0));
    text(&mut second, a, "A");
    doc.pages.push(second);
    let options = ExportOptions { dpi: 30.0, ..ExportOptions::default() };

    assert_eq!(page_file_name(Path::new("out/d.svg"), 1, 2), Path::new("out/d-2.svg"));
    assert_eq!(page_file_name(Path::new("out/d.svg"), 1, 1), Path::new("out/d.svg"));

    let svgs = export_file(&doc, &[0, 1], &dir.join("d.svg"), &options).unwrap();
    assert_eq!(svgs, vec![dir.join("d-1.svg"), dir.join("d-2.svg")]);
    let second_svg = std::fs::read_to_string(&svgs[1]).unwrap();
    assert!(second_svg.contains("<title>Second</title>"));
    let pngs = export_file(&doc, &[1], &dir.join("one.PNG"), &options).unwrap();
    assert_eq!(pngs, vec![dir.join("one.PNG")]);
    assert!(std::fs::read(&pngs[0]).unwrap().starts_with(b"\x89PNG"));
    let pdfs = export_file(&doc, &[0, 1], &dir.join("all.pdf"), &options).unwrap();
    assert_eq!(pdfs.len(), 1);
    assert!(std::fs::read(&pdfs[0]).unwrap().starts_with(b"%PDF-"));
    assert!(matches!(export_file(&doc, &[0], &dir.join("x.bmp"), &options), Err(Error::Format(e)) if e == "bmp"));
    assert!(matches!(export_file(&doc, &[], &dir.join("x.svg"), &options), Err(Error::NoPages)));
    assert!(matches!(export_file(&doc, &[4], &dir.join("x.svg"), &options), Err(Error::NoPage(4))));
    let _ = std::fs::remove_dir_all(&dir);
}
