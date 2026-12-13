//! Placing instances, the style switch, pinned glue.

use crate::{catalog, near, near_v, pin_index, pinned_connector, place};
use diagcraft_engine::Session;
use diagcraft_engine::edit::move_shapes;
use diagcraft_library::{
    DOCUMENT_STYLE_KEY, Style, cells, document_style, instantiate, net_role_for_symbol, next_ref_des,
    set_document_style, switch_style,
};
use diagcraft_model::kurbo::{Point, Shape as _, Size, Vec2};
use diagcraft_model::{
    ConnectionPoint, Document, Endpoint, GlueMode, Shape, ShapeKind, connection_point_attachment, names,
    resolve_endpoint,
};
use diagcraft_routing::{RouteCache, RouterOptions};
use serde_json::Map;

#[test]
fn instantiate_and_ref_des() {
    let cat = catalog();
    let mut doc = Document::default();
    let none = Map::new();
    let r1 = place(&mut doc, &cat, "electronics:resistor", Point::new(50.0, 50.0), &none);
    {
        let r1 = &doc.pages[0].shapes[r1];
        assert_eq!(r1.kind, ShapeKind::Path);
        assert_eq!(r1.text_value(cells::REF_DES), "R1");
        assert_eq!(r1.text_value(cells::VALUE), "10k");
        assert_eq!(r1.text_value(cells::SYMBOL), "electronics:resistor");
        assert_eq!(r1.number(names::PINS_ONLY), 1.0);
        assert_eq!(r1.text, "R1\n10k");
        assert_eq!(r1.connections.len(), 2);
        assert_eq!(pin_index(r1, "2"), Some(1));
        assert!(near(r1.connection_point_on_page(0), Point::new(50.0 - 5.08, 50.0), 1e-3));
        assert_eq!(r1.connections[0].dir, Vec2::new(-1.0, 0.0));
        assert!(r1.text_value(cells::PINS).starts_with("1|1|passive"));
        // outline = symbol box (glue, hit testing, routing)
        let b = r1.outline().bounding_box();
        assert!(near(Point::new(b.width(), b.height()), Point::new(10.16, 5.08), 1e-3));
        assert_eq!(r1.text_value(cells::STYLE), "iec");
    }
    let r2 = place(&mut doc, &cat, "electronics:resistor", Point::new(80.0, 50.0), &none);
    assert_eq!(doc.pages[0].shapes[r2].text_value(cells::REF_DES), "R2");
    let c1 = place(&mut doc, &cat, "electronics:capacitor", Point::new(80.0, 80.0), &none);
    assert_eq!(doc.pages[0].shapes[c1].text_value(cells::REF_DES), "C1");
    doc.pages[0].shapes[r1].set_value(cells::REF_DES, "R7");
    assert_eq!(next_ref_des(&doc.pages[0], "R"), "R8");
    assert_eq!(next_ref_des(&doc.pages[0], ""), "");
}

#[test]
fn symbol_data_and_power_symbols() {
    let cat = catalog();
    let mut doc = Document::default();
    let none = Map::new();
    // RF blocks carry cascade data for the RF scripts
    let lna = instantiate(cat.find("rf:lna").unwrap(), Style::Iec, Point::ZERO, "U1");
    assert_eq!(lna.number("Prop.Gain"), 18.0);
    assert_eq!(lna.number("Prop.NF"), 1.2);
    assert!(lna.has_cell("Prop.OIP3"));
    assert_eq!(lna.number("Prop.P1dB"), 16.0);
    // ...and link-budget / frequency-plan defaults
    let bpf = instantiate(cat.find("rf:filter_bp").unwrap(), Style::Iec, Point::ZERO, "FL1");
    assert_eq!(bpf.text_value("Prop.Response"), "BP");
    assert_eq!(bpf.text_value("Prop.BW"), "100 MHz");
    let mix = instantiate(cat.find("rf:mixer").unwrap(), Style::Iec, Point::ZERO, "U2");
    assert_eq!(mix.text_value("Prop.LO"), "2.33 GHz");
    let x2 = instantiate(cat.find("rf:multiplier_x2").unwrap(), Style::Iec, Point::ZERO, "U3");
    assert_eq!(x2.number("Prop.FreqMult"), 2.0);
    // power symbols: no designator, value as text, net role
    let v = place(&mut doc, &cat, "electronics:p5v", Point::new(10.0, 10.0), &none);
    let v = &doc.pages[0].shapes[v];
    assert!(!v.has_cell(cells::REF_DES));
    assert_eq!(v.text, "+5V");
    assert_eq!(v.text_value(names::NET_ROLE), "power");
    assert_eq!(net_role_for_symbol(cat.find("electronics:resistor").unwrap()), None);
    assert!(create_on_missing_page(&cat));
}

