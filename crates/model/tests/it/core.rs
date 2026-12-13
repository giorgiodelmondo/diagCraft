use crate::{near, near_pt, near_vec, t_distance};
use diagcraft_model::kurbo::{Point, Rect, Size, Vec2};
use diagcraft_model::{
    A4_LANDSCAPE, Cell, CellValue, Color, ConnectionPoint, Document, Endpoint, GeomRowType, GeometryRow,
    GeometrySection, GlueMode, Outline, Page, Shape, ShapeKind, auto_anchors, format_waypoints, has_auto_anchors,
    names, parse_waypoints, resolve_endpoint,
};

fn rect(pin: (f64, f64), size: (f64, f64)) -> Shape {
    Shape::create(ShapeKind::Rectangle, Point::new(pin.0, pin.1), Size::new(size.0, size.1))
}

fn no_extra(_: &Shape) -> Option<Rect> {
    None
}

#[test]
fn new_document_has_one_a4_landscape_page_with_auto_size() {
    let doc = Document::default();
    assert_eq!(doc.pages.len(), 1);
    assert_eq!(doc.pages[0].size, A4_LANDSCAPE);
    assert!(doc.pages[0].auto_size);
    assert_eq!(doc.pages[0].name, "Page-1");
}

#[test]
fn perimeter_starts_top_centre_clockwise() {
    let o = Outline::new(rect((50.0, 50.0), (40.0, 20.0)).outline()); // perimeter 120
    assert!(near(o.length(), 120.0));
    assert!(near_pt(o.point_at(0.0), Point::new(50.0, 40.0), 1e-6));
    assert!(near_pt(o.point_at(0.25), Point::new(70.0, 50.0), 1e-6));
    assert!(near_pt(o.point_at(0.5), Point::new(50.0, 60.0), 1e-6));
    assert!(near_pt(o.point_at(0.75), Point::new(30.0, 50.0), 1e-6));
}

#[test]
fn perimeter_round_trip() {
    for kind in [ShapeKind::Rectangle, ShapeKind::Ellipse, ShapeKind::Diamond] {
        let s = Shape::create(kind, Point::new(100.0, 80.0), Size::new(60.0, 30.0));
        let o = Outline::new(s.outline());
        for i in 0..20 {
            let t = f64::from(i) / 20.0;
            let p = o.point_at(t);
            let (t2, d) = o.nearest_t(p);
            assert!(d < 1e-3, "{kind:?} t={t} d={d}");
            assert!(near_pt(o.point_at(t2), p, 1e-3));
            assert!(t_distance(t, t2) < 1e-3 || near_pt(o.point_at(t2), p, 1e-6));
        }
    }
}

#[test]
fn ellipse_outline_starts_at_top_and_runs_clockwise() {
    let s = Shape::create(ShapeKind::Ellipse, Point::new(0.0, 0.0), Size::new(40.0, 20.0));
    let o = Outline::new(s.outline());
    assert!(near_pt(o.point_at(0.0), Point::new(0.0, -10.0), 1e-6));
    assert!(near_pt(o.point_at(0.25), Point::new(20.0, 0.0), 1e-2));
    assert!(near_pt(o.point_at(0.5), Point::new(0.0, 10.0), 1e-2));
}

#[test]
fn perimeter_normal() {
    let o = Outline::new(rect((50.0, 50.0), (40.0, 20.0)).outline());
    assert!(near_vec(o.outward_normal(0.0), Vec2::new(0.0, -1.0)));
    assert!(near_vec(o.outward_normal(0.25), Vec2::new(1.0, 0.0)));
    assert!(near_vec(o.outward_normal(0.5), Vec2::new(0.0, 1.0)));
    assert!(near_vec(o.outward_normal(0.75), Vec2::new(-1.0, 0.0)));
}

#[test]
fn rotated_outline() {
    let mut s = rect((50.0, 50.0), (40.0, 20.0));
    s.set_value(names::ANGLE, 90.0);
    let b = Outline::new(s.outline()).bounds();
    assert!(near(b.width(), 20.0) && near(b.height(), 40.0));
}

