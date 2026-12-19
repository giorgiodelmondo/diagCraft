use crate::{add_connector, add_rect, near, near_pt};
use diagcraft_engine::Editor;
use diagcraft_engine::edit::{Align, Axis, ZOrder};
use diagcraft_engine::ops::default_shape_size;
use diagcraft_model::kurbo::{Point, Rect};
use diagcraft_model::{ShapeKind, names};

#[test]
fn place_and_draw_shapes_snap_and_select() {
    let mut e = Editor::default();
    e.grid = Some(5.0);
    let a = e.place_shape(ShapeKind::Ellipse, Point::new(41.0, 52.0)).unwrap();
    let s = e.page().unwrap().shape(a).unwrap();
    assert!(near_pt(s.pin(), Point::new(40.0, 50.0)));
    assert_eq!(s.size(), default_shape_size(ShapeKind::Ellipse));
    assert_eq!(e.selection(), vec![a]);
    let t = e.place_shape(ShapeKind::Text, Point::new(0.0, 0.0)).unwrap();
    assert_eq!(e.page().unwrap().shape(t).unwrap().text, "Text");
    let r = e.draw_shape(ShapeKind::Rectangle, Rect::new(11.0, 9.0, 52.0, 31.0)).unwrap();
    let s = e.page().unwrap().shape(r).unwrap();
    assert!(near_pt(s.pin(), Point::new(30.0, 20.0)) && near(s.size().width, 40.0) && near(s.size().height, 20.0));
    // a tiny drag is a click
    let c = e.draw_shape(ShapeKind::Diamond, Rect::new(100.0, 100.0, 100.3, 100.2)).unwrap();
    assert_eq!(e.page().unwrap().shape(c).unwrap().size(), default_shape_size(ShapeKind::Diamond));
    assert_eq!(e.session.undo_count(), 4);
}

#[test]
fn copy_paste_steps_and_cut_pastes_in_place() {
    let mut e = Editor::default();
    let (a, b) = e
        .edit_page("Add", |p| (add_rect(p, (20.0, 20.0), (20.0, 10.0)), add_rect(p, (80.0, 20.0), (20.0, 10.0))))
        .unwrap();
    e.edit_page("Connect", |p| add_connector(p, a, b));
    e.set_selection(&[a, b]);
    let clip = e.copy_selection(false, |_| "sig".into());
    assert_eq!(clip.len(), 3);
    let first = e.paste(clip.clone(), "sig", None);
    assert_eq!(first.len(), 3);
    let pin = |e: &Editor, id| e.page().unwrap().shape(id).unwrap().pin();
    let rect_of = |ids: &[diagcraft_model::ShapeId], e: &Editor| {
        ids.iter().copied().find(|id| !e.page().unwrap().shape(*id).unwrap().is_connector()).unwrap()
    };
    assert!(near_pt(pin(&e, rect_of(&first, &e)), Point::new(25.0, 25.0)));
    let second = e.paste(clip.clone(), "sig", None);
    assert!(near_pt(pin(&e, rect_of(&second, &e)), Point::new(30.0, 30.0)));
    assert_eq!(e.selection(), second);
    // cut then paste: in place
    e.set_selection(&[a]);
    let cut = e.copy_selection(true, |_| "cut".into());
    assert!(e.page().unwrap().shape(a).is_none());
    let back = e.paste(cut, "cut", None);
    assert!(near_pt(pin(&e, back[0]), Point::new(20.0, 20.0)));
    // at a point: centred there
    let at = e.paste(clip, "sig", Some(Point::new(200.0, 100.0)));
    let bounds = diagcraft_model::group::shapes_bounds(e.page().unwrap(), &at).unwrap();
    assert!(near(bounds.center().x, 200.0) && near(bounds.center().y, 100.0));
}

#[test]
fn arrange_commands_are_single_steps() {
    let mut e = Editor::default();
    let (a, b, c) = e
        .edit_page("Add", |p| {
            (
                add_rect(p, (10.0, 10.0), (10.0, 10.0)),
                add_rect(p, (40.0, 30.0), (20.0, 10.0)),
                add_rect(p, (100.0, 60.0), (10.0, 30.0)),
            )
        })
        .unwrap();
    e.set_selection(&[a, b, c]);
    let steps = e.session.undo_count();
    let mut expect = steps;
    let mut step = |e: &mut Editor, what: &str| {
        expect += 1;
        assert_eq!(e.session.undo_count(), expect, "{what} records one step");
    };
    e.distribute_selection(Axis::Horizontal);
    step(&mut e, "distribute");
    e.align_selection(Align::Left, false);
    step(&mut e, "align");
    e.set_selection(&[c]);
    e.order_selection(ZOrder::SendToBack);
    step(&mut e, "order");
    e.set_selection(&[a, b, c]);
    e.rotate_selection(90.0);
    step(&mut e, "rotate");
    e.flip_selection(Axis::Horizontal);
    step(&mut e, "flip");
    e.set_cell("Line Weight", names::LINE_WEIGHT, Some(1.0.into()));
    step(&mut e, "cell");
    assert_eq!(e.session.undo_text(), Some("Line Weight"));
    let g = e.group_selection().unwrap();
    assert_eq!(e.selection(), vec![g]);
    let released = e.ungroup_selection();
    assert_eq!(released.len(), 3);
    let copies = e.duplicate_selection();
    assert_eq!(copies.len(), 3);
    assert_eq!(e.page().unwrap().shapes.len(), 6);
    // one shape: align does nothing and records nothing
    e.set_selection(&[a]);
    let n = e.session.undo_count();
    e.align_selection(Align::Top, false);
    assert_eq!(e.session.undo_count(), n);
}

