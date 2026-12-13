use crate::{add_connector, add_rect, near_pt};
use diagcraft_engine::{Editor, Mods, PointerAt, edit};
use diagcraft_model::kurbo::{Point, Rect, Vec2};
use diagcraft_model::{ShapeId, group::with_descendants};

const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };
const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };

fn at(x: f64, y: f64) -> PointerAt {
    PointerAt::at(Point::new(x, y))
}

fn click(e: &mut Editor, p: PointerAt) {
    e.press(p);
    e.release(p);
}

/// Two rectangles a (20,20) and b (80,20), 20 x 10.
fn two_rects() -> (Editor, ShapeId, ShapeId) {
    let mut e = Editor::default();
    let (a, b) = e
        .edit_page("Add", |p| (add_rect(p, (20.0, 20.0), (20.0, 10.0)), add_rect(p, (80.0, 20.0), (20.0, 10.0))))
        .unwrap();
    (e, a, b)
}

fn pin(e: &Editor, id: ShapeId) -> Point {
    e.page().unwrap().shape(id).unwrap().pin()
}

#[test]
fn click_selects_shift_toggles_empty_click_clears() {
    let (mut e, a, b) = two_rects();
    click(&mut e, at(20.0, 20.0));
    assert_eq!(e.selection(), vec![a]);
    click(&mut e, at(80.0, 20.0).with_mods(SHIFT));
    assert_eq!(e.selection(), vec![a, b]);
    click(&mut e, at(20.0, 20.0).with_mods(SHIFT)); // off at once
    assert_eq!(e.selection(), vec![b]);
    click(&mut e, at(20.0, 20.0).with_mods(CTRL)); // Ctrl adds
    click(&mut e, at(20.0, 20.0).with_mods(CTRL)); // Ctrl on a selected shape: off on release
    assert_eq!(e.selection(), vec![b]);
    click(&mut e, at(150.0, 150.0));
    assert!(e.selection().is_empty());
    assert!(!e.session.can_undo() || e.session.undo_text() == Some("Add"));
}

#[test]
fn drag_moves_the_selection_as_one_step() {
    let (mut e, a, b) = two_rects();
    click(&mut e, at(20.0, 20.0));
    click(&mut e, at(80.0, 20.0).with_mods(SHIFT));
    e.press(at(80.0, 20.0));
    for k in 1..=10 {
        e.drag(at(80.0 + f64::from(k), 20.0 + f64::from(k) * 0.5));
    }
    assert!(near_pt(pin(&e, a), Point::new(30.0, 25.0))); // shown live
    e.release(at(90.0, 25.0));
    assert!(near_pt(pin(&e, a), Point::new(30.0, 25.0)));
    assert!(near_pt(pin(&e, b), Point::new(90.0, 25.0)));
    assert_eq!(e.session.undo_text(), Some("Move"));
    assert_eq!(e.session.undo_count(), 2);
    e.undo();
    assert!(near_pt(pin(&e, a), Point::new(20.0, 20.0)));
}

#[test]
fn small_jitter_is_not_a_drag_and_escape_cancels() {
    let (mut e, a, _) = two_rects();
    e.press(at(20.0, 20.0));
    e.drag(at(20.5, 20.0)); // under the 1 mm threshold
    e.release(at(20.5, 20.0));
    assert!(near_pt(pin(&e, a), Point::new(20.0, 20.0)));
    assert_eq!(e.session.undo_count(), 1);
    e.press(at(20.0, 20.0));
    e.drag(at(40.0, 20.0));
    assert!(e.escape());
    assert!(near_pt(pin(&e, a), Point::new(20.0, 20.0)));
    assert!(!e.is_dragging());
    assert_eq!(e.session.undo_count(), 1);
}

#[test]
fn grid_snaps_the_pressed_shape_pin_and_alt_frees_it() {
    let (mut e, a, _) = two_rects();
    e.grid = Some(5.0);
    e.press(at(21.0, 20.0));
    e.drag(at(28.0, 21.0)); // pin would be (27, 21): snapped to (25, 20)
    e.release(at(28.0, 21.0));
    assert!(near_pt(pin(&e, a), Point::new(25.0, 20.0)));
    let free = Mods { alt: true, ..Mods::default() };
    e.press(at(25.0, 20.0));
    e.drag(at(27.0, 21.0).with_mods(free));
    e.release(at(27.0, 21.0).with_mods(free));
    assert!(near_pt(pin(&e, a), Point::new(27.0, 21.0)));
}

