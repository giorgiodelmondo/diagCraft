use crate::{add_connector, add_rect, near, near_pt};
use diagcraft_engine::Session;
use diagcraft_engine::edit::{self, Align, Axis, ZOrder};
use diagcraft_model::group::{
    fit_group_to_members, members, selectable_ancestor, set_group_box, shape_bounds, with_descendants,
};
use diagcraft_model::kurbo::{Point, Rect, Size, Vec2};
use diagcraft_model::{
    ConnectionPoint, GeomRowType, GeometryRow, GeometrySection, GlueMode, Page, Shape, ShapeId, ShapeKind,
    connection_point_attachment, names, resolve_endpoint,
};
use std::collections::HashSet;

fn bounds(page: &Page, id: ShapeId) -> Rect {
    page.shape(id).map_or(Rect::ZERO, |s| shape_bounds(page, s))
}

#[test]
fn copy_remaps_glue() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (20.0, 20.0), (20.0, 10.0));
    let b = add_rect(&mut pg, (80.0, 20.0), (20.0, 10.0));
    let c = add_rect(&mut pg, (80.0, 80.0), (20.0, 10.0));
    add_connector(&mut pg, a, b);
    let bc = add_connector(&mut pg, b, c);
    // A, B and B->C: A->B comes along (both ends inside), B->C gets a free end at C
    let copies = edit::copy_shapes(&pg, &[a, b, bc]);
    assert_eq!(copies.len(), 4);
    let bc_copy = copies.iter().find(|s| s.id == bc).unwrap();
    assert_eq!(bc_copy.ends[0].mode, GlueMode::Dynamic);
    assert_eq!(bc_copy.ends[1].mode, GlueMode::Free);
    assert!(near_pt(bc_copy.ends[1].point, resolve_endpoint(&pg, pg.shape(bc).unwrap(), 1)));

    let fresh = edit::with_new_ids(copies, None);
    let ids: HashSet<ShapeId> = fresh.iter().map(|s| s.id).collect();
    assert!(fresh.iter().all(|s| pg.shape(s.id).is_none()));
    for s in fresh.iter().filter(|s| s.is_connector()) {
        for e in s.ends.iter().filter(|e| e.mode != GlueMode::Free) {
            assert!(e.target.is_some_and(|t| ids.contains(&t)));
        }
    }
}

#[test]
fn paste_undo_redo() {
    let mut s = Session::default();
    let ids = s
        .edit_page("Paste", 0, |pg| {
            let a = add_rect(pg, (20.0, 20.0), (20.0, 10.0));
            let b = add_rect(pg, (80.0, 20.0), (20.0, 10.0));
            add_connector(pg, a, b);
            let mut shapes = edit::with_new_ids(edit::copy_shapes(pg, &[a, b]), None);
            edit::offset_shapes(&mut shapes, Vec2::new(5.0, 5.0));
            edit::insert_shapes(pg, shapes)
        })
        .unwrap();
    assert_eq!(ids.len(), 3);
    let pg = &s.document().pages[0];
    assert_eq!(pg.shapes.len(), 6);
    assert!(near_pt(pg.shape(ids[0]).unwrap().pin(), Point::new(25.0, 25.0)));
    for id in &ids {
        let sh = pg.shape(*id).unwrap();
        if sh.is_connector() {
            assert!(sh.ends[0].target.is_some_and(|t| ids.contains(&t)));
        }
    }
    s.undo();
    assert!(s.document().pages[0].shapes.is_empty());
    s.redo();
    assert_eq!(s.document().pages[0].shapes.len(), 6);
}

