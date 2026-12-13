//! Waveform shapes: payload, sync of the connection points, export shapes, file round trip.

use crate::{parsed, read_data};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Color, Document, GeomRowType, Shape, ShapeKind, names};
use diagcraft_wave::{
    WAVE_JSON_CELL, WaveEditController, make_default_waveform_shape, make_waveform_shape, set_wave_diagram,
    set_wave_json, sync_document_waveforms, sync_waveform_shape, to_wave_json, wave_connection_points, wave_diagram_of,
    wave_json_of, wave_layout_of, wave_local_to_page, wave_page_to_local, wave_shape_scene, wave_style_of,
    waveform_export_shapes,
};

#[test]
fn shape_points_follow_payload_and_size() {
    let d = parsed("{signal:[{name:'clk', wave:'p..'}, {name:'d', wave:'0.1'}, {name:'d', wave:'x3.'}]}");
    let mut s = make_waveform_shape(Point::new(100.0, 100.0), &d);
    assert_eq!(s.kind, ShapeKind::Waveform);
    assert_eq!(s.connections.len(), 7);
    assert_eq!(s.connections[0].name, "clk@0.5");
    assert_eq!(s.ref_size, s.size());
    s.set_size(Size::new(s.size().width * 2.0, s.size().height * 2.0));
    assert!(sync_waveform_shape(&mut s));
    assert!(!sync_waveform_shape(&mut s));
    let on_page = s.connection_point_on_page(5);
    let l2 = wave_layout_of(&s);
    let expected = wave_local_to_page(&s) * Point::new(l2.x_at(2.0) + l2.slope_mm / 2.0, l2.lanes[1].y_mid);
    assert!(on_page.distance(expected) < 1e-6);
    // rotated and flipped: the model's transform and the waveform's agree after a sync
    s.set_value(names::ANGLE, 30.0);
    s.set_value(names::FLIP_X, 1);
    sync_waveform_shape(&mut s);
    let local = s.connections[3].pos;
    assert!(s.connection_point_on_page(3).distance(wave_local_to_page(&s) * local) < 1e-9);
    assert!((wave_page_to_local(&s) * (wave_local_to_page(&s) * local)).distance(local) < 1e-9);
    // a non-waveform is left alone
    assert!(!sync_waveform_shape(&mut Shape::create(ShapeKind::Rectangle, Point::ZERO, Size::new(1.0, 1.0))));
}

#[test]
fn document_sync_reaches_every_page() {
    let mut doc = Document::default();
    doc.pages.push(diagcraft_model::Page::new("Two"));
    for page in &mut doc.pages {
        let mut s = make_default_waveform_shape(Point::new(50.0, 50.0));
        s.connections.clear(); // as a reader that kept nothing
        page.shapes.push(s);
        page.shapes.push(Shape::create(ShapeKind::Rectangle, Point::ZERO, Size::new(1.0, 1.0)));
    }
    assert_eq!(sync_document_waveforms(&mut doc), 2);
    assert!(doc.pages.iter().all(|p| !p.shapes[0].connections.is_empty()));
    assert_eq!(sync_document_waveforms(&mut doc), 0);
}

#[test]
fn payload_edits_sync() {
    let mut s = make_default_waveform_shape(Point::new(50.0, 50.0));
    let before = s.connections.len();
    assert_eq!(wave_diagram_of(&s), diagcraft_wave::default_wave_diagram());
    let mut c = WaveEditController::new(wave_diagram_of(&s));
    c.set_label(1, 2, "X");
    c.toggle(2, 0);
    assert!(set_wave_diagram(&mut s, c.diagram()));
    assert!(!set_wave_diagram(&mut s, c.diagram()));
    assert_eq!(wave_diagram_of(&s).signal[1].as_signal().unwrap().data[0], "X");
    assert_ne!(s.connections.len(), before);
    assert_eq!(s.connections, wave_connection_points(&wave_diagram_of(&s), &wave_layout_of(&s)));
    // an unparsable payload: an empty diagram, no points, a dashed frame
    assert!(set_wave_json(&mut s, "{ signal: [ oops"));
    assert!(s.connections.is_empty());
    let scene = wave_shape_scene(&s);
    assert!(scene.iter().any(|p| p.dashed && p.pen.is_some()));
}

#[test]
fn style_from_cells() {
    let mut s = make_default_waveform_shape(Point::ZERO);
    let st = wave_style_of(&s);
    assert_eq!(st.background, None);
    assert!((st.font_mm - 8.0 * 25.4 / 72.0).abs() < 1e-12);
    assert_eq!(st.line_width, 0.25);
    s.set_value(names::FILL_PATTERN, 1);
    s.set_value(names::FILL_FOREGND, "#fafafa");
    s.set_value(names::LINE_WEIGHT, 5.0);
    let st = wave_style_of(&s);
    assert_eq!(st.background, Some(Color::rgb(0xfa, 0xfa, 0xfa)));
    assert_eq!(st.line_width, 2.0);
    // the background is drawn first
    assert_eq!(wave_shape_scene(&s)[0].brush, Some(Color::rgb(0xfa, 0xfa, 0xfa)));
}

