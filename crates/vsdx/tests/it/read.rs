//! Reader cases ported from lDiagrams `tests/test_vsdx.cpp`, plus the `.diagcraft` round trip.

#![allow(clippy::panic, reason = "test helpers fail loudly")]

use diagcraft_formula::Engine;
use diagcraft_model::geom::Outline;
use diagcraft_model::kurbo::{BezPath, ParamCurveNearest, Point, Rect, Shape as _};
use diagcraft_model::{Cell, Color, GeomRowType, GlueMode, Page, Shape, ShapeKind, names};
use diagcraft_vsdx::{Imported, is_visio_file, read};
use std::path::{Path, PathBuf};

const TOL: f64 = 0.05; // mm

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("data").join(name)
}

pub fn load(name: &str) -> Imported {
    match read::read_file(&fixture(name)) {
        Ok(i) => i,
        Err(e) => panic!("{name}: {e}"),
    }
}

fn near(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

fn near_pt(a: Point, b: Point, eps: f64) -> bool {
    near(a.x, b.x, eps) && near(a.y, b.y, eps)
}

pub fn by_name<'a>(page: &'a Page, name_u: &str) -> &'a Shape {
    match page.shapes.iter().find(|s| s.text_value("Visio.NameU") == name_u) {
        Some(s) => s,
        None => panic!("no shape {name_u}"),
    }
}

fn describe(s: &Shape) -> String {
    format!("{} pin={:?} size={:?} angle={}", s.kind.name(), s.pin(), s.size(), s.angle())
}

/// The distance from `p` to the nearest point of `path`.
fn distance_to(path: &BezPath, p: Point) -> f64 {
    path.segments().map(|s| s.nearest(p, 1e-9).distance_sq).fold(f64::INFINITY, f64::min).sqrt()
}

/// The inch point (x, y up) on a page `page_h` inches high, in page mm.
fn inch(x: f64, y: f64, page_h: f64) -> Point {
    Point::new(x * 25.4, (page_h - y) * 25.4)
}

#[test]
fn opc_package() {
    let bytes = std::fs::read(fixture("shapes.vsdx")).unwrap_or_default();
    let pkg = craft::opc::Package::open(&bytes, &craft::opc::Limits::new(1000, 1 << 26, 1 << 28));
    let Ok(pkg) = pkg else { panic!("not a package") };
    let doc = pkg.rels("").first("document").map(|r| r.target.clone()).unwrap_or_default();
    assert_eq!(doc, "visio/document.xml");
    assert_eq!(pkg.content_types().of(&doc), Some("application/vnd.ms-visio.drawing.main+xml"));
    let pages = pkg.rels(&doc).first("pages").map(|r| r.target.clone()).unwrap_or_default();
    assert_eq!(pages, "visio/pages/pages.xml");
    assert_eq!(craft::opc::resolve("visio/pages", "../masters/master1.xml"), "visio/masters/master1.xml");
}

#[test]
fn shapes_pages() {
    let doc = load("shapes.vsdx").document;
    assert_eq!(doc.pages.len(), 2);
    assert_eq!(doc.pages[0].name, "Shapes");
    assert_eq!(doc.pages[1].name, "Second");
    assert!(near(doc.pages[0].size.width, 279.4, TOL) && near(doc.pages[0].size.height, 215.9, TOL));
    assert!(near(doc.pages[1].size.width, 215.9, TOL) && near(doc.pages[1].size.height, 279.4, TOL));
    assert_eq!(doc.pages[0].shapes.len(), 8);
    assert_eq!(doc.pages[1].shapes.len(), 1);
    assert_eq!(doc.pages[1].shapes[0].text, "Page two");
}

