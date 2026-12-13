//! Model cases of lDiagrams tests/test_autoconnect.cpp (the canvas cases are in `editor`-level tests
//! once the gestures exist; the autosave cases belong to the app).

use crate::{add_connector, add_rect, near};
use diagcraft_engine::autoconnect::{
    DEFAULT_SPACING, Direction, connector_at, find_neighbor, is_auto_connectable, make_connector, placement_center,
    split_connector,
};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Endpoint, GlueMode, Page, Shape, ShapeId, ShapeKind, names};
use std::collections::HashMap;

fn rect(pg: &mut Page, x: f64, y: f64) -> ShapeId {
    add_rect(pg, (x, y), (20.0, 10.0))
}

fn connectors(pg: &Page) -> Vec<&Shape> {
    pg.shapes.iter().filter(|s| s.is_connector()).collect()
}

#[test]
fn neighbor_search() {
    let mut pg = Page::default();
    let a = rect(&mut pg, 50.0, 50.0);
    let right = rect(&mut pg, 120.0, 54.0); // aligned (overlaps a's centre line)
    let far_right = rect(&mut pg, 100.0, 50.0); // nearer but...
    pg.take(far_right); // ... removed again: only `right` remains
    let _below = rect(&mut pg, 80.0, 100.0); // not aligned with a vertically
    let too_far = rect(&mut pg, -200.0, 50.0);
    assert_eq!(find_neighbor(&pg, a, Direction::Right, 80.0), Some(right));
    assert_eq!(find_neighbor(&pg, a, Direction::Up, 80.0), None);
    assert_eq!(find_neighbor(&pg, a, Direction::Down, 80.0), None); // off a's vertical centre line
    assert_eq!(find_neighbor(&pg, a, Direction::Left, 80.0), None); // beyond the range
    assert_eq!(find_neighbor(&pg, a, Direction::Left, 500.0), Some(too_far));
    // the nearest one wins
    let nearer = rect(&mut pg, 85.0, 48.0);
    assert_eq!(find_neighbor(&pg, a, Direction::Right, 80.0), Some(nearer));
    // connectors and text shapes are no targets
    assert!(is_auto_connectable(pg.shape(a).unwrap()));
    let text = Shape::create(ShapeKind::Text, Point::new(60.0, 50.0), Size::new(10.0, 5.0));
    assert!(!is_auto_connectable(&text));
    let conn = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    assert!(!is_auto_connectable(&conn));
}

#[test]
fn placement() {
    let mut pg = Page::default();
    let a = rect(&mut pg, 50.0, 50.0);
    let size = Size::new(30.0, 20.0);
    let at = |pg: &Page, d| placement_center(pg, a, size, d, 20.0).unwrap();
    let c = at(&pg, Direction::Right);
    assert!(near(c.x, 50.0 + 10.0 + 20.0 + 15.0) && near(c.y, 50.0));
    let c = at(&pg, Direction::Left);
    assert!(near(c.x, 50.0 - 10.0 - 20.0 - 15.0) && near(c.y, 50.0));
    let c = at(&pg, Direction::Down);
    assert!(near(c.x, 50.0) && near(c.y, 50.0 + 5.0 + 20.0 + 10.0));
    let c = at(&pg, Direction::Up);
    assert!(near(c.x, 50.0) && near(c.y, 50.0 - 5.0 - 20.0 - 10.0));
    // occupied spot: one step (size + spacing) further out
    add_rect(&mut pg, (95.0, 50.0), (30.0, 20.0));
    let c = at(&pg, Direction::Right);
    assert!(near(c.x, 95.0 + 50.0) && near(c.y, 50.0), "{}", c.x);
    assert!(near(DEFAULT_SPACING, 20.0));
}

#[test]
fn make_connector_is_dynamic() {
    let mut pg = Page::default();
    let a = rect(&mut pg, 50.0, 50.0);
    let b = rect(&mut pg, 100.0, 50.0);
    let c = make_connector(pg.shape(a).unwrap(), pg.shape(b).unwrap());
    assert!(c.is_connector());
    assert_eq!((c.ends[0].mode, c.ends[0].target), (GlueMode::Dynamic, Some(a)));
    assert_eq!((c.ends[1].mode, c.ends[1].target), (GlueMode::Dynamic, Some(b)));
}

