//! Native format tests, ported from lDiagrams tests/test_core.cpp (nativeRoundTrip,
//! autoSizeToggleAndNative) plus round trips of lDiagrams' own example documents.

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

use diagcraft_io::{clipboard, diagcraft, ldgt};
use diagcraft_model::kurbo::{Point, Rect, Size};
use diagcraft_model::{Cell, Document, Endpoint, GlueMode, Page, Shape, ShapeKind};
use serde_json::Value;
use std::path::PathBuf;

fn oracle(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/oracle/ldgt").join(name)
}

/// JSON equality with numbers compared as f64 (lDiagrams writes 1 and 1.0 alike).
fn same_json(a: &Value, b: &Value, path: &str) -> Result<(), String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() <= 1e-9 * x.abs().max(1.0) { Ok(()) } else { Err(format!("{path}: {x} != {y}")) }
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                match (x.get(k), y.get(k)) {
                    (Some(u), Some(v)) => same_json(u, v, &format!("{path}.{k}"))?,
                    _ => return Err(format!("{path}.{k}: present on one side only")),
                }
            }
            Ok(())
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().try_for_each(|(i, (u, v))| same_json(u, v, &format!("{path}[{i}]")))
        }
        _ if a == b => Ok(()),
        _ => Err(format!("{path}: {a} != {b}")),
    }
}

fn sample_document() -> Document {
    let mut doc = Document::default();
    let mut a = Shape::create(ShapeKind::Ellipse, Point::new(40.0, 40.0), Size::new(20.0, 20.0));
    a.text = "LNA".into();
    a.set_cell("User.Gain", Cell::with_formula(18.5, "18.5 dB"));
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    c.ends[0] =
        Endpoint { mode: GlueMode::Dynamic, target: Some(a.id), t: 0.0, point: Point::new(1.0, 2.0), pin: None };
    c.ends[1].point = Point::new(100.0, 100.0);
    doc.pages[0].insert(a, None);
    doc.pages[0].insert(c, None);
    doc.pages.push(Page::new("Second"));
    doc
}

#[test]
fn diagcraft_round_trip() {
    let doc = sample_document();
    let j1 = diagcraft::to_json(&doc);
    assert_eq!(j1.get("format").and_then(Value::as_str), Some("diagcraft1"));
    let doc2 = diagcraft::from_json(j1.clone()).expect("reads its own file");
    assert_eq!(doc2.pages.len(), 2);
    assert_eq!(doc2.pages[1].name, "Second");
    assert_eq!(diagcraft::to_json(&doc2), j1);
    assert_eq!(doc2, doc);
    let gain = doc2.pages[0].shapes[0].cell("User.Gain").map(|c| c.formula.clone());
    assert_eq!(gain.as_deref(), Some("18.5 dB"));
    // bytes too
    let bytes = diagcraft::write(&doc).expect("writes");
    assert_eq!(diagcraft::read(&bytes).expect("reads"), doc);
}

#[test]
fn diagcraft_refuses_newer_and_foreign_files() {
    let mut j = diagcraft::to_json(&sample_document());
    j["format"] = Value::from("diagcraft99");
    let err = diagcraft::from_json(j).expect_err("newer");
    assert!(err.to_string().contains("newer DiagCraft"), "{err}");
    let mut j = diagcraft::to_json(&sample_document());
    j["format"] = Value::from("vectorcraft1");
    assert!(diagcraft::from_json(j).is_err());
    assert!(diagcraft::read(b"{not json").is_err());
}

#[test]
fn ldgt_versions_are_checked() {
    let mut j = ldgt::to_json(&sample_document());
    assert!(ldgt::from_json(&j).is_ok());
    j["version"] = Value::from(99);
    assert!(ldgt::from_json(&j).is_err());
    j["version"] = Value::from(1);
    assert!(ldgt::from_json(&j).is_ok());
    j["format"] = Value::from("other");
    assert!(ldgt::from_json(&j).is_err());
}

#[test]
fn auto_size_state_survives_and_old_files_keep_a_fixed_page() {
    let mut doc = Document::default();
    let p = &mut doc.pages[0];
    p.insert(Shape::create(ShapeKind::Rectangle, Point::new(-20.0, 300.0), Size::new(20.0, 10.0)), None);
    p.update_auto_size(&|_| None);
    assert_eq!(p.rect(), Rect::new(-297.0, 0.0, 297.0, 420.0));
    p.auto_size = false;

    let doc2 = diagcraft::from_json(diagcraft::to_json(&doc)).expect("round trip");
    let p2 = &doc2.pages[0];
    assert!(!p2.auto_size);
    assert_eq!(p2.rect(), Rect::new(-297.0, 0.0, 297.0, 420.0));
    assert_eq!(p2.tile_size(), Size::new(297.0, 210.0));

    // files without the flag (older .ldgt) keep a fixed page
    let mut j = ldgt::to_json(&doc);
    if let Some(page) = j["pages"][0].as_object_mut() {
        for k in ["autoSize", "tileWidth", "tileHeight", "originX", "originY"] {
            page.remove(k);
        }
    }
    let old = ldgt::from_json(&j).expect("old file");
    assert!(!old.pages[0].auto_size);
    assert_eq!(old.pages[0].rect(), Rect::new(0.0, 0.0, 594.0, 420.0));
}

