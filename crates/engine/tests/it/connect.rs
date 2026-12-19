//! Connector gestures; the canvas cases of lDiagrams tests/test_autoconnect.cpp driven through the
//! editor (the Shapes panel items of the mini toolbar come with the Shapes panel).

use crate::{add_connector, add_rect, near};
use diagcraft_engine::autoconnect::{DEFAULT_SPACING, Direction};
use diagcraft_engine::{Editor, Mods, PointerAt};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{GlueMode, Page, Shape, ShapeId, ShapeKind, names};

const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };

fn at(x: f64, y: f64) -> PointerAt {
    PointerAt { drag_threshold: 0.0, ..PointerAt::at(Point::new(x, y)) }
}

fn editor_with(f: impl FnOnce(&mut Page) -> Vec<ShapeId>) -> (Editor, Vec<ShapeId>) {
    let mut e = Editor::default();
    let ids = e.edit_page("Setup", f).unwrap();
    (e, ids)
}

fn connectors(e: &Editor) -> Vec<Shape> {
    e.page().unwrap().shapes.iter().filter(|s| s.is_connector()).cloned().collect()
}

fn between(e: &Editor, a: ShapeId, b: ShapeId) -> Option<Shape> {
    connectors(e).into_iter().find(|c| c.ends[0].target == Some(a) && c.ends[1].target == Some(b))
}

fn shape_count(e: &Editor) -> usize {
    e.page().unwrap().shapes.len()
}

#[test]
fn the_connector_tool_glues_both_ends() {
    let (mut e, ids) =
        editor_with(|p| vec![add_rect(p, (20.0, 20.0), (20.0, 10.0)), add_rect(p, (80.0, 20.0), (20.0, 10.0))]);
    let (a, b) = (ids[0], ids[1]);
    e.connect_press(at(25.0, 20.0));
    e.drag(at(60.0, 20.0));
    e.drag(at(75.0, 22.0));
    assert_eq!(e.glue_hover().map(|h| h.target), Some(b));
    assert!(e.connect_draft().is_some());
    e.release(at(75.0, 22.0));
    let c = between(&e, a, b).unwrap();
    assert_eq!((c.ends[0].mode, c.ends[1].mode), (GlueMode::Perimeter, GlueMode::Perimeter));
    assert_eq!(e.selection(), vec![c.id]);
    assert_eq!(e.session.undo_text(), Some("Add Connector"));
    // Shift: dynamic glue; a click draws nothing
    e.connect_press(PointerAt { mods: SHIFT, ..at(80.0, 20.0) });
    e.release(PointerAt { mods: SHIFT, ..at(80.0, 20.0) });
    assert_eq!(connectors(&e).len(), 1);
    e.connect_press(PointerAt { mods: SHIFT, ..at(80.0, 20.0) });
    e.drag(PointerAt { mods: SHIFT, ..at(20.0, 21.0) });
    e.release(PointerAt { mods: SHIFT, ..at(20.0, 21.0) });
    let c = between(&e, b, a).unwrap();
    assert_eq!((c.ends[0].mode, c.ends[1].mode), (GlueMode::Dynamic, GlueMode::Dynamic));
    // free ends over empty space
    e.connect_press(at(20.0, 80.0));
    e.drag(at(60.0, 90.0));
    e.release(at(60.0, 90.0));
    let c = connectors(&e).into_iter().find(|c| c.ends[0].target.is_none()).unwrap();
    assert_eq!(c.ends[1].mode, GlueMode::Free);
    assert!(near(c.ends[1].point.x, 60.0) && near(c.ends[1].point.y, 90.0));
}

#[test]
fn a_selected_connectors_end_glues_elsewhere() {
    let (mut e, ids) = editor_with(|p| {
        let a = add_rect(p, (20.0, 20.0), (20.0, 10.0));
        let b = add_rect(p, (80.0, 20.0), (20.0, 10.0));
        let c = add_rect(p, (80.0, 80.0), (20.0, 10.0));
        vec![a, b, c, add_connector(p, a, b)]
    });
    let (a, c, conn) = (ids[0], ids[2], ids[3]);
    e.set_selection(&[conn]);
    let end = *e.route_map()[&conn].last().unwrap();
    e.press(at(end.x, end.y));
    e.drag(at(80.0, 60.0));
    e.drag(at(80.0, 76.0));
    e.release(at(80.0, 76.0));
    let moved = e.page().unwrap().shape(conn).unwrap().clone();
    assert_eq!(moved.ends[0].target, Some(a));
    assert_eq!(moved.ends[1].target, Some(c));
    assert_eq!(e.session.undo_text(), Some("Move Connector End"));
    assert_eq!(e.selection(), vec![conn]);
}