#[test]
fn page_commands_follow_the_shown_page() {
    let mut e = Editor::default();
    e.edit_page("Add", |p| add_rect(p, (10.0, 10.0), (10.0, 10.0)));
    e.add_page();
    assert_eq!(e.page_index(), 1);
    assert_eq!(e.page().unwrap().name, "Page-2");
    e.set_page(0);
    e.duplicate_page();
    assert_eq!(e.page_index(), 1);
    assert_eq!(e.page().unwrap().name, "Page-1 (2)");
    assert_eq!(e.page().unwrap().shapes.len(), 1);
    e.rename_page(1, "  Copy ");
    assert_eq!(e.page().unwrap().name, "Copy");
    e.move_page(1, 2);
    assert_eq!(e.page_index(), 2);
    assert!(e.delete_page());
    assert_eq!(e.session.document().pages.len(), 2);
    assert_eq!(e.page_index(), 1);
    assert!(e.delete_page());
    assert!(!e.delete_page()); // the last page stays
}

#[test]
fn moving_another_page_keeps_the_shown_one() {
    let mut e = Editor::default();
    e.add_page();
    e.add_page();
    let names: Vec<String> = e.session.document().pages.iter().map(|p| p.name.clone()).collect();
    e.set_page(2);
    e.move_page(0, 2);
    assert_eq!(e.page().unwrap().name, names[2]);
    e.move_page(2, 0);
    assert_eq!(e.page().unwrap().name, names[2]);
}

#[test]
fn set_text_is_one_step_only_when_it_changes() {
    let mut e = Editor::default();
    let id = e.place_shape(ShapeKind::Rectangle, Point::new(10.0, 10.0)).unwrap();
    let steps = e.session.undo_count();
    assert!(!e.set_text(id, ""));
    assert!(e.set_text(id, "Hello\nworld"));
    assert_eq!(e.page().unwrap().shape(id).unwrap().text, "Hello\nworld");
    assert_eq!(e.session.undo_count(), steps + 1);
}

#[test]
fn char_style_bits_keep_the_others() {
    let mut e = Editor::default();
    let (a, b) = e
        .edit_page("Add", |p| (add_rect(p, (10.0, 10.0), (10.0, 10.0)), add_rect(p, (40.0, 30.0), (20.0, 10.0))))
        .unwrap();
    e.edit_page("Italic", |p| p.shape_mut(b).unwrap().set_value(names::CHAR_STYLE, 2.0));
    e.set_selection(&[a, b]);
    let steps = e.session.undo_count();
    e.set_char_style("Bold", 1, true);
    assert_eq!(e.session.undo_count(), steps + 1);
    let style = |e: &Editor, id| e.page().unwrap().shape(id).unwrap().number(names::CHAR_STYLE) as i64;
    assert_eq!((style(&e, a), style(&e, b)), (1, 3));
    e.set_char_style("Bold", 1, false);
    assert_eq!((style(&e, a), style(&e, b)), (0, 2));
}

#[test]
fn background_pages_are_drawn_behind_and_never_loop() {
    let mut e = Editor::default();
    e.add_page();
    e.edit_page("Add", |p| add_rect(p, (10.0, 10.0), (10.0, 10.0)));
    // page 2 becomes a background; page 1 uses it
    e.set_background_page(true);
    assert!(e.page().unwrap().background);
    e.set_page(0);
    e.set_back_page(Some(1));
    let doc = e.session.document();
    assert_eq!(doc.pages[0].back_page, Some(doc.pages[1].id));
    assert_eq!(doc.background_chain(0), vec![1]);
    assert_eq!(doc.foreground_pages(), vec![0]);
    // a foreground page cannot be a background, nor a page its own
    e.set_back_page(Some(0));
    assert_eq!(e.session.document().background_chain(0), vec![1]);
    // a new page after page 1 takes its background
    e.add_page();
    assert_eq!(e.session.document().background_chain(1), vec![2]);
    // the background behind the background cannot come back to it
    e.set_page(2);
    e.set_back_page(Some(2));
    assert_eq!(e.session.document().pages[2].back_page, None);
    // a background page that stops being one is dropped from the pages it was behind
    e.set_background_page(false);
    let doc = e.session.document();
    assert!(doc.pages.iter().all(|p| p.back_page.is_none()));
    // one undo step brings it back
    assert!(e.session.undo());
    assert_eq!(e.session.document().background_chain(0), vec![2]);
}

#[test]
fn text_from_other_apps_pastes_as_a_text_shape() {
    let mut e = Editor::default();
    assert!(e.paste_text(" \r\n\t", Point::new(50.0, 50.0)).is_none());
    let id = e.paste_text("First line\r\nA longer second line\r\n\r\n", Point::new(50.0, 50.0)).unwrap();
    let s = e.page().unwrap().shape(id).unwrap();
    assert_eq!(s.kind, ShapeKind::Text);
    assert_eq!(s.text, "First line\nA longer second line");
    assert_eq!(s.pin(), Point::new(50.0, 50.0));
    // wide enough for the longer line, two lines high
    let other = e.paste_text("A longer second line", Point::ZERO).unwrap();
    let one = e.page().unwrap().shape(other).unwrap().size();
    let two = e.page().unwrap().shape(id).unwrap().size();
    assert_eq!(one.width, two.width);
    assert!(two.height > one.height * 1.5);
    assert_eq!(e.selection().len(), 1);
    assert!(e.session.undo());
    assert_eq!(e.page().unwrap().shapes.len(), 1);
}