#[test]
fn glued_ends_resolve_on_the_outline() {
    let mut page = Page::new("p");
    let a = rect((50.0, 50.0), (40.0, 20.0));
    let b = rect((150.0, 90.0), (40.0, 20.0));
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    c.ends[0] = Endpoint { mode: GlueMode::Perimeter, target: Some(a.id), t: 0.25, ..Endpoint::default() };
    c.ends[1] = Endpoint { mode: GlueMode::Perimeter, target: Some(b.id), t: 0.75, ..Endpoint::default() };
    page.insert(a, None);
    page.insert(b, None);
    let cid = page.insert(c, None);
    let conn = page.shape(cid).expect("connector");
    assert!(near_pt(resolve_endpoint(&page, conn, 0), Point::new(70.0, 50.0), 1e-6));
    assert!(near_pt(resolve_endpoint(&page, conn, 1), Point::new(130.0, 90.0), 1e-6));
}

#[test]
fn dynamic_glue_faces_the_other_end() {
    let mut page = Page::new("p");
    let a = rect((50.0, 50.0), (40.0, 20.0));
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    c.ends[0] = Endpoint { mode: GlueMode::Dynamic, target: Some(a.id), ..Endpoint::default() };
    c.ends[1] = Endpoint::free(Point::new(200.0, 50.0));
    page.insert(a, None);
    let cid = page.insert(c, None);
    let conn = page.shape(cid).expect("connector");
    assert!(near_pt(resolve_endpoint(&page, conn, 0), Point::new(70.0, 50.0), 1e-3));
}

#[test]
fn auto_size_grows_and_shrinks_by_whole_tiles() {
    let mut page = Page::new("p");
    let tile = A4_LANDSCAPE;
    assert_eq!(page.tile_size(), tile);
    // touching the right border does not add a tile
    page.insert(rect((287.0, 100.0), (20.0, 10.0)), None);
    page.update_auto_size(&no_extra);
    assert_eq!(page.rect(), Rect::new(0.0, 0.0, 297.0, 210.0));
    // beyond the right border: 2x1 tiles
    let id = page.insert(rect((350.0, 100.0), (20.0, 10.0)), None);
    assert!(page.update_auto_size(&no_extra));
    assert_eq!(page.rect(), Rect::new(0.0, 0.0, 594.0, 210.0));
    assert_eq!(page.tile_count(), (2, 1));
    // left and up: the origin moves by whole tiles, shapes stay where they are
    page.shape_mut(id).expect("shape").set_pin(Point::new(-30.0, -20.0));
    page.update_auto_size(&no_extra);
    assert_eq!(page.rect(), Rect::new(-297.0, -210.0, 297.0, 210.0));
    assert_eq!(page.tile_count(), (2, 2));
    // back inside: one tile, never fewer
    page.shape_mut(id).expect("shape").set_pin(Point::new(100.0, 100.0));
    page.update_auto_size(&no_extra);
    assert_eq!(page.rect(), Rect::new(0.0, 0.0, 297.0, 210.0));
    // free connector ends count as content
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    c.ends[0].point = Point::new(10.0, 10.0);
    c.ends[1].point = Point::new(10.0, 300.0);
    page.insert(c, None);
    page.update_auto_size(&no_extra);
    assert_eq!(page.rect(), Rect::new(0.0, 0.0, 297.0, 420.0));
}

#[test]
fn auto_size_off_keeps_the_page() {
    let mut page = Page::new("p");
    page.auto_size = false;
    page.insert(rect((900.0, 900.0), (20.0, 10.0)), None);
    assert!(!page.update_auto_size(&no_extra));
    assert_eq!(page.rect(), Rect::new(0.0, 0.0, 297.0, 210.0));
}

#[test]
fn auto_size_counts_extra_bounds() {
    let mut page = Page::new("p");
    page.insert(rect((100.0, 200.0), (20.0, 10.0)), None);
    page.update_auto_size(&|_| Some(Rect::new(90.0, 205.0, 110.0, 215.0)));
    assert_eq!(page.rect(), Rect::new(0.0, 0.0, 297.0, 420.0));
}