#[test]
fn group_move_resize_rotate() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (10.0, 10.0), (20.0, 10.0));
    let b = add_rect(&mut pg, (50.0, 30.0), (20.0, 10.0));
    let g = edit::group(&mut pg, &[a, b]).unwrap();
    let gs = pg.shape(g).unwrap();
    assert!(gs.is_group());
    assert!(near_pt(gs.pin(), Point::new(30.0, 20.0)));
    assert!(near(gs.size().width, 60.0) && near(gs.size().height, 30.0));
    assert_eq!(pg.shape(a).unwrap().parent_group_id(), Some(g));
    assert_eq!(pg.index_of(g).map(|i| i + 1), pg.index_of(a)); // group directly below its members

    edit::move_shapes(&mut pg, &[g], Vec2::new(10.0, 5.0));
    assert!(near_pt(pg.shape(a).unwrap().pin(), Point::new(20.0, 15.0)));
    assert!(near_pt(pg.shape(b).unwrap().pin(), Point::new(60.0, 35.0)));

    let pin = pg.shape(g).unwrap().pin();
    set_group_box(&mut pg, g, pin, Size::new(120.0, 60.0)); // x2 about (40, 25)
    assert!(near_pt(pg.shape(a).unwrap().pin(), Point::new(0.0, 5.0)));
    assert!(near(pg.shape(a).unwrap().size().width, 40.0) && near(pg.shape(a).unwrap().size().height, 20.0));

    edit::rotate(&mut pg, &[g], 90.0, None);
    assert!(near(pg.shape(g).unwrap().angle(), 90.0));
    assert!(near(pg.shape(a).unwrap().angle(), 90.0));
    assert!(near_pt(pg.shape(a).unwrap().pin(), Point::new(60.0, -15.0)));
    assert!(!fit_group_to_members(&mut pg, g) || near(pg.shape(g).unwrap().angle(), 90.0));
}

#[test]
fn group_ungroup_undo() {
    let mut s = Session::default();
    let (a, b, c) = s
        .edit_page("Add", 0, |pg| {
            (
                add_rect(pg, (10.0, 10.0), (20.0, 10.0)),
                add_rect(pg, (50.0, 30.0), (20.0, 10.0)),
                add_rect(pg, (90.0, 30.0), (20.0, 10.0)),
            )
        })
        .unwrap();
    let g = s.edit_page("Group", 0, |pg| edit::group(pg, &[a, c])).flatten().unwrap();
    // members contiguous above the group, at the frontmost member's position
    assert_eq!(s.document().pages[0].order(), vec![b, g, a, c]);
    let outer = s.edit_page("Group", 0, |pg| edit::group(pg, &[g, b])).flatten().unwrap();
    {
        let pg = &s.document().pages[0];
        assert_eq!(pg.shape(g).unwrap().parent_group_id(), Some(outer));
        assert_eq!(with_descendants(pg, &[outer]).len(), 5);
        assert_eq!(selectable_ancestor(pg, a, None), outer);
        assert_eq!(selectable_ancestor(pg, a, Some(outer)), g);
        assert_eq!(selectable_ancestor(pg, a, Some(g)), a);
    }
    let released = s.edit_page("Ungroup", 0, |pg| edit::ungroup(pg, &[outer])).unwrap();
    assert_eq!(released.len(), 2);
    {
        let pg = &s.document().pages[0];
        assert!(pg.shape(outer).is_none());
        assert_eq!(pg.shape(g).unwrap().parent_group_id(), None);
        assert_eq!(pg.shape(a).unwrap().parent_group_id(), Some(g));
    }
    s.undo();
    assert_eq!(s.document().pages[0].shape(b).unwrap().parent_group_id(), Some(outer));
    s.undo();
    s.undo();
    let pg = &s.document().pages[0];
    assert!(pg.shape(g).is_none());
    assert_eq!(pg.shape(a).unwrap().parent_group_id(), None);
    assert_eq!(pg.order(), vec![a, b, c]);
    s.redo();
    // deleting a group deletes its members (one undo step)
    s.edit_page("Delete", 0, |pg| {
        let all = with_descendants(pg, &[g]);
        edit::remove_shapes(pg, &all);
    });
    assert_eq!(s.document().pages[0].shapes.len(), 1);
    s.undo();
    assert_eq!(s.document().pages[0].shapes.len(), 4);
}

