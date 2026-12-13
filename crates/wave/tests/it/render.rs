//! Layout and display list (the lDiagrams image checks become checks on the primitives).

use crate::{parsed, read_data};
use diagcraft_model::Color;
use diagcraft_model::kurbo::{BezPath, PathEl, Point, Rect, Size};
use diagcraft_wave::{
    WaveLayout, WavePrim, WavePrimKind, WaveRole, WaveStyle, build_wave_scene, layout_wave, natural_wave_size,
    wave_connection_points, wave_scene_to_svg, wave_to_svg,
};

fn rect(w: f64, h: f64) -> Rect {
    Rect::new(0.0, 0.0, w, h)
}

/// The line segments of a path (curves by their end points).
fn segments(p: &BezPath) -> Vec<(Point, Point)> {
    let mut out = Vec::new();
    let (mut start, mut cur) = (Point::ZERO, Point::ZERO);
    for el in p.elements() {
        match *el {
            PathEl::MoveTo(q) => (start, cur) = (q, q),
            PathEl::LineTo(q) | PathEl::QuadTo(_, q) | PathEl::CurveTo(_, _, q) => {
                out.push((cur, q));
                cur = q;
            }
            PathEl::ClosePath => {
                out.push((cur, start));
                cur = start;
            }
        }
    }
    out
}

/// Does a stroked path of `role` pass within 0.05 mm of `p`?
fn stroked_at(scene: &[WavePrim], role: WaveRole, p: Point) -> bool {
    scene
        .iter()
        .filter(|q| q.role == role && q.pen.is_some())
        .any(|q| segments(&q.path).iter().any(|&(a, b)| diagcraft_model::geom::distance_to_segment(p, a, b) < 0.05))
}

fn texts(scene: &[WavePrim], role: WaveRole) -> Vec<String> {
    scene.iter().filter(|p| p.kind == WavePrimKind::Text && p.role == role).map(|p| p.text.clone()).collect()
}

#[test]
fn renderer_smoke() {
    let d = parsed(&read_data("spi_mode0.json"));
    let st = WaveStyle::default();
    let size = natural_wave_size(&d, &st);
    assert!(size.width > 50.0 && size.height > 20.0);
    let l = layout_wave(&d, rect(size.width, size.height), &st);
    let scene = build_wave_scene(&d, &l, &st);
    // names, bus labels, rails, bus fills, the edge annotation and the title
    let names = texts(&scene, WaveRole::Name);
    assert!(names.contains(&"SCLK".to_owned()) && names.contains(&"MOSI".to_owned()));
    assert!(texts(&scene, WaveRole::Label).contains(&"1".to_owned()));
    assert_eq!(texts(&scene, WaveRole::EdgeLabel), ["0xA5 (MSB first)"]);
    assert!(texts(&scene, WaveRole::Caption).contains(&"SPI mode 0 (CPOL=0, CPHA=0)".to_owned()));
    let rails = scene.iter().filter(|p| p.role == WaveRole::Rail && p.pen.is_some()).count();
    assert_eq!(rails, 4);
    let fills: Vec<Color> = scene.iter().filter(|p| p.role == WaveRole::Fill).filter_map(|p| p.brush).collect();
    assert_eq!(fills.len(), 16); // 8 MOSI ('5') + 8 MISO ('4') segments
    assert!(fills.contains(&Color::rgb(0xa5, 0xd8, 0xff)) && fills.contains(&Color::rgb(0xff, 0xd8, 0xa8)));
    // tick numbers 0..12 (every cycle fits)
    assert!(texts(&scene, WaveRole::Caption).contains(&"12".to_owned()));
}

