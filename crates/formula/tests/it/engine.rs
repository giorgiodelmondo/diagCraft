//! Engine cases of test_formula.cpp. The C++ undo commands are replaced by direct model edits
//! followed by `Engine::cells_changed` (what the commands notified).

use crate::{near, near_eps};
use diagcraft_formula::{Engine, ErrorCode};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{
    Cell, Color, Document, GeomRowType, GeometryRow, GeometrySection, Page, Shape, ShapeId, ShapeKind, names,
};

fn make_shape(kind: ShapeKind, pin: (f64, f64), size: (f64, f64)) -> Shape {
    Shape::create(kind, Point::new(pin.0, pin.1), Size::new(size.0, size.1))
}

fn shape(doc: &Document, id: ShapeId) -> &Shape {
    doc.pages[0].shape(id).unwrap()
}

/// Sets a literal cell value and notifies the engine (SetCellsCommand).
fn set_value(eng: &mut Engine, page: &mut Page, id: ShapeId, cell: &str, value: f64) {
    page.shape_mut(id).unwrap().set_value(cell, value);
    eng.cells_changed(page, &[(id, cell)]);
}

/// x of local point (x, y) of geometry row `row` on the page.
fn row_page_x(s: &Shape, row: usize, with_y: bool) -> f64 {
    let r = &s.geometry[0].rows[row];
    (s.local_to_page() * Point::new(r.x, if with_y { r.y } else { 0.0 })).x
}

#[test]
fn engine_geometry_recalc() {
    let mut doc = Document::default();
    let mut s = make_shape(ShapeKind::Path, (100.0, 100.0), (50.8, 25.4)); // 2 x 1 in
    // A box whose right edge is inset by a fixed 0.25 in: not a pure scale, needs the formula.
    let mut sec = GeometrySection {
        rows: vec![
            GeometryRow::new(GeomRowType::MoveTo, 0.0, 0.0),
            GeometryRow::new(GeomRowType::LineTo, 50.8 - 6.35, 0.0),
            GeometryRow::new(GeomRowType::LineTo, 50.8 - 6.35, 25.4),
            GeometryRow::new(GeomRowType::LineTo, 0.0, 25.4),
            GeometryRow::new(GeomRowType::LineTo, 0.0, 0.0),
        ],
        ..GeometrySection::default()
    };
    sec.rows[1].formulas.insert("X".into(), "Width-0.25 in".into());
    sec.rows[2].formulas.insert("X".into(), "Geometry1.X2".into());
    sec.rows[2].formulas.insert("Y".into(), "Height*0".into()); // y-up 0 = bottom
    s.geometry = vec![sec];
    s.ref_size = s.size();
    s.set_cell("User.Half", Cell::with_formula(1.0, "Width/2"));
    let id = doc.pages[0].insert(s, None);
    let mut eng = Engine::attach(&mut doc);
    let dg = eng.diagnostics();
    assert!(dg.is_empty(), "{}", dg.first().map(|d| d.message.as_str()).unwrap_or_default());
    assert!(near(shape(&doc, id).number("User.Half"), 1.0)); // inches, raw Visio unit
    assert!(near(shape(&doc, id).geometry[0].rows[2].y, 25.4)); // bottom in y-down

    // user resizes to 4 in wide: the inset stays 0.25 in (in page terms)
    set_value(&mut eng, &mut doc.pages[0], id, names::WIDTH, 101.6);
    let sp = shape(&doc, id);
    assert!(near(sp.number("User.Half"), 2.0));
    let p = row_page_x(sp, 1, false);
    assert!(near_eps(p, 100.0 + 50.8 - 6.35, 1e-6), "{p}");
    let p2 = row_page_x(sp, 2, false);
    assert!(near_eps(p2, p, 1e-6));
    // rows without formulas keep scaling with the shape
    let p3 = row_page_x(sp, 3, true);
    assert!(near_eps(p3, 100.0 - 50.8, 1e-6));

    // undo restores
    set_value(&mut eng, &mut doc.pages[0], id, names::WIDTH, 50.8);
    let sp = shape(&doc, id);
    assert!(near(sp.number("User.Half"), 1.0));
    let q = row_page_x(sp, 1, false);
    assert!(near_eps(q, 100.0 + 25.4 - 6.35, 1e-6));
}