#[test]
fn shapes_basic() {
    let doc = load("shapes.vsdx").document;
    let pg = &doc.pages[0];

    let r = by_name(pg, "RedRect");
    assert_eq!(r.kind, ShapeKind::Rectangle, "{}", describe(r));
    assert!(near_pt(r.pin(), Point::new(50.8, 50.8), TOL), "{}", describe(r));
    assert!(near(r.size().width, 50.8, TOL) && near(r.size().height, 25.4, TOL));
    assert_eq!(r.fill_color(), Color::rgb(255, 0, 0));
    assert_eq!(r.line_color(), Color::rgb(0, 0, 255));
    assert!(near(r.line_weight(), 2.0 / 72.0 * 25.4, 1e-3)); // 2 pt
    assert_eq!(r.text, "Hello");
    assert_eq!(r.text_color(), Color::rgb(0, 128, 0));
    assert!(near(r.char_size(), 14.0, 1e-6));
    assert!(!r.has_cell("LocPinX")); // consumed by the transform
    assert_eq!(r.number_or("ResizeMode", -1.0), 0.0); // pass-through cell

    let e = by_name(pg, "Ellipse");
    assert_eq!(e.kind, ShapeKind::Ellipse, "{}", describe(e));
    assert!(near_pt(e.pin(), Point::new(127.0, 44.45), TOL));
    assert!(near(e.size().width, 50.8, TOL) && near(e.size().height, 38.1, TOL));
    assert_eq!(e.fill_color(), Color::rgb(255, 255, 0));
    // style inheritance (Normal -> Theme -> No Style): black 0.75 pt line
    assert_eq!(e.line_color(), Color::rgb(0, 0, 0));
    assert!(near(e.line_weight(), 0.75 / 72.0 * 25.4, 1e-3));
    assert!(near(e.char_size(), 12.0, 1e-6));

    let t = by_name(pg, "TextBox");
    assert_eq!(t.text, "Just text");
    assert_eq!(t.number_or(names::FILL_PATTERN, 1.0), 0.0);
    assert_eq!(t.number_or(names::LINE_PATTERN, 1.0), 0.0);
}

#[test]
fn shapes_rotation_and_flip() {
    let doc = load("shapes.vsdx").document;
    let pg = &doc.pages[0];

    // VSDX +30 deg (counter-clockwise, y up) == -30 deg in the y-down / clockwise convention.
    let r = by_name(pg, "Rotated");
    assert!(near(r.angle(), -30.0, 1e-6), "{}", describe(r));
    assert!(near_pt(r.pin(), Point::new(203.2, 50.8), TOL));
    // Its local right edge midpoint is up-right of the pin on screen (y decreases).
    let right = r.rotation() * (r.pin() + diagcraft_model::kurbo::Vec2::new(r.size().width / 2.0, 0.0));
    assert!(right.x > r.pin().x && right.y < r.pin().y);
    assert_eq!(r.text, "Rot30");

    // FlipX triangle: apex stays on top (symmetric), base at the bottom.
    let tri = by_name(pg, "Triangle");
    assert_eq!(tri.kind, ShapeKind::Path, "{}", describe(tri));
    assert!(tri.flip_x());
    assert!(near_pt(tri.pin(), Point::new(152.4, 139.7), TOL));
    let b = tri.outline().bounding_box();
    assert!(near(b.x0, 127.0, TOL) && near(b.x1, 177.8, TOL) && near(b.y0, 114.3, TOL) && near(b.y1, 165.1, TOL));
    assert!(tri.outline().contains(Point::new(152.4, 120.0))); // near the apex
    assert!(!tri.outline().contains(Point::new(130.0, 120.0)));

    // 1-D arc: kept as a Path (not straight), rotated by its ATAN2 angle (VSDX 45 deg).
    let arc = by_name(pg, "Arc");
    assert_eq!(arc.kind, ShapeKind::Path, "{}", describe(arc));
    assert!(near(arc.angle(), -45.0, 1e-6));
    let ap = arc.draw_paths();
    assert!(ap.fill.elements().is_empty());
    // the three defining points (8,2) (9,3) (10,2) inches lie on the arc
    for (x, y) in [(8.0, 2.0), (9.0, 3.0), (10.0, 2.0)] {
        let d = distance_to(&ap.stroke, inch(x, y, 8.5));
        assert!(d < 0.2, "arc point ({x},{y}) off by {d}");
    }
}

