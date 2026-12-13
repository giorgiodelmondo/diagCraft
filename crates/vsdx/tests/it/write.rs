//! The VSDX writer without the reader: package structure, parts, cells and formulas written
//! (port of the writer cases of lDiagrams `tests/test_vsdx.cpp`), the pass-through parts written
//! back, pictures, groups, the `.vssx` stencil writer and deterministic output.

#![allow(clippy::unwrap_used, clippy::panic, reason = "test helpers fail loudly")]

use craft::opc::{Limits, Package};
use diagcraft_model::kurbo::{Point, Size, Vec2};
use diagcraft_model::{
    Cell, ConnectionPoint, Document, Endpoint, GeomRowType, GeometryRow, GeometrySection, GlueMode, Page, Shape,
    ShapeKind, names,
};
use diagcraft_vsdx::write::{write, write_file, write_stencil};
use serde_json::{Value, json};

pub fn open(bytes: &[u8]) -> Package {
    Package::open(bytes, &Limits::new(10_000, 1 << 28, 1 << 30)).unwrap()
}

pub fn part(pkg: &Package, name: &str) -> String {
    String::from_utf8(pkg.get(name).unwrap_or_else(|| panic!("missing part {name}")).to_vec()).unwrap()
}

pub fn row(kind: GeomRowType, x: f64, y: f64) -> GeometryRow {
    GeometryRow::new(kind, x, y)
}

pub fn row4(kind: GeomRowType, x: f64, y: f64, a: f64, b: f64, c: f64, d: f64) -> GeometryRow {
    GeometryRow::with_abcd(kind, x, y, a, b, c, d)
}

pub fn shape(kind: ShapeKind, pin: (f64, f64), size: (f64, f64)) -> Shape {
    Shape::create(kind, Point::new(pin.0, pin.1), Size::new(size.0, size.1))
}

fn cp(x: f64, y: f64, dx: f64, dy: f64) -> ConnectionPoint {
    ConnectionPoint { pos: Point::new(x, y), dir: Vec2::new(dx, dy), ..ConnectionPoint::default() }
}

fn glued(mode: GlueMode, target: &Shape, t: f64) -> Endpoint {
    Endpoint { mode, target: Some(target.id), t, ..Endpoint::default() }
}