fn create_on_missing_page(cat: &diagcraft_library::Catalog) -> bool {
    let doc = Document::default();
    diagcraft_library::create_instances(
        cat,
        cat.find("electronics:resistor").unwrap(),
        &doc,
        3,
        Point::ZERO,
        &Map::new(),
    )
    .is_err()
}

#[test]
fn style_switch_keeps_placement_data_and_glue() {
    let cat = catalog();
    let mut doc = Document::default();
    let none = Map::new();
    let r1 = place(&mut doc, &cat, "electronics:resistor", Point::new(40.0, 40.0), &none);
    let u1 = place(&mut doc, &cat, "electronics:and2", Point::new(90.0, 40.0), &none);
    let page = &mut doc.pages[0];
    page.shapes[r1].set_size(Size::new(20.32, 10.16)); // user-resized: kept
    page.shapes[r1].set_value(cells::VALUE, "4k7");
    let w = pinned_connector(&page.shapes[r1], 1, &page.shapes[u1], 0);
    page.shapes.push(w);
    let w = page.shapes.len() - 1;
    let geom_before = page.shapes[r1].geometry.clone();
    let pin_before = page.shapes[r1].connection_point_on_page(1);
    assert_eq!(page.shapes[r1].text_value(cells::STYLE), "iec");

    let mut session = Session::new(doc);
    let changed = session.edit("Symbol Style: ANSI", |d| switch_style(d, &cat, Style::Ansi));
    assert_eq!(changed, 2);
    let doc = session.document();
    assert_eq!(document_style(doc), Style::Ansi);
    let page = &doc.pages[0];
    let r = &page.shapes[r1];
    assert_eq!(r.text_value(cells::STYLE), "ansi");
    assert_ne!(r.geometry, geom_before);
    assert_eq!(r.pin(), Point::new(40.0, 40.0));
    assert_eq!(r.size(), Size::new(20.32, 10.16));
    assert_eq!(r.text_value(cells::VALUE), "4k7");
    assert!(near(r.connection_point_on_page(1), pin_before, 1e-3));
    assert_eq!(page.shapes[w].ends[0].mode, GlueMode::Pinned);
    assert!(near(resolve_endpoint(page, &page.shapes[w], 0), pin_before, 1e-3));

    // new instances follow the document style
    let mut copy = doc.clone();
    let r2 = place(&mut copy, &cat, "electronics:resistor", Point::new(40.0, 80.0), &none);
    assert_eq!(copy.pages[0].shapes[r2].text_value(cells::STYLE), "ansi");
    // switching again to the same style changes nothing
    assert_eq!(switch_style(&mut copy, &cat, Style::Ansi), 0);

    assert!(session.undo());
    let doc = session.document();
    assert_eq!(document_style(doc), Style::Iec);
    assert_eq!(doc.pages[0].shapes[r1].geometry, geom_before);
    assert_eq!(doc.pages[0].shapes[r1].text_value(cells::STYLE), "iec");
    assert!(session.redo());
    assert_eq!(session.document().pages[0].shapes[u1].text_value(cells::STYLE), "ansi");

    // edited instances (pin count changed) are left alone
    let mut edited = session.document().clone();
    edited.pages[0].shapes[u1].connections.pop();
    assert_eq!(switch_style(&mut edited, &cat, Style::Iec), 1);
    assert_eq!(edited.pages[0].shapes[u1].text_value(cells::STYLE), "ansi");
}

