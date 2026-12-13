//! pins / resolve_pin / pinned_endpoint.

use crate::{near, place};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{ConnectionPoint, Document, GlueMode, Shape, ShapeKind};
use diagcraft_ops::{PinInfo, PlaceOptions, pinned_endpoint, pins, resolve_pin};

#[test]
fn symbol_pins_come_from_the_library() {
    let mut doc = Document::default();
    let id = place(&mut doc, "electronics:regulator", 60.0, 80.0, &PlaceOptions::default());
    let s = doc.pages[0].shape(id).unwrap();
    let list = pins(s);
    assert_eq!(list.len(), 3);
    assert_eq!(list[0], PinInfo { index: 0, number: "1".into(), name: "IN".into(), kind: list[0].kind.clone() });
    assert_eq!(list[2].name, "OUT");
    assert!(!list[0].kind.is_empty());

    // name (any case), number, 1-based index
    assert_eq!(resolve_pin(s, "in"), Ok(0));
    assert_eq!(resolve_pin(s, " OUT "), Ok(2));
    assert_eq!(resolve_pin(s, "Gnd"), Ok(1));
    assert_eq!(resolve_pin(s, "3"), Ok(2));
    let err = resolve_pin(s, "VDD").unwrap_err();
    assert!(err.contains("no pin 'VDD'"), "{err}");
    assert!(err.contains("IN (1)") && err.contains("OUT (3)"), "{err}");
}

#[test]
fn pin_numbers_win_over_indices() {
    let mut doc = Document::default();
    let id = place(&mut doc, "electronics:timer_555", 60.0, 80.0, &PlaceOptions::default());
    let s = doc.pages[0].shape(id).unwrap();
    // pin number 2 is the first connection point (TRIG), number 1 (GND) the eighth
    assert_eq!(resolve_pin(s, "2"), Ok(0));
    assert_eq!(resolve_pin(s, "1"), Ok(7));
    assert_eq!(resolve_pin(s, "trig"), Ok(0));
}

#[test]
fn plain_shapes_list_their_connection_points() {
    let mut s = Shape::create(ShapeKind::Rectangle, Point::new(50.0, 50.0), Size::new(20.0, 10.0));
    assert_eq!(resolve_pin(&s, "1").unwrap_err(), "shape has no pins (connection points)");
    s.connections = vec![
        ConnectionPoint { pos: Point::new(0.0, 5.0), ..ConnectionPoint::default() },
        ConnectionPoint { pos: Point::new(20.0, 5.0), name: "Right".into(), ..ConnectionPoint::default() },
    ];
    let list = pins(&s);
    assert_eq!(list[0].number, "1");
    assert_eq!(list[0].name, "");
    assert_eq!(list[1].name, "Right");
    assert_eq!(resolve_pin(&s, "right"), Ok(1));
    assert_eq!(resolve_pin(&s, "1"), Ok(0));
    assert!(resolve_pin(&s, "3").is_err());
    assert!(resolve_pin(&s, "0").is_err());

    let ep = pinned_endpoint(&s, 1);
    assert_eq!(ep.mode, GlueMode::Pinned);
    assert_eq!(ep.target, Some(s.id));
    assert_eq!(ep.pin, Some(1));
    assert!(near(ep.point.x, 60.0) && near(ep.point.y, 50.0), "{:?}", ep.point);
}