#[test]
fn auto_connect_duplicates_the_shape() {
    let (mut e, ids) = editor_with(|p| {
        let a = add_rect(p, (60.0, 60.0), (30.0, 20.0));
        let s = p.shape_mut(a).unwrap();
        s.set_value(names::FILL_FOREGND, "#123456");
        s.text = "Source".into();
        vec![a]
    });
    let a = ids[0];
    let steps = e.session.undo_count();
    let made = e.auto_connect_from(a, Direction::Right).unwrap();
    assert_eq!(shape_count(&e), 3);
    let copy = e.page().unwrap().shape(made).unwrap().clone();
    assert_eq!(copy.kind, ShapeKind::Rectangle);
    assert_eq!(copy.text_value(names::FILL_FOREGND), "#123456"); // same style
    assert!(copy.text.is_empty());
    assert!(near(copy.pin().x, 60.0 + 15.0 + DEFAULT_SPACING + 15.0) && near(copy.pin().y, 60.0));
    assert!(between(&e, a, made).is_some());
    assert_eq!(e.selection(), vec![made]);
    assert_eq!(e.session.undo_count(), steps + 1); // one undo step
    e.undo();
    assert_eq!(shape_count(&e), 1);
    e.redo();
    assert_eq!(shape_count(&e), 3);
}

#[test]
fn auto_connect_connects_a_neighbor() {
    let (mut e, ids) =
        editor_with(|p| vec![add_rect(p, (60.0, 60.0), (20.0, 10.0)), add_rect(p, (120.0, 62.0), (20.0, 10.0))]);
    let (a, b) = (ids[0], ids[1]);
    assert_eq!(e.auto_connect_from(a, Direction::Right), Some(b));
    assert_eq!(shape_count(&e), 3); // just a connector
    assert!(between(&e, a, b).is_some());
}

#[test]
fn an_arrow_click_duplicates_and_an_arrow_drag_connects() {
    let (mut e, ids) =
        editor_with(|p| vec![add_rect(p, (80.0, 60.0), (30.0, 20.0)), add_rect(p, (200.0, 140.0), (30.0, 20.0))]);
    let (a, b) = (ids[0], ids[1]);
    assert!(e.arrow_press(a, Direction::Up, at(80.0, 45.0)));
    e.release(at(80.0, 45.0));
    assert_eq!(shape_count(&e), 4);
    e.undo();
    assert_eq!(shape_count(&e), 2);
    // a drag from the arrow draws a dynamic connector to where it is released
    assert!(e.arrow_press(a, Direction::Up, at(80.0, 45.0)));
    e.drag(at(110.0, 45.0));
    e.drag(at(200.0, 140.0));
    e.release(at(200.0, 140.0));
    let c = between(&e, a, b).unwrap();
    assert_eq!(c.ends[1].mode, GlueMode::Dynamic);
}

#[test]
fn dropping_an_unconnected_shape_on_a_connector_splits_it() {
    let (mut e, ids) = editor_with(|p| {
        let a = add_rect(p, (20.0, 60.0), (20.0, 10.0));
        let b = add_rect(p, (220.0, 60.0), (20.0, 10.0));
        let conn = add_connector(p, a, b);
        let c = add_rect(p, (120.0, 140.0), (24.0, 16.0));
        vec![a, b, conn, c]
    });
    let (a, b, conn, c) = (ids[0], ids[1], ids[2], ids[3]);
    let steps = e.session.undo_count();
    e.press(at(120.0, 140.0));
    let mut y = 130.0;
    while y >= 60.0 {
        e.drag(at(120.0, y));
        y -= 10.0;
    }
    assert_eq!(e.split_target(), Some(conn));
    e.release(at(120.0, 60.0));
    assert_eq!(e.split_target(), None);
    assert_eq!(connectors(&e).len(), 2);
    assert_eq!(between(&e, a, c).map(|s| s.id), Some(conn)); // the original keeps its id
    assert!(between(&e, c, b).is_some());
    assert_eq!(e.session.undo_count(), steps + 1);
    e.undo(); // move and split in one step
    assert_eq!(connectors(&e).len(), 1);
    assert!(between(&e, a, b).is_some());
    assert!(near(e.page().unwrap().shape(c).unwrap().pin().y, 140.0));
    // a connected shape does not split
    e.edit_page("Connect", |p| add_connector(p, c, a));
    e.press(at(120.0, 140.0));
    let mut y = 130.0;
    while y >= 60.0 {
        e.drag(at(120.0, y));
        y -= 10.0;
    }
    assert_eq!(e.split_target(), None);
    e.release(at(120.0, 60.0));
    assert_eq!(connectors(&e).len(), 2);
}

