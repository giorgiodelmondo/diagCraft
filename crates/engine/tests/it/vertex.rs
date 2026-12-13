use crate::near_pt;
use diagcraft_engine::{Editor, Mods, PointerAt, VertexHandle};
use diagcraft_model::drawing::{self, make_line, make_polyline};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Shape, ShapeId};

const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };
const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };

fn at(x: f64, y: f64) -> PointerAt {
    PointerAt::at(Point::new(x, y))
}

fn drag(e: &mut Editor, from: PointerAt, to: PointerAt) {
    e.press(from);
    e.drag(to);
    e.release(to);
}

/// An editor with `shape` added and selected.
fn editing(shape: Shape) -> (Editor, ShapeId) {
    let mut e = Editor::default();
    let id = e.add_shapes("Draw", vec![shape])[0];
    (e, id)
}

fn vertices(e: &Editor, id: ShapeId) -> Vec<Point> {
    drawing::vertices(e.page().unwrap().shape(id).unwrap())
}

#[test]
fn a_vertex_follows_the_drag_as_one_step() {
    let (mut e, id) = editing(make_line(Point::new(0.0, 0.0), Point::new(40.0, 0.0)));
    assert!(e.hides_box());
    assert_eq!(e.vertex_handle_at(Point::new(40.2, 0.0), 0.5), Some(VertexHandle::Vertex(1)));
    drag(&mut e, at(40.0, 0.0), at(30.0, 20.0));
    let vs = vertices(&e, id);
    assert!(near_pt(vs[0], Point::new(0.0, 0.0)) && near_pt(vs[1], Point::new(30.0, 20.0)));
    assert_eq!(e.session.undo_text(), Some("Move Vertex"));
    assert_eq!(e.selection(), vec![id]);
    e.undo();
    assert!(near_pt(vertices(&e, id)[1], Point::new(40.0, 0.0)));
}

#[test]
fn a_vertex_snaps_to_the_grid_and_shift_keeps_45_degrees() {
    let (mut e, id) = editing(make_line(Point::new(0.0, 0.0), Point::new(40.0, 0.0)));
    e.grid = Some(5.0);
    drag(&mut e, at(40.0, 0.0), at(31.0, 22.0));
    assert!(near_pt(vertices(&e, id)[1], Point::new(30.0, 20.0)));
    e.grid = None;
    drag(&mut e, at(30.0, 20.0), PointerAt { mods: SHIFT, ..at(30.0, 2.0) });
    assert!((vertices(&e, id)[1].y).abs() < 1e-6); // horizontal from vertex 0
}

#[test]
fn ctrl_click_on_a_segment_adds_a_vertex_and_delete_removes_it() {
    let poly = make_polyline(&[Point::new(0.0, 0.0), Point::new(40.0, 0.0), Point::new(40.0, 30.0)], false).unwrap();
    let (mut e, id) = editing(poly);
    let p = PointerAt { mods: CTRL, ..at(20.0, 0.1) };
    e.press(p);
    e.release(p);
    assert_eq!(vertices(&e, id).len(), 4);
    assert_eq!(e.selection(), vec![id]); // Ctrl+click did not deselect
    assert_eq!(e.session.undo_text(), Some("Add Vertex"));
    e.hover(at(20.0, 0.0));
    assert_eq!(e.hovered_vertex(), Some(1));
    assert!(e.delete_hovered_vertex());
    assert_eq!(vertices(&e, id).len(), 3);
    // a two-point line has no vertex to spare
    let (mut e, _) = editing(make_line(Point::new(0.0, 0.0), Point::new(40.0, 0.0)));
    e.hover(at(0.0, 0.0));
    assert!(!e.delete_hovered_vertex());
}

#[test]
fn a_bow_handle_curves_the_segment() {
    let arc = drawing::make_arc(Point::new(0.0, 0.0), Point::new(40.0, 0.0), 10.0).unwrap();
    let (mut e, id) = editing(arc);
    let (handles, segments) = drawing::bow_handles(e.page().unwrap().shape(id).unwrap());
    assert_eq!(segments, vec![0]);
    let h = handles[0];
    assert_eq!(e.vertex_handle_at(h, 0.5), Some(VertexHandle::Bow(0)));
    drag(&mut e, PointerAt::at(h), PointerAt::at(Point::new(h.x, h.y + (h.y.signum() * 5.0))));
    assert_eq!(e.session.undo_text(), Some("Change Arc"));
    let (after, _) = drawing::bow_handles(e.page().unwrap().shape(id).unwrap());
    assert!((after[0].y.abs() - (h.y.abs() + 5.0)).abs() < 1e-6);
}

#[test]
fn a_box_shape_has_no_vertex_handles() {
    let mut e = Editor::default();
    let id = e.edit_page("Add", |p| crate::add_rect(p, (20.0, 20.0), (20.0, 10.0))).unwrap();
    e.set_selection(&[id]);
    assert!(e.vertex_shape().is_none());
    assert!(e.vertex_handle_at(Point::new(10.0, 15.0), 1.0).is_none());
}
