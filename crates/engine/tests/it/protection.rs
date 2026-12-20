//! Shape protection: locked shapes refuse moves, resizes, turns, deletes, selection, text and format
//! edits; unlocked shapes beside them still take them.

use crate::{add_rect, near, near_pt};
use diagcraft_engine::edit::Axis;
use diagcraft_engine::themes::{QuickStyle, Strength};
use diagcraft_engine::transform::rect_quad;
use diagcraft_engine::{Editor, PointerAt};
use diagcraft_model::kurbo::{Point, Rect, Vec2};
use diagcraft_model::protection::Lock;
use diagcraft_model::{CellValue, ShapeId, names};

fn at(x: f64, y: f64) -> PointerAt {
    PointerAt::at(Point::new(x, y))
}

fn click(e: &mut Editor, p: PointerAt) {
    e.press(p);
    e.release(p);
}

fn drag(e: &mut Editor, from: (f64, f64), to: (f64, f64)) {
    e.press(at(from.0, from.1));
    e.drag(at(to.0, to.1));
    e.release(at(to.0, to.1));
}

/// Two rectangles 20 x 10: `locked` at (20,20) with `locks` on, `free` at (80,20).
fn locked_and_free(locks: &[Lock]) -> (Editor, ShapeId, ShapeId) {
    let mut e = Editor::default();
    let (locked, free) = e
        .edit_page("Add", |p| {
            let locked = add_rect(p, (20.0, 20.0), (20.0, 10.0));
            for lock in locks {
                p.shape_mut(locked).unwrap().set_value(lock.cell(), 1);
            }
            (locked, add_rect(p, (80.0, 20.0), (20.0, 10.0)))
        })
        .unwrap();
    (e, locked, free)
}

fn pin(e: &Editor, id: ShapeId) -> Point {
    e.page().unwrap().shape(id).unwrap().pin()
}

fn width(e: &Editor, id: ShapeId) -> f64 {
    e.page().unwrap().shape(id).unwrap().size().width
}

fn exists(e: &Editor, id: ShapeId) -> bool {
    e.page().unwrap().shape(id).is_some()
}

#[test]
fn a_shape_locked_in_place_stays_while_the_others_move() {
    let (mut e, locked, free) = locked_and_free(&[Lock::MoveX, Lock::MoveY]);
    e.set_selection(&[locked, free]);
    drag(&mut e, (20.0, 20.0), (30.0, 25.0));
    assert!(near_pt(pin(&e, locked), Point::new(20.0, 20.0)));
    assert!(near_pt(pin(&e, free), Point::new(90.0, 25.0)));
    e.nudge(Vec2::new(1.0, 0.0));
    assert!(near_pt(pin(&e, locked), Point::new(20.0, 20.0)));
    assert!(near_pt(pin(&e, free), Point::new(91.0, 25.0)));
}

#[test]
fn one_locked_axis_keeps_that_coordinate() {
    let (mut e, locked, _) = locked_and_free(&[Lock::MoveX]);
    e.set_selection(&[locked]);
    drag(&mut e, (20.0, 20.0), (30.0, 25.0));
    assert!(near_pt(pin(&e, locked), Point::new(20.0, 25.0)));
    e.nudge(Vec2::new(0.0, 2.0));
    assert!(near_pt(pin(&e, locked), Point::new(20.0, 27.0)));
}

#[test]
fn align_leaves_a_locked_shape_where_it_is() {
    let (mut e, locked, free) = locked_and_free(&[Lock::MoveY]);
    e.edit_page("Move", |p| p.shape_mut(free).unwrap().set_pin(Point::new(80.0, 60.0)));
    e.set_selection(&[locked, free]);
    e.align_selection(diagcraft_engine::edit::Align::Top, false);
    assert!(near_pt(pin(&e, locked), Point::new(20.0, 20.0)));
    assert!(near_pt(pin(&e, free), Point::new(80.0, 20.0)));
}

#[test]
fn a_locked_width_refuses_resizes_an_unlocked_shape_takes_them() {
    let (mut e, locked, free) = locked_and_free(&[Lock::Width]);
    e.set_selection(&[locked]);
    let from = e.selection_box().unwrap();
    assert!(!e.transform_selection("Resize", &from, &rect_quad(Rect::new(10.0, 15.0, 40.0, 25.0))));
    assert!(near(width(&e, locked), 20.0));
    // the height may change
    assert!(e.transform_selection("Resize", &from, &rect_quad(Rect::new(10.0, 15.0, 30.0, 35.0))));
    assert!(near(e.page().unwrap().shape(locked).unwrap().size().height, 20.0));
    e.set_selection(&[free]);
    let from = e.selection_box().unwrap();
    assert!(e.transform_selection("Resize", &from, &rect_quad(Rect::new(70.0, 15.0, 100.0, 25.0))));
    assert!(near(width(&e, free), 30.0));
}

#[test]
fn a_locked_aspect_allows_proportional_resizes_only() {
    let (mut e, locked, _) = locked_and_free(&[Lock::Aspect]);
    e.set_selection(&[locked]);
    let from = e.selection_box().unwrap();
    assert!(!e.transform_selection("Resize", &from, &rect_quad(Rect::new(10.0, 15.0, 40.0, 25.0))));
    assert!(e.transform_selection("Resize", &from, &rect_quad(Rect::new(10.0, 15.0, 50.0, 35.0))));
    assert!(near(width(&e, locked), 40.0));
}

