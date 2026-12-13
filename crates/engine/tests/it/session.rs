use crate::{add_connector, add_rect, near_pt};
use diagcraft_engine::{Session, edit, pages};
use diagcraft_model::kurbo::{Point, Size, Vec2};
use diagcraft_model::{Document, GlueMode, Shape, ShapeKind};

#[test]
fn move_undo() {
    let mut s = Session::default();
    let shape = Shape::create(ShapeKind::Rectangle, Point::new(10.0, 10.0), Size::new(20.0, 10.0));
    let id = shape.id;
    s.edit_page("Add", 0, |p| p.insert(shape, None));
    s.edit_page("Move", 0, |p| edit::move_shapes(p, &[id], Vec2::new(5.0, 7.0)));
    let pin = |s: &Session| s.document().pages[0].shape(id).map(Shape::pin);
    assert!(near_pt(pin(&s).unwrap(), Point::new(15.0, 17.0)));
    assert!(s.undo());
    assert!(near_pt(pin(&s).unwrap(), Point::new(10.0, 10.0)));
    assert!(s.undo());
    assert!(pin(&s).is_none());
    assert!(!s.undo());
    assert!(s.redo());
    assert!(pin(&s).is_some());
}

#[test]
fn remove_unglues_connectors() {
    let mut s = Session::default();
    let (a, b, c) = s
        .edit_page("Add", 0, |p| {
            let a = add_rect(p, (50.0, 50.0), (40.0, 20.0));
            let b = add_rect(p, (150.0, 50.0), (40.0, 20.0));
            let c = add_connector(p, a, b);
            let conn = p.shape_mut(c).unwrap();
            conn.ends[0].mode = GlueMode::Perimeter;
            conn.ends[0].t = 0.25;
            conn.ends[1].mode = GlueMode::Perimeter;
            conn.ends[1].t = 0.75;
            (a, b, c)
        })
        .unwrap();
    s.edit_page("Delete", 0, |p| edit::remove_shapes(p, &[b]));
    let page = &s.document().pages[0];
    let conn = page.shape(c).unwrap();
    assert_eq!(conn.ends[1].mode, GlueMode::Free);
    assert!(near_pt(conn.ends[1].point, Point::new(130.0, 50.0)));
    assert_eq!(conn.ends[0].mode, GlueMode::Perimeter);
    assert_eq!(conn.ends[0].target, Some(a));

    s.undo();
    let page = &s.document().pages[0];
    assert!(page.shape(b).is_some());
    assert_eq!(page.shape(c).unwrap().ends[1].mode, GlueMode::Perimeter);
    assert_eq!(page.index_of(b), Some(1)); // Z order restored
}

#[test]
fn no_op_edits_leave_no_step_and_modified_tracks_saves() {
    let mut s = Session::default();
    assert!(!s.is_modified());
    s.edit("Nothing", |_| ());
    assert!(!s.can_undo());
    let id = s.edit_page("Add", 0, |p| add_rect(p, (10.0, 10.0), (20.0, 10.0))).unwrap();
    assert!(s.is_modified());
    s.mark_saved();
    assert!(!s.is_modified());
    s.edit_page("Move", 0, |p| edit::move_shapes(p, &[id], Vec2::new(1.0, 0.0)));
    assert!(s.is_modified());
    s.undo();
    assert!(!s.is_modified());
    s.undo();
    assert!(s.is_modified());
    s.redo();
    assert!(!s.is_modified());
    assert_eq!(s.redo_text(), Some("Move"));
}

#[test]
fn merged_edits_are_one_step() {
    let mut s = Session::default();
    let id = s.edit_page("Add", 0, |p| add_rect(p, (10.0, 10.0), (20.0, 10.0))).unwrap();
    for _ in 0..5 {
        s.edit_merged("Move", "drag", |d| edit::move_shapes(&mut d.pages[0], &[id], Vec2::new(1.0, 0.0)));
    }
    assert_eq!(s.undo_count(), 2);
    s.end_merge();
    s.edit_merged("Move", "drag", |d| edit::move_shapes(&mut d.pages[0], &[id], Vec2::new(1.0, 0.0)));
    assert_eq!(s.undo_count(), 3);
    s.undo();
    s.undo();
    assert!(near_pt(s.document().pages[0].shape(id).unwrap().pin(), Point::new(10.0, 10.0)));
}