#[test]
fn shapes_geometry() {
    let doc = load("shapes.vsdx").document;
    let pg = &doc.pages[0];

    let pl = by_name(pg, "Polyline");
    assert_eq!(pl.kind, ShapeKind::Path, "{}", describe(pl));
    assert_eq!(pl.geometry.len(), 1);
    assert!(pl.geometry[0].no_fill);
    assert!(!pl.geometry[0].is_closed());
    let pp = pl.draw_paths();
    assert!(pp.fill.elements().is_empty());
    for (x, y) in [(1.0, 2.0), (2.0, 4.0), (3.0, 2.0), (4.0, 4.0)] {
        let d = distance_to(&pp.stroke, inch(x, y, 8.5));
        assert!(d < 0.05, "vertex ({x},{y}) off by {d}");
    }
    assert!(pl.line_color().r.abs_diff(128) <= 1 && pl.line_color().b == 128);

    let sp = by_name(pg, "Spline");
    assert_eq!(sp.kind, ShapeKind::Path, "{}", describe(sp));
    let spp = sp.draw_paths();
    // NURBS endpoints, and the spline stays within its box (a smooth S through the 4 points)
    let bb = spp.stroke.bounding_box();
    assert!(near(bb.x0, 25.4, 0.1) && near(bb.x1, 101.6, 0.1), "{} {}", bb.x0, bb.x1);
    let lr = sp.local_rect();
    assert!(bb.y0 > lr.y0 - 0.5 && bb.y1 < lr.y1 + 0.5);
    for (x, y) in [(2.0, 1.5), (3.0, 0.5)] {
        let d = distance_to(&spp.stroke, inch(x, y, 8.5));
        assert!(d < 1.5, "spline pt ({x},{y}) off by {d}");
    }

    // Path outline (perimeter) round-trips like built-in kinds
    let o = Outline::new(by_name(pg, "Triangle").outline());
    for i in 0..10 {
        let p = o.point_at(f64::from(i) / 10.0);
        assert!(o.nearest_t(p).1 < 1e-3);
    }
}

#[test]
fn connectors_masters_and_glue() {
    let doc = load("connectors.vsdx").document;
    assert_eq!(doc.pages.len(), 1);
    let pg = &doc.pages[0];
    assert!(near(pg.size.width, 279.4, TOL) && near(pg.size.height, 215.9, TOL));
    assert_eq!(pg.shapes.len(), 10); // A B C Dyn Pts Line Group(+2 children) Tri

    // master inheritance: A only overrides PinX/PinY/text
    let a = by_name(pg, "A");
    assert_eq!(a.kind, ShapeKind::Rectangle, "{}", describe(a));
    assert_eq!(a.text_value("Visio.Master"), "Rectangle");
    assert!(near_pt(a.pin(), Point::new(50.8, 63.5), TOL));
    assert!(near(a.size().width, 38.1, TOL) && near(a.size().height, 25.4, TOL));
    assert_eq!(a.text, "A");
    assert_eq!(a.connections.len(), 5);
    assert!(near_pt(a.connection_point_on_page(0), Point::new(50.8, 76.2), TOL)); // bottom centre
    assert!(near(a.char_size(), 10.0, 1e-6)); // master Character row

    let b = by_name(pg, "B");
    assert_eq!(b.text_value("Visio.Master"), "Circle");
    assert!(near(b.size().width, 38.1, TOL) && near(b.size().height, 38.1, TOL));
    let bb = b.outline().bounding_box();
    assert!(near(bb.width(), 38.1, 0.1) && near(bb.height(), 38.1, 0.1));

    let c = by_name(pg, "C");
    assert_eq!(c.kind, ShapeKind::Rectangle);
    assert_eq!(c.connections.len(), 2);
}

#[test]
fn connectors_glue() {
    let doc = load("connectors.vsdx").document;
    let pg = &doc.pages[0];
    let (a, b, c) = (by_name(pg, "A"), by_name(pg, "B"), by_name(pg, "C"));
    let dyn_ = by_name(pg, "Dyn");
    assert!(dyn_.is_connector(), "{}", describe(dyn_));
    assert_eq!(dyn_.text_value(names::ROUTE_STYLE), "orthogonal");
    assert_eq!(dyn_.ends[0].mode, GlueMode::Dynamic);
    assert_eq!(dyn_.ends[0].target, Some(a.id));
    assert_eq!(dyn_.ends[1].mode, GlueMode::Dynamic);
    assert_eq!(dyn_.ends[1].target, Some(b.id));

    let pts = by_name(pg, "Pts");
    assert!(pts.is_connector());
    assert_eq!(pts.ends[0].mode, GlueMode::Perimeter);
    assert_eq!(pts.ends[0].target, Some(a.id));
    assert!(near_pt(Outline::new(a.outline()).point_at(pts.ends[0].t), Point::new(50.8, 76.2), TOL));
    assert_eq!(pts.ends[1].mode, GlueMode::Perimeter);
    assert_eq!(pts.ends[1].target, Some(c.id));
    assert!(near_pt(Outline::new(c.outline()).point_at(pts.ends[1].t), Point::new(101.6, 165.1), TOL));
    assert!(near_pt(pts.ends[0].point, Point::new(50.8, 76.2), TOL));
}