#[test]
fn a_locked_rotation_refuses_turns_and_flips() {
    let (mut e, locked, free) = locked_and_free(&[Lock::Rotate]);
    e.set_selection(&[locked]);
    e.rotate_selection(90.0);
    e.flip_selection(Axis::Horizontal);
    let s = e.page().unwrap().shape(locked).unwrap();
    assert!(near(s.angle(), 0.0) && !s.flip_x());
    e.set_selection(&[free]);
    e.rotate_selection(90.0);
    assert!(near(e.page().unwrap().shape(free).unwrap().angle(), 90.0));
}

#[test]
fn a_shape_locked_against_deletion_stays_and_stays_selected() {
    let (mut e, locked, free) = locked_and_free(&[Lock::Delete]);
    e.set_selection(&[locked, free]);
    e.delete_selection();
    assert!(exists(&e, locked));
    assert!(!exists(&e, free));
    assert_eq!(e.selection(), vec![locked]);
    // a cut takes nothing it may not delete
    let cut = e.copy_selection(true, |_| String::new());
    assert!(cut.is_empty());
    assert!(exists(&e, locked));
    // a group holding it is kept too
    let (mut e, locked, free) = locked_and_free(&[Lock::Delete]);
    e.set_selection(&[locked, free]);
    let g = e.group_selection().unwrap();
    e.delete_selection();
    assert!(exists(&e, g) && exists(&e, locked));
}

#[test]
fn a_shape_locked_against_selection_is_passed_by() {
    let (mut e, _, free) = locked_and_free(&[Lock::Select]);
    click(&mut e, at(20.0, 20.0));
    assert!(e.selection().is_empty());
    assert_eq!(e.pick_at(Point::new(20.0, 20.0), 0.5), None);
    e.select_all();
    assert_eq!(e.selection(), vec![free]);
    e.clear_selection();
    drag(&mut e, (0.0, 0.0), (120.0, 50.0)); // a marquee round both
    assert_eq!(e.selection(), vec![free]);
    click(&mut e, at(80.0, 20.0));
    assert_eq!(e.selection(), vec![free]);
}

#[test]
fn a_locked_text_refuses_edits() {
    let (mut e, locked, free) = locked_and_free(&[Lock::TextEdit]);
    assert!(!e.can_edit_text(locked));
    assert!(!e.set_text(locked, "new"));
    assert!(e.page().unwrap().shape(locked).unwrap().text.is_empty());
    assert!(e.can_edit_text(free));
    assert!(e.set_text(free, "new"));
}

#[test]
fn a_locked_format_keeps_fill_text_style_painter_and_quick_styles_off() {
    let (mut e, locked, free) = locked_and_free(&[Lock::Format]);
    let fill = |e: &Editor, id| e.page().unwrap().shape(id).unwrap().text_value(names::FILL_FOREGND);
    let before = fill(&e, locked);
    e.set_selection(&[locked, free]);
    e.set_cell("Fill Color", names::FILL_FOREGND, Some(CellValue::from("#ff0000")));
    assert_eq!(fill(&e, locked), before);
    assert_eq!(fill(&e, free), "#ff0000");
    e.set_char_style("Bold", 1, true);
    assert!(near(e.page().unwrap().shape(locked).unwrap().number(names::CHAR_STYLE), 0.0));
    assert!(near(e.page().unwrap().shape(free).unwrap().number(names::CHAR_STYLE), 1.0));
    e.set_selection(&[locked]);
    e.apply_format_from(free);
    assert_eq!(fill(&e, locked), before);
    e.apply_quick_style(QuickStyle { strength: Strength::Intense, accent: 1 });
    assert_eq!(fill(&e, locked), before);
    // cells that are not format still change: the place, the locks themselves
    assert!(e.set_selection_lock(Lock::Format, false));
    e.set_cell("Fill Color", names::FILL_FOREGND, Some(CellValue::from("#00ff00")));
    assert_eq!(fill(&e, locked), "#00ff00");
}

#[test]
fn a_locked_group_does_not_move_or_resize() {
    let (mut e, a, b) = locked_and_free(&[]);
    e.set_selection(&[a, b]);
    let g = e.group_selection().unwrap();
    assert!(e.set_selection_lock(Lock::MoveX, true));
    assert!(e.set_selection_lock(Lock::Width, true));
    drag(&mut e, (20.0, 20.0), (30.0, 30.0));
    assert!(near_pt(pin(&e, a), Point::new(20.0, 30.0)));
    assert!(near_pt(pin(&e, g), Point::new(50.0, 30.0)));
    let from = e.selection_box().unwrap();
    let wider = rect_quad(Rect::new(10.0, 25.0, 100.0, 35.0));
    assert!(!e.transform_selection("Resize", &from, &wider));
    assert!(near(width(&e, g), 80.0));
    // inside the group, its members keep to the group's lock
    e.enter_group(Some(g));
    e.set_selection(&[b]);
    e.nudge(Vec2::new(3.0, 0.0));
    assert!(near_pt(pin(&e, b), Point::new(80.0, 30.0)));
}

#[test]
fn locks_are_set_as_one_step_and_read_back_mixed() {
    let (mut e, locked, free) = locked_and_free(&[Lock::Rotate]);
    e.set_selection(&[locked, free]);
    assert_eq!(e.selection_lock(Lock::Rotate), None);
    assert!(e.selection_locked(Lock::Rotate));
    assert_eq!(e.selection_lock(Lock::Width), Some(false));
    let steps = e.session.undo_count();
    assert!(e.set_selection_lock(Lock::Rotate, true));
    assert_eq!(e.session.undo_count(), steps + 1);
    assert_eq!(e.session.undo_text(), Some("Protection"));
    assert_eq!(e.selection_lock(Lock::Rotate), Some(true));
    assert!(!e.set_selection_lock(Lock::Rotate, true)); // nothing to change
    e.undo();
    assert_eq!(e.selection_lock(Lock::Rotate), None);
}
