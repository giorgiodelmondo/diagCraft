//! SVG paths, hatching, items and the stroke font.

use diagcraft_library::stroke_font::{stroke_font_has, stroke_text, stroke_text_width};
use diagcraft_library::{
    Align, Fill, Item, ItemKind, Pin, Symbol, TextItem, hatch, item_sections, parse_svg_path, symbol_connection_points,
    symbol_sections,
};
use diagcraft_model::kurbo::{Point, Rect, Shape as _, Size, Vec2};
use diagcraft_model::{GeomRowType, GeometrySection};

#[test]
fn svg_path_and_hatch() {
    let mut secs = Vec::new();
    parse_svg_path("M0 0 A5 5 0 0 1 10 0 L10 5 h-10 z", &mut secs).unwrap();
    assert_eq!(secs.len(), 1);
    assert_eq!(secs[0].rows[1].kind, GeomRowType::ArcTo);
    assert!((secs[0].rows[1].a.abs() - 5.0).abs() < 1e-9); // semicircle: bow = radius
    assert!(secs[0].is_closed());
    let b = secs[0].path().bounding_box();
    assert!((b.y0 + 5.0).abs() < 0.05, "{b:?}"); // sweep 1 = clockwise on screen: bulges upwards (y down)
    assert!(parse_svg_path("M0 0 X3", &mut secs).is_err());
    let sq = Rect::new(0.0, 0.0, 2.0, 2.0).to_path(0.1);
    assert!(hatch(&sq, 0.2).len() >= 9);
}

#[test]
fn svg_path_commands() {
    let mut secs = Vec::new();
    // relative commands, implicit repeats, two subpaths, cubic and quadratic curves
    parse_svg_path("m1,1 2,0 0,2 Z M5 5 c1 0 2 1 2 2 q1 1 2 0 V9 H5", &mut secs).unwrap();
    assert_eq!(secs.len(), 2);
    let a = &secs[0];
    assert_eq!(a.rows.len(), 4);
    assert_eq!((a.rows[1].x, a.rows[1].y), (3.0, 1.0));
    assert_eq!((a.rows[2].x, a.rows[2].y), (3.0, 3.0));
    assert_eq!((a.rows[3].x, a.rows[3].y), (1.0, 1.0)); // Z closes
    let b = &secs[1];
    assert_eq!(b.rows[1].kind, GeomRowType::CubicTo);
    assert_eq!((b.rows[1].a, b.rows[1].b, b.rows[1].x, b.rows[1].y), (6.0, 5.0, 7.0, 7.0));
    assert_eq!(b.rows[2].kind, GeomRowType::QuadTo);
    assert_eq!((b.rows[2].x, b.rows[2].y), (9.0, 7.0));
    assert_eq!((b.rows[3].x, b.rows[3].y), (9.0, 9.0));
    assert_eq!((b.rows[4].x, b.rows[4].y), (5.0, 9.0));
    // arc flags without separators; an elliptical arc
    secs.clear();
    parse_svg_path("M0 0 a2 1 0 01 4 0", &mut secs).unwrap();
    let r = &secs[0].rows[1];
    assert_eq!(r.kind, GeomRowType::EllipticalArcTo);
    assert!((r.a - 2.0).abs() < 1e-9 && (r.b + 1.0).abs() < 1e-9 && (r.d - 2.0).abs() < 1e-9, "{r:?}");
    // a syntax error keeps the sections parsed so far
    secs.clear();
    let e = parse_svg_path("M0 0 L1 1 M2 2 L3", &mut secs).unwrap_err();
    assert!(e.to_string().contains("bad lineto"), "{e}");
    assert_eq!(secs.len(), 1); // the unfinished second subpath is dropped
}

#[test]
fn item_fills() {
    let solid = Item { kind: ItemKind::Path("M0 0 L2 0 L2 2 Z".into()), fill: Fill::Solid };
    let (secs, err) = item_sections(&solid);
    assert!(err.is_none());
    assert_eq!(secs.len(), 2); // outline + hatch
    assert!(secs.iter().all(|s| s.no_fill));
    let bg = Item { kind: ItemKind::Rect(Rect::new(0.0, 0.0, 2.0, 1.0)), fill: Fill::Bg };
    let (secs, _) = item_sections(&bg);
    assert_eq!(secs.len(), 1);
    assert!(!secs[0].no_fill && secs[0].is_closed());
    let dot = Item::new(ItemKind::Dot { c: Point::new(1.0, 1.0), r: 0.5 });
    let (secs, _) = item_sections(&dot);
    assert_eq!(secs.len(), 2);
    assert_eq!(secs[0].rows[0].kind, GeomRowType::Ellipse);
    let bad = Item::new(ItemKind::Path("M0 0 L".into()));
    assert!(item_sections(&bad).1.is_some());
}

#[test]
fn stroke_font() {
    assert!(stroke_font_has('A') && stroke_font_has('a') && stroke_font_has(' ') && stroke_font_has('≥'));
    assert!(!stroke_font_has('@'));
    assert!((stroke_text_width("AB", 6.0) - 9.6).abs() < 1e-12);
    let lines = stroke_text("H", Point::new(10.0, 10.0), 6.0, Align::Center);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], vec![Point::new(8.0, 7.0), Point::new(8.0, 13.0)]);
    // small capitals: 3/4 size, on the baseline
    let small = stroke_text("h", Point::new(10.0, 10.0), 6.0, Align::Left);
    assert_eq!(small[0], vec![Point::new(10.5, 8.5), Point::new(10.5, 13.0)]);
    // rotated text item: 90 degrees reads downwards
    let t = Item::new(ItemKind::Text(TextItem {
        text: "-".into(),
        at: Point::new(5.0, 5.0),
        h: 6.0,
        align: Align::Center,
        rot: 90.0,
    }));
    let (secs, _) = item_sections(&t);
    let r = &secs[0].rows;
    assert!((r[0].x - 5.0).abs() < 1e-12 && (r[0].y - 3.5).abs() < 1e-12, "{r:?}");
    assert!((r[1].x - 5.0).abs() < 1e-12 && (r[1].y - 6.5).abs() < 1e-12);
}

#[test]
fn sections_and_connection_points() {
    let s = Symbol {
        id: "t:x".into(),
        size: Size::new(10.0, 4.0),
        pins: vec![
            Pin {
                number: "1".into(),
                pos: Point::new(0.0, 2.0),
                dir: Vec2::new(-1.0, 0.0),
                length: 2.0,
                ..Pin::default()
            },
            Pin { number: "1".into(), pos: Point::new(10.0, 2.0), dir: Vec2::new(1.0, 0.0), ..Pin::default() },
            Pin { number: "A+".into(), pos: Point::new(5.0, 0.0), dir: Vec2::new(0.0, -1.0), ..Pin::default() },
        ],
        ..Symbol::default()
    };
    let secs = symbol_sections(&s, diagcraft_library::Style::Iec);
    assert_eq!(secs.len(), 2);
    assert!(secs[0].no_fill && secs[0].no_line && secs[0].is_closed());
    let pin_lines: &GeometrySection = &secs[1];
    assert_eq!((pin_lines.rows[1].x, pin_lines.rows[1].y), (2.0, 2.0));
    let cps = symbol_connection_points(&s);
    let names: Vec<&str> = cps.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["P1", "", ""]); // duplicate and non-identifier numbers stay unnamed
}