#[test]
fn align_distribute() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (10.0, 10.0), (10.0, 10.0));
    let b = add_rect(&mut pg, (40.0, 30.0), (20.0, 10.0));
    let c = add_rect(&mut pg, (100.0, 60.0), (10.0, 30.0));
    edit::align(&mut pg, &[a, b, c], Align::Left, None);
    for id in [a, b, c] {
        assert!(near(bounds(&pg, id).x0, 5.0));
    }
    edit::align(&mut pg, &[a, b, c], Align::Bottom, None);
    assert!(near(bounds(&pg, a).y1, 75.0) && near(bounds(&pg, c).y1, 75.0));
    for (id, x) in [(a, 0.0), (b, 30.0), (c, 90.0)] {
        let dx = x - bounds(&pg, id).x0;
        edit::move_shapes(&mut pg, &[id], Vec2::new(dx, 0.0));
    }
    edit::distribute(&mut pg, &[a, b, c], Axis::Horizontal);
    let (ra, rb, rc) = (bounds(&pg, a), bounds(&pg, b), bounds(&pg, c));
    assert!(near(rb.x0 - ra.x1, rc.x0 - rb.x1));
    assert!(near(ra.x0, 0.0) && near(rc.x1, 100.0));
    // align to an anchor
    edit::align(&mut pg, &[a, b, c], Align::Top, Some(b));
    assert!(near(bounds(&pg, a).y0, rb.y0) && near(bounds(&pg, c).y0, rb.y0));
}

#[test]
fn zorder_siblings() {
    let mut pg = Page::default();
    let [a, b, c, d] = [10.0, 20.0, 30.0, 40.0].map(|x| add_rect(&mut pg, (x, 10.0), (20.0, 10.0)));
    edit::zorder(&mut pg, &[a], ZOrder::BringToFront);
    assert_eq!(pg.order(), vec![b, c, d, a]);
    edit::zorder(&mut pg, &[a], ZOrder::SendBackward);
    assert_eq!(pg.order(), vec![b, c, a, d]);
    edit::zorder(&mut pg, &[b], ZOrder::BringForward);
    assert_eq!(pg.order(), vec![c, b, a, d]);
    edit::zorder(&mut pg, &[d], ZOrder::SendToBack);
    assert_eq!(pg.order(), vec![d, c, b, a]);
    // a group moves as a block; inside the group only its members are reordered
    let g = edit::group(&mut pg, &[c, a]).unwrap();
    edit::zorder(&mut pg, &[g], ZOrder::SendToBack);
    let o = pg.order();
    assert_eq!(o[0], g);
    let pos = |id: ShapeId, o: &[ShapeId]| o.iter().position(|x| *x == id).unwrap();
    assert_eq!(pos(g, &o) + 1, pos(c, &o));
    edit::zorder(&mut pg, &[c], ZOrder::BringToFront);
    let o = pg.order();
    assert_eq!(pos(c, &o), pos(a, &o) + 1);
    assert!(pos(c, &o) < pos(d, &o));
}

#[test]
fn flip_mirrors_pins() {
    let mut pg = Page::default();
    let mut s = Shape::create(ShapeKind::Path, Point::new(50.0, 50.0), Size::new(20.0, 10.0));
    let sec = GeometrySection {
        rows: vec![
            GeometryRow::new(GeomRowType::MoveTo, 0.0, 0.0),
            GeometryRow::new(GeomRowType::LineTo, 20.0, 5.0),
            GeometryRow::new(GeomRowType::LineTo, 0.0, 10.0),
            GeometryRow::new(GeomRowType::LineTo, 0.0, 0.0),
        ],
        ..Default::default()
    };
    s.geometry = vec![sec];
    s.ref_size = Size::new(20.0, 10.0);
    s.connections =
        vec![ConnectionPoint { pos: Point::new(0.0, 5.0), dir: Vec2::new(-1.0, 0.0), ..Default::default() }];
    s.text = "U1".into();
    let id = pg.insert(s, None);
    let sh = |pg: &Page| pg.shape(id).unwrap().clone();
    assert!(near_pt(sh(&pg).connection_point_on_page(0), Point::new(40.0, 50.0)));
    edit::flip(&mut pg, &[id], Axis::Horizontal);
    assert!(sh(&pg).flip_x());
    assert!(near(sh(&pg).angle(), 0.0)); // text stays upright
    assert!(near_pt(sh(&pg).connection_point_on_page(0), Point::new(60.0, 50.0)));
    let (_, dir, _) = connection_point_attachment(&sh(&pg), 0);
    assert!(dir.x > 0.5); // the pin leaves to the right
    edit::flip(&mut pg, &[id], Axis::Vertical);
    assert!(sh(&pg).flip_y());
    assert!(near(sh(&pg).angle(), 0.0));
    // a pinned connector follows the mirrored pin
    let other = add_rect(&mut pg, (120.0, 50.0), (20.0, 10.0));
    let cid = add_connector(&mut pg, id, other);
    {
        let c = pg.shape_mut(cid).unwrap();
        c.ends[0].mode = GlueMode::Pinned;
        c.ends[0].pin = Some(0);
    }
    assert!(near_pt(resolve_endpoint(&pg, pg.shape(cid).unwrap(), 0), Point::new(60.0, 50.0)));
    edit::flip(&mut pg, &[id], Axis::Horizontal);
    edit::flip(&mut pg, &[id], Axis::Vertical);
    assert!(!sh(&pg).flip_x() && !sh(&pg).flip_y());
    assert!(near_pt(sh(&pg).connection_point_on_page(0), Point::new(40.0, 50.0)));
}