#[test]
fn glue_prefers_pins_and_snaps_to_midpoints() {
    let (e, ids) = editor_with(|p| vec![add_rect(p, (50.0, 50.0), (40.0, 20.0))]);
    let page = e.page().unwrap();
    use diagcraft_engine::glue::{GlueQuery, glue_hit};
    let q = GlueQuery { pixel: 0.1, snap: true, auto_anchors: false, exclude: None };
    // near the top midpoint: snapped onto it
    let h = glue_hit(page, Point::new(50.5, 40.3), &q).unwrap();
    assert_eq!(h.target, ids[0]);
    assert!(h.snapped && near(h.point.x, 50.0) && near(h.point.y, 40.0));
    // without snapping: the nearest outline point
    let h = glue_hit(page, Point::new(50.5, 40.3), &GlueQuery { snap: false, ..q }).unwrap();
    assert!(!h.snapped && near(h.point.x, 50.5) && near(h.point.y, 40.0));
    // too far outside
    assert!(glue_hit(page, Point::new(50.0, 30.0), &q).is_none());
    let _ = Size::ZERO;
}

#[test]
fn reset_route_and_route_style() {
    let (mut e, ids) = editor_with(|p| {
        let a = add_rect(p, (20.0, 20.0), (20.0, 10.0));
        let b = add_rect(p, (80.0, 60.0), (20.0, 10.0));
        let c = add_connector(p, a, b);
        p.shape_mut(c).unwrap().set_value(names::WAYPOINTS, "50,20;50,60");
        vec![a, c]
    });
    let (a, c) = (ids[0], ids[1]);
    e.set_selection(&[a]);
    assert!(!e.reset_route()); // no connector selected
    e.set_selection(&[a, c]);
    assert!(e.reset_route());
    assert!(!e.page().unwrap().shape(c).unwrap().has_cell(names::WAYPOINTS));
    assert!(!e.reset_route());
    e.set_route_style("straight");
    assert_eq!(e.page().unwrap().shape(c).unwrap().text_value(names::ROUTE_STYLE), "straight");
    assert!(!e.page().unwrap().shape(a).unwrap().has_cell(names::ROUTE_STYLE));
    assert_eq!(e.session.undo_text(), Some("Straight Connector"));
}

#[test]
fn dragging_a_segment_keeps_it_as_a_manual_route() {
    let (mut e, ids) = editor_with(|p| {
        let a = add_rect(p, (20.0, 20.0), (20.0, 10.0));
        let b = add_rect(p, (100.0, 80.0), (20.0, 10.0));
        vec![a, b, add_connector(p, a, b)]
    });
    let conn = ids[2];
    e.set_selection(&[conn]);
    let handles = e.segment_handles(0.1);
    assert!(!handles.is_empty());
    // a middle segment (not touching an end), whichever way it runs
    let h = handles.iter().find(|h| h.segment > 0 && h.segment + 2 < handles.len() + 1).copied().unwrap_or(handles[0]);
    let target = if h.horizontal { Point::new(h.at.x, h.at.y + 7.0) } else { Point::new(h.at.x + 7.0, h.at.y) };
    e.press(at(h.at.x, h.at.y));
    assert_eq!(e.segment_drag().map(|d| d.0), Some(h.segment));
    e.drag(at(target.x, target.y));
    e.release(at(target.x, target.y));
    assert_eq!(e.session.undo_text(), Some("Move Segment"));
    let c = e.page().unwrap().shape(conn).unwrap().clone();
    assert!(c.has_cell(names::WAYPOINTS));
    let route = e.route_map()[&conn].clone();
    let on = |p: &Point| if h.horizontal { near(p.y, target.y) } else { near(p.x, target.x) };
    assert!(route.iter().filter(|p| on(p)).count() >= 2, "{route:?}");
    e.undo();
    assert!(!e.page().unwrap().shape(conn).unwrap().has_cell(names::WAYPOINTS));
    // a press and release without moving changes nothing
    e.set_selection(&[conn]);
    let h = e.segment_handles(0.1)[0];
    e.press(at(h.at.x, h.at.y));
    e.release(at(h.at.x, h.at.y));
    assert!(!e.page().unwrap().shape(conn).unwrap().has_cell(names::WAYPOINTS));
}

