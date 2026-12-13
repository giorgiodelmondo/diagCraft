//! The example scripts of `scripts/examples` (lDiagrams renumberRefdes, and a run of every
//! non-RF example).

use diagcraft_model::GlueMode;

use crate::{Fixture, scripts_dir};

fn example(f: &mut Fixture, name: &str) -> diagcraft_script::RunResult {
    let r = f.rt.run_file(&mut f.ed, &scripts_dir().join("examples").join(name));
    assert!(r.ok, "{name}: {}", r.error);
    r
}

#[test]
fn renumber_refdes() {
    let mut f = Fixture::new();
    f.ok(r#"
        let p = app.page;
        p.add_shape(#{x: 50, y: 10, text: "R?"});
        p.add_shape(#{x: 10, y: 12, text: "R?"});
        p.add_shape(#{x: 10, y: 50, text: "C?"});
        p.add_shape(#{x: 30, y: 50, text: "R5"});
        p.add_shape(#{x: 60, y: 50, text: "LNA"});
    "#);
    let r = example(&mut f, "renumber_refdes.rhai");
    assert_eq!(r.values, ["4"]);
    let texts: Vec<&str> = f.page().shapes.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["R2", "R1", "C1", "R3", "LNA"]);
    assert!(f.printed().iter().any(|l| l == "Renumbered 4 of 4 designators (C x1, R x3)"), "{:?}", f.printed());
    assert_eq!(f.ed.session.undo_text(), Some("Renumber Reference Designators"));
}

#[test]
fn demo_network() {
    let mut f = Fixture::new();
    example(&mut f, "demo_network.rhai");
    let page = f.page();
    assert_eq!(page.name, "Office network");
    let connectors: Vec<_> = page.shapes.iter().filter(|s| s.is_connector()).collect();
    assert_eq!(connectors.len(), 11);
    assert!(connectors.iter().all(|c| c.ends.iter().all(|e| e.mode != GlueMode::Free)));
    assert_eq!(page.shapes.iter().filter(|s| s.text_value("Prop.Hostname") == "core01").count(), 1);
    assert_eq!(f.ed.session.undo_text(), Some("Demo network"));
}

#[test]
fn demo_testbench() {
    let mut f = Fixture::new();
    example(&mut f, "demo_testbench.rhai");
    let page = f.page();
    assert_eq!(page.name, "LNA test bench");
    let connectors: Vec<_> = page.shapes.iter().filter(|s| s.is_connector()).collect();
    assert_eq!(connectors.len(), 8);
    assert!(connectors.iter().all(|c| c.ends.iter().all(|e| e.mode != GlueMode::Free)));
    assert!(connectors.iter().any(|c| c.line_color().to_string() == "#7c3aed"));
    assert!(f.ed.selection().is_empty());
}

#[test]
fn spi_waveform() {
    let mut f = Fixture::new();
    let r = example(&mut f, "spi_waveform.rhai");
    assert_eq!(r.values, ["SPI waveform for 0xA5 (8 bits) on 'Page-1'"]);
    let wave = &f.page().shapes[0];
    assert_eq!(wave.kind, diagcraft_model::ShapeKind::Waveform);
    let json = wave.text_value("User.ldWaveJSON");
    assert!(json.contains("0xA5"), "{json}");
    assert!(json.contains(r#""data": ["1", "0", "1", "0", "0", "1", "0", "1"]"#), "{json}");
    assert_eq!(f.ed.selection(), vec![wave.id]);
}

#[test]
fn util_library() {
    let mut f = Fixture::new();
    f.ok(r#"
        import "ld_util" as util;
        let p = app.page;
        let a = p.add_shape(#{x: 20, y: 20, w: 10, h: 10});
        let b = p.add_shape(#{x: 60, y: 40, w: 10, h: 10});
        let wires = util::chain(p, [a, b]);
        let box = util::bbox([a, b]);
        let fresh = util::blank_page("Fresh");
    "#);
    assert_eq!(f.eval("wires.len()"), "1");
    assert_eq!(f.eval("`${box.x},${box.y},${box.w},${box.h}`"), "15.0,15.0,50.0,30.0");
    assert_eq!(f.eval("fresh.name"), "Fresh");
    assert_eq!(f.eval("app.page == fresh"), "true");
    assert_eq!(f.eval("import \"ld_util\" as util; util::join([1, 2, 3], \"-\")"), "1-2-3");
    // ld.run_script runs a file below a script folder, with ARGS.
    assert_eq!(f.eval("ld.run_script(\"examples/renumber_refdes.rhai\")"), "0");
}