/// A native document exercising every shape kind, geometry row type, glue mode and style.
pub fn native_doc() -> Document {
    let mut doc = Document::empty();
    let mut pg = Page::new("Native");
    pg.set_size(Size::new(297.0, 210.0));
    let mut rect = shape(ShapeKind::Rectangle, (50.0, 40.0), (40.0, 20.0));
    rect.text = "Rect".into();
    rect.set_value(names::FILL_FOREGND, "#ff8000");
    rect.set_value(names::LINE_COLOR, "#0000ff");
    rect.set_value(names::LINE_WEIGHT, 0.7);
    rect.set_value(names::CHAR_SIZE, 14.0);
    rect.set_value(names::CHAR_COLOR, "#008000");
    rect.set_value("User.Gain", 18.5);
    rect.set_value("Prop.Part", "LNA1");
    rect.set_value("Prop.Part.Label", "Part number");
    rect.connections = vec![cp(0.0, 10.0, -1.0, 0.0), cp(40.0, 10.0, 1.0, 0.0)];

    let mut ell = shape(ShapeKind::Ellipse, (150.0, 40.0), (30.0, 20.0));
    ell.set_value(names::ANGLE, 30.0);

    let mut dia = shape(ShapeKind::Diamond, (230.0, 40.0), (30.0, 30.0));
    dia.set_value(names::FLIP_X, 1);
    dia.text = "Line 1\nLine 2".into();

    let mut txt = shape(ShapeKind::Text, (50.0, 100.0), (40.0, 10.0));
    txt.text = "Just text & <markup>".into();

    let mut path = shape(ShapeKind::Path, (150.0, 110.0), (50.0, 40.0));
    let g0 = GeometrySection {
        rows: vec![
            row(GeomRowType::MoveTo, 0.0, 40.0),
            row(GeomRowType::LineTo, 20.0, 40.0),
            row4(GeomRowType::ArcTo, 30.0, 30.0, 4.0, 0.0, 0.0, 0.0),
            row4(GeomRowType::EllipticalArcTo, 50.0, 20.0, 45.0, 30.0, 0.3, 1.6),
            row4(GeomRowType::CubicTo, 40.0, 0.0, 50.0, 10.0, 45.0, 0.0),
            row4(GeomRowType::QuadTo, 10.0, 5.0, 25.0, -5.0, 0.0, 0.0),
            row(GeomRowType::LineTo, 0.0, 40.0),
        ],
        ..GeometrySection::default()
    };
    let mut g1 = GeometrySection { no_fill: true, ..GeometrySection::default() };
    let mut poly = row(GeomRowType::PolylineTo, 45.0, 35.0);
    poly.points = vec![Point::new(15.0, 25.0), Point::new(25.0, 35.0), Point::new(35.0, 25.0)];
    g1.rows = vec![row(GeomRowType::MoveTo, 5.0, 35.0), poly];
    let g2 = GeometrySection {
        rows: vec![row4(GeomRowType::Ellipse, 25.0, 20.0, 30.0, 20.0, 25.0, 15.0)],
        ..GeometrySection::default()
    };
    path.geometry = vec![g0, g1, g2];
    path.ref_size = Size::new(50.0, 40.0);
    path.set_value(names::FLIP_Y, 1);
    path.set_value(names::ANGLE, -15.0);
    path.connections = vec![cp(25.0, 0.0, 0.0, 0.0)];

    // a shape resized after its geometry was captured (geometry scaled by size / ref_size)
    let mut scaled = shape(ShapeKind::Path, (240.0, 110.0), (40.0, 20.0));
    scaled.geometry = vec![GeometrySection {
        rows: vec![
            row(GeomRowType::MoveTo, 0.0, 10.0),
            row(GeomRowType::LineTo, 10.0, 0.0),
            row(GeomRowType::LineTo, 20.0, 10.0),
            row(GeomRowType::LineTo, 0.0, 10.0),
        ],
        ..GeometrySection::default()
    }];
    scaled.ref_size = Size::new(20.0, 10.0);

    let mut c1 = shape(ShapeKind::Connector, (0.0, 0.0), (10.0, 10.0));
    c1.ends = [glued(GlueMode::Dynamic, &rect, 0.0), glued(GlueMode::Dynamic, &ell, 0.0)];
    let mut c2 = shape(ShapeKind::Connector, (0.0, 0.0), (10.0, 10.0));
    c2.ends = [glued(GlueMode::Perimeter, &rect, 0.37), glued(GlueMode::Perimeter, &dia, 0.8)];
    c2.set_value(names::BEGIN_ARROW, 4);
    c2.set_value(names::LINE_COLOR, "#c00000");
    let mut c3 = shape(ShapeKind::Connector, (0.0, 0.0), (10.0, 10.0));
    c3.ends = [Endpoint::free(Point::new(20.0, 180.0)), glued(GlueMode::Perimeter, &ell, 0.1)];
    c3.set_value(names::ROUTE_STYLE, "straight");

    pg.shapes = vec![rect, ell, dia, txt, path, scaled, c1, c2, c3];
    doc.pages.push(pg);

    let mut p2 = Page::new("Second");
    p2.set_size(Size::new(210.0, 297.0));
    let mut r2 = shape(ShapeKind::Rectangle, (105.0, 100.0), (60.0, 30.0));
    r2.text = "Page two".into();
    p2.shapes.push(r2);
    doc.pages.push(p2);
    doc
}

/// The two shapes of writerFormulasSurvive: geometry, connection point and cell formulas.
pub fn formulas_doc() -> Document {
    let mut doc = Document::empty();
    let mut pg = Page::new("F");
    let mut a = shape(ShapeKind::Path, (60.0, 60.0), (50.8, 25.4)); // 2 x 1 in
    a.set_value("Visio.ID", 1);
    a.set_value("Visio.NameU", "Inset");
    let mut rows = vec![
        row(GeomRowType::MoveTo, 0.0, 25.4),
        row(GeomRowType::LineTo, 44.45, 25.4),
        row(GeomRowType::LineTo, 44.45, 0.0),
        row(GeomRowType::LineTo, 0.0, 0.0),
        row(GeomRowType::LineTo, 0.0, 25.4),
    ];
    rows[1].formulas.insert("X".into(), "Width-0.25 in".into());
    rows[2].formulas.insert("X".into(), "Geometry1.X2".into());
    a.geometry = vec![GeometrySection { rows, ..GeometrySection::default() }];
    a.ref_size = a.size();
    let mut point = cp(50.8 - 2.54, 12.7, 0.0, 0.0);
    point.formulas.insert("X".into(), "Width-0.1 in".into());
    a.connections = vec![point];
    a.set_cell("User.Half", Cell::with_formula(1.0, "Width/2"));
    a.set_cell("Prop.Label", Cell::with_formula("W=2.00", "\"W=\"&FORMAT(Width,\"0.00\")"));
    let mut b = shape(ShapeKind::Rectangle, (160.0, 60.0), (25.4, 25.4));
    b.set_value("Visio.ID", 2);
    b.set_value("Visio.NameU", "Follower");
    b.set_cell(names::HEIGHT, Cell::with_formula(25.4, "Sheet.1!Height*2"));
    b.set_cell("User.Ref", Cell::with_formula(4.0, "Sheet.1!Width*2"));
    b.set_cell(names::FILL_FOREGND, Cell::with_formula("#ff0000", "RGB(255,0,0)"));
    pg.shapes = vec![a, b];
    doc.pages.push(pg);
    doc
}