#[test]
fn an_unselected_connectors_end_can_be_dragged() {
    let (mut e, ids) = editor_with(|p| {
        let a = add_rect(p, (20.0, 20.0), (20.0, 10.0));
        let b = add_rect(p, (80.0, 20.0), (20.0, 10.0));
        let c = add_rect(p, (80.0, 80.0), (20.0, 10.0));
        vec![a, b, c, add_connector(p, a, b)]
    });
    let (a, c, conn) = (ids[0], ids[2], ids[3]);
    // a shape is selected, not the connector: the press still takes the connector's end
    e.set_selection(&[a]);
    let end = *e.route_map()[&conn].last().unwrap();
    e.press(at(end.x, end.y));
    assert_eq!(e.selection(), vec![conn]);
    e.drag(at(80.0, 60.0));
    e.drag(at(80.0, 76.0));
    e.release(at(80.0, 76.0));
    let moved = e.page().unwrap().shape(conn).unwrap().clone();
    assert_eq!(moved.ends[0].target, Some(a));
    assert_eq!(moved.ends[1].target, Some(c));
    assert_eq!(e.session.undo_text(), Some("Move Connector End"));
}

#[test]
fn a_connectors_label_moves_by_its_text_handle() {
    let (mut e, ids) = editor_with(|p| {
        let a = add_rect(p, (20.0, 20.0), (20.0, 10.0));
        let b = add_rect(p, (120.0, 20.0), (20.0, 10.0));
        let c = add_connector(p, a, b);
        vec![a, b, c]
    });
    let conn = ids[2];
    e.set_selection(&[conn]);
    // no text: no handle, and the label is typed in a box on the path
    assert!(e.text_handle().is_none());
    let new_box = e.text_edit_box(conn).unwrap();
    assert!(near(new_box.center().y, 20.0), "{new_box:?}");
    assert!(e.set_text(conn, "VLAN 10"));
    let (id, start) = e.text_handle().unwrap();
    assert_eq!(id, conn);
    assert_eq!(e.connector_label_at(start), Some(conn));
    e.press(at(start.x, start.y));
    assert!(e.is_moving_text());
    e.drag(at(start.x + 10.0, start.y + 5.0));
    e.release(at(start.x + 10.0, start.y + 5.0));
    assert_eq!(e.session.undo_text(), Some("Move Text"));
    let (_, moved) = e.text_handle().unwrap();
    assert!(near(moved.x, start.x + 10.0) && near(moved.y, start.y + 5.0), "{moved:?}");
    // the connector stays where it was
    assert_eq!(e.selection(), vec![conn]);
    e.undo();
    let (_, back) = e.text_handle().unwrap();
    assert!(near(back.x, start.x) && near(back.y, start.y), "{back:?}");
}

/// A resistor-like symbol at (50, 50) whose label "R1\n10k" stands below it.
fn symbol_with_label(p: &mut Page) -> ShapeId {
    let mut s = Shape::create(ShapeKind::Rectangle, Point::new(50.0, 50.0), Size::new(10.0, 4.0));
    s.set_value("User.ldTxtX", 5.0);
    s.set_value("User.ldTxtY", 12.0);
    s.set_value("User.ldTxtW", 10.0);
    s.set_value("User.ldTxtH", 6.0);
    s.set_value("Prop.RefDes", "R1");
    s.set_value("Prop.Value", "10k");
    s.text = "R1\n10k".to_owned();
    p.insert(s, None)
}

#[test]
fn a_symbols_label_selects_it_and_edits_keep_its_designator_and_value() {
    let (mut e, ids) = editor_with(|p| vec![symbol_with_label(p)]);
    let r = ids[0];
    e.set_selection(&[r]);
    let (_, label) = e.text_handle().unwrap();
    assert!(label.y > 52.0, "the label stands below the body: {label:?}");
    e.clear_selection();
    // a click on the label selects the symbol
    let off_handle = label + diagcraft_model::kurbo::Vec2::new(2.0, 0.5);
    e.press(at(off_handle.x, off_handle.y));
    e.release(at(off_handle.x, off_handle.y));
    assert_eq!(e.selection(), vec![r]);
    // the label edited in place sets the designator and the value
    assert!(e.set_text(r, "R7\n22k"));
    let s = e.page().unwrap().shape(r).unwrap().clone();
    assert_eq!((s.text_value("Prop.RefDes"), s.text_value("Prop.Value")), ("R7".to_owned(), "22k".to_owned()));
    // the value set as shape data shows in the label
    assert!(e.set_shape_data(r, "Prop.Value", "47k".into()));
    assert_eq!(e.page().unwrap().shape(r).unwrap().text, "R7\n47k");
    // a drag from the selected label moves the label, not the symbol
    e.press(at(off_handle.x, off_handle.y));
    e.drag(at(off_handle.x + 10.0, off_handle.y));
    e.release(at(off_handle.x + 10.0, off_handle.y));
    assert_eq!(e.page().unwrap().shape(r).unwrap().pin(), Point::new(50.0, 50.0));
    assert!(e.text_handle().unwrap().1.x > label.x + 5.0);
}
