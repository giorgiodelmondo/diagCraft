//! Shape protection: the lock cells and how groups pass them on.

use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::protection::{Lock, has_lock, is_format_cell, is_locked};
use diagcraft_model::{Page, Shape, ShapeKind, names, text};

#[test]
fn locks_read_numbers_booleans_and_text() {
    let mut s = Shape::create(ShapeKind::Rectangle, Point::new(10.0, 10.0), Size::new(10.0, 10.0));
    assert!(!has_lock(&s, Lock::Width));
    s.set_value(names::LOCK_WIDTH, 1);
    s.set_value(names::LOCK_HEIGHT, "TRUE");
    s.set_value(names::LOCK_DELETE, 0);
    s.set_value(names::LOCK_SELECT, true);
    assert!(has_lock(&s, Lock::Width));
    assert!(has_lock(&s, Lock::Height));
    assert!(!has_lock(&s, Lock::Delete));
    assert!(has_lock(&s, Lock::Select));
}

#[test]
fn a_group_lock_covers_its_members() {
    let mut page = Page::new("P");
    let mut g = Shape::new(ShapeKind::Group);
    g.set_value(names::LOCK_MOVE_X, 1);
    let mut m = Shape::create(ShapeKind::Rectangle, Point::new(10.0, 10.0), Size::new(10.0, 10.0));
    m.set_value(names::GROUP_ID, g.id.to_string());
    let (gid, mid) = (g.id, m.id);
    page.insert(g, None);
    page.insert(m, None);
    assert!(is_locked(&page, mid, Lock::MoveX));
    assert!(is_locked(&page, gid, Lock::MoveX));
    assert!(!is_locked(&page, mid, Lock::MoveY));
}

#[test]
fn format_cells_are_the_look_not_the_place() {
    assert!(is_format_cell(names::FILL_FOREGND));
    assert!(is_format_cell(text::CHAR_FONT));
    assert!(!is_format_cell(names::PIN_X));
    assert!(!is_format_cell(names::LOCK_FORMAT));
    assert!(!is_format_cell(names::COMMENT));
}
