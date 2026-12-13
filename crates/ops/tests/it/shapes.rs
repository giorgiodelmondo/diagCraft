//! create_shape / style_cells / apply_props and the value helpers.

use diagcraft_model::kurbo::Point;
use diagcraft_model::{Cell, CellValue, Page, ShapeKind, names};
use diagcraft_ops::{
    ShapeOptions, ShapeProps, StyleOptions, cell_value_from_json, cell_value_to_json, create_shape, data_from_json,
    label_text, parse_color, style_cells,
};
use serde_json::json;

#[test]
fn kinds_and_default_sizes() {
    let page = Page::new("P");
    let r = create_shape(&page, "rectangle", &ShapeOptions::default()).unwrap();
    assert_eq!(r.kind, ShapeKind::Rectangle);
    assert_eq!(r.pin(), Point::new(148.5, 105.0), "the page centre");
    assert_eq!((r.size().width, r.size().height), (30.0, 18.0));
    let t = create_shape(&page, "Text", &ShapeOptions { at: Some(Point::new(10.0, 20.0)), ..ShapeOptions::default() })
        .unwrap();
    assert_eq!(t.kind, ShapeKind::Text);
    assert_eq!((t.size().width, t.size().height), (40.0, 10.0));
    assert_eq!(t.pin(), Point::new(10.0, 20.0));
    let e =
        create_shape(&page, "ellipse", &ShapeOptions { w: Some(12.0), angle: Some(30.0), ..ShapeOptions::default() })
            .unwrap();
    assert_eq!(e.size().width, 12.0);
    assert_eq!(e.angle(), 30.0);

    assert!(create_shape(&page, "hexagon", &ShapeOptions::default()).unwrap_err().contains("unknown shape kind"));
    assert!(create_shape(&page, "connector", &ShapeOptions::default()).is_err());
    let err = create_shape(&page, "diamond", &ShapeOptions { h: Some(0.0), ..ShapeOptions::default() }).unwrap_err();
    assert_eq!(err, "w and h must be positive");
}

#[test]
fn style_text_and_data() {
    let page = Page::new("P");
    let props = ShapeProps {
        text: Some("Hello".into()),
        style: StyleOptions {
            fill: Some("red".into()),
            line: Some("#00f".into()),
            text_color: Some("#80112233".into()),
            line_weight: Some(0.5),
            text_size: Some(9.0),
            line_pattern: Some(2),
            fill_pattern: Some(0),
        },
        data: [("Cost".to_owned(), CellValue::Number(3.0))].into_iter().collect(),
        user: [("Tag".to_owned(), CellValue::from("x"))].into_iter().collect(),
        cells: [("Height".to_owned(), Cell::with_formula(10.0, "Width/3"))].into_iter().collect(),
    };
    let s = create_shape(&page, "rectangle", &ShapeOptions { props, ..ShapeOptions::default() }).unwrap();
    assert_eq!(s.text, "Hello");
    assert_eq!(s.text_value(names::FILL_FOREGND), "#ff0000");
    assert_eq!(s.text_value(names::LINE_COLOR), "#0000ff");
    assert_eq!(s.text_value(names::CHAR_COLOR), "#80112233", "Qt order: alpha first");
    assert_eq!(s.number(names::LINE_WEIGHT), 0.5);
    assert_eq!(s.number(names::CHAR_SIZE), 9.0);
    assert_eq!(s.number(names::LINE_PATTERN), 2.0);
    assert_eq!(s.number(names::FILL_PATTERN), 0.0);
    assert_eq!(s.number("Prop.Cost"), 3.0);
    assert_eq!(s.text_value("User.Tag"), "x");
    assert_eq!(s.cell("Height").unwrap().formula, "Width/3");

    let bad = StyleOptions { line: Some("notacolour".into()), ..StyleOptions::default() };
    assert_eq!(style_cells(&bad).unwrap_err(), "line: invalid colour 'notacolour' (use #rrggbb or a CSS name)");
    assert!(style_cells(&StyleOptions::default()).unwrap().is_empty());
    assert_eq!(parse_color("SteelBlue", "fill").unwrap(), "#4682b4");
    assert!(parse_color("#12345", "fill").is_err());
}

#[test]
fn waveforms_from_wavejson() {
    let page = Page::new("P");
    let o = ShapeOptions {
        at: Some(Point::new(100.0, 60.0)),
        wavejson: Some(r#"{"signal":[{"name":"clk","wave":"p......"}]}"#.into()),
        ..ShapeOptions::default()
    };
    let w = create_shape(&page, "waveform", &o).unwrap();
    assert_eq!(w.kind, ShapeKind::Waveform);
    assert!(!w.connections.is_empty(), "transitions synced");
    let bad = ShapeOptions { wavejson: Some("{not json".into()), ..ShapeOptions::default() };
    assert!(create_shape(&page, "waveform", &bad).unwrap_err().starts_with("invalid WaveJSON"));
}

#[test]
fn paths_from_points() {
    let page = Page::new("P");
    let pts = vec![Point::new(10.0, 10.0), Point::new(30.0, 10.0), Point::new(30.0, 20.0)];
    let open = create_shape(&page, "path", &ShapeOptions { points: pts.clone(), ..ShapeOptions::default() }).unwrap();
    assert_eq!(open.kind, ShapeKind::Path);
    assert_eq!(open.pin(), Point::new(20.0, 15.0));
    assert_eq!(open.geometry[0].rows.len(), 3);
    assert!(open.geometry[0].no_fill);
    let closed =
        create_shape(&page, "path", &ShapeOptions { points: pts, closed: true, ..ShapeOptions::default() }).unwrap();
    assert_eq!(closed.geometry[0].rows.len(), 4);
    assert!(!closed.geometry[0].no_fill && closed.geometry[0].is_closed());
    // a horizontal line still gets a positive box
    let line = vec![Point::new(0.0, 5.0), Point::new(10.0, 5.0)];
    let l = create_shape(&page, "path", &ShapeOptions { points: line, ..ShapeOptions::default() }).unwrap();
    assert!(l.size().height > 0.0);
    let one = ShapeOptions { points: vec![Point::new(0.0, 0.0)], ..ShapeOptions::default() };
    assert!(create_shape(&page, "path", &one).is_err());
}

#[test]
fn values_and_labels() {
    assert_eq!(cell_value_from_json(&json!(3)).unwrap(), CellValue::Number(3.0));
    assert_eq!(cell_value_from_json(&json!("a")).unwrap(), CellValue::from("a"));
    assert_eq!(cell_value_from_json(&json!(true)).unwrap(), CellValue::Bool(true));
    assert!(cell_value_from_json(&json!([1])).is_err());
    assert_eq!(cell_value_to_json(&CellValue::Number(2.0)).to_string(), "2");
    assert_eq!(cell_value_to_json(&CellValue::Number(2.5)).to_string(), "2.5");
    assert_eq!(cell_value_to_json(&CellValue::Empty), serde_json::Value::Null);
    let data = data_from_json(json!({"Gain": 20, "Note": "x"}).as_object().unwrap()).unwrap();
    assert_eq!(data["Gain"], CellValue::Number(20.0));
    assert!(data_from_json(json!({"Bad": {}}).as_object().unwrap()).is_err());
    assert_eq!(label_text("U1", "7805"), "U1\n7805");
    assert_eq!(label_text("", "7805"), "7805");
    assert_eq!(label_text("U1", ""), "U1");
}
