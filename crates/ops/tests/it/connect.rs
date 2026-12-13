//! connector / endpoint_for (lDiagrams `connectPerimeterAndDynamic`, `placeConnectDescribe`,
//! `luaAdditions`) and traversal.

use crate::{near, place};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Document, GlueMode, Page, ShapeId, names, resolve_endpoint};
use diagcraft_ops::{
    ConnectOptions, EndSpec, PlaceOptions, ShapeEnd, ShapeOptions, ShapeProps, Traversal, connector, create_shape,
    endpoint_for, neighbours, traverse,
};

fn rect(page: &mut Page, x: f64, y: f64, text: &str) -> ShapeId {
    let o = ShapeOptions {
        at: Some(Point::new(x, y)),
        w: Some(40.0),
        h: Some(20.0),
        props: ShapeProps { text: Some(text.into()), ..ShapeProps::default() },
        ..ShapeOptions::default()
    };
    let s = create_shape(page, "rectangle", &o).unwrap();
    page.insert(s, None)
}

fn add(page: &mut Page, from: &EndSpec, to: &EndSpec, options: &ConnectOptions) -> ShapeId {
    let c = connector(page, from, to, options).unwrap();
    page.insert(c, None)
}

fn perimeter(id: ShapeId, t: Option<f64>) -> EndSpec {
    EndSpec::Shape(ShapeEnd { glue: Some(GlueMode::Perimeter), t, ..ShapeEnd::new(id) })
}

#[test]
fn perimeter_dynamic_and_free_ends() {
    let mut page = Page::new("P");
    let a = rect(&mut page, 40.0, 50.0, "A");
    let b = rect(&mut page, 140.0, 50.0, "B");
    let text = ShapeOptions::default().props;
    let o = ConnectOptions { props: ShapeProps { text: Some("rf".into()), ..text }, ..ConnectOptions::default() };
    let c1 = add(&mut page, &perimeter(a, Some(0.25)), &perimeter(b, Some(0.75)), &o);
    let c2 = add(
        &mut page,
        &EndSpec::Shape(ShapeEnd::new(a)),
        &EndSpec::Shape(ShapeEnd::new(b)),
        &ConnectOptions::default(),
    );
    let c3 = add(&mut page, &perimeter(a, None), &perimeter(b, None), &ConnectOptions::default());
    let c4 = add(
        &mut page,
        &EndSpec::Shape(ShapeEnd::new(a)),
        &EndSpec::Point(Point::new(40.0, 150.0)),
        &ConnectOptions::default(),
    );

    let c1s = page.shape(c1).unwrap();
    assert_eq!(c1s.text, "rf");
    assert_eq!(c1s.ends[0].mode, GlueMode::Perimeter);
    assert!(near(c1s.ends[0].t, 0.25) && near(c1s.ends[1].t, 0.75));
    let p = resolve_endpoint(&page, c1s, 0);
    assert!(near(p.x, 60.0) && near(p.y, 50.0), "right-middle of A: {p:?}");
    let c2s = page.shape(c2).unwrap();
    assert_eq!((c2s.ends[0].mode, c2s.ends[1].mode), (GlueMode::Dynamic, GlueMode::Dynamic));
    let c3s = page.shape(c3).unwrap();
    assert!((c3s.ends[0].t - 0.25).abs() < 1e-3, "facing B: {}", c3s.ends[0].t);
    assert!((c3s.ends[1].t - 0.75).abs() < 1e-3, "facing A: {}", c3s.ends[1].t);
    let c4s = page.shape(c4).unwrap();
    assert_eq!(c4s.ends[1].mode, GlueMode::Free);
    assert_eq!(c4s.ends[1].target, None);
    assert_eq!(page.connectors_glued_to(a).count(), 4);

    // t wraps; gluing to a connector is refused
    let e = endpoint_for(&page, &perimeter(b, Some(1.5)), Point::ZERO).unwrap();
    assert!(near(e.t, 0.5));
    let err = connector(
        &page,
        &EndSpec::Shape(ShapeEnd::new(a)),
        &EndSpec::Shape(ShapeEnd::new(c1)),
        &ConnectOptions::default(),
    )
    .unwrap_err();
    assert!(err.starts_with("to: cannot glue to a connector"), "{err}");
    let missing = EndSpec::Shape(ShapeEnd::new(ShapeId::new()));
    assert!(
        connector(&page, &missing, &EndSpec::Point(Point::ZERO), &ConnectOptions::default())
            .unwrap_err()
            .starts_with("from: ")
    );
}