#[test]
fn renderer_levels() {
    let d = parsed("{signal:[{name:'s', wave:'0.1.z.x.'}]}");
    let st = WaveStyle { line: Color::BLACK, ..WaveStyle::default() };
    let l = layout_wave(&d, rect(100.0, 20.0), &st);
    let scene = build_wave_scene(&d, &l, &st);
    assert_eq!(l.cycles, 8.0);
    let g = &l.lanes[0];
    let at = |t: f64, y: f64| stroked_at(&scene, WaveRole::Rail, Point::new(l.x_at(t), y));
    assert!(at(1.0, g.y_low) && !at(1.0, g.y_high)); // low in cycles 0-2
    assert!(at(3.0, g.y_high) && !at(3.0, g.y_low)); // high in cycles 2-4
    assert!(at(5.0, g.y_mid) && !at(5.0, g.y_high)); // z: mid line
    assert!(at(7.0, g.y_high) && at(7.0, g.y_low)); // x: both rails, hatched
    assert!(scene.iter().any(|p| p.role == WaveRole::Hatch && !p.path.is_empty()));
    // transitions slope over slope_mm
    assert!(stroked_at(&scene, WaveRole::Rail, Point::new(l.x_at(2.0) + l.slope_mm / 2.0, g.y_mid)));
    // resizing re-lays out: twice the width, twice the cycle width, same text size
    let l2 = layout_wave(&d, rect(200.0, 20.0), &st);
    assert!(l2.cycle_w > l.cycle_w * 1.9);
    assert_eq!(l2.font_mm, l.font_mm);
}

#[test]
fn clocks_arrows_gaps_groups_markers_regions() {
    let d = parsed(
        "{signal:[{name:'c', wave:'P.N.|.'}, ['G', {name:'h', wave:'0H.L'}], {}, {name:'d', wave:'u.d.'}],\
         markers:[{at:2, label:'M'}], regions:[{from:1, to:3, label:'R', color:'#00ff00'}],\
         head:{text:'T', tick:0, every:2}, foot:{text:'F', tock:0}}",
    );
    let st = WaveStyle::default();
    let l = layout_wave(&d, rect(120.0, 50.0), &st);
    let scene = build_wave_scene(&d, &l, &st);
    assert_eq!(l.lanes.len(), 4);
    assert_eq!(l.groups.len(), 1);
    assert_eq!((l.groups[0].first_lane, l.groups[0].last_lane), (1, Some(1)));
    // arrow heads (P, N, H, L) are filled rail paths
    assert!(scene.iter().any(|p| p.role == WaveRole::Rail && p.brush.is_some()));
    // u / d are dashed rails
    assert!(scene.iter().any(|p| p.role == WaveRole::Rail && p.dashed));
    // a gap band (fill + edges)
    assert_eq!(scene.iter().filter(|p| p.role == WaveRole::Gap).count(), 2);
    // the group bracket and its rotated bold label
    let label = scene.iter().find(|p| p.role == WaveRole::Group && p.kind == WavePrimKind::Text).unwrap();
    assert_eq!((label.text.as_str(), label.angle, label.bold), ("G", -90.0, true));
    // marker line dashed, label bold; region translucent
    assert!(scene.iter().any(|p| p.role == WaveRole::Marker && p.dashed));
    assert_eq!(texts(&scene, WaveRole::Marker), ["M"]);
    let region = scene.iter().find(|p| p.role == WaveRole::Region && p.brush.is_some()).unwrap();
    assert_eq!(region.brush.unwrap(), Color { r: 0, g: 255, b: 0, a: 31 });
    // ticks every 2 cycles at the tick row, tocks every cycle at the tock row
    let ticks: Vec<&WavePrim> =
        scene.iter().filter(|p| p.role == WaveRole::Caption && (p.anchor.y - l.tick_y).abs() < 1e-9).collect();
    assert_eq!(ticks.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["0", "2", "4", "6"]);
    assert!(scene.iter().any(|p| p.role == WaveRole::Caption && (p.anchor.y - l.tock_y).abs() < 1e-9));
    assert!(texts(&scene, WaveRole::Caption).contains(&"F".to_owned()));
    // the clock lane: a transition every half cycle
    let cps = wave_connection_points(&d, &l);
    assert_eq!(cps.iter().filter(|c| c.name.starts_with("c@")).count(), 11);
}