#[test]
fn pinned_glue_resolution_and_routing() {
    let cat = catalog();
    let mut doc = Document::default();
    let none = Map::new();
    let a = place(&mut doc, &cat, "rf:filter_bp", Point::new(50.0, 50.0), &none);
    let b = place(&mut doc, &cat, "rf:lna", Point::new(100.0, 70.0), &none);
    let page = &mut doc.pages[0];
    let w = pinned_connector(&page.shapes[a], 1, &page.shapes[b], 0);
    let wid = w.id;
    page.shapes.push(w);
    let w = page.shapes.len() - 1;
    let a_pin = page.shapes[a].connection_point_on_page(1);
    assert!(near(resolve_endpoint(page, &page.shapes[w], 0), a_pin, 1e-3));
    assert!(near(resolve_endpoint(page, &page.shapes[w], 1), Point::new(100.0 - 5.08, 70.0), 1e-3));

    let (_, d, ok) = connection_point_attachment(&page.shapes[b], 0);
    assert!(ok && d == Vec2::new(-1.0, 0.0));
    page.shapes[b].set_value(names::ANGLE, 90.0); // rotated: the pin direction rotates too (clockwise on screen)
    let (_, d, _) = connection_point_attachment(&page.shapes[b], 0);
    assert!(near_v(d, Vec2::new(0.0, -1.0)), "{d:?}");
    page.shapes[b].set_value(names::ANGLE, 0.0);

    let mut cache = RouteCache::new(RouterOptions::default());
    cache.update(page);
    let route = &cache.route(wid).unwrap().points;
    assert!(route.len() >= 2);
    let n = route.len();
    assert!(near(route[0], a_pin, 1e-3));
    assert!(near(route[n - 1], page.shapes[b].connection_point_on_page(0), 1e-3));
    // leaves the pins along their direction: first segment goes right, last arrives from the left
    assert!(route[1].x > route[0].x && (route[1].y - route[0].y).abs() < 1e-6);
    assert!(route[n - 2].x < route[n - 1].x);

    // the end follows the shape
    let bid = page.shapes[b].id;
    move_shapes(page, &[bid], Vec2::new(10.0, 5.0));
    assert!(near(resolve_endpoint(page, &page.shapes[w], 1), Point::new(110.0 - 5.08, 75.0), 1e-3));
    cache.update(page);
    assert!(near(*cache.route(wid).unwrap().points.last().unwrap(), Point::new(110.0 - 5.08, 75.0), 1e-3));

    // a point with no direction leaves through the nearest side of the box
    let mut bx = Shape::create(ShapeKind::Rectangle, Point::new(20.0, 20.0), Size::new(20.0, 10.0));
    bx.connections = vec![ConnectionPoint { pos: Point::new(20.0, 2.0), ..ConnectionPoint::default() }];
    let (_, d, _) = connection_point_attachment(&bx, 0);
    assert!(near_v(d, Vec2::new(1.0, 0.0)));
    assert!(!connection_point_attachment(&bx, 5).2); // out of range
}

#[test]
fn pinned_glue_undo_and_native_round_trip() {
    let cat = catalog();
    let mut doc = Document::default();
    let r1 = place(&mut doc, &cat, "electronics:resistor", Point::new(40.0, 40.0), &Map::new());
    let c = Shape::create(ShapeKind::Connector, Point::new(60.0, 60.0), Size::new(20.0, 0.0));
    let cid = c.id;
    doc.pages[0].shapes.push(c);
    let r1_id = doc.pages[0].shapes[r1].id;
    let after = Endpoint {
        mode: GlueMode::Pinned,
        target: Some(r1_id),
        t: 0.0,
        point: doc.pages[0].shapes[r1].connection_point_on_page(0),
        pin: Some(0),
    };
    let mut session = Session::new(doc);
    session.edit("Glue", |d| d.pages[0].shape_mut(cid).unwrap().ends[1] = after);
    assert_eq!(session.document().pages[0].shape(cid).unwrap().ends[1].mode, GlueMode::Pinned);
    assert!(session.undo());
    assert_eq!(session.document().pages[0].shape(cid).unwrap().ends[1].mode, GlueMode::Free);
    assert!(session.redo());
    assert_eq!(session.document().pages[0].shape(cid).unwrap().ends[1].pin, Some(0));

    let mut doc = session.document().clone();
    set_document_style(&mut doc, Style::Ansi);
    assert_eq!(doc.pass_through[DOCUMENT_STYLE_KEY], "ansi");
    let bytes = diagcraft_io::diagcraft::write(&doc).unwrap();
    let copy = diagcraft_io::diagcraft::read(&bytes).unwrap();
    let cc = copy.pages[0].shape(cid).unwrap();
    assert_eq!(cc.ends[1].mode, GlueMode::Pinned);
    assert_eq!(cc.ends[1].pin, Some(0));
    assert_eq!(cc.ends[1].target, Some(r1_id));
    assert_eq!(document_style(&copy), Style::Ansi);
    let orig = doc.pages[0].shape(r1_id).unwrap();
    let rc = copy.pages[0].shape(r1_id).unwrap();
    assert_eq!(rc.geometry, orig.geometry);
    assert_eq!(rc.connections, orig.connections);
    assert_eq!(rc.text, orig.text);
}