#[test]
fn pins_explicit_and_nearest_free() {
    let mut doc = Document::default();
    let reg = place(&mut doc, "electronics:regulator", 60.0, 80.0, &PlaceOptions::default());
    let amp = place(&mut doc, "electronics:opamp", 100.0, 80.0, &PlaceOptions::default());
    let page = &mut doc.pages[0];
    let options = ConnectOptions { end_arrow: Some(0), route: Some("straight".into()), ..ConnectOptions::default() };
    let w = add(page, &EndSpec::Shape(ShapeEnd::pin(reg, "out")), &EndSpec::Shape(ShapeEnd::pin(amp, "3")), &options);
    let ws = page.shape(w).unwrap();
    assert_eq!(ws.ends[0].mode, GlueMode::Pinned);
    assert_eq!(ws.ends[0].pin, Some(2));
    assert_eq!(ws.ends[1].pin, Some(2), "number 3 is '+', the third pin");
    assert_eq!(ws.number(names::END_ARROW), 0.0);
    assert_eq!(ws.text_value(names::ROUTE_STYLE), "straight");

    // a pins-only symbol without a pin: the nearest free one
    let w2 = add(
        page,
        &EndSpec::Point(Point::new(20.0, 80.0)),
        &EndSpec::Shape(ShapeEnd::new(reg)),
        &ConnectOptions::default(),
    );
    assert_eq!(page.shape(w2).unwrap().ends[1].pin, Some(0), "IN, on the left");
    let w3 = add(
        page,
        &EndSpec::Point(Point::new(20.0, 80.0)),
        &EndSpec::Shape(ShapeEnd::new(reg)),
        &ConnectOptions::default(),
    );
    assert_eq!(page.shape(w3).unwrap().ends[1].pin, Some(1), "IN is taken: GND, the nearest free");

    let err = connector(
        page,
        &EndSpec::Shape(ShapeEnd::pin(reg, "VDD")),
        &EndSpec::Point(Point::ZERO),
        &ConnectOptions::default(),
    )
    .unwrap_err();
    assert!(err.starts_with("from: no pin 'VDD'"), "{err}");
    let err = connector(
        page,
        &EndSpec::Shape(ShapeEnd::pin(reg, "IN")),
        &EndSpec::Shape(ShapeEnd::pin(reg, "1")),
        &ConnectOptions::default(),
    )
    .unwrap_err();
    assert_eq!(err, "both ends are the same pin");
}

#[test]
fn traversal_follows_connector_directions() {
    let mut page = Page::new("P");
    let a = rect(&mut page, 20.0, 20.0, "A");
    let b = rect(&mut page, 80.0, 20.0, "B");
    let c = rect(&mut page, 140.0, 20.0, "C");
    let d = rect(&mut page, 80.0, 80.0, "D");
    let glue = |id| EndSpec::Shape(ShapeEnd::new(id));
    add(&mut page, &glue(a), &glue(b), &ConnectOptions::default());
    add(&mut page, &glue(b), &glue(c), &ConnectOptions::default());
    add(&mut page, &glue(d), &glue(b), &ConnectOptions::default());
    add(&mut page, &glue(c), &EndSpec::Point(Point::new(200.0, 20.0)), &ConnectOptions::default());
    assert_eq!(neighbours(&page, b, Traversal::Outgoing), [c]);
    assert_eq!(neighbours(&page, b, Traversal::Incoming), [a, d]);
    assert_eq!(neighbours(&page, b, Traversal::Both), [a, c, d]);
    assert_eq!(traverse(&page, a, true), [b, c]);
    assert_eq!(traverse(&page, c, false), [b, a, d]);
    assert!(traverse(&page, c, true).is_empty(), "free ends lead nowhere");
}