#[test]
fn undo_limit_keeps_the_newest_steps() {
    let mut s = Session::default();
    s.set_limit(3);
    let id = s.edit_page("Add", 0, |p| add_rect(p, (10.0, 10.0), (20.0, 10.0))).unwrap();
    for _ in 0..5 {
        s.edit_page("Move", 0, |p| edit::move_shapes(p, &[id], Vec2::new(1.0, 0.0)));
    }
    assert_eq!(s.undo_count(), 3);
    while s.undo() {}
    assert!(near_pt(s.document().pages[0].shape(id).unwrap().pin(), Point::new(12.0, 10.0)));
    assert!(s.is_modified());
}

#[test]
fn page_commands_undo_redo() {
    let mut s = Session::default();
    let first = s.document().pages[0].id;
    s.edit("Add Page", |d| d.add_page());
    assert_eq!(s.document().pages[1].name, "Page-2");
    s.edit("Add Page", |d| {
        let mut front = diagcraft_model::Page::new("Front");
        front.set_size(Size::new(297.0, 210.0));
        d.insert_page(front, Some(0))
    });
    s.edit("Move Page", |d| d.move_page(0, 2));
    assert_eq!(s.document().pages[2].name, "Front");
    assert_eq!(s.document().pages[0].id, first);
    s.edit("Rename Page", |d| pages::rename_page(d, 2, "Back"));
    s.edit_page("Add", 0, |p| add_rect(p, (10.0, 10.0), (20.0, 10.0)));
    s.edit("Delete Page", |d| pages::remove_page(d, 0));
    assert_eq!(s.document().pages.len(), 2);
    assert_eq!(s.document().page_index(first), None);
    s.edit("Page Setup", |d| {
        pages::page_setup(d, 0, pages::PageSetup { size: Size::new(210.0, 297.0), auto_size: false })
    });
    assert_eq!(s.document().pages[0].size, Size::new(210.0, 297.0));
    assert!(!s.document().pages[0].auto_size);

    s.undo(); // page setup
    assert!(s.document().pages[0].auto_size);
    assert_eq!(s.document().pages[0].tile_size(), Size::new(297.0, 210.0));
    s.undo(); // remove
    assert_eq!(s.document().page_index(first), Some(0));
    assert_eq!(s.document().pages[0].shapes.len(), 1);
    s.undo(); // add shape
    s.undo(); // rename
    assert_eq!(s.document().pages[2].name, "Front");
    s.undo(); // move
    assert_eq!(s.document().pages[0].name, "Front");
    s.undo();
    s.undo();
    assert_eq!(s.document().pages.len(), 1);
    while s.redo() {}
    assert_eq!(s.document().pages.len(), 2);
    assert_eq!(s.document().pages[1].name, "Back");
    assert_eq!(s.document().pages[0].size, Size::new(210.0, 297.0));

    // the last page cannot be removed
    let mut single = Session::new(Document::default());
    assert!(!single.edit("Delete Page", |d| pages::remove_page(d, 0)));
    assert_eq!(single.document().pages.len(), 1);
    assert!(!single.can_undo());
}

#[test]
fn duplicate_page_remaps() {
    let mut doc = Document::default();
    let page = &mut doc.pages[0];
    let a = add_rect(page, (10.0, 10.0), (20.0, 10.0));
    let b = add_rect(page, (60.0, 10.0), (20.0, 10.0));
    add_connector(page, a, b);
    edit::group(page, &[a, b]);
    let copy = pages::duplicate_page(&doc, 0, None).unwrap();
    let src = &doc.pages[0];
    assert_eq!(copy.name, "Page-1 (2)");
    assert_eq!(copy.shapes.len(), src.shapes.len());
    for s in &copy.shapes {
        assert!(src.shape(s.id).is_none());
        if s.is_connector() {
            assert!(s.ends.iter().all(|e| e.target.is_some_and(|t| copy.shape(t).is_some())));
        }
        if let Some(g) = s.parent_group_id() {
            assert!(copy.shape(g).is_some());
        }
    }
}

#[test]
fn an_unsaved_document_stays_modified_through_undo() {
    let mut s = Session::default();
    s.mark_unsaved();
    assert!(s.is_modified());
    s.edit_page("Add", 0, |p| add_rect(p, (10.0, 10.0), (20.0, 10.0)));
    s.undo();
    assert!(s.is_modified());
    s.mark_saved();
    assert!(!s.is_modified());
}