#[test]
fn ldiagrams_examples_round_trip_losslessly() {
    for name in ["demo_network.ldgt", "demo_testbench.ldgt"] {
        let bytes = std::fs::read(oracle(name)).expect("fixture");
        let original: Value = serde_json::from_slice(&bytes).expect("json");
        let doc = ldgt::read(&bytes).expect("reads lDiagrams example");
        assert!(doc.pages.iter().map(|p| p.shapes.len()).sum::<usize>() > 10, "{name} has shapes");
        same_json(&original, &ldgt::to_json(&doc), name).unwrap_or_else(|e| panic!("{e}"));
        // and through the native format
        let again = diagcraft::read(&diagcraft::write(&doc).expect("write")).expect("read");
        assert_eq!(again, doc, "{name}");
    }
}

#[test]
fn clipboard_round_trip_and_ldiagrams_payloads() {
    let doc = sample_document();
    let shapes = &doc.pages[0].shapes;
    let back = clipboard::read(&clipboard::write(shapes)).expect("own payload");
    assert_eq!(&back, shapes);
    let ld = serde_json::json!({"format": "ldiagrams-shapes", "version": 3, "units": "mm",
        "shapes": [{"id": "{6f1d2a3b-0000-4000-8000-000000000001}", "kind": "Rectangle", "cells": {"PinX": 5, "Width": {"v": 10, "f": "5 mm*2"}}}]});
    let got = clipboard::read(&serde_json::to_vec(&ld).expect("json")).expect("lDiagrams payload");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].number("PinX"), 5.0);
    assert_eq!(got[0].cell("Width").map(|c| c.formula.as_str()), Some("5 mm*2"));
    assert!(clipboard::read(b"hello").is_err());
}

#[test]
fn layers_round_trip() {
    let mut doc = sample_document();
    let mut hidden = diagcraft_model::Layer::new("Cabling");
    hidden.visible = false;
    hidden.lock = true;
    doc.pages[0].layers = vec![diagcraft_model::Layer::new("Devices"), hidden];
    doc.pages[0].shapes[0].set_value(diagcraft_model::names::LAYER_MEMBER, "0;1");
    let back = diagcraft::from_json(diagcraft::to_json(&doc)).expect("reads its own file");
    assert_eq!(back, doc);
    assert!(diagcraft::to_json(&sample_document())["pages"][0].get("layers").is_none());
}

#[test]
fn drawing_scale_round_trips() {
    let mut doc = sample_document();
    doc.pages[0].scale = 50.0;
    doc.pages[0].units = diagcraft_model::Unit::Centimetre;
    let back = diagcraft::from_json(diagcraft::to_json(&doc)).expect("reads its own file");
    assert_eq!(back, doc);
    assert!(diagcraft::to_json(&sample_document())["pages"][0].get("scale").is_none());
}

/// A page with a data link and data graphics of every kind.
pub fn with_data(mut doc: Document) -> Document {
    use diagcraft_model::Color;
    use diagcraft_model::data::{DataGraphicItem, DataGraphicKind, DataGraphics, DataLink, ValueColor};
    let id = doc.pages[0].shapes[0].id;
    doc.pages[0].data_links = vec![DataLink {
        path: "C:/data/devices.xlsx".into(),
        sheet: Some("Switches".into()),
        key: "Host Name".into(),
        shapes: vec![id],
    }];
    let mut color = DataGraphicItem::new("Status", DataGraphicKind::Color);
    color.colors = vec![ValueColor { value: "Down".into(), color: Color::rgb(255, 0, 0) }];
    let mut text = DataGraphicItem::new("Model", DataGraphicKind::Text);
    text.show_name = true;
    doc.pages[0].data_graphics = DataGraphics {
        show: false,
        items: vec![
            text,
            color,
            DataGraphicItem::new("Load", DataGraphicKind::Bar),
            DataGraphicItem::new("Load", DataGraphicKind::Icon),
        ],
    };
    doc
}

#[test]
fn data_links_and_graphics_round_trip() {
    let doc = with_data(sample_document());
    let json = diagcraft::to_json(&doc);
    assert_eq!(json["pages"][0]["dataLinks"][0]["sheet"], "Switches");
    let back = diagcraft::from_json(json).expect("reads its own file");
    assert_eq!(back, doc);
    let plain = diagcraft::to_json(&sample_document());
    assert!(plain["pages"][0].get("dataLinks").is_none() && plain["pages"][0].get("dataGraphics").is_none());
    // a damaged entry is dropped, not the page
    let mut json = diagcraft::to_json(&doc);
    json["pages"][0]["dataLinks"] = serde_json::json!([42, {"path": "a.csv", "key": "Name"}]);
    json["pages"][0]["dataGraphics"] = serde_json::json!("nonsense");
    let back = diagcraft::from_json(json).expect("still reads");
    assert_eq!(back.pages[0].data_links.len(), 1);
    assert_eq!(back.pages[0].data_links[0].path, "a.csv");
    assert!(back.pages[0].data_graphics.is_default());
    assert_eq!(back.pages[0].shapes, doc.pages[0].shapes);
}

#[test]
fn tables_read_a_named_sheet() {
    use diagcraft_io::table::read_table_sheet;
    let one = r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>"#;
    let two = r#"<row r="1"><c r="A1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>2</v></c></row>"#;
    let bytes = craft::xlsx::testing::workbook(&[("First", one), ("Second", two)], &["A", "B", "x"]).unwrap();
    let t = read_table_sheet(&bytes, "xlsx", Some("second")).unwrap();
    assert_eq!(t.columns, ["B"]);
    assert_eq!(t.rows, [vec!["x"]]);
    assert_eq!(t.sheet.as_deref(), Some("Second"));
    assert_eq!(read_table_sheet(&bytes, "xlsx", None).unwrap().sheet.as_deref(), Some("First"));
    assert!(read_table_sheet(&bytes, "xlsx", Some("Third")).is_err());
    assert_eq!(read_table_sheet(b"a,b\n1,2\n", "csv", Some("ignored")).unwrap().sheet, None);
}
