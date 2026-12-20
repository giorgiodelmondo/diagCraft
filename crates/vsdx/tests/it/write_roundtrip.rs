//! Writer round trips through the reader (port of writerNativeRoundTrip, writerFixtureRoundTrip,
//! writerTextMarkupAndSections, writerFormulasSurvive, writerGeometryRows and autoSizeRoundTrip of
//! lDiagrams `tests/test_vsdx.cpp`), plus pictures, groups and stencils read back.

#![allow(clippy::unwrap_used, clippy::panic, reason = "test helpers fail loudly")]

use crate::write::{
    auto_size_doc, formulas_doc, geometry_rows_doc, group_doc, native_doc, open, part, picture_doc, stencil_masters,
};
use diagcraft_formula::Engine;
use diagcraft_model::kurbo::{BezPath, Point, Rect, Size};
use diagcraft_model::{Cell, Document, GlueMode, Page, Shape, ShapeKind, names, resolve_endpoint};
use diagcraft_vsdx::read::{read, read_stencil};
use diagcraft_vsdx::tags;
use diagcraft_vsdx::write::{write, write_stencil};

fn data(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)).unwrap()
}

fn near(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

fn near_pt(a: Point, b: Point, eps: f64) -> bool {
    near(a.x, b.x, eps) && near(a.y, b.y, eps)
}

fn polylines(p: &BezPath) -> Vec<Vec<Point>> {
    let mut out: Vec<Vec<Point>> = Vec::new();
    diagcraft_model::kurbo::flatten(p.iter(), 0.001, |el| match el {
        diagcraft_model::kurbo::PathEl::MoveTo(q) => out.push(vec![q]),
        diagcraft_model::kurbo::PathEl::LineTo(q) => {
            if let Some(last) = out.last_mut() {
                last.push(q);
            }
        }
        diagcraft_model::kurbo::PathEl::ClosePath => {
            if let Some(last) = out.last_mut()
                && let Some(&first) = last.first()
            {
                last.push(first);
            }
        }
        _ => {}
    });
    out
}

fn dist_to_polys(polys: &[Vec<Point>], p: Point) -> f64 {
    let mut best = f64::MAX;
    for poly in polys {
        if poly.len() == 1 {
            best = best.min((poly[0] - p).hypot());
        }
        for w in poly.windows(2) {
            let (a, b) = (w[0], w[1]);
            let ab = b - a;
            let len2 = ab.hypot2();
            let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
            best = best.min((a + ab * t - p).hypot());
        }
    }
    best
}

/// Max distance between the flattened paths, both ways.
fn path_distance(a: &BezPath, b: &BezPath) -> f64 {
    let (pa, pb) = (polylines(a), polylines(b));
    if pa.is_empty() && pb.is_empty() {
        return 0.0;
    }
    if pa.is_empty() || pb.is_empty() {
        return 1e9;
    }
    let one_way =
        |x: &[Vec<Point>], y: &[Vec<Point>]| x.iter().flatten().map(|&p| dist_to_polys(y, p)).fold(0.0_f64, f64::max);
    one_way(&pa, &pb).max(one_way(&pb, &pa))
}

fn describe(s: &Shape) -> String {
    format!("{:?} '{}' {}", s.kind, s.text, s.text_value("Visio.NameU"))
}

fn index_of(p: &Page, id: Option<diagcraft_model::ShapeId>) -> Option<usize> {
    id.and_then(|id| p.index_of(id))
}

fn compare_common(sa: &Shape, sb: &Shape, what: &str) {
    assert_eq!(sb.kind, sa.kind, "{what} -> {}", describe(sb));
    assert_eq!(sb.text, sa.text, "{what}");
    assert_eq!(sb.line_color(), sa.line_color(), "{what}");
    assert!(near(sb.line_weight(), sa.line_weight(), 1e-6), "{what}");
    for n in [names::LINE_PATTERN, names::BEGIN_ARROW, names::END_ARROW] {
        let fb = if n == names::LINE_PATTERN { 1.0 } else { 0.0 };
        assert_eq!(sb.number_or(n, fb), sa.number_or(n, fb), "{what} {n}");
    }
    assert!(near(sb.char_size(), sa.char_size(), 1e-6), "{what}");
    assert_eq!(sb.text_color(), sa.text_color(), "{what}");
    for (key, c) in &sa.cells {
        if !key.starts_with("User.") && !key.starts_with("Prop.") {
            continue;
        }
        let b = sb.value(key).unwrap_or_else(|| panic!("{what} missing {key}"));
        assert_eq!(b.to_text(), c.value.to_text(), "{what} {key}");
    }
}

fn compare_connector(pa: &Page, pb: &Page, sa: &Shape, sb: &Shape, what: &str, exact_glue: bool) {
    assert_eq!(sb.text_value(names::ROUTE_STYLE), sa.text_value(names::ROUTE_STYLE), "{what}");
    for w in 0..2 {
        let (ea, eb) = (&sa.ends[w], &sb.ends[w]);
        assert_eq!(eb.mode, ea.mode, "{what} end {w} mode");
        if ea.mode == GlueMode::Free {
            assert!(near_pt(eb.point, ea.point, 1e-6), "{what} end {w}");
            continue;
        }
        assert_eq!(index_of(pb, eb.target), index_of(pa, ea.target), "{what} end {w} target");
        if ea.mode == GlueMode::Perimeter {
            let eps = if exact_glue { 1e-6 } else { 1e-3 };
            assert!(near(eb.t, ea.t, eps), "{what} t {} != {}", eb.t, ea.t);
        }
        let (qa, qb) = (resolve_endpoint(pa, sa, w), resolve_endpoint(pb, sb, w));
        assert!(near_pt(qa, qb, 0.01), "{what} end {w}: {qa:?} != {qb:?}");
    }
}

fn compare_2d(sa: &Shape, sb: &Shape, what: &str) {
    let to = format!("{what} -> {}", describe(sb));
    assert!(near_pt(sb.pin(), sa.pin(), 1e-6), "{to} pin {:?} != {:?}", sb.pin(), sa.pin());
    let (za, zb) = (sa.size(), sb.size());
    assert!(near(zb.width, za.width, 1e-6) && near(zb.height, za.height, 1e-6), "{to} size");
    let d = (sb.angle() - sa.angle()) / 360.0;
    assert!(near(d, d.round(), 1e-6 / 360.0), "{to} angle {} != {}", sb.angle(), sa.angle());
    assert!(sb.flip_x() == sa.flip_x() && sb.flip_y() == sa.flip_y(), "{to} flips");
    assert_eq!(sb.fill_color(), sa.fill_color(), "{what}");
    assert_eq!(sb.number_or(names::FILL_PATTERN, 1.0), sa.number_or(names::FILL_PATTERN, 1.0), "{what}");
    let (da, db) = (sa.draw_paths(), sb.draw_paths());
    let (ds, df) = (path_distance(&da.stroke, &db.stroke), path_distance(&da.fill, &db.fill));
    assert!(ds < 0.01 && df < 0.01, "{to} geometry off by {ds} / {df}");
    assert!(path_distance(&sa.outline(), &sb.outline()) < 0.01, "{to} outline");
    assert_eq!(sb.connections.len(), sa.connections.len(), "{what}");
    for c in 0..sa.connections.len() {
        let (a, b) = (sa.connection_point_on_page(c), sb.connection_point_on_page(c));
        assert!(near_pt(b, a, 1e-6), "{what} connection point {c}");
    }
}

/// Compares two documents shape by shape (Z order); glue targets are mapped by index.
fn compare_docs(a: &Document, b: &Document, exact_glue: bool) {
    assert_eq!(b.pages.len(), a.pages.len());
    for (p, (pa, pb)) in a.pages.iter().zip(&b.pages).enumerate() {
        assert_eq!(pb.name, pa.name);
        assert!(near(pb.size.width, pa.size.width, 1e-6) && near(pb.size.height, pa.size.height, 1e-6), "page {p}");
        assert_eq!(pb.shapes.len(), pa.shapes.len(), "page {p}");
        for (i, (sa, sb)) in pa.shapes.iter().zip(&pb.shapes).enumerate() {
            let what = format!("page {p} shape {i} ({})", describe(sa));
            compare_common(sa, sb, &what);
            if sa.is_connector() {
                compare_connector(pa, pb, sa, sb, &what, exact_glue);
            } else {
                compare_2d(sa, sb, &what);
            }
        }
    }
}

fn round_trip(doc: &Document) -> Document {
    let (bytes, _) = write(doc).unwrap();
    read(&bytes).unwrap().document
}

#[test]
fn writer_native_round_trip() {
    let doc = native_doc();
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let back = read(&bytes).unwrap().document;
    compare_docs(&doc, &back, true);
    // the helper rows are consumed by the reader
    for s in &back.pages[0].shapes {
        for tag in [tags::PERIMETER_BEGIN, tags::GENERATED_ROWS, tags::KIND] {
            assert!(!s.has_cell(&format!("User.{tag}")), "{} keeps {tag}", describe(s));
        }
    }
    // the second generation is stable
    let back2 = round_trip(&back);
    compare_docs(&back, &back2, true);
}

#[test]
fn writer_fixture_round_trip() {
    for f in ["shapes.vsdx", "connectors.vsdx", "themed.vsdx"] {
        let original = data(f);
        let doc = read(&original).unwrap().document;
        let (bytes, _) = write(&doc).unwrap();
        let back = read(&bytes).unwrap().document;
        compare_docs(&doc, &back, true);
        // names and pass-through cells survive
        for (pa, pb) in doc.pages.iter().zip(&back.pages) {
            for (a, b) in pa.shapes.iter().zip(&pb.shapes) {
                assert_eq!(b.text_value("Visio.NameU"), a.text_value("Visio.NameU"), "{f}");
                assert_eq!(b.number("Visio.ID"), a.number("Visio.ID"), "{f}");
                for key in a.cells.keys() {
                    if key.starts_with("Visio.") || key == names::GROUP_ID {
                        continue;
                    }
                    assert!(b.has_cell(key), "{f}: {}: {key} lost", describe(a));
                }
            }
        }
        // the original package parts are kept
        if f == "themed.vsdx" {
            let (src, out) = (open(&original), open(&bytes));
            assert_eq!(out.get("visio/theme/theme1.xml"), src.get("visio/theme/theme1.xml"));
            assert!(out.get("visio/masters/masters.xml").is_some_and(|m| !m.is_empty()));
        }
    }
}

#[test]
fn writer_text_markup_and_sections() {
    let mut doc = read(&data("shapes.vsdx")).unwrap().document;
    let (bytes, _) = write(&doc).unwrap();
    let page1 = part(&open(&bytes), "visio/pages/page1.xml");
    assert!(page1.contains("<cp IX=\"0\"/>Hello"), "unchanged text keeps its runs");
    assert!(page1.contains("N=\"Paragraph\"") || page1.contains("N=\"Character\""));
    // edited text is written plain
    let red = doc.pages[0].shapes.iter_mut().find(|s| s.text_value("Visio.NameU") == "RedRect").unwrap();
    red.text = "Changed".into();
    let back = round_trip(&doc);
    let red = back.pages[0].shapes.iter().find(|s| s.text_value("Visio.NameU") == "RedRect").unwrap();
    assert_eq!(red.text, "Changed");
}

#[test]
fn writer_formulas_survive() {
    let mut doc = formulas_doc();
    let mut engine = Engine::attach(&mut doc);
    assert!(near(doc.pages[0].shapes[1].size().height, 50.8, 1e-9));
    assert!(engine.diagnostics().is_empty());
    let mut back = round_trip(&doc);
    compare_docs(&doc, &back, true);
    {
        let (ba, bb) = (&back.pages[0].shapes[0], &back.pages[0].shapes[1]);
        assert_eq!(ba.geometry[0].rows[1].formulas.get("X").map(String::as_str), Some("Width-0.25 in"));
        assert_eq!(ba.connections[0].formulas.get("X").map(String::as_str), Some("Width-0.1 in"));
        assert_eq!(bb.cell("User.Ref").map(|c| c.formula.as_str()), Some("Sheet.1!Width*2"));
    }
    engine = Engine::attach(&mut back);
    assert!(engine.diagnostics().is_empty(), "{:?}", engine.diagnostics());
    // resizing the reloaded shape recalculates geometry, connection points and dependents
    let page = &mut back.pages[0];
    let (ida, idb) = (page.shapes[0].id, page.shapes[1].id);
    page.shapes[0].set_cell(names::WIDTH, Cell::new(101.6));
    engine.cells_changed(page, &[(ida, names::WIDTH)]);
    let (ba, bb) = (page.shape(ida).unwrap(), page.shape(idb).unwrap());
    let inset = ba.local_to_page() * Point::new(ba.geometry[0].rows[1].x, 0.0);
    assert!(near(inset.x, 60.0 + 50.8 - 6.35, 1e-6), "{}", inset.x);
    assert!(near(ba.connection_point_on_page(0).x, 60.0 + 50.8 - 2.54, 1e-6));
    assert!(near(bb.number("User.Ref"), 8.0, 1e-9));
    assert_eq!(ba.text_value("Prop.Label"), "W=4.00");
    page.shapes[0].set_cell(names::HEIGHT, Cell::new(12.7));
    engine.cells_changed(page, &[(ida, names::HEIGHT)]);
    assert!(near(page.shape(idb).unwrap().size().height, 25.4, 1e-9));
}

#[test]
fn writer_geometry_rows() {
    let doc = geometry_rows_doc();
    compare_docs(&doc, &round_trip(&doc), true);
}

#[test]
fn auto_size_round_trip() {
    let back = round_trip(&auto_size_doc());
    assert_eq!(back.pages.len(), 2);
    let b1 = &back.pages[0];
    assert!(b1.auto_size);
    assert_eq!(b1.tile_size(), Size::new(297.0, 210.0));
    // VSDX pages start at (0, 0): the grown page is rebased, shapes keep their place on the page
    assert_eq!(b1.rect(), Rect::new(0.0, 0.0, 594.0, 420.0));
    let up = b1.shapes.iter().find(|s| s.kind == ShapeKind::Ellipse).unwrap();
    assert!(near(up.pin().x, 100.0, 1e-3));
    assert!(near(up.pin().y, 160.0, 1e-3)); // -50 + 210
    let b2 = &back.pages[1];
    assert!(!b2.auto_size);
    assert_eq!(b2.rect(), Rect::new(0.0, 0.0, 210.0, 297.0));
}

#[test]
fn pictures_round_trip() {
    let doc = picture_doc();
    let back = round_trip(&doc);
    let (a, b) = (&doc.pages[0].shapes[0], &back.pages[0].shapes[0]);
    compare_2d(a, b, "picture");
    let bytes = |s: &Shape| s.pass_through.get("ld.picture").map(|v| serde_json::to_string(v).unwrap());
    assert_eq!(bytes(b), bytes(a));
    assert_eq!(b.number(names::LOCK_ASPECT), 1.0);
}

#[test]
fn protection_round_trip() {
    use diagcraft_model::protection::{Lock, has_lock};
    let mut doc = Document::default();
    let mut locked = crate::write::shape(ShapeKind::Rectangle, (50.0, 50.0), (40.0, 20.0));
    for lock in Lock::ALL {
        locked.set_value(lock.cell(), 1);
    }
    let mut some = crate::write::shape(ShapeKind::Ellipse, (120.0, 50.0), (20.0, 20.0));
    some.set_value(names::LOCK_MOVE_X, 1);
    some.set_value(names::LOCK_DELETE, 0);
    doc.pages[0].shapes.push(locked);
    doc.pages[0].shapes.push(some);
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page_xml = part(&open(&bytes), "visio/pages/page1.xml");
    for name in ["LockMoveX", "LockMoveY", "LockWidth", "LockHeight", "LockRotate", "LockSelect", "LockFormat"] {
        assert!(page_xml.contains(&format!(r#"N="{name}" V="1""#)), "{name} not written");
    }
    let back = read(&bytes).unwrap().document;
    let (a, b) = (&back.pages[0].shapes[0], &back.pages[0].shapes[1]);
    for lock in Lock::ALL {
        assert!(has_lock(a, lock), "{lock:?} lost");
    }
    assert!(has_lock(b, Lock::MoveX));
    assert!(!has_lock(b, Lock::MoveY));
    assert!(!has_lock(b, Lock::Delete));
}

#[test]
fn groups_round_trip() {
    let doc = group_doc();
    let back = round_trip(&doc);
    let pa = &doc.pages[0];
    let pb = &back.pages[0];
    assert_eq!(pb.shapes.len(), 3);
    for (sa, sb) in pa.shapes.iter().zip(&pb.shapes).skip(1) {
        compare_2d(sa, sb, "member");
        assert_eq!(sb.parent_group_id(), Some(pb.shapes[0].id));
    }
}

#[test]
fn stencil_round_trip() {
    let masters = stencil_masters();
    let refs: Vec<(&str, &Page)> = masters.iter().map(|(n, p)| (n.as_str(), p)).collect();
    let (back, _) = read_stencil(&write_stencil(&refs).unwrap()).unwrap();
    let names: Vec<_> = back.iter().map(|m| m.name_u.as_str()).collect();
    assert_eq!(names, ["Box", "Curve", "Box.2"]);
    for (m, (_, page)) in back.iter().zip(&masters) {
        assert_eq!(m.page.shapes.len(), page.shapes.len());
        for (a, b) in page.shapes.iter().zip(&m.page.shapes) {
            compare_2d(a, b, &m.name_u);
        }
    }
}

fn wave_data(name: &str) -> String {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../wave/tests/data");
    std::fs::read_to_string(dir.join(name)).unwrap()
}

/// Port of lDiagrams `TestWaveform::vsdxRoundTrip`: waveforms are written as groups (their
/// WaveJSON in chunked User rows, their drawing as children) and read back as waveforms.
#[test]
fn waveform_round_trip() {
    use diagcraft_wave::{WaveItem, WaveSignal, make_waveform_shape, parse_wave_json, wave_json_of};
    let mut doc = Document::default();
    // a long payload exercises the chunked User rows
    let mut big = parse_wave_json(&wave_data("spi_mode0.json")).unwrap();
    for i in 0..40 {
        let mut s = WaveSignal::new(format!("extra_signal_{i}"), "x.=.=.=.=.x.");
        s.data = ["\"q\"", "b", "c", "d"].map(String::from).to_vec();
        big.signal.push(WaveItem::Signal(s));
    }
    let w1 = make_waveform_shape(Point::new(80.0, 60.0), &parse_wave_json(&wave_data("i2c_start_stop.json")).unwrap());
    let w2 = make_waveform_shape(Point::new(150.0, 120.0), &big);
    let (j1, j2) = (wave_json_of(&w1), wave_json_of(&w2));
    assert!(j2.chars().count() > 4000, "more than two chunks");
    let size1 = w1.size();
    let page = &mut doc.pages[0];
    page.insert(w1, None);
    page.insert(w2, None);
    page.insert(Shape::create(ShapeKind::Rectangle, Point::new(20.0, 20.0), Size::new(10.0, 10.0)), None);

    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let back = read(&bytes).unwrap().document;
    let (waves, others): (Vec<&Shape>, Vec<&Shape>) =
        back.pages[0].shapes.iter().partition(|s| s.kind == ShapeKind::Waveform);
    assert_eq!(waves.len(), 2);
    // the group children (the drawing) are not imported as separate shapes
    assert_eq!(others.len(), 1);
    assert_eq!(wave_json_of(waves[0]), j1);
    assert_eq!(wave_json_of(waves[1]), j2);
    assert!(near(waves[0].size().width, size1.width, 0.01));
    assert!(near(waves[0].pin().x, 80.0, 0.01));
    for key in waves[0].cells.keys() {
        assert!(!key.starts_with("User.ldWaveJSON_"), "{key}");
    }
    assert!(!waves[0].connections.is_empty());
}

#[test]
fn comments_hyperlinks_and_curved_connectors_round_trip() {
    let mut doc = native_doc();
    let page = &mut doc.pages[0];
    let id = page.shapes.iter().find(|s| !s.is_connector()).unwrap().id;
    let s = page.shape_mut(id).unwrap();
    s.set_value(names::COMMENT, "Backup nightly");
    s.set_value("Hyperlink.Row_1.Address", "https://example.com");
    let c = page.shapes.iter_mut().find(|s| s.is_connector()).unwrap();
    c.set_value(names::ROUTE_STYLE, "curved");
    let cid = c.id;
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let back = read(&bytes).unwrap().document;
    let page = &back.pages[0];
    let s = page.shapes.iter().find(|s| s.text_value(names::COMMENT) == "Backup nightly");
    let s = s.expect("the comment survives");
    assert_eq!(s.text_value("Hyperlink.Row_1.Address"), "https://example.com");
    let curved = page.shapes.iter().filter(|s| s.text_value(names::ROUTE_STYLE) == "curved").count();
    assert_eq!(curved, 1, "connector {cid:?} stays curved");
}

#[test]
fn layers_round_trip() {
    let mut doc = native_doc();
    let page = &mut doc.pages[0];
    let mut cabling = diagcraft_model::Layer::new("Cabling & <wires>");
    cabling.visible = false;
    cabling.print = false;
    cabling.lock = true;
    page.layers = vec![diagcraft_model::Layer::new("Devices"), cabling];
    let ids: Vec<_> = page.shapes.iter().map(|s| s.id).take(2).collect();
    page.shape_mut(ids[0]).unwrap().set_value(names::LAYER_MEMBER, "0;1");
    page.shape_mut(ids[1]).unwrap().set_value(names::LAYER_MEMBER, "1");
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let back = read(&bytes).unwrap().document;
    assert_eq!(back.pages[0].layers, doc.pages[0].layers);
    let members: Vec<String> = back.pages[0].shapes.iter().map(|s| s.text_value(names::LAYER_MEMBER)).collect();
    assert!(members.contains(&"0;1".to_owned()) && members.contains(&"1".to_owned()), "{members:?}");
    // the second generation keeps one Layer section
    let (again, _) = write(&back).unwrap();
    assert_eq!(read(&again).unwrap().document.pages[0].layers, doc.pages[0].layers);
}

#[test]
fn transparency_and_shadow_round_trip() {
    let mut doc = native_doc();
    let page = &mut doc.pages[0];
    let id = page.shapes.iter().find(|s| !s.is_connector() && !s.is_group()).unwrap().id;
    let s = page.shape_mut(id).unwrap();
    s.set_value(names::FILL_TRANS, 0.5);
    s.set_value(names::LINE_TRANS, 0.25);
    s.set_value(names::SHADOW_PATTERN, 1.0);
    s.set_value(names::SHADOW_COLOR, "#336699");
    s.set_value(names::SHADOW_OFFSET_X, 3.0);
    s.set_value(names::SHADOW_OFFSET_Y, 1.5);
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let back = read(&bytes).unwrap().document;
    let b = back.pages[0].shapes.iter().find(|s| s.number_or(names::FILL_TRANS, 0.0) > 0.0).expect("transparency kept");
    assert!(near(b.number(names::FILL_TRANS), 0.5, 1e-9) && near(b.number(names::LINE_TRANS), 0.25, 1e-9));
    let (color, offset) = b.shadow().expect("shadow kept");
    assert_eq!(color, diagcraft_model::Color::rgb(0x33, 0x66, 0x99));
    assert!(near(offset.x, 3.0, 1e-6) && near(offset.y, 1.5, 1e-6), "{offset:?}");
    assert_eq!(b.fill_paint().a, 128);
}

#[test]
fn drawing_scale_round_trips_in_drawing_units() {
    let mut doc = native_doc();
    let page = &mut doc.pages[0];
    page.scale = 100.0;
    page.units = diagcraft_model::Unit::Metre;
    let before: Vec<(Point, Size)> =
        page.shapes.iter().filter(|s| !s.is_connector()).map(|s| (s.pin(), s.size())).collect();
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    // coordinates are stored in drawing units: a hundred times the paper lengths
    let xml = part(&open(&bytes), "visio/pages/pages.xml");
    assert!(xml.contains(r#"N="DrawingScale" V="3.937007874015748" U="M""#), "{xml}");
    let back = &read(&bytes).unwrap().document.pages[0];
    assert!((back.scale - 100.0).abs() < 1e-9, "{}", back.scale);
    assert_eq!(back.units, diagcraft_model::Unit::Metre);
    assert!((back.size.width - doc.pages[0].size.width).abs() < 1e-6);
    let after: Vec<(Point, Size)> =
        back.shapes.iter().filter(|s| !s.is_connector()).map(|s| (s.pin(), s.size())).collect();
    assert_eq!(after.len(), before.len());
    for ((p0, s0), (p1, s1)) in before.iter().zip(&after) {
        assert!((*p0 - *p1).hypot() < 1e-6 && (s0.width - s1.width).abs() < 1e-6, "{p0:?} {s0:?} -> {p1:?} {s1:?}");
    }
}

#[test]
fn gradient_fills_round_trip() {
    let mut doc = native_doc();
    let page = &mut doc.pages[0];
    let ids: Vec<_> = page.shapes.iter().filter(|s| !s.is_connector() && !s.is_group()).map(|s| s.id).take(2).collect();
    for (i, id) in ids.iter().enumerate() {
        let s = page.shape_mut(*id).unwrap();
        s.set_value(names::FILL_FOREGND, "#ff0000");
        s.set_value(names::FILL_BKGND, "#0000ff");
        s.set_value(names::FILL_GRADIENT, 1.0);
        if i == 0 {
            s.set_value(names::FILL_GRADIENT_ANGLE, 45.0);
        } else {
            s.set_value(names::FILL_GRADIENT_DIR, 1.0);
        }
    }
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let gradients = |d: &Document| -> Vec<_> { d.pages[0].shapes.iter().filter_map(Shape::fill_gradient).collect() };
    let back = read(&bytes).unwrap().document;
    let (before, after) = (gradients(&doc), gradients(&back));
    assert_eq!(before.len(), 2);
    assert_eq!(after.len(), 2, "{after:?}");
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((a.from, a.to, a.radial), (b.from, b.to, b.radial));
        assert!((a.angle_deg - b.angle_deg).abs() < 1e-6, "{a:?} {b:?}");
    }
    // a second generation reads back the same
    let (again, _) = write(&back).unwrap();
    assert_eq!(gradients(&read(&again).unwrap().document), after);
}

#[test]
fn character_runs_round_trip() {
    use diagcraft_model::runs::{self, BOLD, ITALIC};
    let mut doc = native_doc();
    let page = &mut doc.pages[0];
    let id = page.shapes.iter().find(|s| !s.is_connector() && !s.is_group()).map(|s| s.id).unwrap();
    let s = page.shape_mut(id).unwrap();
    s.text = "Plain bold red big".to_owned();
    runs::toggle_style(s, 6, 10, BOLD);
    runs::toggle_style(s, 11, 14, ITALIC);
    runs::set_range_color(s, 11, 14, diagcraft_model::Color::parse("#ff0000"));
    runs::set_range_size(s, 15, 18, Some(20.0));
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let first = |d: &Document| d.pages[0].shapes.iter().find(|s| s.text.starts_with("Plain bold")).cloned().unwrap();
    let back = read(&bytes).unwrap().document;
    let (before, after) = (runs::runs(&first(&doc)), runs::runs(&first(&back)));
    assert_eq!(before.len(), 3);
    assert_eq!(after, before);
    // a second generation, with the markup read, reads back the same
    let (again, _) = write(&back).unwrap();
    assert_eq!(runs::runs(&first(&read(&again).unwrap().document)), before);
    // edited after reading: written afresh
    let mut edited = back.clone();
    let id = first(&edited).id;
    runs::set_text_keeping_runs(edited.pages[0].shape_mut(id).unwrap(), "Plain bold red big!");
    let (third, _) = write(&edited).unwrap();
    assert_eq!(runs::runs(&first(&read(&third).unwrap().document)).len(), 3);
}

#[test]
fn background_pages_round_trip() {
    let mut doc = native_doc();
    let mut back = diagcraft_model::Page::new("Frame");
    back.background = true;
    let back_id = back.id;
    doc.pages.push(back);
    doc.pages[0].back_page = Some(back_id);
    let (bytes, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let read_back = read(&bytes).unwrap();
    assert!(read_back.warnings.iter().all(|w| !w.contains("Background")), "{:?}", read_back.warnings);
    let d = read_back.document;
    let last = d.pages.len() - 1;
    assert!(d.pages[last].background && !d.pages[0].background);
    assert_eq!(d.pages[0].back_page, Some(d.pages[last].id));
    assert_eq!(d.background_chain(0), vec![last]);
}

#[test]
fn fill_patterns_round_trip_with_their_background() {
    let mut doc = native_doc();
    let id = doc.pages[0].shapes[0].id;
    let s = doc.pages[0].shape_mut(id).unwrap();
    s.set_value(names::FILL_PATTERN, 13);
    s.set_value(names::FILL_FOREGND, "#112233");
    s.set_value(names::FILL_BKGND, "#ffeecc");
    let (bytes, _) = write(&doc).unwrap();
    let read_back = read(&bytes).unwrap();
    assert!(read_back.warnings.iter().all(|w| !w.contains("pattern")), "{:?}", read_back.warnings);
    let s = read_back.document.pages[0].shapes.iter().find(|s| s.text == "Rect").unwrap();
    let h = s.fill_hatch().expect("the pattern");
    assert_eq!(h.pattern.index, 13);
    assert_eq!(h.background, diagcraft_model::Color::rgb(0xff, 0xee, 0xcc));
    assert!(s.number_or(names::FILL_GRADIENT, 0.0) == 0.0);
}

#[test]
fn templates_are_drawings_of_their_own_type() {
    let doc = native_doc();
    let (bytes, _) = diagcraft_vsdx::write::write_template(&doc).unwrap();
    let types = crate::write::part(&crate::write::open(&bytes), "[Content_Types].xml");
    assert!(types.contains("application/vnd.ms-visio.template.main+xml"), "{types}");
    assert!(!types.contains("drawing.main+xml"));
    let back = read(&bytes).unwrap().document;
    assert_eq!(back.pages.len(), doc.pages.len());
    assert_eq!(back.pages[0].shapes.len(), doc.pages[0].shapes.len());
}

/// The first page's part of a written package, wherever the package keeps it.
fn page_xml(bytes: &[u8]) -> String {
    let pkg = open(bytes);
    let name = pkg.names().find(|n| n.ends_with("/pages/page1.xml")).unwrap().to_owned();
    part(&pkg, &name)
}

/// A 2 x 1 in block arrow whose head starts at control row `Row_1` (10 mm from the right edge,
/// the shaft's top at three quarters of the height), with a cell the reader does not know.
const CONTROLS_PAGE: &str = "<Shapes>\
     <Shape ID='1' NameU='Arrow' Type='Shape'><Cell N='PinX' V='2'/><Cell N='PinY' V='2'/>\
     <Cell N='Width' V='2'/><Cell N='Height' V='1'/><Cell N='LocPinX' V='1'/><Cell N='LocPinY' V='0.5'/>\
     <Cell N='NoCtlHandles' V='0'/>\
     <Section N='Control'><Row N='Row_1'><Cell N='X' V='1.5' F='Width-0.5 in'/>\
     <Cell N='Y' V='0.75' F='Height*0.75'/><Cell N='XDyn' V='1.5' F='Controls.Row_1'/>\
     <Cell N='YDyn' V='0.75' F='Controls.Row_1.Y'/><Cell N='XCon' V='4'/><Cell N='YCon' V='0'/>\
     <Cell N='CanGlue' V='0'/><Cell N='Prompt' V='Head and shaft' U='STR'/><Cell N='Future' V='7'/></Row></Section>\
     <Section N='Geometry' IX='0'>\
     <Row T='MoveTo' IX='1'><Cell N='X' V='0'/><Cell N='Y' V='0.75' F='Controls.Row_1.Y'/></Row>\
     <Row T='LineTo' IX='2'><Cell N='X' V='1.5' F='Controls.Row_1'/><Cell N='Y' V='0.75' F='Controls.Row_1.Y'/></Row>\
     <Row T='LineTo' IX='3'><Cell N='X' V='1.5' F='Controls.Row_1'/><Cell N='Y' V='1'/></Row>\
     <Row T='LineTo' IX='4'><Cell N='X' V='2'/><Cell N='Y' V='0.5'/></Row>\
     <Row T='LineTo' IX='5'><Cell N='X' V='1.5' F='Controls.Row_1'/><Cell N='Y' V='0'/></Row>\
     <Row T='LineTo' IX='6'><Cell N='X' V='1.5' F='Controls.Row_1'/><Cell N='Y' V='0.25' F='Height-Controls.Row_1.Y'/></Row>\
     <Row T='LineTo' IX='7'><Cell N='X' V='0'/><Cell N='Y' V='0.25' F='Height-Controls.Row_1.Y'/></Row>\
     <Row T='LineTo' IX='8'><Cell N='X' V='0'/><Cell N='Y' V='0.75' F='Controls.Row_1.Y'/></Row>\
     </Section></Shape></Shapes>";

#[test]
fn controls_section_round_trip() {
    let mut doc = read(&crate::read::synthetic(CONTROLS_PAGE)).unwrap().document;
    let formula = |s: &Shape, n: &str| s.cell(n).map(|c| c.formula.clone()).unwrap_or_default();
    {
        let s = &doc.pages[0].shapes[0];
        assert!(near(s.number("Control.Row_1.X"), 1.5, 1e-9));
        assert_eq!(formula(s, "Control.Row_1.X"), "Width-0.5 in");
        assert_eq!(formula(s, "Control.Row_1.Y"), "Height*0.75");
        assert_eq!(formula(s, "Control.Row_1.XDyn"), "Controls.Row_1");
        assert_eq!(s.number("Control.Row_1.XCon"), 4.0);
        assert_eq!(s.text_value("Control.Row_1.Prompt"), "Head and shaft");
        assert_eq!(s.number("Control.Row_1.Future"), 7.0);
        assert_eq!(s.number("NoCtlHandles"), 0.0);
        assert_eq!(s.geometry[0].rows[1].formulas.get("X").map(String::as_str), Some("Controls.Row_1"));
    }
    let engine = Engine::attach(&mut doc);
    assert!(engine.diagnostics().is_empty(), "{:?}", engine.diagnostics());

    // the section is written back whole, and a second save is byte for byte the first
    let (bytes, _) = write(&doc).unwrap();
    let page1 = page_xml(&bytes);
    for cell in ["X", "Y", "XDyn", "YDyn", "XCon", "YCon", "CanGlue", "Prompt", "Future"] {
        assert!(page1.contains(&format!("N=\"{cell}\"")), "{cell} lost: {page1}");
    }
    assert!(page1.contains("N=\"Control\""));
    assert!(page1.contains("F=\"Width-0.5 in\""));
    let back = read(&bytes).unwrap().document;
    compare_docs(&doc, &back, true);
    let (again, _) = write(&back).unwrap();
    assert_eq!(page_xml(&again), page1);

    // a moved handle (new formulas) is saved and read back
    let mut moved = back.clone();
    {
        let s = &mut moved.pages[0].shapes[0];
        s.set_cell("Control.Row_1.X", Cell::with_formula(1.25, "Width-0.75 in"));
        s.set_cell("Control.Row_1.Y", Cell::with_formula(0.9, "Height*0.9"));
    }
    Engine::attach(&mut moved);
    let s = &moved.pages[0].shapes[0];
    // geometry row 2 follows: 1.25 in from the left, 0.1 in below the top
    assert!(near(s.geometry[0].rows[1].x * s.size().width / s.ref_size.width.max(1e-9), 31.75, 1e-6));
    let back = round_trip(&moved);
    let b = &back.pages[0].shapes[0];
    assert_eq!(formula(b, "Control.Row_1.X"), "Width-0.75 in");
    assert_eq!(formula(b, "Control.Row_1.Y"), "Height*0.9");
    assert!(near(b.number("Control.Row_1.X"), 1.25, 1e-9));
    assert_eq!(b.text_value("Control.Row_1.Prompt"), "Head and shaft");
    assert_eq!(b.geometry[0].rows[1].formulas.get("Y").map(String::as_str), Some("Controls.Row_1.Y"));
}

#[test]
fn data_links_and_graphics_survive_as_page_user_rows() {
    use diagcraft_model::Color;
    use diagcraft_model::data::{DataGraphicItem, DataGraphicKind, DataGraphics, DataLink, ValueColor};
    let mut doc = native_doc();
    let id = doc.pages[0].shapes[0].id;
    doc.pages[0].data_links = vec![DataLink {
        path: "D:/tables/devices \"2026\".xlsx".into(),
        sheet: Some("Switches".into()),
        key: "Host Name".into(),
        shapes: vec![id],
    }];
    let mut color = DataGraphicItem::new("Status", DataGraphicKind::Color);
    // long enough to be written in several chunks
    color.colors =
        (0..200).map(|i| ValueColor { value: format!("state number {i}"), color: Color::rgb(i as u8, 0, 0) }).collect();
    doc.pages[0].data_graphics = DataGraphics {
        show: false,
        items: vec![
            color,
            DataGraphicItem::new("Load", DataGraphicKind::Bar),
            DataGraphicItem::new("Load", DataGraphicKind::Icon),
        ],
    };
    let (bytes, _) = write(&doc).unwrap();
    let pages = part(&open(&bytes), "visio/pages/pages.xml");
    assert!(pages.contains(tags::DATA_GRAPHICS) && pages.contains(&format!("{}_2", tags::DATA_GRAPHICS)));
    let back = read(&bytes).unwrap().document;
    assert_eq!(back.pages[0].data_links, doc.pages[0].data_links);
    assert_eq!(back.pages[0].data_graphics, doc.pages[0].data_graphics);
    // written again from the imported page sheet: still once, and gone once cleared
    let mut again = round_trip(&back);
    assert_eq!(again.pages[0].data_graphics, doc.pages[0].data_graphics);
    again.pages[0].data_graphics = DataGraphics::default();
    again.pages[0].data_links.clear();
    let (bytes, _) = write(&again).unwrap();
    assert!(!part(&open(&bytes), "visio/pages/pages.xml").contains("ldData"));
    let cleared = read(&bytes).unwrap().document;
    assert!(cleared.pages[0].data_links.is_empty() && cleared.pages[0].data_graphics.is_default());
}
