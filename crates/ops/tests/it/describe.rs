//! describe_page / describe_shape / list_pages (keys as lDiagrams' Operations writes them).

use crate::place;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Cell, ConnectionPoint, Document, Page, Shape, ShapeId, ShapeKind};
use diagcraft_ops::{
    ConnectOptions, DescribeOptions, EndSpec, PlaceOptions, ShapeEnd, connector, describe_page, describe_shape,
    list_pages,
};

/// A regulator, an opamp and a wire from the regulator's OUT to the opamp's `+`.
fn chain() -> (Document, ShapeId, ShapeId, ShapeId) {
    let mut doc = Document::default();
    let data = [("Gain".to_owned(), 20.0.into())].into_iter().collect();
    let reg = place(&mut doc, "electronics:regulator", 60.0, 80.0, &PlaceOptions { data, ..PlaceOptions::default() });
    let amp = place(&mut doc, "electronics:opamp", 100.0, 80.0, &PlaceOptions::default());
    let page = &doc.pages[0];
    let c = connector(
        page,
        &EndSpec::Shape(ShapeEnd::pin(reg, "out")),
        &EndSpec::Shape(ShapeEnd::pin(amp, "+")),
        &ConnectOptions { end_arrow: Some(0), ..ConnectOptions::default() },
    )
    .unwrap();
    let wire = doc.pages[0].insert(c, None);
    (doc, reg, amp, wire)
}

#[test]
fn page_keys_and_counts() {
    let (doc, ..) = chain();
    let d = describe_page(&doc, 0, &DescribeOptions::default()).unwrap();
    let o = d.as_object().unwrap();
    let mut keys: Vec<&str> = o.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["connectors", "height", "id", "index", "name", "shapes", "units", "width"]);
    assert_eq!(d["index"], 1);
    assert_eq!(d["name"], "Page-1");
    assert_eq!(d["width"], 297);
    assert_eq!(d["height"], 210);
    assert_eq!(d["units"], "mm, origin top-left, y down");
    assert_eq!(d["shapes"].as_array().unwrap().len(), 2);
    assert_eq!(d["connectors"].as_array().unwrap().len(), 1);
    assert!(describe_page(&doc, 1, &DescribeOptions::default()).is_none());
}

#[test]
fn shape_entries() {
    let (doc, reg, _, _) = chain();
    let d = describe_page(&doc, 0, &DescribeOptions::default()).unwrap();
    let s = &d["shapes"][0];
    assert_eq!(ShapeId::parse(s["id"].as_str().unwrap()), Some(reg), "ids round-trip");
    assert_eq!(s["kind"], "path");
    assert_eq!(s["symbol"], "electronics:regulator");
    assert_eq!(s["x"], 60);
    assert_eq!(s["y"], 80);
    assert_eq!(s["text"], "U1\n7805");
    assert_eq!(s["data"]["RefDes"], "U1");
    assert_eq!(s["data"]["Gain"], 20);
    assert!(s.get("cells").is_none() && s.get("user").is_none());
    assert_eq!(s["pins"][0]["name"], "IN");
    assert!(s["pins"][0].get("at").is_none());
}

#[test]
fn connector_entries() {
    let (doc, reg, _, wire) = chain();
    let d = describe_page(&doc, 0, &DescribeOptions::default()).unwrap();
    let c = &d["connectors"][0];
    assert_eq!(ShapeId::parse(c["id"].as_str().unwrap()), Some(wire));
    assert_eq!(c["kind"], "connector");
    assert_eq!(c["from"]["glue"], "pinned");
    assert_eq!(c["from"]["pin"], "OUT");
    assert_eq!(c["from"]["shape"], reg.to_string());
    assert_eq!(c["to"]["pin"], "+");
    assert!(c["from"]["at"]["x"].is_number());
    assert_eq!(c["route"], "orthogonal");
    assert!(c.get("pins").is_none() && c.get("x").is_none());
}

#[test]
fn cells_and_geometry_on_request() {
    let (doc, reg, _, _) = chain();
    let page = &doc.pages[0];
    let s = page.shape(reg).unwrap();
    let full = describe_shape(page, s, &DescribeOptions { include_cells: true, include_geometry: true });
    assert_eq!(full["cells"]["PinX"], 60);
    assert!(full["cells"].get("Prop.RefDes").is_none());
    // bookkeeping cells stay out of `user`
    assert!(full.get("user").is_none_or(|u| u.get("ldPins").is_none() && u.get("ldSymbol").is_none()), "{full}");
    assert_eq!(full["pins"].as_array().unwrap().len(), 3);
    assert!(full["pins"][0]["at"]["x"].is_number());
    assert!(full["pins"][0]["type"].is_string());

    // formulas are shown with their values; user cells with include_cells
    let mut r = Shape::create(ShapeKind::Rectangle, Point::new(10.0, 20.0), Size::new(30.0, 18.0));
    r.set_cell("Width", Cell::with_formula(30.0, "Height*2"));
    r.set_value("User.Owner", "me");
    r.set_value("Prop.Cost.Label", "hidden");
    r.set_value(diagcraft_model::names::ANGLE, 45.0);
    r.text = "A".into();
    let plain = describe_shape(page, &r, &DescribeOptions::default());
    assert_eq!(plain["angle"], 45);
    assert_eq!(plain["text"], "A");
    assert!(plain.get("data").is_none(), "Prop.X.Y keys are not data: {plain}");
    let full = describe_shape(page, &r, &DescribeOptions { include_cells: true, include_geometry: false });
    assert_eq!(full["cells"]["Width"]["formula"], "Height*2");
    assert_eq!(full["cells"]["Width"]["value"], 30);
    assert_eq!(full["user"]["Owner"], "me");
}

#[test]
fn many_unnamed_pins_are_left_out_unless_asked() {
    let page = Page::new("P");
    let mut s = Shape::create(ShapeKind::Rectangle, Point::new(50.0, 50.0), Size::new(20.0, 10.0));
    s.connections =
        (0..9).map(|i| ConnectionPoint { pos: Point::new(f64::from(i), 0.0), ..ConnectionPoint::default() }).collect();
    s.connections[4].name = "MID".into();
    let d = describe_shape(&page, &s, &DescribeOptions::default());
    assert_eq!(d["pins"].as_array().unwrap().len(), 1);
    assert_eq!(d["pins"][0]["name"], "MID");
    let d = describe_shape(&page, &s, &DescribeOptions { include_cells: false, include_geometry: true });
    assert_eq!(d["pins"].as_array().unwrap().len(), 9);
}

#[test]
fn list_pages_counts() {
    let (mut doc, ..) = chain();
    doc.add_page();
    let l = list_pages(&doc);
    assert_eq!(l[0]["index"], 1);
    assert_eq!(l[0]["shapes"], 2);
    assert_eq!(l[0]["connectors"], 1);
    assert_eq!(l[1]["name"], "Page-2");
    assert_eq!(l[1]["shapes"], 0);
}