#[test]
fn ctrl_drag_copies_and_ctrl_release_mid_drag_moves() {
    let (mut e, a, b) = two_rects();
    let c = e.edit_page("Connect", |p| add_connector(p, a, b)).unwrap();
    click(&mut e, at(20.0, 20.0));
    click(&mut e, at(80.0, 20.0).with_mods(SHIFT));
    let count = e.page().unwrap().shapes.len();
    e.press(at(20.0, 20.0).with_mods(CTRL));
    e.drag(at(20.0, 60.0).with_mods(CTRL));
    assert!(e.is_copying());
    assert_eq!(e.page().unwrap().shapes.len(), count + 3); // a, b and the connector between them
    assert!(near_pt(pin(&e, a), Point::new(20.0, 20.0))); // originals stay
    // Ctrl released mid-drag: a move again, the copies vanish
    e.drag(at(20.0, 60.0));
    assert!(!e.is_copying());
    assert_eq!(e.page().unwrap().shapes.len(), count);
    assert!(near_pt(pin(&e, a), Point::new(20.0, 60.0)));
    // Ctrl at the drop decides: copy
    e.release(at(20.0, 60.0).with_mods(CTRL));
    assert_eq!(e.session.undo_text(), Some("Copy"));
    let page = e.page().unwrap();
    assert_eq!(page.shapes.len(), count + 3);
    assert!(near_pt(pin(&e, a), Point::new(20.0, 20.0)));
    let sel = e.selection();
    assert_eq!(sel.len(), 3);
    assert!(sel.iter().all(|id| *id != a && *id != b && *id != c));
    e.undo();
    assert_eq!(e.page().unwrap().shapes.len(), count);
}

#[test]
fn marquee_selects_enclosed_items() {
    let (mut e, a, b) = two_rects();
    let g = e.edit_page("Group", |p| edit::group(p, &[a, b])).flatten().unwrap();
    let c = e.edit_page("Add", |p| add_rect(p, (20.0, 80.0), (10.0, 10.0))).unwrap();
    e.press(at(0.0, 0.0));
    e.drag(at(100.0, 50.0));
    assert_eq!(e.marquee(), Some(Rect::new(0.0, 0.0, 100.0, 50.0)));
    e.release(at(100.0, 50.0));
    assert_eq!(e.selection(), vec![g]); // the group, not its members
    e.press(at(0.0, 60.0).with_mods(SHIFT));
    e.release(at(40.0, 100.0).with_mods(SHIFT));
    assert_eq!(e.selection(), vec![g, c]);
}

#[test]
fn groups_select_whole_then_member_and_double_click_enters() {
    let (mut e, a, b) = two_rects();
    let g = e.edit_page("Group", |p| edit::group(p, &[a, b])).flatten().unwrap();
    click(&mut e, at(20.0, 20.0));
    assert_eq!(e.selection(), vec![g]);
    click(&mut e, at(20.0, 20.0)); // second click on the selected group: the member, group entered
    assert_eq!(e.selection(), vec![a]);
    assert_eq!(e.entered_group(), Some(g));
    // moving a member refits the group
    e.press(at(20.0, 20.0));
    e.drag(at(10.0, 20.0));
    e.release(at(10.0, 20.0));
    let gs = e.page().unwrap().shape(g).unwrap().clone();
    assert!(near_pt(gs.pin(), Point::new(45.0, 20.0)));
    assert!(e.escape()); // leaves the group selecting it
    assert_eq!(e.selection(), vec![g]);
    assert_eq!(e.entered_group(), None);
    assert!(e.double_click(at(80.0, 20.0)));
    assert_eq!(e.selection(), vec![b]);
    click(&mut e, at(150.0, 150.0)); // outside: still entered (empty click hits nothing)
    click(&mut e, at(80.0, 20.0));
    assert_eq!(e.selection(), vec![b]);
    e.select_all();
    assert_eq!(e.selection(), vec![a, b]);
}

#[test]
fn nudge_and_delete() {
    let (mut e, a, b) = two_rects();
    let c = e.edit_page("Connect", |p| add_connector(p, a, b)).unwrap();
    click(&mut e, at(20.0, 20.0));
    e.nudge(Vec2::new(1.0, 0.0));
    e.nudge(Vec2::new(0.0, -0.1));
    assert!(near_pt(pin(&e, a), Point::new(21.0, 19.9)));
    assert_eq!(e.session.undo_text(), Some("Nudge"));
    click(&mut e, at(80.0, 20.0));
    e.delete_selection();
    let page = e.page().unwrap();
    assert!(page.shape(b).is_none());
    assert!(page.shape(c).unwrap().ends[1].target.is_none());
    assert!(e.selection().is_empty());
    e.undo();
    assert!(e.page().unwrap().shape(b).is_some());
    // deleting a group deletes its members
    let g = e.edit_page("Group", |p| edit::group(p, &[a, b])).flatten().unwrap();
    e.set_selection(&[g]);
    e.delete_selection();
    assert!(with_descendants(e.page().unwrap(), &[g]).is_empty());
    assert_eq!(e.page().unwrap().shapes.len(), 1);
}

#[test]
fn previews_bump_the_generation_and_edits_cancel_them() {
    let (mut e, a, _) = two_rects();
    let g0 = e.session.generation();
    e.press(at(20.0, 20.0));
    e.drag(at(30.0, 20.0));
    assert!(e.session.generation() > g0);
    assert!(e.session.is_previewing());
    e.nudge(Vec2::new(1.0, 0.0)); // an edit mid-drag cancels the drag first
    assert!(!e.session.is_previewing());
    assert!(near_pt(pin(&e, a), Point::new(21.0, 20.0)));
}