#[test]
fn export_shapes() {
    let mut s = make_waveform_shape(Point::new(80.0, 60.0), &parsed(&read_data("i2c_start_stop.json")));
    let kids = waveform_export_shapes(&s);
    let texts: Vec<&str> =
        kids.iter().filter(|k| k.shape.kind == ShapeKind::Text).map(|k| k.shape.text.as_str()).collect();
    for t in ["SCL", "SDA", "tHD;STA", "tSU;STO", "S", "P", "I2C START / data / STOP"] {
        assert!(texts.contains(&t), "{t} in {texts:?}");
    }
    // names left aligned, the title bold
    let name = kids.iter().find(|k| k.shape.text == "SCL").unwrap();
    assert_eq!((name.h_align, name.bold), (-1, false));
    assert!(kids.iter().find(|k| k.shape.text.starts_with("I2C")).unwrap().bold);
    // paths: geometry in their own box, translucent colours composed over white
    let paths: Vec<&Shape> = kids.iter().filter(|k| k.shape.kind == ShapeKind::Path).map(|k| &k.shape).collect();
    assert!(!paths.is_empty());
    for p in &paths {
        assert!(!p.geometry.is_empty());
        assert_eq!(p.ref_size, p.size());
        assert!(p.geometry.iter().flat_map(|g| &g.rows).all(|r| r.x >= -1e-9 && r.x <= p.size().width + 1e-9));
        assert_eq!(p.geometry[0].rows[0].kind, GeomRowType::MoveTo);
    }
    let grid = paths[0];
    assert_eq!(grid.text_value(names::LINE_COLOR), "#dbdddf"); // #1f2937 at 16 % over white
    assert_eq!(grid.number(names::LINE_PATTERN), 2.0);
    // a filled background comes first
    s.set_value(names::FILL_PATTERN, 1);
    let first = &waveform_export_shapes(&s)[0].shape;
    assert_eq!((first.number(names::FILL_PATTERN), first.number(names::LINE_PATTERN)), (1.0, 0.0));
    assert!(first.geometry[0].is_closed() && !first.geometry[0].no_fill && first.geometry[0].no_line);
}

#[test]
fn native_round_trip() {
    let mut doc = Document::default();
    let shape = make_waveform_shape(Point::new(80.0, 60.0), &parsed(&read_data("i2c_start_stop.json")));
    let (id, json, points) = (shape.id, wave_json_of(&shape), shape.connections.clone());
    doc.pages[0].insert(shape, None);
    let bytes = diagcraft_io::diagcraft::write(&doc).unwrap();
    let back = diagcraft_io::diagcraft::read(&bytes).unwrap();
    let s = back.pages[0].shape(id).unwrap();
    assert_eq!(s.kind, ShapeKind::Waveform);
    assert_eq!(wave_json_of(s), json);
    assert_eq!(s.connections.len(), points.len());
    let mut resynced = s.clone();
    assert!(!sync_waveform_shape(&mut resynced));
    assert_eq!(diagcraft_io::diagcraft::write(&back).unwrap(), bytes);
    assert!(s.has_cell(WAVE_JSON_CELL));
}

/// lDiagrams' `cli_spi_waveform` (scripts/examples/spi_waveform.lua), built through the API: an SPI
/// mode 0 transfer of 0xA5 as a waveform shape 120 x 48 mm at (148.5, 60) with 8 pt text.
pub fn spi_waveform_shape() -> Shape {
    use diagcraft_wave::{WaveCaption, WaveDiagram, WaveItem, WaveSignal};
    let byte: u8 = 0xA5;
    let bits: Vec<u8> = (0..8).rev().map(|i| (byte >> i) & 1).collect();
    let mut sclk = WaveSignal::new("SCLK", format!("0....{}...", "10".repeat(8)));
    sclk.period = Some(0.5);
    let mut mosi = WaveSignal::new("MOSI", format!("x.{}x.", "5".repeat(8)));
    mosi.data = bits.iter().map(u8::to_string).collect();
    mosi.node = "..a.......b.".into();
    let d = WaveDiagram {
        signal: vec![
            WaveItem::Signal(WaveSignal::new("CS#", "10........1.")),
            WaveItem::Signal(sclk),
            WaveItem::Signal(mosi),
            WaveItem::Signal(WaveSignal::new("MISO", "z.........z.")),
        ],
        edge: vec![format!("a<->b 0x{byte:02X}, MSB first")],
        head: WaveCaption {
            text: format!("SPI mode 0 (CPOL=0, CPHA=0): 0x{byte:02X}"),
            tick: Some(0.0),
            ..WaveCaption::default()
        },
        ..WaveDiagram::default()
    };
    let mut s = make_waveform_shape(Point::new(148.5, 60.0), &d);
    s.set_size(Size::new(120.0, 48.0));
    s.set_value(names::CHAR_SIZE, 8.0);
    sync_waveform_shape(&mut s);
    s
}

#[test]
fn spi_waveform() {
    let s = spi_waveform_shape();
    let d = wave_diagram_of(&s);
    assert_eq!(d.signal.len(), 4);
    let mosi = d.signal[2].as_signal().unwrap();
    assert_eq!(mosi.wave, "x.55555555x.");
    assert_eq!(mosi.data, ["1", "0", "1", "0", "0", "1", "0", "1"]);
    assert_eq!(d.signal[1].as_signal().unwrap().wave.len(), 24);
    assert_eq!(d.edge, ["a<->b 0xA5, MSB first"]);
    assert_eq!(to_wave_json(&d), wave_json_of(&s));
    // 12 cycles: CS# 2 edges, SCLK 16, MOSI 9 (x -> 8 bits -> x, equal neighbours merge), MISO 0
    let l = wave_layout_of(&s);
    assert_eq!(l.cycles, 12.0);
    let count = |p: &str| s.connections.iter().filter(|c| c.name.starts_with(p)).count();
    assert_eq!((count("CS#@"), count("SCLK@"), count("MOSI@"), count("MISO@")), (2, 16, 9, 0));
    assert_eq!(s.connections[0].name, "CS#@1");
    assert_eq!(s.connections[1].name, "CS#@10");
    assert_eq!((s.pin(), s.size()), (Point::new(148.5, 60.0), Size::new(120.0, 48.0)));
}