#[test]
fn edge_labels_avoid_bus_text() {
    // Nodes on bus transitions: the edge midpoints lie on the bus lanes, over the value text.
    let d = parsed(
        "{signal:[{name:'clk', wave:'p.......'},\
         {name:'addr', wave:'x=.=.=.x', data:['A0','A1','A2'], node:'.a.b.c'},\
         {name:'data', wave:'x.=.=.=.', data:['D0','D1','D2'], node:'..d.e.f'}],\
         edge:['a<->b tADDR','d<->e tDATA','b-|->f tACC','c<->f t3']}",
    );
    let st = WaveStyle::default();
    let size = natural_wave_size(&d, &st);
    let l = layout_wave(&d, rect(size.width, size.height), &st);
    let scene = build_wave_scene(&d, &l, &st);
    let boxes = |role: WaveRole| -> Vec<(String, Rect)> {
        scene
            .iter()
            .filter(|p| p.kind == WavePrimKind::Text && p.role == role)
            .map(|p| (p.text.clone(), p.text_rect()))
            .collect()
    };
    let (bus, edge) = (boxes(WaveRole::Label), boxes(WaveRole::EdgeLabel));
    let hit = |a: Rect, b: Rect| a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
    assert_eq!(edge.len(), 4);
    assert!(bus.len() >= 4); // most bus values stay
    for (i, (et, er)) in edge.iter().enumerate() {
        for (bt, br) in &bus {
            assert!(!hit(*er, *br), "{et} over {bt}");
        }
        for (j, (ot, or)) in edge.iter().enumerate() {
            assert!(i == j || !hit(*er, *or), "{et} over {ot}");
        }
        assert!(er.y0 >= l.rect.y0 - 0.01 && er.y1 <= l.rect.y1 + 0.01);
    }
}

#[test]
fn edges_draw_every_shape() {
    let d = parsed(
        "{signal:[{name:'a', wave:'0101', node:'.ab.'}, {name:'b', wave:'1010', node:'.cd.'}],\
         edge:['a~>c', 'a-~>d', 'a~->d', 'a-|>c', 'a|->d', 'b-|-c', 'b+d 5', 'a<->d', 'x->y']}",
    );
    let st = WaveStyle::default();
    let l = layout_wave(&d, rect(80.0, 30.0), &st);
    let scene = build_wave_scene(&d, &l, &st);
    // 8 drawable edges (x / y are no nodes): a stroke each, arrow heads for 6 of them
    let strokes = scene.iter().filter(|p| p.role == WaveRole::Edge && p.pen.is_some()).count();
    let heads = scene.iter().filter(|p| p.role == WaveRole::Edge && p.brush.is_some()).count();
    assert_eq!((strokes, heads), (8, 6));
    // splines are curves
    let curves = scene
        .iter()
        .filter(|p| p.role == WaveRole::Edge && p.path.elements().iter().any(|e| matches!(e, PathEl::CurveTo(..))))
        .count();
    assert_eq!(curves, 3);
    assert_eq!(texts(&scene, WaveRole::EdgeLabel), ["5"]);
}

#[test]
fn svg_export() {
    let d = parsed(&read_data("i2c_start_stop.json"));
    let st = WaveStyle::default();
    let size = natural_wave_size(&d, &st);
    let l = layout_wave(&d, rect(size.width, size.height), &st);
    let svg = wave_scene_to_svg(&build_wave_scene(&d, &l, &st), size, "");
    assert!(svg.starts_with("<?xml"));
    assert!(svg.contains("<path"));
    assert!(svg.contains(">SDA</text>"));
    assert!(svg.contains("tSU"));
    let with_bg = wave_to_svg(&d, Size::new(100.0, 30.0), &WaveStyle { background: Some(Color::WHITE), ..st });
    assert!(with_bg.contains("width=\"100mm\"") && with_bg.contains("fill=\"#ffffff\""));
}

#[test]
fn transitions_as_connection_points() {
    let d = parsed("{signal:[{name:'clk', wave:'p..'}, {name:'d', wave:'0.1'}, {name:'d', wave:'x3.'}]}");
    let l: WaveLayout = layout_wave(&d, rect(60.0, 30.0), &WaveStyle::default());
    let cps = wave_connection_points(&d, &l);
    let names: Vec<&str> = cps.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["clk@0.5", "clk@1", "clk@1.5", "clk@2", "clk@2.5", "d@2", "d#2@1"]);
    // positions: on the lane centre at the transition time
    assert_eq!(cps[5].pos.y, l.lanes[1].y_mid);
    assert!((cps[5].pos.x - (l.x_at(2.0) + l.slope_mm / 2.0)).abs() < 1e-9);
}