#[test]
fn connectors_free_ends_and_flips() {
    let doc = load("connectors.vsdx").document;
    let pg = &doc.pages[0];
    let line = by_name(pg, "Line");
    assert!(line.is_connector(), "{}", describe(line));
    assert_eq!(line.text_value(names::ROUTE_STYLE), "straight");
    assert_eq!(line.ends[0].mode, GlueMode::Free);
    assert!(near_pt(line.ends[0].point, Point::new(203.2, 190.5), TOL));
    assert!(near_pt(line.ends[1].point, Point::new(254.0, 165.1), TOL));
    assert_eq!(line.number(names::END_ARROW), 13.0);
    assert_eq!(line.line_color(), Color::rgb(255, 0, 0));

    // FlipY triangle from a master with LocPinY = Height/3
    let tri = by_name(pg, "Tri");
    assert!(tri.flip_y(), "{}", describe(tri));
    assert!(near_pt(tri.pin(), Point::new(50.8, (8.5 - 1.78333) * 25.4), 0.1), "{}", describe(tri));
    let tb = tri.outline().bounding_box();
    assert!(near(tb.height(), 33.02, 0.1));
    // pointing down: the apex is the lowest point and lies on the vertical centre line
    assert!(tri.outline().contains(Point::new(50.8, tb.y1 - 2.0)));
    assert!(!tri.outline().contains(Point::new(tb.x0 + 2.0, tb.y1 - 2.0)));
}

#[test]
fn connectors_group() {
    let doc = load("connectors.vsdx").document;
    let pg = &doc.pages[0];
    let g = by_name(pg, "Group");
    assert_eq!(g.text_value("Visio.Type"), "Group");
    assert_eq!(g.kind, ShapeKind::Group);
    let gp = g.draw_paths();
    assert!(gp.stroke.elements().is_empty() && gp.fill.elements().is_empty());
    let kids: Vec<&Shape> = pg.shapes.iter().filter(|s| s.parent_group_id() == Some(g.id)).collect();
    assert_eq!(kids.len(), 2);
    // group rotated by VSDX 90 deg (CCW): the rectangle (left child) ends up below the ellipse
    let (rect, ell) = if kids[0].kind == ShapeKind::Rectangle { (kids[0], kids[1]) } else { (kids[1], kids[0]) };
    assert_eq!(ell.kind, ShapeKind::Ellipse);
    assert!(near_pt(rect.pin(), Point::new(215.9, (8.5 - 3.9) * 25.4), TOL), "{}", describe(rect));
    assert!(near_pt(ell.pin(), Point::new(215.9, (8.5 - 5.1) * 25.4), TOL), "{}", describe(ell));
    assert!(near(rect.angle(), -90.0, 1e-6));
    assert_eq!(rect.fill_color(), Color::rgb(255, 128, 0));
}

#[test]
fn stencil() {
    let bytes = std::fs::read(fixture("stencil.vssx")).unwrap_or_default();
    let Ok((masters, _)) = read::read_stencil(&bytes) else { panic!("stencil not read") };
    assert_eq!(masters.len(), 4);
    let names: Vec<&str> = masters.iter().map(|m| m.name_u.as_str()).collect();
    assert!(names.contains(&"Rectangle"));
    assert!(names.contains(&"Dynamic connector"));
    for m in &masters {
        assert!(!m.page.shapes.is_empty());
        if m.name_u == "Rectangle" {
            assert!(!m.icon.is_empty());
            let s = &m.page.shapes[0];
            assert!(near(s.size().width, 38.1, TOL) && near(s.size().height, 25.4, TOL));
            assert!(near_pt(s.pin(), Point::new(50.8, 50.8), TOL)); // master page 4x4 in, pin (2,2)
        }
        if m.name_u == "Dynamic connector" {
            assert!(m.page.shapes[0].is_connector());
        }
    }
    // a drawing can also be opened as a stencil (its document masters)
    let bytes = std::fs::read(fixture("connectors.vsdx")).unwrap_or_default();
    let Ok((masters, _)) = read::read_stencil(&bytes) else { panic!("drawing not read as a stencil") };
    assert_eq!(masters.len(), 4);
}

#[test]
fn user_stencil_if_present() {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else { return };
    let path = Path::new(&home).join("OneDrive/Documents/My Shapes/Favorites.vssx");
    let Ok(bytes) = std::fs::read(&path) else { return }; // skipped: no local Favorites.vssx
    if bytes.is_empty() {
        return;
    }
    let (masters, warnings) = match read::read_stencil(&bytes) {
        Ok(r) => r,
        Err(e) => panic!("{}: {e}", path.display()),
    };
    println!("Favorites.vssx: {} masters; warnings: {warnings:?}", masters.len());
    for m in &masters {
        for s in &m.page.shapes {
            assert!(s.pin().x.is_finite() && s.pin().y.is_finite());
            if !s.is_connector() {
                let _ = s.draw_paths();
            }
        }
    }
}

