//! Golden check against lDiagrams' writer: `tests/data/golden/write/*.vsdx` are what lDiagrams
//! saved (`ldiagrams-cli --script noop.lua --in X --out X.vsdx`, the build of lDiagrams v0.1.1 in
//! `build/pkg-win`; the older `build/agent-pkg` one predates the text format cells) for its example documents
//! (`examples/*.ldgt`, read here with `diagcraft_io::ldgt`) and for the Visio fixtures (read here
//! with this crate's reader). DiagCraft must write the same parts, and in every page the same
//! shapes (ids, names, types, styles), cells (values within 1e-6, formulas, units), sections,
//! rows, text and connects.

#![allow(clippy::unwrap_used, clippy::panic, reason = "test helpers fail loudly")]

use crate::write::open;
use craft::xml::{El, Node};
use diagcraft_model::Document;
use diagcraft_vsdx::write::write;
use std::path::{Path, PathBuf};

fn data(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(rel)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0)
}

/// Attribute or value text equal, numbers within tolerance.
fn same_text(a: &str, b: &str) -> bool {
    a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if near(x, y)) || same_formula(a, b)
}

/// Formulas holding numbers (`Width*0.5`, `POLYLINE(0, 0, 0.25, 1)`): the same text with every
/// number within tolerance.
fn same_formula(a: &str, b: &str) -> bool {
    let split = |s: &str| -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut in_num = false;
        for c in s.chars() {
            let num_char = c.is_ascii_digit() || c == '.' || (c == '-' && !in_num && cur.is_empty());
            if num_char != in_num && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            in_num = c.is_ascii_digit() || c == '.';
            cur.push(c);
        }
        out.push(cur);
        out
    };
    let (ta, tb) = (split(a), split(b));
    ta.len() == tb.len()
        && ta
            .iter()
            .zip(&tb)
            .all(|(x, y)| x == y || matches!((x.parse::<f64>(), y.parse::<f64>()), (Ok(p), Ok(q)) if near(p, q)))
}

fn local(n: &str) -> &str {
    n.rsplit(':').next().unwrap_or(n)
}

/// Compares two elements recursively: names, attributes (namespace declarations aside), text and
/// children in order.
fn compare(a: &El, b: &El, path: &str, diffs: &mut Vec<String>) {
    if diffs.len() > 400 {
        return;
    }
    let here = format!(
        "{path}/{}{}",
        local(&a.name),
        a.attr("N").or(a.attr("ID")).map(|n| format!("[{n}]")).unwrap_or_default()
    );
    if local(&a.name) != local(&b.name) {
        diffs.push(format!("{here}: element {} != {}", b.name, a.name));
        return;
    }
    let attrs = |e: &El| -> Vec<(String, String)> {
        let mut v: Vec<_> = e.attrs.iter().filter(|(k, _)| !k.starts_with("xmlns")).cloned().collect();
        v.sort();
        v
    };
    let (aa, ab) = (attrs(a), attrs(b));
    if aa.len() != ab.len() || aa.iter().zip(&ab).any(|(x, y)| x.0 != y.0 || !same_text(&x.1, &y.1)) {
        diffs.push(format!("{here}: attributes\n  lDiagrams: {aa:?}\n  DiagCraft: {ab:?}"));
    }
    let text = |e: &El| -> String {
        e.children.iter().filter_map(|n| if let Node::Text(t) = n { Some(t.as_str()) } else { None }).collect()
    };
    if text(a).trim() != text(b).trim() {
        diffs.push(format!("{here}: text {:?} != {:?}", text(b), text(a)));
    }
    let (ca, cb): (Vec<&El>, Vec<&El>) = (a.elements().collect(), b.elements().collect());
    if ca.len() != cb.len() {
        let names = |v: &[&El]| {
            v.iter()
                .map(|e| format!("{}{}", local(&e.name), e.attr("N").map(|n| format!("[{n}]")).unwrap_or_default()))
                .collect::<Vec<_>>()
        };
        diffs.push(format!("{here}: children\n  lDiagrams: {:?}\n  DiagCraft: {:?}", names(&ca), names(&cb)));
        return;
    }
    for (x, y) in ca.iter().zip(&cb) {
        compare(x, y, &here, diffs);
    }
}

/// Known divergence: interior points of connector routes come from `diagcraft-routing`, whose
/// orthogonal router does not always pick lDiagrams' channels; they are not compared (the ends,
/// the row count and the row types are).
fn blank_route_interiors(el: &mut El) {
    let one_d = el.local() == "Shape"
        && el.children("Cell").any(|c| c.attr("N") == Some("ObjType") && c.attr("V") == Some("2"));
    for child in el.elements_mut() {
        if one_d && child.local() == "Section" && child.attr("N") == Some("Geometry") {
            let rows = child.children("Row").count();
            for (i, row) in child.elements_mut().filter(|r| r.local() == "Row").enumerate() {
                if i > 0 && i + 1 < rows {
                    row.elements_mut().for_each(|c| c.set_attr("V", "route"));
                }
            }
        } else {
            blank_route_interiors(child);
        }
    }
}

fn xml(pkg: &craft::opc::Package, name: &str) -> El {
    let mut el = craft::xml::parse(pkg.get(name).unwrap_or_else(|| panic!("missing {name}"))).unwrap();
    blank_route_interiors(&mut el);
    el
}

