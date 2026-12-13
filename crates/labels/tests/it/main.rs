//! diagcraft-labels integration tests, ported from lDiagrams `tests/test_labels.cpp`.

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

use diagcraft_formula::Engine;
use diagcraft_labels::{
    LabelContext, Routes, TextBlockKind, cells, connector_label_anchor, estimate_text_size, has_manual_text_position,
    has_symbol_label, label_overlap_cost, layout_connector_label, layout_connector_labels, longest_segment,
    place_symbol_label, shape_text_block, symbol_label_rect, text_block_kind, text_block_move_cells,
    text_block_reset_cells, tidy_symbol_labels,
};
use diagcraft_model::kurbo::{Point, Rect, Size};
use diagcraft_model::{Cell, Document, Page, Shape, ShapeKind, names};

fn near(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

fn near_pt(p: Point, x: f64, y: f64) -> bool {
    near(p.x, x, 1e-9) && near(p.y, y, 1e-9)
}

fn pts(p: &[(f64, f64)]) -> Vec<Point> {
    p.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

/// `QRectF::intersects`.
fn intersects(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

fn rect_shape(pin: (f64, f64), size: (f64, f64)) -> Shape {
    Shape::create(ShapeKind::Rectangle, Point::new(pin.0, pin.1), Size::new(size.0, size.1))
}

fn connector(a: (f64, f64), b: (f64, f64), text: &str) -> Shape {
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    c.ends[0].point = Point::new(a.0, a.1);
    c.ends[1].point = Point::new(b.0, b.1);
    c.text = text.to_owned();
    c.set_value(names::CHAR_SIZE, 10.0);
    c
}

/// A 10 x 10 mm "symbol" at `pin` with a RefDes/Value label box below it (like library::instantiate).
fn symbol_with(pin: (f64, f64), text: &str) -> Shape {
    let mut s = rect_shape(pin, (10.0, 10.0));
    s.ref_size = Size::new(10.0, 10.0);
    s.set_value(names::CHAR_SIZE, 7.0);
    s.set_value(cells::TEXT_X, 5.0);
    s.set_value(cells::TEXT_Y, 10.0 + 3.8);
    s.set_value(cells::TEXT_W, 18.0);
    s.set_value(cells::TEXT_H, 7.0);
    s.text = text.to_owned();
    s
}

fn symbol(pin: (f64, f64)) -> Shape {
    symbol_with(pin, "R1\n10k")
}

fn apply(s: &mut Shape, cells: Vec<(&'static str, Cell)>) {
    for (n, c) in cells {
        s.set_cell(n, c);
    }
}

#[test]
fn anchor_on_longest_segment() {
    let route = pts(&[(0.0, 0.0), (10.0, 0.0), (10.0, 50.0), (30.0, 50.0)]);
    assert_eq!(longest_segment(&route), Some(1));
    assert_eq!(connector_label_anchor(&route), Some(Point::new(10.0, 25.0)));
    assert_eq!(connector_label_anchor(&pts(&[(0.0, 0.0), (40.0, 0.0)])), Some(Point::new(20.0, 0.0)));
    // (extra) degenerate routes
    assert_eq!(connector_label_anchor(&[]), None);
    assert_eq!(connector_label_anchor(&pts(&[(3.0, 4.0)])), Some(Point::new(3.0, 4.0)));
    assert_eq!(longest_segment(&pts(&[(3.0, 4.0)])), None);
}

#[test]
fn connector_label_bounds() {
    let mut c = connector((0.0, 0.0), (100.0, 0.0), "CLK 100 MHz");
    let route = pts(&[(0.0, 0.0), (100.0, 0.0)]);
    let l = layout_connector_label(&c, &route, None).unwrap();
    assert!(near_pt(l.center, 50.0, 0.0));
    assert!(near(l.rect.center().x, 50.0, 1e-6) && near(l.rect.center().y, 0.0, 1e-6));
    let est = estimate_text_size(&c.text, 10.0);
    assert!(l.rect.width() > est.width && l.rect.height() > est.height); // knockout padding
    assert!(est.width > 10.0 && est.width < 40.0); // 11 chars at 10 pt
    // multi-line text is taller
    c.text = "a\nb".into();
    assert!(layout_connector_label(&c, &route, None).unwrap().rect.height() > l.rect.height());
    // no text, no label
    c.text.clear();
    assert!(layout_connector_label(&c, &route, None).is_none());
}

#[test]
fn connector_label_offset() {
    let mut c = connector((0.0, 0.0), (100.0, 0.0), "x");
    c.set_value(cells::TEXT_OFFSET_X, 5.0);
    c.set_value(cells::TEXT_OFFSET_Y, -4.0);
    let mut page = Page::default();
    page.insert(rect_shape((55.0, -4.0), (20.0, 20.0)), None); // would be avoided, but the offset wins
    let l = layout_connector_label(&c, &pts(&[(0.0, 0.0), (100.0, 0.0)]), Some(&page)).unwrap();
    assert!(near_pt(l.center, 55.0, -4.0));
}

#[test]
fn connector_label_avoids_shapes() {
    let mut page = Page::default();
    // A shape sitting on the middle of a long horizontal line.
    let box_id = page.insert(rect_shape((50.0, 0.0), (20.0, 20.0)), None);
    let c_id = page.insert(connector((0.0, 0.0), (100.0, 0.0), "DATA"), None);
    let route = pts(&[(0.0, 0.0), (100.0, 0.0)]);
    let c = page.shape(c_id).unwrap();
    let free = layout_connector_label(c, &route, None).unwrap(); // no page: plain midpoint
    assert!(near_pt(free.center, 50.0, 0.0));
    let l = layout_connector_label(c, &route, Some(&page)).unwrap();
    let body = page.shape(box_id).unwrap().box_bounds();
    assert!(!intersects(l.rect, body), "label at {}", l.center.x);
    assert!(near(l.center.y, 0.0, 1e-6)); // still on the path
    assert!((l.center.x - 50.0).abs() < 35.0); // and close to the middle
}

#[test]
fn symbol_label_bounds() {
    let mut s = symbol((50.0, 50.0));
    assert!(has_symbol_label(&s));
    let r = symbol_label_rect(&s).unwrap();
    // below the 10 x 10 body (45..55), centred
    assert!(r.y0 > 55.0 - 1e-9 && near(r.center().x, 50.0, 1e-6));
    assert!(r.width() >= 18.0 - 1e-9);
    s.text.clear();
    assert!(!has_symbol_label(&s) && symbol_label_rect(&s).is_none());
}

#[test]
fn label_placement_picks_free_side() {
    let mut page = Page::default();
    let s_id = page.insert(symbol((50.0, 50.0)), None);
    // Neighbour right below: the default "below" label overlaps it.
    let below_id = page.insert(rect_shape((50.0, 64.0), (30.0, 8.0)), None);
    let below_box = page.shape(below_id).unwrap().box_bounds();
    assert!(intersects(symbol_label_rect(page.shape(s_id).unwrap()).unwrap(), below_box));
    // A wire running above the symbol: "above" is not free either.
    let wire = page.insert(connector((20.0, 40.0), (80.0, 40.0), ""), None);
    let mut routes = Routes::new();
    routes.insert(wire, pts(&[(20.0, 40.0), (80.0, 40.0)]));
    let ctx = LabelContext::new(&routes);

    let m = place_symbol_label(&page, page.shape(s_id).unwrap(), &ctx, false).unwrap();
    let s = page.shape_mut(s_id).unwrap();
    s.set_value(cells::TEXT_X, m.x);
    s.set_value(cells::TEXT_Y, m.y);
    s.set_value(cells::TEXT_W, m.w);
    s.set_value(cells::TEXT_H, m.h);
    let s = page.shape(s_id).unwrap();
    let placed = symbol_label_rect(s).unwrap();
    let body = s.box_bounds();
    assert!(!intersects(placed, below_box));
    assert!(!intersects(placed, body));
    assert!(placed.y0 > 40.0 || placed.y1 < 40.0); // does not straddle the wire
    assert!(label_overlap_cost(&page, placed, s_id, &ctx) < 1e-6);
    // Already free: nothing to do.
    assert!(place_symbol_label(&page, s, &ctx, false).is_none());
}

#[test]
fn tidy_keeps_pinned_and_free_labels() {
    let mut page = Page::default();
    let a = page.insert(symbol((50.0, 50.0)), None);
    let b = page.insert(symbol((100.0, 50.0)), None); // far away: free
    page.insert(rect_shape((50.0, 64.0), (30.0, 8.0)), None);
    let routes = Routes::new();
    let moves = tidy_symbol_labels(&page, &routes, &[]);
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].shape, a);
    page.shape_mut(a).unwrap().set_value(cells::LABEL_PINNED, 1);
    assert!(tidy_symbol_labels(&page, &routes, &[]).is_empty());
    assert!(tidy_symbol_labels(&page, &routes, &[b]).is_empty());
}

#[test]
fn auto_size_includes_labels() {
    let mut page = Page::default();
    page.set_size(Size::new(100.0, 100.0));
    // Body 85..95 inside the 100 mm tile, label below it (~98.8 .. 106) sticks out of the page.
    let s = page.insert(symbol((50.0, 90.0)), None);
    let labels = |s: &Shape| symbol_label_rect(s);
    assert!(symbol_label_rect(page.shape(s).unwrap()).unwrap().y1 > 100.0);
    assert!(page.content_bounds(&labels).unwrap().y1 > 100.0);
    assert!(page.update_auto_size(&labels));
    assert_eq!(page.size, Size::new(100.0, 200.0));
    // Without text there is no label: back to one tile.
    page.shape_mut(s).unwrap().text.clear();
    assert!(page.update_auto_size(&labels));
    assert_eq!(page.size, Size::new(100.0, 100.0));
}

/// Shape text moved with the text handle: TxtPinX/Y formulas relative to the size (follows resize
/// and rotation); Reset Text Position clears it. The C++ case applied the cells through the undo
/// stack and round-tripped them through .vsdx; here undo/redo is restoring / reapplying the cells,
/// and the imported shape is simulated with the `vsdx.cells` pass-through list.
#[test]
fn shape_text_move_undo_and_reset() {
    let mut s = rect_shape((50.0, 50.0), (40.0, 20.0));
    s.text = "Server".into();
    assert_eq!(text_block_kind(&s), TextBlockKind::ShapeText);
    assert!(!has_manual_text_position(&s));
    assert!(near_pt(shape_text_block(&s).unwrap().center, 50.0, 50.0));
    let before = s.clone();
    let moved = text_block_move_cells(&s, Point::new(60.0, 35.0), &[]);
    apply(&mut s, moved.clone());
    let c = shape_text_block(&s).unwrap().center;
    assert!(near(c.x, 60.0, 1e-3) && near(c.y, 35.0, 1e-3));
    assert_eq!(s.cell(cells::TXT_PIN_X).unwrap().formula, "Width*0.75");
    assert_eq!(s.cell(cells::TXT_PIN_Y).unwrap().formula, "Height*1.25"); // y-up: 5 mm above the top
    assert!(near(s.number(cells::TXT_PIN_X), 30.0 / 25.4, 1e-4)); // VSDX value: inches
    assert!(has_manual_text_position(&s));
    // relative position: follows a resize and a rotation
    s.set_size(Size::new(80.0, 20.0));
    assert!(near(shape_text_block(&s).unwrap().center.x, 70.0, 1e-3));
    s.set_value(names::ANGLE, 90.0);
    let r = shape_text_block(&s).unwrap().center; // (+20, -15) rotated by 90 deg (y-down, clockwise) = (15, 20)
    assert!(near(r.x, 65.0, 1e-3) && near(r.y, 70.0, 1e-3), "{},{}", r.x, r.y);
    s.set_value(names::ANGLE, 0.0);
    s.set_size(Size::new(40.0, 20.0));
    // undo
    for (n, _) in &moved {
        match before.cell(n) {
            Some(c) => s.set_cell(*n, c.clone()),
            None => {
                s.remove_cell(n);
            }
        }
    }
    assert!(!s.has_cell(cells::TXT_PIN_X) && !s.has_cell(cells::TXT_PIN_Y));
    assert!(near_pt(shape_text_block(&s).unwrap().center, 50.0, 50.0));
    // redo
    apply(&mut s, moved);
    assert!(near(shape_text_block(&s).unwrap().center.y, 35.0, 1e-3));

    // Reset: imported cells go back to the centred VSDX defaults
    let mut imported = s.clone();
    imported.pass_through.insert("vsdx.cells".into(), "TxtPinX,TxtPinY".into());
    let reset = text_block_reset_cells(&imported);
    assert_eq!(reset.len(), 2);
    assert_eq!(reset[0].1.as_ref().unwrap().formula, "Width*0.5");
    // ours are removed
    let own = text_block_reset_cells(&s);
    assert!(own.len() == 2 && own[0].1.is_none() && own[1].1.is_none());
}

/// The formula engine evaluates the `Width*k` text pin like VSDX editors (inches), and the text block
/// follows the evaluated geometry.
#[test]
fn moved_shape_text_formulas_evaluate_in_the_engine() {
    let mut doc = Document::empty();
    let pi = doc.add_page();
    let mut s = rect_shape((50.0, 50.0), (40.0, 20.0));
    s.text = "Server".into();
    let moved = text_block_move_cells(&s, Point::new(60.0, 35.0), &[]);
    apply(&mut s, moved);
    let id = doc.pages[pi].insert(s, None);
    let mut engine = Engine::attach(&mut doc);
    let page = &mut doc.pages[pi];
    assert!(near(page.shape(id).unwrap().number(cells::TXT_PIN_X), 30.0 / 25.4, 1e-6));
    page.shape_mut(id).unwrap().set_value(names::WIDTH, 80.0);
    engine.cells_changed(page, &[(id, names::WIDTH)]);
    let s = page.shape(id).unwrap();
    assert!(near(s.number(cells::TXT_PIN_X), 60.0 / 25.4, 1e-6));
    assert!(near(shape_text_block(s).unwrap().center.x, 70.0, 1e-3));
}

/// The manual connector label offset is relative to the anchor on the routed path: when the route
/// changes the label moves with it.
#[test]
fn connector_label_offset_follows_reroute() {
    let mut c = connector((0.0, 0.0), (100.0, 0.0), "DATA");
    let route = pts(&[(0.0, 0.0), (100.0, 0.0)]);
    let offset = text_block_move_cells(&c, Point::new(40.0, -8.0), &route);
    apply(&mut c, offset);
    assert_eq!(c.number(cells::TEXT_OFFSET_X), -10.0);
    assert_eq!(c.number(cells::TEXT_OFFSET_Y), -8.0);
    assert!(near_pt(layout_connector_label(&c, &route, None).unwrap().center, 40.0, -8.0));
    // rerouted: the label keeps its offset from the new anchor (longest segment centre)
    let moved = pts(&[(0.0, 0.0), (0.0, 50.0), (200.0, 50.0)]);
    assert!(near_pt(layout_connector_label(&c, &moved, None).unwrap().center, 90.0, 42.0));
    assert!(has_manual_text_position(&c));
    let reset = text_block_reset_cells(&c);
    assert_eq!(reset.len(), 2);
    for (n, _) in reset {
        c.remove_cell(n);
    }
    assert!(near_pt(layout_connector_label(&c, &moved, None).unwrap().center, 100.0, 50.0));
}

/// Dragging a symbol label writes the local text block centre and pins the label: Tidy Labels
/// leaves it.
#[test]
fn symbol_label_move_pins() {
    let mut page = Page::default();
    let id = page.insert(symbol((50.0, 50.0)), None);
    let s = page.shape(id).unwrap();
    assert_eq!(text_block_kind(s), TextBlockKind::SymbolLabel);
    let cells_to_set = text_block_move_cells(s, Point::new(70.0, 40.0), &[]);
    apply(page.shape_mut(id).unwrap(), cells_to_set);
    let s = page.shape(id).unwrap();
    assert_eq!(s.number(cells::LABEL_PINNED), 1.0);
    let r = symbol_label_rect(s).unwrap();
    assert!(near(r.center().x, 70.0, 1e-3) && near(r.center().y, 40.0, 1e-3));
    page.insert(rect_shape((70.0, 40.0), (10.0, 10.0)), None); // now covered, but pinned
    let routes = Routes::new();
    assert!(tidy_symbol_labels(&page, &routes, &[]).is_empty());
    let s = page.shape(id).unwrap();
    assert!(has_manual_text_position(s));
    // forced placement (Reset Text Position) finds a free side again
    assert!(place_symbol_label(&page, s, &LabelContext::new(&routes), true).is_some());
}

#[test]
fn connector_labels_keep_off_each_other() {
    let mut page = Page::default();
    // two transitions on one line between two states, as opposite transitions often are
    page.insert(rect_shape((0.0, 0.0), (20.0, 20.0)), None);
    page.insert(rect_shape((60.0, 0.0), (20.0, 20.0)), None);
    let a = page.insert(connector((10.0, 0.0), (50.0, 0.0), "start [ready] / go"), None);
    let b = page.insert(connector((50.0, 0.0), (10.0, 0.0), "stop / halt"), None);
    let route_of = |c: &Shape| vec![c.ends[0].point, c.ends[1].point];
    let labels = layout_connector_labels(&page, &route_of);
    let (la, lb) = (labels[&a], labels[&b]);
    assert!(near_pt(la.center, 30.0, 0.0)); // the first keeps the middle
    assert!(!intersects(la.rect, lb.rect), "{:?} {:?}", la.rect, lb.rect);
    // a lone connector lays out as before
    let one = layout_connector_label(page.shape(b).unwrap(), &route_of(page.shape(b).unwrap()), Some(&page)).unwrap();
    assert!(near_pt(one.center, 30.0, 0.0));
}