#[test]
fn auto_anchor_points() {
    let contains =
        |anchors: &[diagcraft_model::AutoAnchor], p: Point| anchors.iter().any(|a| near_pt(a.point, p, 1e-3));
    let on_outline = |s: &Shape, anchors: &[diagcraft_model::AutoAnchor]| {
        let o = Outline::new(s.outline());
        anchors.iter().all(|a| near_pt(o.point_at(a.t), a.point, 1e-3))
    };

    // rectangle: 4 corners + 4 side midpoints
    let r = rect((50.0, 50.0), (40.0, 20.0));
    assert!(has_auto_anchors(&r));
    let ra = auto_anchors(&r);
    assert_eq!(ra.len(), 8);
    for (x, y) in
        [(30.0, 40.0), (50.0, 40.0), (70.0, 40.0), (70.0, 50.0), (70.0, 60.0), (50.0, 60.0), (30.0, 60.0), (30.0, 50.0)]
    {
        assert!(contains(&ra, Point::new(x, y)), "{x},{y}");
    }
    assert!(on_outline(&r, &ra));
    for a in &ra {
        if near_pt(a.point, Point::new(70.0, 50.0), 1e-3) {
            assert!(t_distance(a.t, 0.25) < 1e-4);
        }
    }

    // ellipse: 8 points at 45° steps
    let e = Shape::create(ShapeKind::Ellipse, Point::ZERO, Size::new(40.0, 20.0));
    let ea = auto_anchors(&e);
    assert_eq!(ea.len(), 8);
    for p in [Point::new(20.0, 0.0), Point::new(0.0, -10.0), Point::new(-20.0, 0.0), Point::new(0.0, 10.0)] {
        assert!(contains(&ea, p), "{p:?}");
    }
    let h = 0.5f64.sqrt();
    assert!(ea.iter().any(|a| near_pt(a.point, Point::new(20.0 * h, -10.0 * h), 0.05)));

    // diamond: 4 vertices + 4 edge midpoints
    let d = Shape::create(ShapeKind::Diamond, Point::ZERO, Size::new(20.0, 20.0));
    let da = auto_anchors(&d);
    assert_eq!(da.len(), 8);
    assert!(
        contains(&da, Point::new(10.0, 0.0))
            && contains(&da, Point::new(5.0, 5.0))
            && contains(&da, Point::new(0.0, -10.0))
    );

    // rotated rectangle keeps its 8 anchors
    let mut rr = rect((0.0, 0.0), (40.0, 20.0));
    rr.set_value(names::ANGLE, 90.0);
    let rra = auto_anchors(&rr);
    assert_eq!(rra.len(), 8);
    assert!(on_outline(&rr, &rra));
    assert!(contains(&rra, Point::new(10.0, 20.0)));

    // general geometry: triangle, 3 vertices + 3 midpoints
    let mut tri = Shape::new(ShapeKind::Path);
    tri.set_pin(Point::new(10.0, 10.0));
    tri.set_size(Size::new(20.0, 20.0));
    tri.geometry = vec![GeometrySection {
        rows: vec![
            GeometryRow::new(GeomRowType::MoveTo, 0.0, 20.0),
            GeometryRow::new(GeomRowType::LineTo, 10.0, 0.0),
            GeometryRow::new(GeomRowType::LineTo, 20.0, 20.0),
            GeometryRow::new(GeomRowType::LineTo, 0.0, 20.0),
        ],
        ..GeometrySection::default()
    }];
    let ta = auto_anchors(&tri);
    assert_eq!(ta.len(), 6);
    assert!(
        contains(&ta, Point::new(10.0, 0.0))
            && contains(&ta, Point::new(10.0, 20.0))
            && contains(&ta, Point::new(5.0, 10.0))
    );

    // connection points, pins-only and connectors: none
    let mut with_pins = rect((0.0, 0.0), (10.0, 10.0));
    with_pins.connections = vec![ConnectionPoint { pos: Point::new(0.0, 5.0), ..ConnectionPoint::default() }];
    assert!(!has_auto_anchors(&with_pins) && auto_anchors(&with_pins).is_empty());
    let mut pins_only = rect((0.0, 0.0), (10.0, 10.0));
    pins_only.set_value(names::PINS_ONLY, 1);
    assert!(!has_auto_anchors(&pins_only));
    assert!(!has_auto_anchors(&Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO)));
}

