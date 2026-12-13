//! diagcraft-scene integration tests.

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

use diagcraft_model::kurbo::{Point, Rect, Shape as _, Size};
use diagcraft_model::{Color, GlueMode, Page, Shape, ShapeId, ShapeKind, names};
use diagcraft_scene::{Options, Prim, build, hit_test, shapes_inside, straight_route, style};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3
}

fn rect(page: &mut Page, pin: (f64, f64), size: (f64, f64)) -> ShapeId {
    page.insert(Shape::create(ShapeKind::Rectangle, Point::new(pin.0, pin.1), Size::new(size.0, size.1)), None)
}

fn connector(page: &mut Page, a: ShapeId, b: ShapeId) -> ShapeId {
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    for (end, (target, t)) in c.ends.iter_mut().zip([(a, 0.25), (b, 0.75)]) {
        end.mode = GlueMode::Perimeter;
        end.target = Some(target);
        end.t = t;
    }
    page.insert(c, None)
}

#[test]
fn shapes_draw_fill_stroke_and_text_in_z_order() {
    let mut page = Page::default();
    let a = rect(&mut page, (50.0, 50.0), (40.0, 20.0));
    let b = rect(&mut page, (150.0, 50.0), (40.0, 20.0));
    page.shape_mut(a).unwrap().text = "A".into();
    page.shape_mut(b).unwrap().set_value(names::FILL_PATTERN, 0);
    page.shape_mut(b).unwrap().set_value(names::LINE_PATTERN, 2);
    let scene = build(&page, &Options::default());
    assert_eq!(scene.items.iter().map(|i| i.shape).collect::<Vec<_>>(), vec![a, b]);
    let ia = scene.item(a).unwrap();
    assert!(matches!(ia.prims[0], Prim::Fill { .. }));
    assert!(matches!(ia.prims[1], Prim::Stroke { .. }));
    let Prim::Text(t) = &ia.prims[2] else { panic!("text expected") };
    assert_eq!(t.text, "A");
    assert_eq!(t.center, Point::new(50.0, 50.0));
    // bounds include half the line width
    let w = page.shape(a).unwrap().line_weight();
    assert!(near(ia.bounds.x0, 30.0 - w / 2.0) && near(ia.bounds.y1, 60.0 + w / 2.0));
    // b: no fill, dashed line
    let ib = scene.item(b).unwrap();
    assert_eq!(ib.prims.len(), 1);
    let Prim::Stroke { stroke, .. } = &ib.prims[0] else { panic!("stroke expected") };
    assert_eq!(stroke.dash, style::dash_pattern(2));
    // hidden text
    let scene = build(&page, &Options { hide_text_of: Some(a), ..Options::default() });
    assert_eq!(scene.item(a).unwrap().prims.len(), 2);
}

#[test]
fn connectors_route_arrows_and_label() {
    let mut page = Page::default();
    let a = rect(&mut page, (50.0, 50.0), (40.0, 20.0));
    let b = rect(&mut page, (150.0, 50.0), (40.0, 20.0));
    let c = connector(&mut page, a, b);
    page.shape_mut(c).unwrap().set_value(names::END_ARROW, 1);
    page.shape_mut(c).unwrap().set_value(names::BEGIN_ARROW, 10);
    page.shape_mut(c).unwrap().text = "net".into();
    let route = straight_route(&page, page.shape(c).unwrap());
    assert_eq!(route, vec![Point::new(70.0, 50.0), Point::new(130.0, 50.0)]);
    let scene = build(&page, &Options { background: Color::rgb(1, 2, 3), ..Options::default() });
    let item = scene.item(c).unwrap();
    // line, filled end triangle, open begin circle (fill + outline), label
    assert_eq!(item.prims.len(), 5);
    let Prim::Fill { path, .. } = &item.prims[1] else { panic!("end arrow fill expected") };
    assert!(near(path.bounding_box().x1, 130.0));
    let Prim::Fill { color, .. } = &item.prims[2] else { panic!("open circle fill expected") };
    assert_eq!(*color, Color::rgb(1, 2, 3));
    let Prim::Text(label) = &item.prims[4] else { panic!("label expected") };
    assert_eq!(label.center, Point::new(100.0, 50.0));
    assert_eq!(label.knockout, Some(Color::rgb(1, 2, 3)));
}

#[test]
fn hit_testing_and_marquee() {
    let mut page = Page::default();
    let a = rect(&mut page, (50.0, 50.0), (40.0, 20.0));
    let b = rect(&mut page, (60.0, 50.0), (40.0, 20.0)); // overlaps a, on top
    let far = rect(&mut page, (150.0, 150.0), (20.0, 20.0));
    let c = connector(&mut page, b, far);
    let routes = &straight_route;
    assert_eq!(hit_test(&page, Point::new(35.0, 50.0), 0.5, routes), Some(a));
    assert_eq!(hit_test(&page, Point::new(55.0, 50.0), 0.5, routes), Some(b)); // topmost wins
    assert_eq!(hit_test(&page, Point::new(29.8, 50.0), 0.5, routes), Some(a)); // near the edge
    assert_eq!(hit_test(&page, Point::new(20.0, 50.0), 0.5, routes), None);
    let route = straight_route(&page, page.shape(c).unwrap());
    let mid = route[0].midpoint(route[1]);
    assert_eq!(hit_test(&page, mid, 0.5, routes), Some(c));
    // an unfilled shape is still hit inside (outline area), as before
    let inside = shapes_inside(&page, Rect::new(25.0, 35.0, 85.0, 65.0), routes);
    assert_eq!(inside, vec![a, b]);
}

#[test]
fn arrow_styles_shapes() {
    let from = Point::new(0.0, 0.0);
    let to = Point::new(10.0, 0.0);
    assert!(style::arrow_head(0, from, to, Color::BLACK, 0.35, Color::WHITE).is_empty());
    assert!(style::arrow_head(1, to, to, Color::BLACK, 0.35, Color::WHITE).is_empty());
    for s in style::ARROW_STYLES.iter().filter(|s| s.index != 0) {
        let prims = style::arrow_head(s.index, from, to, Color::BLACK, 0.35, Color::WHITE);
        assert!(!prims.is_empty(), "{}", s.name);
    }
    assert!(near(style::arrow_size(0.1), 2.5) && near(style::arrow_size(1.0), 8.0));
}