#[test]
fn split_model() {
    let mut pg = Page::default();
    let a = rect(&mut pg, 20.0, 50.0);
    let b = rect(&mut pg, 180.0, 50.0);
    let conn = add_connector(&mut pg, a, b);
    {
        let c = pg.shape_mut(conn).unwrap();
        c.set_value(names::LINE_COLOR, "#ff0000");
        c.set_value(names::BEGIN_ARROW, 2);
        c.set_value(names::END_ARROW, 4);
        c.set_value(names::LINE_WEIGHT, 0.7);
        c.set_value(names::WAYPOINTS, "100,80");
        c.set_value("User.ldTxtDX", 3.0);
        c.text = "signal".into();
        // a pinned end on B stays pinned on the second half
        c.ends[1] = Endpoint { mode: GlueMode::Pinned, target: Some(b), t: 0.0, point: Point::ZERO, pin: Some(0) };
    }
    let mid = rect(&mut pg, 100.0, 50.0);
    let second = split_connector(&mut pg, conn, mid).unwrap();
    assert_eq!(connectors(&pg).len(), 2);
    let first = pg.shape(conn).unwrap();
    let sec = pg.shape(second).unwrap();
    assert_eq!(first.ends[0].target, Some(a));
    assert_eq!((first.ends[1].target, first.ends[1].mode), (Some(mid), GlueMode::Dynamic));
    assert_eq!((sec.ends[0].target, sec.ends[0].mode), (Some(mid), GlueMode::Dynamic));
    assert_eq!((sec.ends[1].target, sec.ends[1].mode, sec.ends[1].pin), (Some(b), GlueMode::Pinned, Some(0)));
    // style and arrows on both halves, text on the first only, manual route dropped
    for s in [first, sec] {
        assert_eq!(s.text_value(names::LINE_COLOR), "#ff0000");
        assert!(near(s.number(names::BEGIN_ARROW), 2.0));
        assert!(near(s.number(names::END_ARROW), 4.0));
        assert!(near(s.number(names::LINE_WEIGHT), 0.7));
        assert!(!s.has_cell(names::WAYPOINTS));
    }
    assert_eq!(first.text, "signal");
    assert!(first.has_cell("User.ldTxtDX"));
    assert!(sec.text.is_empty());
    assert!(!sec.has_cell("User.ldTxtDX"));
    // the second half sits right above the first in Z-order
    assert_eq!(pg.index_of(second), pg.index_of(conn).map(|i| i + 1));
}

#[test]
fn split_refuses_glued_shape() {
    let mut pg = Page::default();
    let a = rect(&mut pg, 20.0, 50.0);
    let b = rect(&mut pg, 180.0, 50.0);
    let conn = add_connector(&mut pg, a, b);
    assert_eq!(split_connector(&mut pg, conn, a), None); // already glued to it
    assert_eq!(split_connector(&mut pg, a, b), None); // not a connector
    assert_eq!(split_connector(&mut pg, conn, conn), None);
    assert_eq!(connectors(&pg).len(), 1);
}

#[test]
fn connector_at_point() {
    let mut pg = Page::default();
    let a = rect(&mut pg, 20.0, 50.0);
    let b = rect(&mut pg, 180.0, 50.0);
    let conn = add_connector(&mut pg, a, b);
    let routes = HashMap::from([(conn, vec![Point::new(30.0, 50.0), Point::new(170.0, 50.0)])]);
    assert_eq!(connector_at(&pg, &routes, Point::new(100.0, 52.0), 3.0, None), Some(conn));
    assert_eq!(connector_at(&pg, &routes, Point::new(100.0, 60.0), 3.0, None), None);
    assert_eq!(connector_at(&pg, &routes, Point::new(100.0, 50.0), 3.0, Some(a)), None); // glued to it
}