#[test]
fn geometry_arcs_and_ellipses_build_paths() {
    // a closed half-disc: line across, arc back
    let sec = GeometrySection {
        rows: vec![
            GeometryRow::new(GeomRowType::MoveTo, 0.0, 10.0),
            GeometryRow::new(GeomRowType::LineTo, 20.0, 10.0),
            GeometryRow::with_abcd(GeomRowType::ArcTo, 0.0, 10.0, 10.0, 0.0, 0.0, 0.0),
        ],
        ..GeometrySection::default()
    };
    assert!(sec.is_closed());
    let o = Outline::new(sec.path());
    assert!((o.length() - (20.0 + std::f64::consts::PI * 10.0)).abs() < 1e-2);
    let ell = GeometrySection {
        rows: vec![GeometryRow::with_abcd(GeomRowType::Ellipse, 10.0, 10.0, 20.0, 10.0, 10.0, 15.0)],
        ..GeometrySection::default()
    };
    assert!(ell.is_closed());
    let b = Outline::new(ell.path()).bounds();
    assert!((b.width() - 20.0).abs() < 1e-3 && (b.height() - 10.0).abs() < 1e-3);
}

#[test]
fn path_shapes_scale_with_their_reference_size_and_flip() {
    let mut s = Shape::new(ShapeKind::Path);
    s.set_pin(Point::new(100.0, 100.0));
    s.set_size(Size::new(40.0, 20.0));
    s.ref_size = Size::new(20.0, 10.0);
    s.connections = vec![ConnectionPoint { pos: Point::new(0.0, 5.0), ..ConnectionPoint::default() }];
    assert!(near_pt(s.connection_point_on_page(0), Point::new(80.0, 100.0), 1e-9));
    s.set_value(names::FLIP_X, 1);
    assert!(near_pt(s.connection_point_on_page(0), Point::new(120.0, 100.0), 1e-9));
}

#[test]
fn waypoints_round_trip() {
    let pts = vec![Point::new(1.5, -2.0), Point::new(100.0, 1.0 / 3.0)];
    let text = format_waypoints(&pts);
    assert_eq!(text, "1.5,-2;100,0.3333333333");
    let back = parse_waypoints(&text);
    assert_eq!(back.len(), 2);
    assert!(near_pt(back[1], pts[1], 1e-9));
    assert!(parse_waypoints("1,2;bad;3,4,5;;6, 7").len() == 2);
}

#[test]
fn cell_values_convert_like_qvariant() {
    assert_eq!(CellValue::from("12.5").to_number(), Some(12.5));
    assert_eq!(CellValue::from(true).to_number(), Some(1.0));
    assert_eq!(CellValue::from(3.0).to_text(), "3");
    let mut s = rect((0.0, 0.0), (1.0, 1.0));
    s.set_cell("User.Gain", Cell::with_formula(18.5, "18.5 dB"));
    s.set_value_keep_formula("User.Gain", 20.0);
    assert_eq!(s.cell("User.Gain").map(|c| c.formula.as_str()), Some("18.5 dB"));
    assert_eq!(s.number("User.Gain"), 20.0);
    assert_eq!(s.fill_color(), Color::rgb(0xe8, 0xf0, 0xfe));
    assert_eq!(Color::parse("#80ff0000").map(|c| (c.a, c.r)), Some((0x80, 0xff)));
    assert_eq!(Color::rgb(1, 2, 3).to_string(), "#010203");
}

#[test]
fn text_format_defaults_and_cells() {
    use diagcraft_model::text::{self, HAlign, Margins, VAlign};
    let mut s = rect((50.0, 50.0), (60.0, 30.0));
    let f = text::format(&s);
    assert!(f.family.is_empty());
    assert_eq!((f.h_align, f.v_align), (HAlign::Center, VAlign::Middle));
    assert_eq!(f.line_spacing, 1.0);
    assert!(!f.bullet && !f.bold);
    assert_eq!(f.margins_mm, Margins { left: 1.0, top: 1.0, right: 1.0, bottom: 1.0 });

    s.set_value(text::CHAR_FONT, " Courier New ");
    s.set_value(text::HORZ_ALIGN, 2);
    s.set_value(text::VERTICAL_ALIGN, 2);
    s.set_value(text::LINE_SPACING, 50.0);
    s.set_value(text::BULLET, 1);
    s.set_value(text::LEFT_MARGIN, 0.25);
    s.set_value(names::CHAR_STYLE, 5);
    let f = text::format(&s);
    assert_eq!(f.family, "Courier New");
    assert_eq!((f.h_align, f.v_align), (HAlign::Right, VAlign::Bottom));
    assert_eq!(f.line_spacing, 10.0); // clamped
    assert!(f.bullet && f.bold && !f.italic && f.underline);
    assert!(near(f.margins_mm.left, 6.35));
}
