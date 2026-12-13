use crate::{near, near_pt};
use diagcraft_engine::Editor;
use diagcraft_engine::transform::{Quad, box_quad, grid_box, rect_quad};
use diagcraft_model::ShapeKind;
use diagcraft_model::kurbo::{Affine, Point, Rect, Vec2};

fn rect(e: &mut Editor, r: Rect) -> diagcraft_model::ShapeId {
    e.draw_shape(ShapeKind::Rectangle, r).unwrap()
}

#[test]
fn resize_one_shape_through_its_box() {
    let mut e = Editor::default();
    let id = rect(&mut e, Rect::new(40.0, 45.0, 60.0, 55.0));
    let from = e.selection_box().unwrap();
    assert_eq!(from, rect_quad(Rect::new(40.0, 45.0, 60.0, 55.0)));
    // the right edge 10 mm out
    let out = Vec2::new(10.0, 0.0);
    let to: Quad = [from[0], from[1] + out, from[2] + out, from[3]];
    e.preview_transform(&from, &to);
    e.preview_transform(&from, &to); // previews start from the press, they do not add up
    assert!(e.commit_preview("Resize"));
    let s = e.page().unwrap().shape(id).unwrap();
    assert!(near_pt(s.pin(), Point::new(55.0, 50.0)));
    assert!(near(s.size().width, 30.0) && near(s.size().height, 10.0));
    e.undo();
    assert!(near(e.page().unwrap().shape(id).unwrap().size().width, 20.0));
}

#[test]
fn rotate_one_shape_and_its_box_follows() {
    let mut e = Editor::default();
    let id = rect(&mut e, Rect::new(40.0, 45.0, 60.0, 55.0));
    let from = e.selection_box().unwrap();
    let turn = Affine::rotate_about(30f64.to_radians(), Point::new(50.0, 50.0));
    let to = from.map(|p| turn * p);
    assert!(e.transform_selection("Rotate", &from, &to));
    let s = e.page().unwrap().shape(id).unwrap();
    assert!(near(s.angle(), 30.0) && near(s.size().width, 20.0));
    let now = e.selection_box().unwrap();
    assert!(now.iter().zip(to.iter()).all(|(a, b)| near_pt(*a, *b)));
}

#[test]
fn several_shapes_scale_with_their_bounds_and_cancel_restores() {
    let mut e = Editor::default();
    let a = rect(&mut e, Rect::new(5.0, 5.0, 15.0, 15.0));
    let b = rect(&mut e, Rect::new(25.0, 5.0, 35.0, 15.0));
    e.set_selection(&[a, b]);
    let from = e.selection_box().unwrap();
    assert_eq!(from, rect_quad(Rect::new(5.0, 5.0, 35.0, 15.0)));
    let steps = e.session.undo_count();
    e.preview_transform(&from, &rect_quad(Rect::new(5.0, 5.0, 65.0, 15.0)));
    assert!(near_pt(e.page().unwrap().shape(b).unwrap().pin(), Point::new(55.0, 10.0)));
    e.cancel_preview();
    assert!(near_pt(e.page().unwrap().shape(b).unwrap().pin(), Point::new(30.0, 10.0)));
    assert_eq!(e.session.undo_count(), steps);
}

#[test]
fn a_straight_line_has_no_box() {
    let mut e = Editor::default();
    let line = diagcraft_model::drawing::make_line(Point::new(0.0, 10.0), Point::new(40.0, 10.0));
    e.add_shapes("Draw Line", vec![line]);
    assert!(e.selection_box().is_none());
}

#[test]
fn set_selection_box_and_preview_cells() {
    use diagcraft_model::kurbo::Size;
    use diagcraft_model::names;
    let mut e = Editor::default();
    let id = rect(&mut e, Rect::new(40.0, 45.0, 60.0, 55.0));
    assert!(e.set_selection_box(Point::new(10.0, 20.0), Size::new(8.0, 4.0), 45.0));
    let s = e.page().unwrap().shape(id).unwrap();
    assert!(near_pt(s.pin(), Point::new(10.0, 20.0)) && near(s.size().width, 8.0) && near(s.angle(), 45.0));
    let steps = e.session.undo_count();
    e.preview_cell(names::FILL_FOREGND, Some("#ff0000".into()));
    e.preview_cell(names::FILL_FOREGND, Some("#00ff00".into()));
    assert!(e.commit_preview("Fill"));
    assert_eq!(e.session.undo_count(), steps + 1);
    assert_eq!(e.page().unwrap().shape(id).unwrap().fill_color().to_string(), "#00ff00");
}

#[test]
fn grid_box_puts_the_moved_sides_on_the_grid() {
    let from = rect_quad(Rect::new(215.0, 35.0, 265.0, 65.0));
    // the right side dragged to 274.92: it goes to 275, the others stay
    let to = rect_quad(Rect::new(215.0, 35.0, 274.92, 65.0));
    assert_eq!(grid_box(&from, &to, 5.0), rect_quad(Rect::new(215.0, 35.0, 275.0, 65.0)));
    // a side off the grid that did not move stays off it
    let from = rect_quad(Rect::new(1.5, 2.5, 21.5, 12.5));
    let to = rect_quad(Rect::new(1.5, 2.5, 21.5, 18.7));
    assert_eq!(grid_box(&from, &to, 5.0), rect_quad(Rect::new(1.5, 2.5, 21.5, 20.0)));
}

#[test]
fn grid_box_leaves_turns_and_collapsing_sides() {
    let from = rect_quad(Rect::new(0.0, 0.0, 20.0, 10.0));
    let turned = box_quad(Point::new(10.0, 5.0), diagcraft_model::kurbo::Size::new(20.0, 10.0), 30.0);
    assert_eq!(grid_box(&from, &turned, 5.0), turned);
    // a side that would land on the one across keeps where it was dragged
    let from = rect_quad(Rect::new(0.0, 0.0, 20.0, 10.0));
    let to = rect_quad(Rect::new(0.0, 0.0, 1.0, 10.0));
    assert_eq!(grid_box(&from, &to, 5.0), to);
}