/// writerGeometryRows: one shape per row type, plain / rotated and flipped / resized
/// non-uniformly.
pub fn geometry_rows_doc() -> Document {
    let mut doc = Document::empty();
    let mut pg = Page::new("Rows");
    pg.set_size(Size::new(420.0, 297.0));
    let mut poly = row(GeomRowType::PolylineTo, 40.0, 30.0);
    poly.points = vec![Point::new(10.0, 0.0), Point::new(20.0, 30.0), Point::new(30.0, 0.0)];
    let mv = || row(GeomRowType::MoveTo, 0.0, 30.0);
    let variants = vec![
        vec![mv(), row4(GeomRowType::ArcTo, 40.0, 30.0, 8.0, 0.0, 0.0, 0.0)],
        vec![mv(), row4(GeomRowType::ArcTo, 40.0, 30.0, -8.0, 0.0, 0.0, 0.0)],
        vec![mv(), row4(GeomRowType::EllipticalArcTo, 40.0, 30.0, 20.0, 10.0, 0.0, 2.0)],
        vec![mv(), row4(GeomRowType::EllipticalArcTo, 40.0, 30.0, 20.0, 10.0, 0.4, 1.6)],
        vec![mv(), row4(GeomRowType::CubicTo, 40.0, 30.0, 10.0, 0.0, 30.0, 0.0)],
        vec![mv(), row4(GeomRowType::QuadTo, 40.0, 30.0, 20.0, -10.0, 0.0, 0.0)],
        vec![row4(GeomRowType::Ellipse, 20.0, 15.0, 40.0, 20.0, 15.0, 5.0)],
        vec![mv(), poly],
    ];
    for (i, rows) in variants.into_iter().enumerate() {
        for v in 0..3 {
            let mut s = shape(ShapeKind::Path, (30.0 + 50.0 * i as f64, 40.0 + 80.0 * f64::from(v)), (40.0, 30.0));
            s.geometry = vec![GeometrySection { no_fill: true, rows: rows.clone(), ..GeometrySection::default() }];
            s.ref_size = Size::new(40.0, 30.0);
            if v == 1 {
                s.set_value(names::ANGLE, 25.0);
                s.set_value(names::FLIP_X, 1);
            } else if v == 2 {
                s.set_size(Size::new(60.0, 20.0)); // non-uniform scale of the captured geometry
            }
            pg.shapes.push(s);
        }
    }
    doc.pages.push(pg);
    doc
}

/// autoSizeRoundTrip: page 1 grown by Auto Size to 2x2 tiles (origin above the base tile),
/// page 2 fixed.
pub fn auto_size_doc() -> Document {
    let mut doc = Document::default();
    let p1 = &mut doc.pages[0];
    p1.shapes.push(shape(ShapeKind::Rectangle, (400.0, 100.0), (20.0, 10.0)));
    p1.shapes.push(shape(ShapeKind::Ellipse, (100.0, -50.0), (20.0, 20.0)));
    p1.update_auto_size(&|_| None);
    assert_eq!(p1.rect(), diagcraft_model::kurbo::Rect::new(0.0, -210.0, 594.0, 210.0));
    let mut p2 = Page::new("Fixed");
    p2.auto_size = false;
    p2.set_size(Size::new(210.0, 297.0));
    doc.pages.push(p2);
    doc
}