/// A package of `(part, xml)` entries.
pub fn package(parts: &[(&str, String)]) -> Vec<u8> {
    let entries: Vec<(String, Vec<u8>)> =
        parts.iter().map(|(n, x)| ((*n).to_owned(), x.clone().into_bytes())).collect();
    craft::opc::zip_entries(&entries).unwrap_or_default()
}

/// A one-page drawing whose page contents are `page_xml` (the inside of `<PageContents>`), on a
/// 10 x 10 in page.
pub fn synthetic(page_xml: &str) -> Vec<u8> {
    const NS: &str = "xmlns='http://schemas.microsoft.com/office/visio/2012/main' \
                      xmlns:r='http://schemas.openxmlformats.org/officeDocument/2006/relationships'";
    const RELS: &str = "xmlns='http://schemas.openxmlformats.org/package/2006/relationships'";
    package(&[
        (
            "[Content_Types].xml",
            "<?xml version='1.0'?><Types xmlns='http://schemas.openxmlformats.org/package/2006/content-types'>\
             <Default Extension='rels' ContentType='application/vnd.openxmlformats-package.relationships+xml'/>\
             <Default Extension='xml' ContentType='application/xml'/>\
             <Override PartName='/visio/document.xml' ContentType='application/vnd.ms-visio.drawing.main+xml'/></Types>"
                .to_owned(),
        ),
        (
            "_rels/.rels",
            format!(
                "<?xml version='1.0'?><Relationships {RELS}><Relationship Id='rId1' \
                 Type='http://schemas.microsoft.com/visio/2010/relationships/document' Target='visio/document.xml'/></Relationships>"
            ),
        ),
        ("visio/document.xml", format!("<?xml version='1.0'?><VisioDocument {NS}/>")),
        (
            "visio/_rels/document.xml.rels",
            format!(
                "<?xml version='1.0'?><Relationships {RELS}><Relationship Id='rId1' \
                 Type='http://schemas.microsoft.com/visio/2010/relationships/pages' Target='pages/pages.xml'/></Relationships>"
            ),
        ),
        (
            "visio/pages/pages.xml",
            format!(
                "<?xml version='1.0'?><Pages {NS}><Page ID='0' Name='P'><PageSheet><Cell N='PageWidth' V='10'/>\
                 <Cell N='PageHeight' V='10'/></PageSheet><Rel r:id='rId1'/></Page></Pages>"
            ),
        ),
        (
            "visio/pages/_rels/pages.xml.rels",
            format!(
                "<?xml version='1.0'?><Relationships {RELS}><Relationship Id='rId1' \
                 Type='http://schemas.microsoft.com/visio/2010/relationships/page' Target='page1.xml'/></Relationships>"
            ),
        ),
        ("visio/pages/page1.xml", format!("<?xml version='1.0'?><PageContents {NS}>{page_xml}</PageContents>")),
    ])
}

