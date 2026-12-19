//! The built-in libraries: loading, validity, JSON round trip, equipment libraries.

use crate::{catalog, load, pin_index, place};
use diagcraft_library::{
    Catalog, Library, LibraryKind, Pin, PinType, Style, Symbol, cells, symbol_from_json, symbol_sections,
    symbol_to_json, validate_symbol,
};
use diagcraft_model::Document;
use diagcraft_model::kurbo::{Point, Vec2};
use serde_json::Map;
use std::collections::HashSet;

/// Everything that does not need the generators (parametric symbols may be missing).
#[test]
fn static_libraries_valid() {
    let (cat, errors, n) = load();
    assert_eq!(n, 12); // electronics, electrical, rf, network, instruments; uml, statemachine, bpmn, orgchart,
    // floorplan, timeline, general (masters)
    for e in &errors {
        assert!(e.contains("generator"), "{e}");
    }
    let problems = cat.validate_all(2.54); // every pin on the 2.54 mm grid
    assert!(problems.is_empty(), "{}", problems[..problems.len().min(20)].join("\n"));
    let mut ids = HashSet::new();
    let mut variants = 0;
    for s in cat.symbols() {
        assert!(ids.insert(s.id.clone()), "{}", s.id);
        if s.master.is_some() {
            continue; // shape libraries: see masters.rs
        }
        if !s.styles.is_empty() {
            assert!(s.styles.contains_key(&Style::Iec) && s.styles.contains_key(&Style::Ansi), "{}", s.id);
            assert_ne!(symbol_sections(s, Style::Iec), symbol_sections(s, Style::Ansi), "{}", s.id);
            variants += 1;
        }
        assert!(!symbol_sections(s, Style::Iec).is_empty(), "{}", s.id);
    }
    assert!(variants >= 40);
    for id in [
        "electronics:resistor",
        "electronics:capacitor_polarized",
        "electronics:inductor",
        "electronics:ground",
        "electronics:and2",
        "electronics:nor3",
        "electronics:fuse",
        "electronics:switch_spst",
        "electronics:diode",
        "electrical:breaker",
    ] {
        assert!(cat.find(id).is_some_and(Symbol::has_variants), "{id}");
    }
    for lib in ["electronics", "rf", "electrical", "network", "instruments"] {
        assert!(cat.library(lib).is_some(), "{lib}");
    }
    let net = cat.library("network").unwrap();
    let te = cat.library("instruments").unwrap();
    assert!(net.order > cat.library("rf").unwrap().order && te.order > net.order);
}

#[test]
fn json_round_trip() {
    let cat = catalog();
    for s in cat.symbols() {
        let back = symbol_from_json(&symbol_to_json(s), &s.library, &s.category).unwrap();
        assert_eq!(&back, s, "{}", s.id);
    }
}

