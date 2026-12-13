//! The object model (lDiagrams objectModelCrud, shapeDataAndCells, connectPerimeterAndDynamic,
//! traversal, selection).

use diagcraft_model::kurbo::Size;
use diagcraft_model::{CellValue, GlueMode};

use crate::{Fixture, near};

#[test]
fn object_model_crud() {
    let mut f = Fixture::new();
    f.ok(r##"
        let p = app.page;
        let a = p.add_shape(#{kind: "rectangle", x: 40, y: 50, w: 30, h: 20, text: "LNA", fill: "#ff0000"});
        let b = p.add_shape(#{kind: "ellipse", x: 120, y: 50, text: "Mixer"});
        if !(a.kind == "rectangle" && b.kind == "ellipse") { throw "kind"; }
        if !(a.x == 40 && a.y == 50 && a.w == 30 && a.h == 20) { throw "geometry"; }
        a.x = 60; a.w = 36; a.text = "LNA2"; a.angle = 15;
        if p.find(a.id) != a { throw "find"; }
        if p.count != 2 { throw "count"; }
        let n = 0;
        for s in p.shapes() { n += 1; }
        if n != 2 { throw "shapes"; }
        b.delete();
    "##);
    assert_eq!(f.shape_count(), 1);
    let s = &f.page().shapes[0];
    assert_eq!(s.text, "LNA2");
    assert!(near(s.pin().x, 60.0, 1e-9));
    assert!(near(s.size().width, 36.0, 1e-9));
    assert!(near(s.angle(), 15.0, 1e-9));
    assert_eq!(s.fill_color().to_string(), "#ff0000");

    // Pages
    assert_eq!(f.eval("doc.page_count"), "1");
    f.ok("let p = doc.add_page(\"Second\"); p.name = \"Renamed\"; p.set_size(420, 297);");
    let doc = f.ed.session.document();
    assert_eq!(doc.pages.len(), 2);
    assert_eq!(doc.pages[1].name, "Renamed");
    assert_eq!(doc.pages[1].size, Size::new(420.0, 297.0));
    assert_eq!(f.eval("doc.page(\"Renamed\").index"), "2");
    assert_eq!(f.eval("doc.page(1) == app.page"), "true");
    assert_eq!(f.eval("doc.page(7) == ()"), "true");
    assert!(!f.run("app.page.add_shape(#{w: -1})").ok);
    assert!(!f.run("app.page.add_shape(#{fill: \"notacolour\"})").ok);

    // Stale handles fail cleanly.
    f.ok("let stale = app.page.add_shape(); stale.delete();");
    assert_eq!(f.eval("stale.valid"), "false");
    let r = f.run("stale.text");
    assert!(!r.ok && r.error.contains("no longer exists"), "{}", r.error);

    // Native save from a script; other formats are refused (doc.export writes them).
    let dir = crate::temp_dir("save");
    let path = dir.join("saved.diagcraft");
    let p = path.display().to_string().replace('\\', "/");
    assert_eq!(f.eval(&format!("doc.save(\"{p}\")")), "true");
    assert!(path.exists());
    assert_eq!(f.eval("doc.path").replace('\\', "/"), p);
    assert!(!f.run("doc.save(\"x.exe\")").ok);
    let svg = dir.join("page.svg").display().to_string().replace('\\', "/");
    f.ok(&format!("doc.export_file(\"{svg}\")"));
    assert!(dir.join("page-1.svg").exists() || dir.join("page.svg").exists());
}

#[test]
fn shape_data_and_cells() {
    let mut f = Fixture::new();
    f.ok(r#"
        let s = app.page.add_shape(#{text: "Amp", data: #{Gain: 20, NF: 1.5, Part: "HMC"}, user: #{Tag: 7},
                                    cells: #{Custom: [3, "Width*2"]}});
        if !(s.data.Gain == 20 && s.data.NF == 1.5 && s.data.Part == "HMC") { throw "data"; }
        if s.user.Tag != 7 { throw "user"; }
        if s.data.Missing != () { throw "missing"; }
        s.data.OIP3 = 30;
        s.data.Part = ();
        s.set_cell("LineWeight", 0.5);
        s.set_prop("Freq", "2.4 GHz", "Frequency");
        if s.formula("Custom") != "Width*2" { throw "formula"; }
        if s.prop("Freq") != "2.4 GHz" { throw "prop"; }
        let keys = s.data.keys();
        keys.sort();
        let data_keys = keys;
    "#);
    assert_eq!(f.eval("data_keys"), r#"["Freq", "Gain", "NF", "OIP3"]"#);
    let s = &f.page().shapes[0];
    assert_eq!(s.number("Prop.Gain"), 20.0);
    assert_eq!(s.number("Prop.OIP3"), 30.0);
    assert!(!s.has_cell("Prop.Part"));
    assert_eq!(s.text_value("Prop.Freq.Label"), "Frequency");
    assert_eq!(s.cell("Custom").unwrap().formula, "Width*2");
    assert!(near(s.line_weight(), 0.5, 1e-9));
    // The formula is live: DiagCraft recalculates it during the run (lDiagrams kept 3 until the
    // next recalculation).
    assert!(matches!(s.value("Custom"), Some(CellValue::Number(v)) if *v != 3.0));
    assert_eq!(f.eval("s.cells().PinX"), f.eval("s.x"));
    assert_eq!(f.eval("s.has_cell(\"Custom\")"), "true");
    f.ok("s.remove_cell(\"Custom\")");
    assert_eq!(f.eval("s.has_cell(\"Custom\")"), "false");
}

#[test]
fn connect_perimeter_and_dynamic() {
    let mut f = Fixture::new();
    f.ok(r#"
        let p = app.page;
        let a = p.add_shape(#{x: 40, y: 50, w: 40, h: 20, text: "A"});
        let b = p.add_shape(#{x: 140, y: 50, w: 40, h: 20, text: "B"});
        let c1 = p.connect(a, b, #{mode: "perimeter", t_from: 0.25, t_to: 0.75, text: "rf"});
        let c2 = p.connect(a, b);                       // dynamic by default
        let c3 = p.connect(a, b, #{mode: "perimeter"});  // t picked facing the other shape
        let c4 = p.connect(a, #{x: 40, y: 150});         // free end
    "#);
    assert_eq!(f.eval("c1.is_connector && c1.from == a && c1.to == b"), "true");
    assert_eq!(f.eval("c1.endpoint(\"begin\").mode"), "perimeter");
    assert_eq!(f.eval("c1.endpoint(\"begin\").t"), "0.25");
    assert_eq!(f.eval("c1.endpoint(\"end\").t"), "0.75");
    assert!(near(f.num("c1.endpoint(\"begin\").x"), 60.0, 1e-3)); // right-middle of A
    assert_eq!(f.eval("`${c2.endpoint(0).mode},${c2.endpoint(1).mode}`"), "dynamic,dynamic");
    assert!(near(f.num("c3.endpoint(\"begin\").t"), 0.25, 1e-3));
    assert!(near(f.num("c3.endpoint(\"end\").t"), 0.75, 1e-3));
    assert_eq!(f.eval("c4.endpoint(\"end\").mode"), "free");
    assert_eq!(f.eval("c4.to == ()"), "true");
    assert_eq!(f.eval("a.connectors().len()"), "4");

    let c1 = f.page().shapes.iter().find(|s| s.is_connector() && s.text == "rf").unwrap();
    assert_eq!(c1.ends[0].mode, GlueMode::Perimeter);
    assert!(near(c1.ends[0].t, 0.25, 1e-9));

    // Re-glue and unglue.
    f.ok("c4.glue(\"end\", b, #{mode: \"perimeter\", t: 0.5})");
    assert_eq!(f.eval("c4.to == b && c4.endpoint(\"end\").t == 0.5"), "true");
    f.ok("c4.glue(\"end\", ())");
    assert_eq!(f.eval("c4.to == ()"), "true");
    assert!(!f.run("app.page.connect(a, c1)").ok); // cannot glue to a connector
    assert!(!f.run("c4.glue(\"middle\", b)").ok);
    let bounds = f.eval("let bb = c2.bounds(); bb.w > 0");
    assert_eq!(bounds, "true");
}

#[test]
fn traversal() {
    let mut f = Fixture::new();
    f.ok(r#"
        let p = app.page;
        let s = [];
        for i in 1..=4 { s.push(p.add_shape(#{x: i * 40, y: 50, text: `N${i}`})); }
        p.connect(s[0], s[1]); p.connect(s[1], s[2]); p.connect(s[2], s[3]);
        let side = p.add_shape(#{x: 80, y: 100, text: "side"});
        p.connect(side, s[2]);
        let down = s[0].downstream().map(|n| n.text);
        let inc = s[2].incoming().map(|n| n.text);
        inc.sort();
        let up = s[3].upstream().len();
        let nb = s[1].neighbors().len();
        let out = s[1].outgoing().map(|n| n.text);
    "#);
    assert_eq!(f.eval("down"), r#"["N2", "N3", "N4"]"#);
    assert_eq!(f.eval("inc"), r#"["N2", "side"]"#);
    assert_eq!(f.eval("up"), "4");
    assert_eq!(f.eval("nb"), "2");
    assert_eq!(f.eval("out"), r#"["N3"]"#);
}

#[test]
fn selection() {
    let mut f = Fixture::new();
    f.ok(r#"
        let a = app.page.add_shape(#{text: "a"});
        let b = app.page.add_shape(#{text: "b"});
        selection.set([a, b]);
    "#);
    assert_eq!(f.ed.selection().len(), 2);
    assert_eq!(f.eval("selection.count"), "2");
    assert_eq!(f.eval("selection.list()[1] == b"), "true");
    f.ok("selection.clear(); selection.add(b);");
    let b = f.shape_with_text("b").unwrap().id;
    assert_eq!(f.ed.selection(), vec![b]);
    // A selection on another page switches to it.
    f.ok("let p2 = doc.add_page(\"Two\"); let c = p2.add_shape(#{text: \"c\"}); selection.set(c);");
    assert_eq!(f.ed.page_index(), 1);
    assert_eq!(f.eval("app.page_index"), "2");
    assert_eq!(f.eval("app.page.name"), "Two");
    f.ok("app.page_index = 1;");
    assert_eq!(f.ed.page_index(), 0);
    f.ok("app.page = p2;");
    assert_eq!(f.ed.page_index(), 1);
    assert!(!f.run("app.page_index = 9;").ok);
}

#[test]
fn place_symbols_and_paths() {
    let mut f = Fixture::new();
    let hits = f.eval("let hits = ld.search_symbols(\"resistor\", 5); hits.len() > 0 && hits[0].id != ()");
    assert_eq!(hits, "true");
    f.ok(r#"
        let p = app.page;
        let r1 = p.place_symbol("electronics:resistor", #{x: 50, y: 50, refdes: "R7", value: "10k", data: #{Tol: "1%"}});
        let r2 = p.place_symbol("electronics:resistor", #{x: 100, y: 50});
        let w = p.connect(r1, r2, #{from_pin: 2, to_pin: 1});
        let pins = r1.pins();
        let line = p.add_shape(#{kind: "path", points: [[10, 10], [60, 10], [60, 40]], closed: false});
        let wave = p.add_waveform("{ \"signal\": [{ \"name\": \"clk\", \"wave\": \"p...\" }] }", #{x: 100, y: 120});
        let note = p.add_text(20, 120, "note", #{text_size: 14});
    "#);
    assert_eq!(f.eval("r1.data.Tol"), "1%");
    assert_eq!(f.eval("w.endpoint(\"begin\").mode"), "pinned");
    assert_eq!(f.eval("pins.len()"), "2");
    assert_eq!(f.eval("pins[0].index"), "1");
    assert_eq!(f.eval("line.kind"), "path");
    assert_eq!(f.eval("wave.kind"), "waveform");
    assert_eq!(f.eval("note.kind == \"text\" && note.text_size == 14"), "true");
    assert_eq!(f.eval("ld.shape(r1.id) == r1"), "true");
    assert_eq!(f.eval("app.page.find_text(\"note\") == note"), "true");
    let d = f.eval("let d = app.page.describe(#{pins: true}); `${d.name}:${d.shapes.len()}:${d.connectors.len()}`");
    assert_eq!(d, "Page-1:5:1");
    assert!(!f.run("app.page.place_symbol(\"no:such\")").ok);
    assert!(!f.run("app.page.connect(r1, r2, #{from_pin: \"nope\"})").ok);
    assert_eq!(f.eval("app.page.delete([r2, line])"), "2");
    assert_eq!(f.eval("ld.inch(1)"), "25.4");
}