// Hand-crafted package: ArcTo bow direction, relative rows, Ellipse row, named connection glue.
#[test]
fn synthetic_arc_and_rel_rows() {
    let bytes = synthetic(
        "<Shapes>\
         <Shape ID='1' NameU='Arc' Type='Shape'><Cell N='PinX' V='2'/><Cell N='PinY' V='2'/>\
         <Cell N='Width' V='2'/><Cell N='Height' V='1'/><Cell N='LocPinX' V='1'/><Cell N='LocPinY' V='0.5'/>\
         <Section N='Geometry' IX='0'><Cell N='NoFill' V='1'/>\
         <Row T='MoveTo' IX='1'><Cell N='X' V='0'/><Cell N='Y' V='1'/></Row>\
         <Row T='ArcTo' IX='2'><Cell N='X' V='2'/><Cell N='Y' V='1'/><Cell N='A' V='0.5'/></Row>\
         </Section></Shape>\
         <Shape ID='2' NameU='Rel' Type='Shape'><Cell N='PinX' V='6'/><Cell N='PinY' V='6'/>\
         <Cell N='Width' V='2'/><Cell N='Height' V='2'/><Cell N='FillForegnd' V='4'/>\
         <Section N='Connection'><Row T='Connection' N='Top'><Cell N='X' V='1'/><Cell N='Y' V='2'/></Row></Section>\
         <Section N='User'><Row N='Gain'><Cell N='Value' V='18.5' F='18.5'/></Row></Section>\
         <Section N='Property'><Row N='Part'><Cell N='Value' V='LNA1' F='\"LNA1\"'/>\
         <Cell N='Label' V='Part number'/></Row></Section>\
         <Section N='Geometry' IX='0'><Cell N='NoFill' V='1'/>\
         <Row T='RelMoveTo' IX='1'><Cell N='X' V='0'/><Cell N='Y' V='0'/></Row>\
         <Row T='RelLineTo' IX='2'><Cell N='X' V='1'/><Cell N='Y' V='0'/></Row>\
         <Row T='RelCubBezTo' IX='3'><Cell N='X' V='0'/><Cell N='Y' V='0'/><Cell N='A' V='1'/>\
         <Cell N='B' V='1'/><Cell N='C' V='0'/><Cell N='D' V='1'/></Row></Section>\
         <Section N='Geometry' IX='1'><Row T='Ellipse' IX='1'><Cell N='X' V='1'/><Cell N='Y' V='1'/>\
         <Cell N='A' V='1.5'/><Cell N='B' V='1'/><Cell N='C' V='1'/><Cell N='D' V='1.25'/></Row></Section>\
         <Text><cp IX='0'/>Fi<fld IX='0'>eld</fld>\n</Text></Shape>\
         <Shape ID='3' NameU='K' Type='Shape'><Cell N='BeginX' V='1'/><Cell N='BeginY' V='8'/>\
         <Cell N='EndX' V='6'/><Cell N='EndY' V='7'/><Cell N='ObjType' V='2'/>\
         <Section N='Geometry' IX='0'><Row T='MoveTo' IX='1'/><Row T='LineTo' IX='2'/></Section></Shape>\
         </Shapes><Connects><Connect FromSheet='3' FromCell='EndX' ToSheet='2' ToCell='Connections.Top.X'/></Connects>",
    );
    let doc = match read::read(&bytes) {
        Ok(i) => i.document,
        Err(e) => panic!("{e}"),
    };
    let pg = &doc.pages[0];
    assert_eq!(pg.shapes.len(), 3);

    // VSDX: positive bow = counter-clockwise from start to end -> bulges below the chord on screen.
    let arc = by_name(pg, "Arc");
    assert_eq!(arc.kind, ShapeKind::Path);
    let ab = arc.draw_paths().stroke.bounding_box();
    // chord at y = 10 - 2.5 = 7.5 in -> 190.5 mm; bow 0.5 in = 12.7 mm below
    assert!(near(ab.y0, 190.5, 0.05) && near(ab.y1, 203.2, 0.05), "{}..{}", ab.y0, ab.y1);

    let rel = by_name(pg, "Rel");
    assert_eq!(rel.kind, ShapeKind::Path);
    assert_eq!(rel.fill_color(), Color::rgb(0, 0, 255)); // palette index 4
    assert_eq!(rel.text, "Field");
    assert_eq!(rel.number("User.Gain"), 18.5);
    assert_eq!(rel.cell("User.Gain").map(|c| c.formula.as_str()), Some("18.5"));
    assert_eq!(rel.text_value("Prop.Part"), "LNA1");
    assert_eq!(rel.text_value("Prop.Part.Label"), "Part number");
    assert_eq!(rel.geometry.len(), 2);
    assert_eq!(rel.geometry[0].rows[2].kind, GeomRowType::CubicTo);
    assert_eq!(rel.geometry[1].rows[0].kind, GeomRowType::Ellipse);
    let paths = rel.draw_paths();
    let rb = paths.stroke.bounding_box();
    assert!(near(rb.x0, 127.0, TOL) && near(rb.x1, 177.8, TOL) && near(rb.y1, 127.0, TOL), "{rb:?}");
    let eb: Rect = paths.fill.bounding_box();
    assert!(eb.width() > 25.0 && near(eb.width(), 25.4, 0.1) && near(eb.height(), 12.7, 0.1), "{eb:?}");
    assert_eq!(
        rel.pass_through.get("vsdx.textXml").and_then(|v| v.as_str()),
        Some("<cp IX=\"0\"/>Fi<fld IX=\"0\">eld</fld>\n")
    );

    let k = by_name(pg, "K");
    assert!(k.is_connector());
    assert_eq!(k.ends[1].mode, GlueMode::Perimeter);
    assert_eq!(k.ends[1].target, Some(rel.id));
    assert!(near_pt(rel.connection_point_on_page(0), Point::new(152.4, 76.2), TOL));
    assert_eq!(k.ends[0].mode, GlueMode::Free);
    assert!(near_pt(k.ends[0].point, Point::new(25.4, 50.8), TOL));
}

