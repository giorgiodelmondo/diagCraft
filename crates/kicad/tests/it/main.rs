//! diagcraft-kicad integration tests, ported from lDiagrams `tests/test_library.cpp` (kicadImport)
//! plus S-expression parser tests.

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

mod parser;

use std::path::{Path, PathBuf};

use diagcraft_kicad::{
    CATEGORY_ID, KicadError, convert_kicad_sym, import_kicad_library_file, library_id_for, sanitize_id,
    to_library_json_text,
};
use serde_json::Value;

const GRID: f64 = 1.27;

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/fixture.kicad_sym")
}

fn fixture() -> String {
    std::fs::read_to_string(fixture_path()).unwrap()
}

fn symbols(lib: &diagcraft_kicad::ImportedLibrary) -> Vec<Value> {
    lib.categories[0].1["symbols"].as_array().unwrap().clone()
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

fn on_grid(v: f64) -> bool {
    (v / GRID - (v / GRID).round()).abs() < 1e-6
}

/// The checks of lDiagrams `validateSymbol(s, 1.27)` that apply to imported symbols.
fn validate(s: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let id = s["id"].as_str().unwrap_or_default();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')) {
        problems.push(format!("{id}: bad id"));
    }
    if s["name"].as_str().unwrap_or_default().trim().is_empty() {
        problems.push(format!("{id}: empty name"));
    }
    let (w, h) = (f(&s["size"][0]), f(&s["size"][1]));
    if !(w > 0.0 && h > 0.0) || !on_grid(w) || !on_grid(h) {
        problems.push(format!("{id}: bad size {w} x {h}"));
    }
    let mut numbers = std::collections::HashSet::new();
    for p in s["pins"].as_array().into_iter().flatten() {
        let (x, y) = (f(&p["at"][0]), f(&p["at"][1]));
        if !(-1e-9..=w + 1e-9).contains(&x) || !(-1e-9..=h + 1e-9).contains(&y) {
            problems.push(format!("{id}: pin outside the box"));
        }
        if !on_grid(x) || !on_grid(y) {
            problems.push(format!("{id}: pin off grid ({x}, {y})"));
        }
        if !numbers.insert(p["number"].as_str().unwrap().to_owned()) {
            problems.push(format!("{id}: duplicate pin number"));
        }
    }
    problems
}

fn pin_type(p: &Value) -> &str {
    p.get("type").and_then(Value::as_str).unwrap_or("passive")
}

fn pin_name(p: &Value) -> &str {
    p.get("name").and_then(Value::as_str).unwrap_or_else(|| p["number"].as_str().unwrap())
}

fn check_resistor(r: &Value) {
    assert_eq!(r["id"], "R_Small");
    assert_eq!(r["name"], "R_Small");
    assert_eq!(r["prefix"], "R");
    assert_eq!(r["description"], "Resistor, small symbol");
    assert_eq!(r["keywords"], "R resistor");
    assert_eq!(r["size"], serde_json::json!([2.54, 5.08]));
    let pins = r["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[0]["dir"], "up"); // KiCad angle 270 at the top: the wire leaves upwards
    assert_eq!(pins[1]["dir"], "down");
    assert_eq!(pins[0]["at"], serde_json::json!([1.27, 0]));
    assert_eq!(pins[1]["at"], serde_json::json!([1.27, 5.08]));
    assert_eq!(pins[0]["length"], 0.762);
    assert!(pins[0].get("name").is_none()); // "~": the number
    assert!(pins[0].get("type").is_none()); // passive
    assert_eq!(r["label"], "right");
    assert!(r.get("data").is_none()); // empty Footprint, "~" Datasheet
    // body rectangle only: pin names and numbers are hidden
    let g = r["graphics"].as_array().unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0]["rect"][0], 0.508);
    assert_eq!(g[0]["rect"][1], 0.762);
}

