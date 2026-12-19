//! Parametric symbols: the libraries' `generators.rhai` run by diagcraft-symgen.

use crate::{load, params, place};
use diagcraft_library::{PinType, Style, Symbol, cells, switch_style, validate_symbol};
use diagcraft_model::Document;
use diagcraft_model::kurbo::Point;
use serde_json::{Map, json};

fn pin<'a>(s: &'a Symbol, num: &str) -> Option<&'a diagcraft_library::Pin> {
    s.pins.iter().find(|p| p.number == num)
}

#[test]
fn builtin_libraries_valid() {
    let (cat, errors, n) = load();
    assert!(errors.is_empty(), "{}", errors[..errors.len().min(10)].join("\n"));
    assert_eq!(n, 12); // five symbol libraries and seven shape libraries
    assert!(cat.count() >= 580, "{}", cat.count());
    let problems = cat.validate_all(2.54);
    assert!(problems.is_empty(), "{}", problems[..problems.len().min(20)].join("\n"));
    let lib_count = |id: &str| cat.library(id).unwrap().categories.iter().map(|c| c.symbol_ids.len()).sum::<usize>();
    assert!(lib_count("network") >= 80, "{}", lib_count("network"));
    assert!(lib_count("instruments") >= 50, "{}", lib_count("instruments"));
}

#[test]
fn parametric_symbols() {
    let (cat, _, _) = load();
    let h5 = cat.find("electronics:header_1x05").expect("header_1x05 (needs generators)");
    assert_eq!(h5.pins.len(), 5);
    assert!(h5.is_parametric());
    let h7 = cat.resolve(h5, &params(&[("pins", json!("7"))])).unwrap();
    assert_eq!(h7.pins.len(), 7);
    assert!(validate_symbol(&h7, 2.54).is_empty());
    assert_eq!(h7.id, h5.id);
    assert_eq!(h7.name, h5.name);
    assert_eq!(h7.params["pins"], "7");

    let ic = cat.find("electronics:ic_custom").unwrap();
    let ic2 = cat.resolve(ic, &params(&[("table", json!("1:A:input;2:B:input;3:Y:output"))])).unwrap();
    assert_eq!(ic2.pins.len(), 3);
    assert_eq!(ic2.pins[2].kind, PinType::Output);

    let sp8 = cat.find("rf:switch_sp8t").unwrap();
    assert_eq!(sp8.pins.len(), 9);
    let r87 = cat.find("electrical:relay_87").unwrap();
    assert_eq!(r87.value, "87");

    // placing with parameters stores them
    let mut doc = Document::default();
    let i = place(&mut doc, &cat, "electronics:header_1x05", Point::new(40.0, 40.0), &params(&[("pins", json!(3))]));
    let s = &doc.pages[0].shapes[i];
    assert_eq!(s.connections.len(), 3);
    assert!(s.text_value(cells::PARAMS).contains("\"pins\""), "{}", s.text_value(cells::PARAMS));

    // the style switch regenerates from the stored parameters
    let rn =
        place(&mut doc, &cat, "electronics:resistor_network4", Point::new(60.0, 90.0), &params(&[("n", json!(3))]));
    assert_eq!(doc.pages[0].shapes[rn].connections.len(), 4);
    assert!(switch_style(&mut doc, &cat, Style::Ansi) >= 1);
    assert_eq!(doc.pages[0].shapes[rn].connections.len(), 4);
    assert!(cat.search("relay 87", 3).iter().any(|h| h.symbol.id == "electrical:relay_87"));
}

#[test]
fn equipment_parametric() {
    let (cat, _, _) = load();
    let sw24 = cat.find("network:switch_24").expect("switch_24 (needs generators)");
    assert!(sw24.is_parametric());
    assert!(pin(sw24, "eth24").is_some() && pin(sw24, "eth25").is_none() && pin(sw24, "sfp4").is_some());
    assert_eq!(sw24.data["Ports"].as_f64(), Some(28.0));
    let sw12 = cat.resolve(sw24, &params(&[("n", json!(12)), ("sfp", json!(2))])).unwrap();
    assert!(pin(&sw12, "eth12").is_some() && pin(&sw12, "eth13").is_none() && pin(&sw12, "sfp3").is_none());
    assert!(sw12.size.width < sw24.size.width);
    assert_eq!(sw12.data["Ports"].as_f64(), Some(14.0));
    assert!(validate_symbol(&sw12, 2.54).is_empty());
    // odd ports on the top edge, even ports on the bottom edge
    assert_eq!(pin(&sw12, "eth1").unwrap().pos.y, 0.0);
    assert_eq!(pin(&sw12, "eth2").unwrap().pos.y, sw12.size.height);
    let scope = cat.find("instruments:oscilloscope_4ch").unwrap();
    assert!(pin(scope, "CH4").is_some() && pin(scope, "CH5").is_none());
    let scope8 = cat.resolve(scope, &params(&[("ch", json!(8)), ("digital", json!(16))])).unwrap();
    assert!(pin(&scope8, "CH8").is_some() && pin(&scope8, "DIGITAL").is_some());
    assert!(validate_symbol(&scope8, 2.54).is_empty());
    let vna4 = cat.find("instruments:vna_4port").unwrap();
    assert!(pin(vna4, "PORT4").is_some() && pin(vna4, "REF_OUT").is_some());
    let rack = cat.find("network:rack_42u").unwrap();
    assert!(pin(rack, "U1").is_some() && pin(rack, "U42").is_some() && pin(rack, "U43").is_none());
    assert!(pin(rack, "U1").unwrap().pos.y > pin(rack, "U42").unwrap().pos.y); // U1 at the bottom
    let psu = cat.find("instruments:psu_triple").unwrap();
    assert!(pin(psu, "CH3_P").is_some() && pin(psu, "CH3_N").is_some());
    assert_eq!(pin(psu, "CH1_P").unwrap().kind, PinType::PowerOut);

    let in_top = |q: &str, id: &str, n: usize| cat.search(q, n).iter().any(|h| h.symbol.id == id);
    for (q, id, n) in [
        ("ToR", "network:switch_tor_48", 3),
        ("PoE switch", "network:switch_poe_24", 5),
        ("scope", "instruments:oscilloscope_4ch", 8),
        ("VNA", "instruments:vna_2port", 5),
        ("PSU", "instruments:psu_single", 5),
    ] {
        assert!(in_top(q, id, n), "{q} -> {id}");
    }
    let _ = Map::<String, serde_json::Value>::new();
}