#[test]
fn not_a_visio_file() {
    assert!(read::read_file(&fixture("does-not-exist.vsdx")).is_err_and(|e| !e.to_string().is_empty()));
    assert!(read::read(b"not a zip").is_err());
    // a ZIP that is not a VSDX package
    assert!(read::read(&package(&[("a.txt", "x".to_owned())])).is_err());
    assert!(is_visio_file(Path::new("x.VSDX")) && is_visio_file(Path::new("a/b.vssx")));
    assert!(!is_visio_file(Path::new("x.ldgt")));
}

#[test]
fn themed_import() {
    let imported = load("themed.vsdx");
    for w in &imported.warnings {
        let lw = w.to_lowercase();
        assert!(!lw.contains("theme") && !lw.contains("themed"), "{w}");
    }
    let doc = imported.document;
    let close = |c: Color, r: u8, g: u8, b: u8| c.r.abs_diff(r) <= 1 && c.g.abs_diff(g) <= 1 && c.b.abs_diff(b) <= 1;
    // expected values as evaluated by a VSDX editor (lDiagrams tests/data/scripts/make_themed_fixture.ps1)
    for n in ["ThemedRect", "ThemedCircle", "DrawnRect"] {
        let s = by_name(&doc.pages[0], n);
        assert!(close(s.fill_color(), 70, 114, 196), "{n} {}", s.fill_color());
        assert!(close(s.line_color(), 200, 200, 200), "{n} {}", s.line_color());
        assert!(near(s.line_weight(), 0.25 / 72.0 * 25.4, 1e-4), "{}", s.line_weight());
        assert!(close(s.text_color(), 254, 255, 255), "{n} {}", s.text_color());
    }
    let drawn = by_name(&doc.pages[0], "DrawnRect");
    assert_eq!(drawn.cell(names::FILL_FOREGND).map(|c| c.formula.as_str()), Some("THEMEVAL()")); // stays themed
    assert!(near(drawn.char_size(), 12.0, 1e-6));
    let local = by_name(&doc.pages[0], "LocalFill");
    assert_eq!(local.fill_color(), Color::rgb(255, 0, 0));
    assert!(near(local.line_weight(), 3.0 / 72.0 * 25.4, 1e-4));
    let conn = by_name(&doc.pages[0], "ThemedConn");
    assert!(conn.is_connector());
    assert!(close(conn.line_color(), 70, 114, 196), "{}", conn.line_color());
    assert!(near(conn.line_weight(), 1.0 / 72.0 * 25.4, 1e-4), "{}", conn.line_weight());
    assert!(conn.text_color().r.abs_diff(61) <= 2 && conn.text_color().b.abs_diff(172) <= 2, "{}", conn.text_color());
    assert!(near(conn.char_size(), 8.0, 1e-6));
    assert_eq!(conn.number(names::END_ARROW), 4.0); // from the theme's connector line style
    assert_eq!(conn.number(names::BEGIN_ARROW), 0.0);
}

#[test]
fn themed_formulas() {
    let mut doc = load("themed.vsdx").document;
    // formulas: evaluated at import and live afterwards
    let rect = by_name(&doc.pages[0], "ThemedRect");
    let rect_id = rect.id;
    assert!(near(rect.number("User.Double"), 3.0, 1e-9));
    assert!(near(rect.number("User.Other"), 2.5, 1e-9));
    assert_eq!(rect.text_value("User.Label"), "W=1.50");
    assert_eq!(rect.cell("User.Double").map(|c| c.formula.as_str()), Some("Width*2"));
    let circ_id = by_name(&doc.pages[0], "ThemedCircle").id;
    let mut engine = Engine::attach(&mut doc);
    assert!(engine.theme().is_valid());
    let page = &mut doc.pages[0];
    if let Some(s) = page.shape_mut(rect_id) {
        s.set_cell(names::WIDTH, Cell::new(2.0 * 25.4));
    }
    engine.cells_changed(page, &[(rect_id, names::WIDTH)]);
    let rect = by_name(page, "ThemedRect");
    assert!(near(rect.number("User.Double"), 4.0, 1e-9));
    assert_eq!(rect.text_value("User.Label"), "W=2.00");
    // a cross-shape reference follows the circle
    if let Some(s) = page.shape_mut(circ_id) {
        s.set_cell(names::WIDTH, Cell::new(25.4));
    }
    engine.cells_changed(page, &[(circ_id, names::WIDTH)]);
    assert!(near(by_name(page, "ThemedRect").number("User.Other"), 2.0, 1e-9));
}