/// Parts whose content is compared (the others hold dates or application names).
fn compared(name: &str) -> bool {
    name.starts_with("visio/") || name == "_rels/.rels" || name == "[Content_Types].xml"
}

fn check(name: &str, doc: &Document) -> Vec<String> {
    let golden = std::fs::read(data(&format!("golden/write/{name}.vsdx"))).unwrap();
    let (ours, _) = write(doc).unwrap();
    let (g, o) = (open(&golden), open(&ours));
    let mut gn: Vec<&str> = g.names().collect();
    let mut on: Vec<&str> = o.names().collect();
    gn.sort_unstable();
    on.sort_unstable();
    assert_eq!(on, gn, "{name}: parts");
    let mut diffs = Vec::new();
    for part in gn.iter().filter(|p| compared(p) && (p.ends_with(".xml") || p.ends_with(".rels"))) {
        compare(&xml(&g, part), &xml(&o, part), &format!("{name}:{part}"), &mut diffs);
    }
    for part in gn.iter().filter(|p| compared(p) && !p.ends_with(".xml") && !p.ends_with(".rels")) {
        assert_eq!(o.get(part), g.get(part), "{name}: {part}");
    }
    diffs
}

#[test]
fn golden_examples() {
    let mut diffs = Vec::new();
    for name in ["demo_network", "demo_superhet", "demo_testbench", "demo_sparams"] {
        let ldgt = std::fs::read(data(&format!("golden/write/{name}.ldgt"))).unwrap();
        diffs.extend(check(name, &diagcraft_io::ldgt::read(&ldgt).unwrap()));
    }
    assert!(diffs.is_empty(), "{} differences:\n{}", diffs.len(), diffs.join("\n"));
}

#[test]
fn golden_fixtures() {
    let mut diffs = Vec::new();
    for name in ["shapes", "connectors", "themed"] {
        let doc = diagcraft_vsdx::read::read(&std::fs::read(data(&format!("{name}.vsdx"))).unwrap()).unwrap().document;
        diffs.extend(check(name, &doc));
    }
    assert!(diffs.is_empty(), "{} differences:\n{}", diffs.len(), diffs.join("\n"));
}

/// Known divergence of waveforms: their drawing is laid out with DiagCraft's text metrics
/// (Helvetica widths) where headless lDiagrams estimates them, so the name column and every x
/// after it move a little. Inside a waveform (its connection points and drawn children) the
/// numbers are blanked, and the hatch child (whose line count follows the widths) loses its
/// geometry; the structure, styles, texts and the shape's own cells are still compared.
fn blank_waveform_numbers(el: &mut El, inside: bool) {
    let is_wave = el.local() == "Shape"
        && el.children("Section").any(|s| {
            s.attr("N") == Some("User")
                && s.children("Row").any(|r| r.attr("N").is_some_and(|n| n.starts_with("ldWaveJSON")))
        });
    if inside && el.local() == "Shape" {
        let hatch = el.children("Cell").any(|c| c.attr("N") == Some("LineColor") && c.attr("V") == Some("#9a9fa5"));
        if hatch {
            el.children
                .retain(|n| !matches!(n, Node::El(e) if e.local() == "Section" && e.attr("N") == Some("Geometry")));
        }
    }
    if inside && el.local() == "Cell" {
        if el.attr("V").is_some_and(|v| v.parse::<f64>().is_ok()) {
            el.set_attr("V", "n");
        }
        if el.attr("F").is_some_and(|f| f.contains("Width*") || f.contains("Height*")) {
            el.set_attr("F", "f");
        }
    }
    for child in el.elements_mut() {
        let into = inside || (is_wave && (child.local() == "Shapes" || child.attr("N") == Some("Connection")));
        blank_waveform_numbers(child, into);
    }
}

/// `waves.ldgt` and `waves.vsdx` are what lDiagrams made of four waveforms added by a script
/// (`page:add_waveform`: SPI at 120 x 48 mm, a three-lane one at 60 x 30 mm, `i2c_start_stop.json`
/// and `spi_mode0.json` at their natural size) and saved as `.ldgt` and `.vsdx`.
#[test]
fn golden_waveforms() {
    let ldgt = std::fs::read(data("golden/write/waves.ldgt")).unwrap();
    let mut doc = diagcraft_io::ldgt::read(&ldgt).unwrap();
    for s in &mut doc.pages[0].shapes {
        diagcraft_wave::sync_waveform_shape(s);
    }
    let golden = std::fs::read(data("golden/write/waves.vsdx")).unwrap();
    let (ours, warnings) = write(&doc).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let (g, o) = (open(&golden), open(&ours));
    let mut diffs = Vec::new();
    for part in g.names().filter(|p| compared(p) && (p.ends_with(".xml") || p.ends_with(".rels"))) {
        let (mut a, mut b) = (xml(&g, part), xml(&o, part));
        blank_waveform_numbers(&mut a, false);
        blank_waveform_numbers(&mut b, false);
        compare(&a, &b, &format!("waves:{part}"), &mut diffs);
    }
    assert!(diffs.is_empty(), "{} differences:\n{}", diffs.len(), diffs.join("\n"));
}