#[test]
fn engine_cross_shape_and_order() {
    let mut doc = Document::default();
    let pg = &mut doc.pages[0];
    pg.set_size(Size::new(279.4, 215.9));
    let mut a = make_shape(ShapeKind::Rectangle, (50.8, 50.8), (25.4, 25.4));
    let mut b = make_shape(ShapeKind::Rectangle, (101.6, 50.8), (25.4, 25.4));
    a.set_value("Visio.ID", 1);
    b.set_value("Visio.ID", 2);
    // b depends on a chain declared in reverse order: C -> B -> A.Width
    b.set_cell("User.C", Cell::with_formula(0.0, "User.B*2"));
    b.set_cell("User.B", Cell::with_formula(0.0, "Sheet.1!Width+1 in"));
    b.set_cell(names::HEIGHT, Cell::with_formula(25.4, "Sheet.1!Width*2")); // model cell in mm
    b.set_cell("User.Y", Cell::with_formula(0.0, "PinY")); // y-up
    b.set_cell("User.P", Cell::with_formula(0.0, "ThePage!PageWidth"));
    b.set_cell(names::FILL_FOREGND, Cell::with_formula("#ffffff", "RGB(255,0,0)"));
    b.set_cell(names::CHAR_SIZE, Cell::with_formula(10.0, "12 pt"));
    b.set_cell("User.S", Cell::with_formula("", "\"W=\"&FORMAT(Sheet.1!Width,\"0.00\")"));
    pg.insert(a, None);
    let bid = pg.insert(b, None);
    let mut eng = Engine::attach(&mut doc);
    let dg = eng.diagnostics();
    assert!(dg.is_empty(), "{}", dg.first().map(|d| d.message.as_str()).unwrap_or_default());
    let b = shape(&doc, bid);
    assert!(near(b.number("User.B"), 2.0));
    assert!(near(b.number("User.C"), 4.0));
    assert!(near(b.number(names::HEIGHT), 50.8));
    assert!(near(b.number("User.Y"), (215.9 - 50.8) / 25.4));
    assert!(near(b.number("User.P"), 11.0));
    assert_eq!(b.fill_color(), Color::rgb(255, 0, 0));
    assert!(near(b.char_size(), 12.0));
    assert_eq!(b.text_value("User.S"), "W=1.00");
    // formulas are preserved
    assert_eq!(b.cell("User.B").unwrap().formula, "Sheet.1!Width+1 in");
    assert_eq!(eng.cell_value(&doc.pages[0], b, "User.B.Value").num, 2.0);
    let v = eng.evaluate(&doc.pages[0], Some(bid), "Sheet.1!PinX + 0 mm");
    assert!(near(v.num, 50.8));
}

#[test]
fn engine_cycles() {
    let mut doc = Document::default();
    let mut s = make_shape(ShapeKind::Rectangle, (50.0, 50.0), (20.0, 20.0));
    s.set_cell("User.A", Cell::with_formula(1.0, "User.B+1"));
    s.set_cell("User.B", Cell::with_formula(2.0, "User.A+1"));
    s.set_cell("User.Self", Cell::with_formula(7.0, "User.Self+1"));
    s.set_cell("User.Ok", Cell::with_formula(0.0, "Width/1 mm"));
    s.set_cell("User.Behind", Cell::with_formula(5.0, "User.A*10")); // depends on a cycle
    let id = doc.pages[0].insert(s, None);
    let eng = Engine::attach(&mut doc);
    let s = shape(&doc, id);
    assert_eq!(s.number("User.A"), 1.0); // last values kept
    assert_eq!(s.number("User.B"), 2.0);
    assert_eq!(s.number("User.Self"), 7.0);
    assert_eq!(s.number("User.Behind"), 5.0);
    assert!(eng.has_error(id, "User.A"));
    assert!(eng.has_error(id, "User.Self"));
    assert!(!eng.has_error(id, "User.Ok"));
    assert!(near(s.number("User.Ok"), 20.0));
    let cycles = eng.diagnostics().iter().filter(|d| d.code == ErrorCode::Cycle).count();
    assert!(cycles >= 3);
}