#[test]
fn import_diagnostics() {
    // Every formula in the fixtures is either evaluated or deliberately kept (application-internal
    // functions, THEMEVAL with stored values): no diagnostics.
    for f in ["shapes.vsdx", "connectors.vsdx", "themed.vsdx"] {
        let mut doc = load(f).document;
        let engine = Engine::attach(&mut doc);
        let msgs: Vec<String> =
            engine.diagnostics().iter().map(|d| format!("{f}: {} = {} -> {}", d.cell, d.formula, d.message)).collect();
        assert!(msgs.is_empty(), "{}", msgs.join("\n"));
    }
}

/// A document read from a VSDX file survives the native `.diagcraft` format unchanged, pass-through
/// included.
#[test]
fn diagcraft_keeps_everything() {
    for f in ["shapes.vsdx", "connectors.vsdx", "themed.vsdx"] {
        let doc = load(f).document;
        assert!(doc.pass_through.contains_key("vsdx.parts"));
        let bytes = match diagcraft_io::diagcraft::write(&doc) {
            Ok(b) => b,
            Err(e) => panic!("{f}: {e}"),
        };
        let back = match diagcraft_io::diagcraft::read(&bytes) {
            Ok(d) => d,
            Err(e) => panic!("{f}: {e}"),
        };
        assert_eq!(back, doc, "{f}");
    }
}

/// Pictures: the media part of a `Foreign` shape travels with the shape; an EMF is recognised.
#[test]
fn foreign_picture() {
    // A minimal EMF: header record (type 1, 108 bytes, " EMF" at 40) and EOF record.
    let mut emf = vec![0u8; 108];
    emf[0] = 1;
    emf[4] = 108;
    emf[40..44].copy_from_slice(b" EMF");
    emf[44..48].copy_from_slice(&0x10000u32.to_le_bytes());
    emf[48..52].copy_from_slice(&128u32.to_le_bytes());
    emf[52..56].copy_from_slice(&2u32.to_le_bytes());
    emf.extend_from_slice(&[14, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 20, 0, 0, 0]);
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&emf);
    let bytes = synthetic(&format!(
        "<Shapes><Shape ID='1' NameU='Pic' Type='Foreign'><Cell N='PinX' V='2'/><Cell N='PinY' V='2'/>\
         <Cell N='Width' V='2'/><Cell N='Height' V='1'/>\
         <ForeignData ForeignType='EnhMetaFile'>{b64}</ForeignData></Shape>\
         <Shape ID='2' NameU='Ole' Type='Foreign'><ForeignData ForeignType='Object'/></Shape></Shapes>"
    ));
    let imported = match read::read(&bytes) {
        Ok(i) => i,
        Err(e) => panic!("{e}"),
    };
    let pg = &imported.document.pages[0];
    assert_eq!(pg.shapes.len(), 1);
    let pic = by_name(pg, "Pic");
    assert_eq!(pic.pass_through.get("ld.pictureFormat").and_then(|v| v.as_str()), Some("emf"));
    let data = pic.pass_through.get("ld.picture").and_then(|v| v.get("base64")).and_then(|v| v.as_str());
    assert_eq!(data, Some(b64.as_str()));
    assert!(imported.warnings.iter().any(|w| w.contains("OLE")));
}

/// Hostile input: deep group nesting is cut, cyclic style sheets terminate, huge NURBS are bounded.
#[test]
fn bounded_input() {
    let mut nested = String::new();
    for i in 0..100 {
        nested.push_str(&format!(
            "<Shape ID='{}' Type='Group'><Cell N='PinX' V='1'/><Cell N='PinY' V='1'/><Cell N='Width' V='1'/><Cell N='Height' V='1'/><Shapes>",
            i + 1
        ));
    }
    for _ in 0..100 {
        nested.push_str("</Shapes></Shape>");
    }
    let bytes = synthetic(&format!("<Shapes>{nested}</Shapes>"));
    let imported = match read::read(&bytes) {
        Ok(i) => i,
        Err(e) => panic!("{e}"),
    };
    assert!(imported.document.pages[0].shapes.len() <= 65);
    assert!(imported.warnings.iter().any(|w| w.contains("nested")));
}