fn assert_well_formed(pkg: &Package) {
    for name in pkg.names() {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let bytes = pkg.get(name).unwrap();
            craft::xml::parse(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}

/// Every relationship target exists, every part has a content type.
fn assert_consistent(pkg: &Package) {
    let ct = pkg.content_types();
    let names: Vec<String> = pkg.names().map(str::to_owned).collect();
    for name in &names {
        assert!(ct.of(name).is_some(), "{name} has no content type");
        let source = if name == "_rels/.rels" {
            Some(String::new())
        } else {
            name.strip_suffix(".rels").map(|n| n.replace("_rels/", ""))
        };
        if let Some(source) = source {
            for r in pkg.rels(&source).list.iter().filter(|r| !r.external) {
                assert!(pkg.get(&r.target).is_some(), "{name} -> {} missing", r.target);
            }
        }
    }
}

#[test]
fn writer_package_structure() {
    let (bytes, warnings) = write(&native_doc()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let pkg = open(&bytes);
    let d = pkg.rels("").first("http://schemas.microsoft.com/visio/2010/relationships/document").cloned().unwrap();
    assert_eq!(d.target, "visio/document.xml");
    assert_eq!(pkg.content_types().of(&d.target), Some("application/vnd.ms-visio.drawing.main+xml"));
    assert!(
        pkg.rels("").first("core-properties").is_some()
            || pkg.rels("").list.iter().any(|r| r.ty.ends_with("/core-properties"))
    );
    assert!(pkg.rels("").list.iter().any(|r| r.ty.ends_with("/extended-properties")));
    let doc_rels = pkg.rels(&d.target);
    let pages = doc_rels.list.iter().find(|r| r.ty.ends_with("/pages")).unwrap();
    assert_eq!(pkg.content_types().of(&pages.target), Some("application/vnd.ms-visio.pages+xml"));
    assert!(doc_rels.list.iter().any(|r| r.ty.ends_with("/windows") && pkg.get(&r.target).is_some()));
    let page_rels = pkg.rels(&pages.target);
    assert_eq!(page_rels.list.len(), 2);
    for r in &page_rels.list {
        assert_eq!(pkg.content_types().of(&r.target), Some("application/vnd.ms-visio.page+xml"));
    }
    assert_well_formed(&pkg);
    assert_consistent(&pkg);

    // glue: dynamic -> PinX, perimeter -> generated Connection row with relative formulas
    let page1 = part(&pkg, "visio/pages/page1.xml");
    assert!(page1.contains("ToCell=\"PinX\""));
    assert!(page1.contains("ToCell=\"Connections.X3\"")); // rect: 2 own points + generated
    assert!(page1.contains("PAR(PNT(Sheet.1!Connections.X3,Sheet.1!Connections.Y3))"));
    assert!(page1.contains("_WALKGLUE(BegTrigger,EndTrigger,WalkPreference)"));
    assert!(page1.contains("F=\"Width*"));
    assert!(page1.contains("N=\"ObjType\" V=\"2\""));
    // DiagCraft glue tags and shape kinds
    for tag in ["ldPerimBeginT", "ldPerimEndT", "ldGenConnRows", "ldKind"] {
        assert!(page1.contains(&format!("N=\"{tag}\"")), "{tag}");
    }
    assert!(page1.contains("<Text>Just text &amp; &lt;markup&gt;</Text>"));
    assert!(page1.contains("<Cell N=\"Value\" V=\"Diamond\" U=\"STR\" F=\"&quot;Diamond&quot;\"/>"));
    // the document part and the required elements
    let document = part(&pkg, "visio/document.xml");
    for el in ["<DocumentSettings", "<FaceNames>", "<StyleSheets>", "<StyleSheet ID='0'", "<DocumentSheet"] {
        assert!(document.contains(el), "{el}");
    }
    let pages_xml = part(&pkg, "visio/pages/pages.xml");
    assert!(pages_xml.contains("NameU=\"Native\"") && pages_xml.contains("NameU=\"Second\""));
    assert!(pages_xml.contains("<Cell N=\"PageWidth\" V=\"11.692913385826772\" U=\"MM\"/>"));
}

#[test]
fn writer_cells_and_sections() {
    let (bytes, _) = write(&native_doc()).unwrap();
    let page1 = part(&open(&bytes), "visio/pages/page1.xml");
    // the rectangle: box, colours, line weight, text size / colour, User and Property rows
    assert!(page1.contains("<Cell N=\"PinX\" V=\"1.968503937007874\"/>"));
    assert!(page1.contains("<Cell N=\"LocPinX\" V=\"0.7874015748031497\" F=\"Width*0.5\"/>"));
    assert!(page1.contains("<Cell N=\"FillForegnd\" V=\"#ff8000\"/>"));
    assert!(page1.contains("<Cell N=\"LineColor\" V=\"#0000ff\"/>"));
    assert!(page1.contains("<Cell N=\"Size\" V=\"0.19444444444444445\" U=\"PT\"/>"));
    assert!(page1.contains("<Row N=\"Gain\"><Cell N=\"Prompt\" V=\"\"/><Cell N=\"Value\" V=\"18.5\"/></Row>"));
    assert!(page1.contains(
        "<Row N=\"Part\"><Cell N=\"Label\" V=\"Part number\"/><Cell N=\"Type\" V=\"0\"/><Cell N=\"Value\" V=\"LNA1\" U=\"STR\" F=\"&quot;LNA1&quot;\"/></Row>"
    ));
    // the ellipse: 30 degrees clockwise -> -pi/6
    assert!(page1.contains("<Cell N=\"Angle\" V=\"-0.5235987755982988\"/>"));
    // every geometry row type
    for t in ["MoveTo", "LineTo", "ArcTo", "EllipticalArcTo", "RelCubBezTo", "RelQuadBezTo", "PolylineTo", "Ellipse"] {
        assert!(page1.contains(&format!("T=\"{t}\"")), "{t}");
    }
    assert!(page1.contains("POLYLINE(0, 0, "));
    // a straight connector
    assert!(page1.contains("<Cell N=\"ShapeRouteStyle\" V=\"2\"/>"));
}

#[test]
fn writer_formulas_written() {
    let (bytes, warnings) = write(&formulas_doc()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page1 = part(&open(&bytes), "visio/pages/page1.xml");
    assert!(page1.contains("F=\"Width-0.25 in\""));
    assert!(page1.contains("F=\"Geometry1.X2\""));
    assert!(page1.contains("F=\"Sheet.1!Width*2\""));
    assert!(page1.contains("F=\"Sheet.1!Height*2\""));
    assert!(page1.contains("F=\"Width-0.1 in\""));
    assert!(page1.contains("F=\"RGB(255,0,0)\""));
    assert!(page1.contains("F=\"&quot;W=&quot;&amp;FORMAT(Width,&quot;0.00&quot;)\""));
    // imported ids and names are kept
    assert!(page1.contains("<Shape ID=\"1\" NameU=\"Inset\" Name=\"Inset\" Type=\"Shape\""));
    assert!(page1.contains("<Shape ID=\"2\" NameU=\"Follower\""));
}

#[test]
fn writer_geometry_rows_written() {
    let (bytes, warnings) = write(&geometry_rows_doc()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let pkg = open(&bytes);
    assert_well_formed(&pkg);
    let page1 = part(&pkg, "visio/pages/page1.xml");
    // the non-uniformly resized arc is written as an elliptical arc (24 shapes)
    assert_eq!(page1.matches("<Shape ").count(), 24);
    assert_eq!(page1.matches("T=\"ArcTo\"").count(), 4);
    assert_eq!(page1.matches("T=\"EllipticalArcTo\"").count(), 8);
}

#[test]
fn auto_size_written() {
    let (bytes, _) = write(&auto_size_doc()).unwrap();
    let pages = part(&open(&bytes), "visio/pages/pages.xml");
    // DrawingResizeType: 1 = automatic, 2 = fixed; the base tile in User rows
    assert!(pages.contains("N=\"DrawingResizeType\" V=\"1\""));
    assert!(pages.contains("N=\"DrawingResizeType\" V=\"2\""));
    assert!(pages.contains(
        "<Row N=\"ldTileWidth\"><Cell N=\"Prompt\" V=\"\"/><Cell N=\"Value\" V=\"11.692913385826772\" U=\"MM\"/></Row>"
    ));
    // the grown page is 594 x 420 mm, rebased at (0, 0): the ellipse sits 160 mm below the top
    let page1 = part(&open(&bytes), "visio/pages/page1.xml");
    assert!(pages.contains("<Cell N=\"PageHeight\" V=\"16.535433070866144\" U=\"MM\"/>"));
    let pin_y = (420.0 - 160.0) / 25.4;
    assert!(page1.contains(&format!("<Cell N=\"PinY\" V=\"{pin_y}\"/>")), "{pin_y}");
}

#[test]
fn writer_text_markup_replayed() {
    let mut doc = Document::default();
    let mut s = shape(ShapeKind::Rectangle, (50.0, 50.0), (40.0, 20.0));
    s.text = "Hello world".into();
    s.pass_through.insert("vsdx.text".into(), json!("Hello world"));
    s.pass_through.insert("vsdx.textXml".into(), json!("<cp IX=\"0\"/>Hello <cp IX=\"1\"/>world\n"));
    s.pass_through.insert(
        "vsdx.sections".into(),
        json!("<Sections><Section N=\"Character\"><Row IX=\"0\"><Cell N=\"Font\" V=\"Arial\"/></Row><Row IX=\"1\"><Cell N=\"Style\" V=\"1\"/></Row></Section><Section N=\"Paragraph\"><Row IX=\"0\"><Cell N=\"HorzAlign\" V=\"0\"/></Row></Section></Sections>"),
    );
    doc.pages[0].shapes.push(s.clone());
    let (bytes, _) = write(&doc).unwrap();
    let page1 = part(&open(&bytes), "visio/pages/page1.xml");
    // unchanged text keeps its runs, and the pass-through sections are written back
    assert!(page1.contains("<Text><cp IX=\"0\"/>Hello <cp IX=\"1\"/>world\n</Text>"), "{page1}");
    assert!(page1.contains("<Row IX=\"1\"><Cell N=\"Style\" V=\"1\"/></Row>"));
    assert!(page1.contains("N=\"Paragraph\""));
    assert!(page1.contains("<Cell N=\"Font\" V=\"Arial\"/>"));
    // edited text is written plain
    doc.pages[0].shapes[0].text = "Changed".into();
    let (bytes, _) = write(&doc).unwrap();
    let page1 = part(&open(&bytes), "visio/pages/page1.xml");
    assert!(page1.contains("<Text>Changed</Text>"));
}

fn b64(bytes: &[u8]) -> Value {
    use base64::Engine;
    json!({ "base64": base64::engine::general_purpose::STANDARD.encode(bytes) })
}

/// A document as the reader leaves it: kept document part, theme, custom properties, a VBA
/// project, page sheet and shape pass-through.
fn imported_doc() -> Document {
    let mut doc = Document::default();
    let document = "<?xml version='1.0' encoding='utf-8' ?><VisioDocument xmlns='http://schemas.microsoft.com/office/visio/2012/main'><DocumentSettings TopPage='3'/><FaceNames><FaceName NameU='Calibri'/></FaceNames><StyleSheets/></VisioDocument>";
    let pt = &mut doc.pass_through;
    pt.insert("vsdx.document".into(), json!("visio/document.xml"));
    pt.insert("vsdx.documentXml".into(), b64(document.as_bytes()));
    pt.insert(
        "vsdx.parts".into(),
        json!({
            "visio/theme/theme1.xml": b64(b"<a:theme xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main' name='T'/>"),
            "docProps/custom.xml": b64(b"<Properties xmlns='http://schemas.openxmlformats.org/officeDocument/2006/custom-properties'/>"),
            "visio/vbaProject.bin": b64(&[1, 2, 3]),
        }),
    );
    pt.insert(
        "vsdx.contentTypes".into(),
        json!({
            "visio/theme/theme1.xml": "application/vnd.openxmlformats-officedocument.theme+xml",
            "docProps/custom.xml": "application/vnd.openxmlformats-officedocument.custom-properties+xml",
            "visio/vbaProject.bin": "application/vnd.ms-office.vbaProject",
        }),
    );
    pt.insert(
        "vsdx.docRels".into(),
        json!([
            { "type": "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme", "target": "visio/theme/theme1.xml" },
            { "type": "http://schemas.microsoft.com/visio/2010/relationships/vbaProject", "target": "visio/vbaProject.bin" },
        ]),
    );
    pt.insert(
        "vsdx.packageRels".into(),
        json!([{ "type": "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties", "target": "docProps/custom.xml" }]),
    );
    let page = &mut doc.pages[0];
    page.pass_through.insert(
        "vsdx.pageSheet".into(),
        json!("<PageSheet LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\"><Cell N=\"PageWidth\" V=\"11\" U=\"IN\"/><Cell N=\"PageScale\" V=\"1\" U=\"IN_F\"/><Section N=\"User\"><Row N=\"Mine\"><Cell N=\"Value\" V=\"3\"/></Row></Section></PageSheet>"),
    );
    let mut s = shape(ShapeKind::Rectangle, (50.0, 50.0), (40.0, 20.0));
    s.set_value("Visio.ID", 7);
    s.set_value("Visio.NameU", "Box");
    s.set_value("Rounding", 0.1);
    s.set_value(diagcraft_model::text::CHAR_FONT, "Consolas");
    s.pass_through.insert("vsdx.cells".into(), json!("Rounding"));
    s.pass_through.insert("vsdx.styles".into(), json!("3,4,5"));
    page.shapes.push(s);
    let mut twin = shape(ShapeKind::Rectangle, (150.0, 50.0), (40.0, 20.0));
    twin.set_value("Visio.ID", 9);
    twin.set_value("Visio.NameU", "Box");
    page.shapes.push(twin);
    doc
}

#[test]
fn writer_pass_through_parts() {
    let (bytes, warnings) = write(&imported_doc()).unwrap();
    assert_eq!(warnings, ["Macros (VBA project) cannot be stored in a .vsdx drawing and were not saved."]);
    let pkg = open(&bytes);
    assert_well_formed(&pkg);
    assert_consistent(&pkg);
    assert_eq!(
        part(&pkg, "visio/theme/theme1.xml"),
        "<a:theme xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main' name='T'/>"
    );
    assert!(pkg.get("visio/vbaProject.bin").is_none());
    let doc_rels = pkg.rels("visio/document.xml");
    assert!(doc_rels.list.iter().any(|r| r.ty.ends_with("/theme") && r.target == "visio/theme/theme1.xml"));
    assert!(!doc_rels.list.iter().any(|r| r.ty.ends_with("/vbaProject")));
    assert!(
        pkg.rels("").list.iter().any(|r| r.ty.ends_with("/custom-properties") && r.target == "docProps/custom.xml")
    );
    assert_eq!(
        pkg.content_types().of("visio/theme/theme1.xml"),
        Some("application/vnd.openxmlformats-officedocument.theme+xml")
    );
    // the kept document part: TopPage renumbered, the font chosen in DiagCraft listed
    let document = part(&pkg, "visio/document.xml");
    assert!(document.contains("TopPage='0'"));
    assert!(document.contains("<FaceName NameU='Calibri'/><FaceName NameU='Consolas'/></FaceNames>"));
    // the kept page sheet: its unit and rows, size and Auto Size from the model
    let pages = part(&pkg, "visio/pages/pages.xml");
    assert!(pages.contains("<Cell N=\"PageWidth\" V=\"11.692913385826772\" U=\"IN\"/>"));
    assert!(pages.contains("<Row N=\"Mine\">"));
    // kept cells, style ids, ids and unique names
    let page1 = part(&pkg, "visio/pages/page1.xml");
    assert!(page1.contains(
        "<Shape ID=\"7\" NameU=\"Box\" Name=\"Box\" Type=\"Shape\" LineStyle=\"3\" FillStyle=\"4\" TextStyle=\"5\">"
    ));
    assert!(page1.contains("<Shape ID=\"9\" NameU=\"Box.9\""));
    assert!(page1.contains("<Cell N=\"Rounding\" V=\"0.1\"/>"));
    assert!(page1.contains("<Cell N=\"Font\" V=\"Consolas\"/>"));
}

#[test]
fn writer_reports_unexported_cells() {
    let mut doc = Document::default();
    let mut s = shape(ShapeKind::Rectangle, (50.0, 50.0), (40.0, 20.0));
    s.set_value("NotAVisioCell", 1);
    doc.pages[0].shapes.push(s);
    let (_, warnings) = write(&doc).unwrap();
    assert_eq!(warnings, ["Cells without a Visio equivalent (e.g. \"NotAVisioCell\") were not exported."]);
}

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D,
    0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

pub fn picture_doc() -> Document {
    let mut doc = Document::default();
    let mut s = shape(ShapeKind::Rectangle, (50.0, 50.0), (40.0, 20.0));
    s.set_value(names::LOCK_ASPECT, 1);
    s.set_value(names::FILL_PATTERN, 0);
    s.pass_through.insert("ld.picture".into(), b64(PNG_1X1));
    s.pass_through.insert("ld.pictureFormat".into(), json!("png"));
    doc.pages[0].shapes.push(s);
    doc
}

#[test]
fn writer_pictures() {
    let (bytes, warnings) = write(&picture_doc()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let pkg = open(&bytes);
    assert_consistent(&pkg);
    assert_eq!(pkg.get("visio/media/image1.png"), Some(PNG_1X1));
    let rels = pkg.rels("visio/pages/page1.xml");
    let r = rels.list.iter().find(|r| r.ty.ends_with("/image")).unwrap();
    assert_eq!(r.target, "visio/media/image1.png");
    let page1 = part(&pkg, "visio/pages/page1.xml");
    assert!(page1.contains("Type=\"Foreign\""));
    assert!(page1.contains(&format!(
        "<ForeignData ForeignType=\"Bitmap\" CompressionType=\"PNG\"><Rel r:id=\"{}\"/></ForeignData>",
        r.id
    )));
    assert!(page1.contains(&format!("<Cell N=\"ImgWidth\" V=\"{}\" F=\"Width*1\"/>", 40.0 / 25.4)));
    assert!(page1.contains("<Cell N=\"LockAspect\" V=\"1\"/>"));
}

pub fn group_doc() -> Document {
    let mut doc = Document::default();
    let mut g = shape(ShapeKind::Group, (100.0, 100.0), (60.0, 40.0));
    g.set_value(names::ANGLE, 90.0);
    g.set_value(names::FILL_PATTERN, 0);
    g.set_value(names::LINE_PATTERN, 0);
    let mut a = shape(ShapeKind::Rectangle, (80.0, 100.0), (20.0, 40.0));
    a.set_value(names::GROUP_ID, g.id.to_string());
    let mut b = shape(ShapeKind::Ellipse, (120.0, 100.0), (20.0, 40.0));
    b.set_value(names::GROUP_ID, g.id.to_string());
    b.set_value(names::ANGLE, 90.0);
    doc.pages[0].shapes = vec![g, a, b];
    doc
}

#[test]
fn writer_groups_nest_members() {
    let (bytes, warnings) = write(&group_doc()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page1 = part(&open(&bytes), "visio/pages/page1.xml");
    let root = craft::xml::parse(page1.as_bytes()).unwrap();
    let shapes = root.child("Shapes").unwrap();
    let top: Vec<_> = shapes.children("Shape").collect();
    assert_eq!(top.len(), 1);
    assert_eq!(top[0].attr("Type"), Some("Group"));
    let members: Vec<_> = top[0].child("Shapes").unwrap().children("Shape").collect();
    assert_eq!(members.len(), 2);
    let cell = |s: &craft::xml::El, n: &str| -> f64 {
        s.children("Cell").find(|c| c.attr("N") == Some(n)).and_then(|c| c.attr_f64("V")).unwrap()
    };
    // the second member is not rotated relative to the group (both turned 90 degrees)
    assert!(cell(members[1], "Angle").abs() < 1e-12);
    // the first one is turned back by -90 degrees relative to the group
    assert!((cell(members[0], "Angle") - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
}

#[test]
fn writer_output_is_deterministic() {
    let doc = native_doc();
    assert_eq!(write(&doc).unwrap().0, write(&doc).unwrap().0);
}

#[test]
fn write_file_is_atomic_and_titled() {
    let dir = std::env::temp_dir().join(format!("diagcraft-vsdx-write-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("My drawing.vsdx");
    std::fs::write(&path, b"old").unwrap();
    let warnings = write_file(&native_doc(), &path).unwrap();
    assert!(warnings.is_empty());
    let bytes = std::fs::read(&path).unwrap();
    let core = part(&open(&bytes), "docProps/core.xml");
    assert!(core.contains("<dc:title>My drawing</dc:title>"));
    let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

pub fn stencil_masters() -> Vec<(String, Page)> {
    let native = native_doc();
    let mut a = Page::new("Box");
    a.set_size(Size::new(40.0, 20.0));
    let mut r = shape(ShapeKind::Rectangle, (20.0, 10.0), (40.0, 20.0));
    r.text = "Box".into();
    r.connections = vec![cp(0.0, 10.0, -1.0, 0.0)];
    a.shapes.push(r);
    let mut b = Page::new("Curve");
    b.set_size(Size::new(50.0, 40.0));
    let mut path = native.pages[0].shapes[4].clone();
    path.set_pin(Point::new(25.0, 20.0));
    path.set_value(names::ANGLE, 0.0);
    b.shapes.push(path);
    vec![("Box".into(), a), ("Curve".into(), b), ("Box".into(), Page::new("Empty"))]
}

#[test]
fn stencil_package_structure() {
    let masters = stencil_masters();
    let refs: Vec<(&str, &Page)> = masters.iter().map(|(n, p)| (n.as_str(), p)).collect();
    let bytes = write_stencil(&refs).unwrap();
    assert_eq!(bytes, write_stencil(&refs).unwrap());
    let pkg = open(&bytes);
    assert_well_formed(&pkg);
    assert_consistent(&pkg);
    assert_eq!(pkg.content_types().of("visio/document.xml"), Some("application/vnd.ms-visio.stencil.main+xml"));
    let doc_rels = pkg.rels("visio/document.xml");
    let masters_rel = doc_rels.list.iter().find(|r| r.ty.ends_with("/masters")).unwrap();
    assert_eq!(masters_rel.target, "visio/masters/masters.xml");
    assert_eq!(pkg.content_types().of(&masters_rel.target), Some("application/vnd.ms-visio.masters+xml"));
    let master_rels = pkg.rels(&masters_rel.target);
    assert_eq!(master_rels.list.len(), 3);
    for r in &master_rels.list {
        assert_eq!(pkg.content_types().of(&r.target), Some("application/vnd.ms-visio.master+xml"));
    }
    let masters_xml = part(&pkg, "visio/masters/masters.xml");
    let root = craft::xml::parse(masters_xml.as_bytes()).unwrap();
    let names: Vec<_> = root.children("Master").map(|m| m.attr("NameU").unwrap_or_default().to_owned()).collect();
    assert_eq!(names, ["Box", "Curve", "Box.2"]);
    for m in root.children("Master") {
        let rid = m.child("Rel").and_then(|r| r.attr("r:id")).unwrap();
        assert!(master_rels.by_id(rid).is_some());
        assert!(m.child("PageSheet").is_some());
    }
    let master1 = part(&pkg, "visio/masters/master1.xml");
    assert!(master1.starts_with("<?xml") && master1.contains("<MasterContents"));
    assert!(master1.contains("<Text>Box</Text>"));
    assert!(part(&pkg, "visio/masters/master2.xml").contains("T=\"EllipticalArcTo\""));
}
