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

#[test]
fn waveforms_draw_their_display_list() {
    use diagcraft_model::text::HAlign;
    let d = diagcraft_wave::parse_wave_json(
        "{signal:[{name:'clk', wave:'p...'}, {name:'bus', wave:'x3.x', data:['A']}], head:{text:'T'}}",
    )
    .unwrap();
    let mut page = Page::default();
    let s = diagcraft_wave::make_waveform_shape(Point::new(100.0, 80.0), &d);
    let bounds = s.box_bounds();
    let id = page.insert(s, None);
    let scene = build(&page, &Options::default());
    let item = scene.item(id).unwrap();
    let texts: Vec<&diagcraft_scene::TextBlock> =
        item.prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some(t) } else { None }).collect();
    let text = |s: &str| texts.iter().find(|t| t.text == s).copied().unwrap();
    assert_eq!(text("clk").format.h_align, HAlign::Left);
    assert!(text("T").format.bold && text("A").format.h_align == HAlign::Center);
    assert!(near(text("clk").format.size_pt, 8.0)); // the shape's text size, lanes roomy enough
    // rails (round joins), the dashed translucent grid, the bus fill
    let strokes: Vec<&diagcraft_scene::Stroke> = item
        .prims
        .iter()
        .filter_map(|p| if let Prim::Stroke { stroke, .. } = p { Some(stroke) } else { None })
        .collect();
    assert!(
        strokes.iter().any(|s| s.dash.is_empty() && s.color == Color::rgb(0x1f, 0x29, 0x37) && near(s.width, 0.25))
    );
    assert!(strokes.iter().any(|s| s.dash == [3.0, 3.0] && s.color.a < 255));
    assert!(item.prims.iter().any(|p| matches!(p, Prim::Fill { color, .. } if *color == Color::rgb(0xff, 0xf3, 0xb0))));
    // everything inside the shape box
    assert!(bounds.inflate(0.5, 0.5).contains_rect(item.bounds), "{:?} in {bounds:?}", item.bounds);

    // rotated: the labels turn with the shape
    let mut page = Page::default();
    let mut s = diagcraft_wave::make_waveform_shape(Point::new(100.0, 80.0), &d);
    s.set_value(names::ANGLE, 90.0);
    let id = page.insert(s, None);
    let scene = build(&page, &Options::default());
    let clk = scene.item(id).unwrap().prims.iter().find_map(|p| match p {
        Prim::Text(t) if t.text == "clk" => Some(t),
        _ => None,
    });
    assert!(near(clk.unwrap().angle_deg, 90.0));

    // an empty payload still draws a frame
    let mut page = Page::default();
    let mut s = Shape::create(ShapeKind::Waveform, Point::new(50.0, 50.0), Size::new(40.0, 20.0));
    s.set_value(diagcraft_wave::WAVE_JSON_CELL, "");
    let id = page.insert(s, None);
    assert!(build(&page, &Options::default()).item(id).is_some());
}

#[test]
fn data_graphics_draw_labels_bars_icons_and_colour_the_fill() {
    use diagcraft_model::data::{DataGraphicItem, DataGraphicKind, DataGraphics, ValueColor};
    let mut page = Page::default();
    let a = rect(&mut page, (50.0, 50.0), (40.0, 20.0));
    let plain = rect(&mut page, (150.0, 50.0), (40.0, 20.0));
    let fill = Color::rgb(10, 20, 30);
    for id in [a, plain] {
        page.shape_mut(id).unwrap().set_value(names::FILL_FOREGND, fill.to_string());
    }
    let before = build(&page, &Options::default());
    {
        let s = page.shape_mut(a).unwrap();
        s.set_value("Prop.Status", "Down");
        s.set_value("Prop.Load", 75.0);
    }
    let mut status = DataGraphicItem::new("Status", DataGraphicKind::Color);
    status.colors = vec![ValueColor { value: "down".into(), color: Color::rgb(255, 0, 0) }];
    let mut label = DataGraphicItem::new("Status", DataGraphicKind::Text);
    label.show_name = true;
    let mut bar = DataGraphicItem::new("Load", DataGraphicKind::Bar);
    bar.high = Color::rgb(0, 0, 255);
    page.data_graphics = DataGraphics {
        show: true,
        items: vec![status, label, bar, DataGraphicItem::new("Load", DataGraphicKind::Icon)],
    };
    let scene = build(&page, &Options::default());
    let item = scene.item(a).unwrap();
    // the fill takes the value's colour; the stored fill is unchanged
    let Prim::Fill { color, .. } = &item.prims[0] else { panic!("fill expected") };
    assert_eq!(*color, Color::rgb(255, 0, 0));
    assert_eq!(page.shape(a).unwrap().fill_paint(), fill);
    // the label under the shape
    let label = item.prims.iter().find_map(|p| if let Prim::Text(t) = p { Some(t) } else { None }).unwrap();
    assert_eq!(label.text, "Status: Down");
    assert!(label.center.y > 60.0 && near(label.center.x, 50.0));
    // the bar: its track and three quarters of it filled, under the label
    let fills: Vec<(Rect, Color)> = item
        .prims
        .iter()
        .filter_map(|p| if let Prim::Fill { path, color } = p { Some((path.bounding_box(), *color)) } else { None })
        .collect();
    let filled = fills.iter().find(|(_, c)| *c == Color::rgb(0, 0, 255)).unwrap().0;
    let track = fills
        .iter()
        .find(|(r, c)| *c != Color::rgb(255, 0, 0) && near(r.x0, filled.x0) && r.width() > filled.width())
        .unwrap()
        .0;
    assert!(near(filled.width(), track.width() * 0.75));
    assert!(track.y0 > label.center.y);
    // the icon at the top right corner, in the colour above the second threshold
    let icon = fills.iter().find(|(_, c)| *c == page.data_graphics.items[3].icons[2]).unwrap().0;
    assert!((icon.center().x - 70.0).abs() < 0.5 && (icon.center().y - 40.0).abs() < 0.5, "{icon:?}");
    assert!(item.bounds.contains_rect(track) && item.bounds.contains_rect(icon));
    // a shape without the fields draws as before
    assert_eq!(scene.item(plain), before.item(plain));
    // hidden, every shape draws as before
    page.data_graphics.show = false;
    assert_eq!(build(&page, &Options::default()), before);
}