#[test]
fn rotate_keeps_readable_angles() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (50.0, 50.0), (20.0, 10.0));
    let angle = |pg: &Page| pg.shape(a).unwrap().angle();
    edit::rotate(&mut pg, &[a], 90.0, None);
    assert!(near(angle(&pg), 90.0));
    assert!(near_pt(pg.shape(a).unwrap().pin(), Point::new(50.0, 50.0)));
    edit::rotate(&mut pg, &[a], 90.0, None);
    edit::rotate(&mut pg, &[a], 90.0, None);
    assert!(near(angle(&pg), -90.0));
    edit::rotate(&mut pg, &[a], 90.0, None);
    assert!(near(angle(&pg), 0.0));
    pg.shape_mut(a).unwrap().set_value(names::ANGLE, 30.0);
    edit::flip(&mut pg, &[a], Axis::Horizontal);
    assert!(near(angle(&pg), -30.0));
    assert!(pg.shape(a).unwrap().flip_x());
    // selection rotation about the common centre
    let b = add_rect(&mut pg, (100.0, 50.0), (10.0, 10.0));
    pg.shape_mut(a).unwrap().set_value(names::ANGLE, 0.0);
    pg.shape_mut(a).unwrap().remove_cell(names::FLIP_X);
    edit::rotate(&mut pg, &[a, b], 90.0, None); // centre of (40..105, 45..55): (72.5, 50)
    assert!(near_pt(pg.shape(b).unwrap().pin(), Point::new(72.5, 77.5)));
}

#[test]
fn format_painter() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (10.0, 10.0), (20.0, 10.0));
    let b = add_rect(&mut pg, (60.0, 10.0), (20.0, 10.0));
    edit::set_cell(&mut pg, &[a], names::FILL_FOREGND, Some("#ff0000".into()));
    edit::set_cell(&mut pg, &[a], names::LINE_PATTERN, Some(2.into()));
    edit::set_cell(&mut pg, &[a], names::CHAR_STYLE, Some(3.into()));
    let src = pg.shape(a).unwrap().clone();
    edit::apply_format(&mut pg, &src, &[b]);
    let sb = pg.shape(b).unwrap();
    assert_eq!(sb.text_value(names::FILL_FOREGND), "#ff0000");
    assert!(near(sb.number(names::LINE_PATTERN), 2.0));
    assert!(near(sb.number(names::CHAR_STYLE), 3.0));
    assert!(!sb.has_cell(names::BEGIN_ARROW)); // arrows only between connectors
}

#[test]
fn colour_makes_hidden_fill_visible() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (10.0, 10.0), (20.0, 10.0));
    edit::set_cell(&mut pg, &[a], names::FILL_PATTERN, Some(0.into()));
    edit::set_cell(&mut pg, &[a], names::FILL_FOREGND, Some("#00ff00".into()));
    assert!(near(pg.shape(a).unwrap().number(names::FILL_PATTERN), 1.0));
    edit::set_cell(&mut pg, &[a], names::FILL_FOREGND, None);
    assert!(!pg.shape(a).unwrap().has_cell(names::FILL_FOREGND));
}

