//! create_symbol / search_symbols / symbol_label.

use crate::{catalog, place};
use diagcraft_library::cells;
use diagcraft_model::kurbo::Point;
use diagcraft_model::{CellValue, Document, names};
use diagcraft_ops::{PlaceOptions, create_symbol, search_symbols, symbol_label};

#[test]
fn place_numbers_designators_and_labels() {
    let mut doc = Document::default();
    let a = place(&mut doc, "electronics:regulator", 60.0, 80.0, &PlaceOptions::default());
    let b = place(&mut doc, "electronics:regulator", 100.0, 80.0, &PlaceOptions::default());
    let page = &doc.pages[0];
    let (a, b) = (page.shape(a).unwrap(), page.shape(b).unwrap());
    assert_eq!(a.text_value(cells::REF_DES), "U1");
    assert_eq!(b.text_value(cells::REF_DES), "U2");
    assert_eq!(a.text, "U1\n7805");
    assert_eq!(a.text_value(cells::SYMBOL), "electronics:regulator");
    assert_eq!(a.pin(), Point::new(60.0, 80.0));
}

#[test]
fn place_options_override_designator_value_data_and_angle() {
    let mut doc = Document::default();
    let options = PlaceOptions {
        ref_des: "FL7".into(),
        value: "LM7805".into(),
        data: [("Gain".to_owned(), CellValue::Number(20.0))].into_iter().collect(),
        angle: 90.0,
        ..PlaceOptions::default()
    };
    let id = place(&mut doc, "electronics:regulator", 100.0, 80.0, &options);
    let s = doc.pages[0].shape(id).unwrap();
    assert_eq!(s.text, "FL7\nLM7805");
    assert_eq!(s.text_value(cells::REF_DES), "FL7");
    assert_eq!(s.text_value(cells::VALUE), "LM7805");
    assert_eq!(s.number("Prop.Gain"), 20.0);
    assert_eq!(s.number(names::ANGLE), 90.0);
    assert_eq!(symbol_label(s).as_deref(), Some("FL7\nLM7805"));
}

#[test]
fn place_errors() {
    let doc = Document::default();
    let o = PlaceOptions::default();
    let err = create_symbol(catalog(), &doc, 0, "electronics:nope", Point::new(1.0, 1.0), &o).unwrap_err();
    assert!(err.starts_with("unknown symbol 'electronics:nope'"), "{err}");
    let err = create_symbol(catalog(), &doc, 0, "electronics:regulator", Point::new(f64::NAN, 1.0), &o).unwrap_err();
    assert_eq!(err, "position must be finite");
    assert!(create_symbol(catalog(), &doc, 3, "electronics:regulator", Point::new(1.0, 1.0), &o).is_err());
}

#[test]
fn parametric_symbols_take_params() {
    let doc = Document::default();
    let mut o = PlaceOptions::default();
    o.params.insert("pins".into(), serde_json::json!(4));
    let shapes = create_symbol(catalog(), &doc, 0, "electronics:header_1x02", Point::new(50.0, 50.0), &o).unwrap();
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].connections.len(), 4, "the generator made 4 pins");
}

#[test]
fn search_lists_ids_pins_and_details() {
    let hits = search_symbols(catalog(), "voltage regulator", 5);
    let arr = hits.as_array().unwrap();
    assert!(!arr.is_empty() && arr.len() <= 5);
    let reg = arr.iter().find(|h| h["id"] == "electronics:regulator").expect("regulator found");
    for key in ["id", "name", "library", "category", "size", "pins", "prefix", "value"] {
        assert!(reg.get(key).is_some(), "missing {key}: {reg}");
    }
    assert_eq!(reg["library"], "electronics");
    assert_eq!(reg["prefix"], "U");
    assert_eq!(reg["pins"][0]["number"], "1");
    assert_eq!(reg["pins"][0]["name"], "IN");
    assert!(reg["pins"][0]["type"].is_string());
    assert!(reg["size"]["w"].as_f64().unwrap() > 0.0);

    // limit 0 still returns the best hit; parametric symbols show their parameters
    assert_eq!(search_symbols(catalog(), "regulator", 0).as_array().unwrap().len(), 1);
    let headers = search_symbols(catalog(), "pin header", 50);
    assert!(headers.as_array().unwrap().iter().any(|h| h.get("params").is_some()), "{headers}");
    assert_eq!(search_symbols(catalog(), "  ", 5).as_array().unwrap().len(), 0);
}