#[test]
fn json_errors() {
    let parse = |text: &str| {
        let v: serde_json::Value = serde_json::from_str(text).unwrap();
        symbol_from_json(v.as_object().unwrap(), "lib", "cat")
    };
    assert!(parse(r#"{"name": "x"}"#).unwrap_err().to_string().contains("without id"));
    assert!(parse(r#"{"id": "x", "graphics": [{"circle": [1, 2]}]}"#).is_err());
    assert!(parse(r#"{"id": "x", "graphics": [{"d": "M0 0", "fill": "red"}]}"#).is_err());
    assert!(parse(r#"{"id": "x", "styles": {"din": []}}"#).is_err());
    assert!(parse(r#"{"id": "x", "pins": [{"number": 1, "at": [0, 0], "dir": "sideways"}]}"#).is_err());
    let s =
        parse(r#"{"id": "x", "size": [5, 5], "pins": [{"number": 1, "at": [0, 0], "dir": [0, 2], "type": "bidi"}]}"#)
            .unwrap();
    assert_eq!(s.id, "lib:x");
    assert_eq!(s.name, "x");
    assert_eq!(s.pins[0].number, "1");
    assert_eq!(s.pins[0].dir, Vec2::new(0.0, 1.0));
    assert_eq!(s.pins[0].kind, PinType::Bidirectional);
    let problems = validate_symbol(&s, 0.0);
    assert!(problems.is_empty(), "{problems:?}");
    let mut bad = s.clone();
    bad.styles.insert(Style::Iec, Vec::new());
    bad.label = "middle".into();
    bad.pins.push(Pin { number: "1".into(), pos: Point::new(9.0, 0.3), dir: Vec2::new(1.0, 0.0), ..Pin::default() });
    let problems = validate_symbol(&bad, 2.54).join("\n");
    for p in [
        "single style variant",
        "unknown label",
        "duplicate pin number 1",
        "outside the symbol box",
        "off the 2.54 mm grid",
    ] {
        assert!(problems.contains(p), "{p}: {problems}");
    }
}

#[test]
fn in_memory_libraries() {
    let mut cat = Catalog::new();
    let sym = Symbol {
        local_id: "box".into(),
        name: "Box".into(),
        size: diagcraft_model::kurbo::Size::new(10.0, 10.0),
        ..Symbol::default()
    };
    let lib = Library {
        id: "mem".into(),
        name: "Memory".into(),
        kind: LibraryKind::Memory,
        categories: vec![diagcraft_library::Category {
            id: "c".into(),
            name: "C".into(),
            symbol_ids: vec!["mem:box".into()],
        }],
        ..Library::default()
    };
    let rev = cat.revision();
    assert!(cat.add_library(lib.clone(), vec![sym.clone()]).is_empty());
    assert!(cat.revision() > rev);
    assert_eq!(cat.find("mem:box").unwrap().library, "mem");
    assert_eq!(cat.symbols_in("mem", "c").len(), 1);
    assert!(cat.add_library(lib, vec![sym]).is_empty()); // replaces
    assert_eq!(cat.count(), 1);
    assert!(cat.remove_library("mem"));
    assert!(!cat.remove_library("mem"));
    assert_eq!(cat.count(), 0);
}

/// Network equipment and test & measurement libraries: categories, named ports on the box edges,
/// shape data, synonyms, placement (the parametric part is in `parametric`).
#[test]
fn equipment_libraries() {
    let cat = catalog();
    let net = cat.library("network").unwrap();
    let te = cat.library("instruments").unwrap();
    let net_cats: Vec<&str> = net.categories.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(net_cats, ["endpoints", "switching", "wireless", "infrastructure", "industrial", "links"]);
    let te_cats: Vec<&str> = te.categories.iter().map(|c| c.id.as_str()).collect();
    for c in ["oscilloscopes", "spectrum", "probes", "chambers"] {
        assert!(te_cats.contains(&c), "{c}");
    }

    for s in cat.symbols() {
        if s.library != "network" && s.library != "instruments" {
            continue;
        }
        assert!(!s.pins.is_empty(), "{}", s.id);
        for p in &s.pins {
            let on_edge = p.pos.x.abs() < 1e-6
                || p.pos.y.abs() < 1e-6
                || (p.pos.x - s.size.width).abs() < 1e-6
                || (p.pos.y - s.size.height).abs() < 1e-6;
            assert!(on_edge, "{} {}", s.id, p.number);
        }
        let keys: &[&str] = if s.library == "network" {
            &["Hostname", "IP", "MAC", "Model", "VLAN", "Ports", "Speed"]
        } else {
            &["Manufacturer", "Model", "Serial", "CalDue", "AssetTag"]
        };
        for k in keys {
            assert!(s.data.contains_key(*k), "{} {k}", s.id);
        }
    }
}

#[test]
fn equipment_ports_and_placement() {
    let cat = catalog();
    let pin = |s: &Symbol, num: &str| s.pins.iter().find(|p| p.number == num).cloned();
    let router = cat.find("network:router").unwrap();
    for n in ["wan", "lan4", "console", "power"] {
        assert!(pin(router, n).is_some(), "{n}");
    }
    assert_eq!(pin(router, "power").unwrap().kind, PinType::PowerIn);
    let sa = cat.find("instruments:spectrum_analyzer").unwrap();
    let rf_in = pin(sa, "RF_IN").unwrap();
    assert!(rf_in.name == "RF IN" && rf_in.kind == PinType::Input && rf_in.dir == Vec2::new(0.0, 1.0));
    let ref_in = pin(sa, "REF_IN").unwrap();
    assert!(ref_in.name == "10 MHz REF IN" && ref_in.pos.y == 0.0); // rear panel on top
    assert!(pin(sa, "GPIB").is_some() && pin(sa, "LAN").is_some() && pin(sa, "USB").is_some());
    assert_eq!(sa.data["FrequencyRange"], "9 kHz - 26.5 GHz");

    // placement: Prop data and named connection points
    let mut doc = Document::default();
    let f = place(&mut doc, &cat, "network:ngfw", Point::new(60.0, 60.0), &Map::new());
    let f1 = &doc.pages[0].shapes[f];
    assert_eq!(f1.text_value(cells::REF_DES), "FW1");
    assert!(f1.has_cell("Prop.Hostname") && f1.has_cell("Prop.IP") && f1.has_cell("Prop.VLAN"));
    assert!(pin_index(f1, "wan1").is_some() && pin_index(f1, "mgmt").is_some());
    let s = place(&mut doc, &cat, "instruments:spectrum_analyzer", Point::new(120.0, 60.0), &Map::new());
    let s1 = &doc.pages[0].shapes[s];
    assert!(s1.has_cell("Prop.CalDue") && s1.has_cell("Prop.AssetTag"));
    assert!(pin_index(s1, "RF_IN").is_some());
}

#[test]
fn equipment_search() {
    let cat = catalog();
    let in_top = |q: &str, id: &str, n: usize| cat.search(q, n).iter().any(|h| h.symbol.id == id);
    for (q, id, n) in [
        ("AP", "network:access_point", 5),
        ("wifi", "network:access_point", 5),
        ("firewall", "network:firewall", 3),
        ("NGFW", "network:ngfw", 3),
        ("FW", "network:firewall", 5),
        ("SA", "instruments:spectrum_analyzer", 8),
        ("AWG", "instruments:awg", 3),
        ("DMM", "instruments:dmm_bench", 5),
        ("SG", "instruments:rf_signal_generator", 8),
        ("multimeter", "instruments:dmm_handheld", 5),
        ("rubidium", "instruments:rubidium_standard", 3),
    ] {
        assert!(in_top(q, id, n), "{q} -> {id}");
    }
}

#[test]
fn catalog_is_send_sync() {
    fn check<T: Send + Sync>() {}
    check::<diagcraft_library::Catalog>();
}