fn check_opamp(op: &Value) {
    let pins = op["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 3); // unit 1 only (units 2 and 3 are skipped)
    assert_eq!(op["prefix"], "U");
    assert_eq!(op["description"], "Operational amplifier, two units");
    assert_eq!(pin_name(&pins[1]), "-");
    assert_eq!(pin_type(&pins[1]), "input");
    assert_eq!(pins[1]["dir"], "left");
    assert_eq!(pin_type(&pins[0]), "output");
    assert_eq!(pins[0]["dir"], "right");
    assert!(f(&pins[2]["at"][1]) < f(&pins[1]["at"][1])); // "+" at y = +2.54 (KiCad y-up) is above "-"
    let g = op["graphics"].as_array().unwrap();
    let has_arc = g.iter().any(|it| it.get("d").and_then(Value::as_str).is_some_and(|d| d.contains('A')));
    let has_circle = g.iter().any(|it| it.get("circle").is_some() && it["fill"] == "solid");
    let has_text = g.iter().any(|it| it["text"] == "A");
    let has_bg = g.iter().any(|it| it.get("d").is_some() && it["fill"] == "bg");
    assert!(has_arc && has_circle && has_text && has_bg);
    // pin name texts inside the body for "-" and "+", numbers along all three pin lines
    assert!(g.iter().any(|it| it["text"] == "-" && it["align"] == "l"));
    assert!(g.iter().any(|it| it["text"] == "+"));
    for n in ["1", "2", "3"] {
        assert!(g.iter().any(|it| it["text"] == n), "pin number {n}");
    }
}

fn check_extends(lm: &Value, op: &Value) {
    assert_eq!(lm["name"], "LM358");
    assert_eq!(lm["value"], "LM358");
    assert_eq!(lm["pins"].as_array().unwrap().len(), 3);
    assert!(lm["keywords"].as_str().unwrap().split(' ').any(|k| k == "dual"));
    assert_eq!(lm["size"], op["size"]);
    assert_eq!(lm["pins"], op["pins"]);
}

fn check_power(gnd: &Value) {
    assert!(gnd.get("prefix").is_none()); // "#PWR"
    assert_eq!(gnd["value"], "GND");
    let pins = gnd["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 1);
    assert_eq!(pin_type(&pins[0]), "power_in");
    assert!(pins[0].get("length").is_none()); // hidden pin: no pin line
    assert_eq!(pins[0]["at"][1], 0);
}

#[test]
fn kicad_import() {
    let lib = convert_kicad_sym(&fixture(), "kicad_fixture", "fixture").unwrap();
    let syms = symbols(&lib);
    assert_eq!(syms.len(), 4);
    assert_eq!(lib.symbol_count(), 4);
    let problems: Vec<String> = syms.iter().flat_map(validate).collect();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(lib.warnings.is_empty(), "{:?}", lib.warnings);
    check_resistor(&syms[0]);
    check_opamp(&syms[1]);
    check_extends(&syms[2], &syms[1]); // LM358 extends OpAmp_Generic
    check_power(&syms[3]);

    // library and category JSON
    assert_eq!(lib.library["id"], "kicad_fixture");
    assert_eq!(lib.library["name"], "fixture (KiCad)");
    assert_eq!(lib.library["order"], 300);
    assert_eq!(lib.library["categories"], serde_json::json!([CATEGORY_ID]));
    assert_eq!(lib.categories[0].0, "symbols");
    assert_eq!(lib.categories[0].1["name"], "fixture");
}

#[test]
fn kicad_import_file() {
    let out = std::env::temp_dir().join(format!("diagcraft-kicad-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let report = import_kicad_library_file(&fixture_path(), &out).unwrap();
    assert_eq!(report.count, 4);
    assert_eq!(report.dir, out.join("kicad_fixture"));
    let library = std::fs::read_to_string(report.dir.join("library.json")).unwrap();
    assert_eq!(
        library,
        "{\n    \"categories\": [\n        \"symbols\"\n    ],\n    \"id\": \"kicad_fixture\",\n    \
         \"name\": \"fixture (KiCad)\",\n    \"order\": 300\n}\n"
    );
    let cat_text = std::fs::read_to_string(report.dir.join("symbols.json")).unwrap();
    let cat: Value = serde_json::from_str(&cat_text).unwrap();
    let direct = convert_kicad_sym(&fixture(), "kicad_fixture", "fixture").unwrap();
    assert_eq!(cat, direct.categories[0].1);
    assert_eq!(cat_text, to_library_json_text(&direct.categories[0].1));
    // Qt-style numbers: integral values without a fraction, keys sorted
    assert!(cat_text.contains("\"at\": [\n                        1.27,\n                        0\n"));
    assert!(!cat_text.contains(".0,") && !cat_text.contains(".0\n"));
    let r = &cat["symbols"][0];
    let keys: Vec<&String> = r.as_object().unwrap().keys().collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    // re-import replaces the files
    let again = import_kicad_library_file(&fixture_path(), &out).unwrap();
    assert_eq!(again.count, 4);
    std::fs::remove_dir_all(&out).unwrap();
}

#[test]
fn kicad_import_errors() {
    assert!(matches!(convert_kicad_sym("(not_a_lib)", "x", "x"), Err(KicadError::NotASymbolLibrary)));
    assert!(matches!(convert_kicad_sym("(kicad_symbol_lib (symbol \"x\"", "x", "x"), Err(KicadError::Parse { .. })));
    assert!(matches!(convert_kicad_sym("(kicad_symbol_lib (version 1))", "x", "x"), Err(KicadError::NoSymbols)));
    let missing = convert_kicad_sym("(kicad_symbol_lib (symbol \"A\" (extends \"B\")))", "x", "x");
    assert!(matches!(missing, Err(KicadError::NoSymbols)));
    let err = import_kicad_library_file(Path::new("does/not/exist.kicad_sym"), &std::env::temp_dir());
    assert!(matches!(err, Err(KicadError::Io { .. })));
}

#[test]
fn kicad_import_warnings_and_edge_cases() {
    let text = r#"(kicad_symbol_lib
        (symbol "A/B C"
            (property "Reference" "Q12?" (at 0 0 0))
            (property "Datasheet" "http://x" (at 0 0 0))
            (symbol "A/B C_1_1"
                (rectangle (start -2.54 2.54) (end 2.54 -2.54) (fill (type background)))
                (image (at 0 0))
                (image (at 1 1))
                (text "~{RST}" (at 0 0 90) (effects (font (size 1.27 1.27)) (justify left)))
                (text "hidden" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))
                (pin free line (at -5.08 0 0) (length 2.54) (name "X") (number "1"))
                (pin weird line (at 5.08 0 180) (length 2.54) (name "Y") (number "1"))
            )
            (symbol "A/B C_1_2" (pin input line (at 0 5.08 270) (length 2.54) (name "Z") (number "9")))
        )
        (symbol "A:B C" (symbol "A:B C_1_1" (circle (center 0 0) (radius 1.27))))
        (symbol "Loop1" (extends "Loop2"))
        (symbol "Loop2" (extends "Loop1"))
        (symbol "Empty")
    )"#;
    let lib = convert_kicad_sym(text, "kicad_t", "t").unwrap();
    let syms = symbols(&lib);
    assert_eq!(syms.len(), 2);
    assert_eq!(syms[0]["id"], "A_B_C");
    assert_eq!(syms[1]["id"], "A_B_C_2");
    assert_eq!(syms[0]["prefix"], "Q");
    assert_eq!(syms[0]["data"]["Datasheet"], "http://x");
    let pins = syms[0]["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 2); // De Morgan body style 2 skipped
    assert_eq!(pin_type(&pins[0]), "unspecified");
    assert_eq!(pin_type(&pins[1]), "unspecified");
    assert_eq!(pins[0]["number"], "1");
    assert_eq!(pins[1]["number"], "1_2");
    let g = syms[0]["graphics"].as_array().unwrap();
    let t = g.iter().find(|it| it["text"] == "RST").unwrap();
    assert_eq!(t["rot"], -90);
    assert_eq!(t["align"], "l");
    assert!(!g.iter().any(|it| it["text"] == "hidden"));
    assert_eq!(lib.warnings.iter().filter(|w| *w == "unsupported element: image").count(), 1);
    assert!(lib.warnings.iter().any(|w| w.starts_with("Loop1: parent symbol")));
    assert!(lib.warnings.iter().any(|w| w == "Empty: no graphics"));
    for s in &syms {
        assert!(validate(s).is_empty(), "{:?}", validate(s));
    }
}

#[test]
fn ids() {
    assert_eq!(sanitize_id("a b//c.d-e_f"), "a_b_c.d-e_f");
    assert_eq!(sanitize_id("Ω"), "_");
    assert_eq!(library_id_for("Device Lib"), "kicad_Device_Lib");
}

#[test]
fn qt_json_formatting() {
    let v = serde_json::json!({"b": [0.0001, 0.001, 0.0012, 1e17, -2.5, 3, []], "a": "q\"\\\n\u{1}é"});
    assert_eq!(
        to_library_json_text(&v),
        "{\n    \"a\": \"q\\\"\\\\\\n\\u0001é\",\n    \"b\": [\n        1e-04,\n        0.001,\n        0.0012,\n        \
         1e+17,\n        -2.5,\n        3,\n        [\n        ]\n    ]\n}\n"
    );
}