#[test]
fn engine_unknown_keeps_value() {
    let mut doc = Document::default();
    let mut s = make_shape(ShapeKind::Rectangle, (50.0, 50.0), (20.0, 20.0));
    s.set_cell("User.U", Cell::with_formula(3.5, "NOSUCHFUNCTION(Width)"));
    s.set_cell("User.R", Cell::with_formula(4.5, "Sheet.99!Width"));
    s.set_cell("User.P", Cell::with_formula(5.5, "1+"));
    s.set_cell("BegTrigger", Cell::with_formula(2.0, "_XFTRIGGER(Sheet.1!EventXFMod)"));
    s.set_cell("User.T", Cell::with_formula("x", "TEXTWIDTH(TheText)"));
    let id = doc.pages[0].insert(s, None);
    let eng = Engine::attach(&mut doc);
    let s = shape(&doc, id);
    assert_eq!(s.number("User.U"), 3.5);
    assert_eq!(s.number("User.R"), 4.5);
    assert_eq!(s.number("User.P"), 5.5);
    assert_eq!(s.number("BegTrigger"), 2.0);
    assert_eq!(s.text_value("User.T"), "x");
    // unknown function, bad ref, parse error; cached functions are silent
    assert_eq!(eng.diagnostics().len(), 3);
    // shapes without formulas are untouched
    assert_eq!(s.number(names::WIDTH), 20.0);
}

#[test]
fn engine_commands_trigger_recalc() {
    let mut doc = Document::default();
    let mut s = make_shape(ShapeKind::Rectangle, (50.0, 50.0), (20.0, 10.0));
    s.set_cell("User.X", Cell::with_formula(0.0, "PinX"));
    let id = doc.pages[0].insert(s, None);
    let mut eng = Engine::attach(&mut doc);
    let pg = &mut doc.pages[0];
    assert!(near(pg.shape(id).unwrap().number("User.X"), 50.0 / 25.4));
    // MoveShapesCommand by 25.4 mm, then undo
    let moved = |pg: &mut Page, eng: &mut Engine, x: f64| {
        let s = pg.shape_mut(id).unwrap();
        s.set_pin(Point::new(x, 50.0));
        eng.cells_changed(pg, &[(id, names::PIN_X), (id, names::PIN_Y)]);
    };
    moved(pg, &mut eng, 75.4);
    assert!(near(pg.shape(id).unwrap().number("User.X"), 75.4 / 25.4));
    moved(pg, &mut eng, 50.0);
    assert!(near(pg.shape(id).unwrap().number("User.X"), 50.0 / 25.4));
    // setting a new formula through a command evaluates it
    pg.shape_mut(id).unwrap().set_cell("User.Y", Cell::with_formula(0.0, "Height*3"));
    eng.cells_changed(pg, &[(id, "User.Y")]);
    assert!(near(pg.shape(id).unwrap().number("User.Y"), 30.0 / 25.4));
    // a shape added by command gets evaluated
    let mut n = make_shape(ShapeKind::Rectangle, (10.0, 10.0), (5.0, 5.0));
    n.set_cell("User.Z", Cell::with_formula(0.0, "Width*2"));
    let nid = pg.insert(n, None);
    eng.cells_changed(pg, &[(nid, "")]);
    assert!(near(pg.shape(nid).unwrap().number("User.Z"), 10.0 / 25.4));
}

#[test]
fn engine_incremental() {
    let mut doc = Document::default();
    let mut ids = Vec::new();
    for i in 0..50 {
        let mut s = make_shape(ShapeKind::Rectangle, (10.0 * f64::from(i), 10.0), (5.0, 5.0));
        s.set_cell("User.W", Cell::with_formula(0.0, "Width*2"));
        ids.push(doc.pages[0].insert(s, None));
    }
    let mut eng = Engine::attach(&mut doc);
    let before = eng.evaluation_count();
    set_value(&mut eng, &mut doc.pages[0], ids[7], names::WIDTH, 6.0);
    assert_eq!(eng.evaluation_count() - before, 1); // only the dependent of the changed cell
    assert!(near(shape(&doc, ids[7]).number("User.W"), 12.0 / 25.4));
    assert!(near(shape(&doc, ids[8]).number("User.W"), 10.0 / 25.4));
}