#[test]
fn duplicate_at_offset() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (20.0, 20.0), (20.0, 10.0));
    let b = add_rect(&mut pg, (80.0, 20.0), (20.0, 10.0));
    let c = add_rect(&mut pg, (80.0, 80.0), (20.0, 10.0));
    let ab = add_connector(&mut pg, a, b);
    let bc = add_connector(&mut pg, b, c); // glued from outside the copied set: stays on the originals
    let g = edit::group(&mut pg, &[a, b]).unwrap();
    let before = pg.shapes.clone();
    let delta = Vec2::new(30.0, 40.0);
    let top = edit::duplicate_shapes(&mut pg, &[g], delta, None);
    assert_eq!(top.len(), 2); // the group and the connector A->B (not a group member)
    let gc = top.iter().filter_map(|id| pg.shape(*id)).find(|s| s.is_group()).unwrap().clone();
    assert_ne!(gc.id, g);
    assert!(near_pt(gc.pin(), pg.shape(g).unwrap().pin() + delta));
    assert_eq!(pg.shapes.len(), before.len() + 4);
    for s in &before {
        assert_eq!(pg.shape(s.id), Some(s));
    }
    assert_eq!(pg.shape(bc).unwrap().ends[0].target, Some(b));
    let member_ids: HashSet<ShapeId> = members(&pg, gc.id, false).into_iter().collect();
    assert_eq!(member_ids.len(), 2);
    assert!(!member_ids.contains(&a) && !member_ids.contains(&b));
    let copied: Vec<&Shape> = pg.shapes.iter().filter(|s| s.is_connector() && s.id != ab && s.id != bc).collect();
    assert_eq!(copied.len(), 1);
    for e in &copied[0].ends {
        assert_ne!(e.mode, GlueMode::Free);
        assert!(e.target.is_some_and(|t| member_ids.contains(&t)));
    }
    for m in &member_ids {
        assert_eq!(pg.connectors_glued_to(*m).count(), 1);
    }
}

#[test]
fn move_rubber_bands_waypoints() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (20.0, 20.0), (20.0, 10.0));
    let b = add_rect(&mut pg, (100.0, 60.0), (20.0, 10.0));
    let c = add_connector(&mut pg, a, b);
    {
        let conn = pg.shape_mut(c).unwrap();
        conn.ends[0].mode = GlueMode::Perimeter;
        conn.ends[0].t = 0.25; // right middle of a: (30, 20)
        conn.ends[1].mode = GlueMode::Perimeter;
        conn.ends[1].t = 0.0; // top middle of b: (100, 55)
    }
    let wps = "100,20";
    pg.shape_mut(c).unwrap().set_value(names::WAYPOINTS, wps);
    // a moves down: the first leg was horizontal, so the waypoint follows in y
    edit::move_shapes(&mut pg, &[a], Vec2::new(0.0, 5.0));
    let now = diagcraft_model::connector_waypoints(pg.shape(c).unwrap());
    assert!(near_pt(now[0], Point::new(100.0, 25.0)));
    // moving back restores it
    edit::move_shapes(&mut pg, &[a], Vec2::new(0.0, -5.0));
    assert_eq!(pg.shape(c).unwrap().text_value(names::WAYPOINTS), wps);
    // moving both ends moves the whole route
    edit::move_shapes(&mut pg, &[a, b], Vec2::new(10.0, 10.0));
    let now = diagcraft_model::connector_waypoints(pg.shape(c).unwrap());
    assert!(near_pt(now[0], Point::new(110.0, 30.0)));
}

#[test]
fn arrows_go_on_drawn_lines_but_not_boxes() {
    let mut pg = Page::default();
    let a = add_rect(&mut pg, (10.0, 10.0), (20.0, 10.0));
    let line = pg.insert(diagcraft_model::drawing::make_line(Point::new(0.0, 40.0), Point::new(40.0, 40.0)), None);
    edit::set_cell(&mut pg, &[a, line], names::END_ARROW, Some(1.into()));
    assert!(near(pg.shape(line).unwrap().number(names::END_ARROW), 1.0));
    assert!(!pg.shape(a).unwrap().has_cell(names::END_ARROW));
}
