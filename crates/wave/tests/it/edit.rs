//! The in-place editor's operations and hit testing.

use crate::parsed;
use diagcraft_model::kurbo::{Point, Rect};
use diagcraft_wave::{
    WaveEditController, WaveHitKind, WaveRole, WaveSignal, WaveStyle, build_wave_scene, cell_rect, edge_label_rect,
    layout_wave, natural_wave_size, nearest_boundary, normalize_wave_cells, parse_edge, wave_edge_geometry,
    wave_hit_test,
};

fn sig(c: &WaveEditController, lane: usize) -> &WaveSignal {
    c.signal(lane).unwrap()
}

#[test]
fn controller_toggle_and_paint() {
    let mut c = WaveEditController::new(parsed("{signal:[{name:'clk', wave:'p...'}, {name:'a', wave:'0...'}]}"));
    assert_eq!(c.toggle(1, 2), Some('1'));
    assert_eq!(sig(&c, 1).wave, "0.10");
    assert_eq!(c.toggle(1, 2), Some('0'));
    assert_eq!(sig(&c, 1).wave, "0...");
    // clock: the whole run toggles phase
    assert_eq!(c.toggle(0, 1), Some('n'));
    assert_eq!(sig(&c, 0).wave, "n...");
    // paint a range; beyond the end extends the wave
    c.set_value(1, 1, 5, '1');
    assert_eq!(sig(&c, 1).wave, "01....");
    c.set_value(1, 2, 3, 'x');
    assert_eq!(sig(&c, 1).wave, "01x.1.");
    c.set_value(1, 0, 0, 'z');
    assert_eq!(sig(&c, 1).wave, "z1x.1.");
    assert!(c.toggle_gap(1, 3));
    assert_eq!(sig(&c, 1).wave, "z1x|1.");
    assert!(!c.toggle_gap(1, 2)); // explicit values cannot become gaps
    assert!(c.is_transition(1, 4));
    assert!(!c.is_transition(1, 5));
    // a cell past the end: set to 1
    assert_eq!(c.toggle(1, 7), Some('1'));
    assert_eq!(sig(&c, 1).wave, "z1x|1...");
    assert_eq!(c.toggle(5, 0), None);
    assert!(c.is_clock_lane(0) && !c.is_clock_lane(1));
    assert_eq!(c.lane_length(1), 8);
}

#[test]
fn controller_labels() {
    let mut c = WaveEditController::new(parsed("{signal:[{name:'b', wave:'x=.=.x', data:['A','B']}]}"));
    assert_eq!(c.label_at(0, 2), "A");
    assert!(c.set_label(0, 4, "Bee"));
    assert_eq!(sig(&c, 0).data, ["A", "Bee"]);
    // a new bus segment in front shifts the labels with their segments
    c.set_value(0, 0, 0, '3');
    assert_eq!(sig(&c, 0).wave, "3=.=.x");
    assert_eq!(sig(&c, 0).data, ["", "A", "Bee"]);
    assert!(c.set_label(0, 0, "S"));
    // recolouring a segment keeps its label
    c.set_value(0, 1, 2, '5');
    assert_eq!(sig(&c, 0).wave, "35.=.x");
    assert_eq!(sig(&c, 0).data, ["S", "A", "Bee"]);
    assert!(!c.set_label(0, 5, "no")); // x is not a bus
    assert_eq!((c.segment_start(0, 2), c.segment_end(0, 1)), (Some(1), Some(2)));
}

#[test]
fn controller_retime() {
    let mut c = WaveEditController::new(parsed(
        "{signal:[{name:'a', wave:'0..1..0.', node:''}, {name:'b', wave:'x.=..x', data:['D']}]}",
    ));
    assert!(c.retime(0, 3, 1));
    assert_eq!(sig(&c, 0).wave, "01....0.");
    assert!(c.retime(0, 1, 4));
    assert_eq!(sig(&c, 0).wave, "0...1.0.");
    // clamped before the next transition
    assert!(c.retime(0, 4, 9));
    assert_eq!(sig(&c, 0).wave, "0....10.");
    assert!(!c.retime(0, 2, 1)); // not a transition
    assert!(c.retime(1, 2, 1));
    assert_eq!(sig(&c, 1).wave, "x=...x");
    assert_eq!(sig(&c, 1).data, ["D"]);
}

#[test]
fn controller_copy_pattern() {
    let mut c = WaveEditController::new(parsed("{signal:[{name:'a', wave:'01......'}, {name:'b', wave:'x.......'}]}"));
    c.copy_pattern(0, (0, 1), 0, (2, 7));
    assert_eq!(sig(&c, 0).wave, "01010101");
    c.copy_pattern(0, (0, 3), 1, (4, 7));
    assert_eq!(sig(&c, 1).wave, "x...0101");
}

#[test]
fn controller_insert_delete() {
    let mut c = WaveEditController::new(parsed(
        "{signal:[{name:'clk', wave:'p...'}, {name:'d', wave:'x=.x', data:['A'], node:'.a..'}, \
         {name:'slow', wave:'01', period:2}], edge:['a->a']}",
    ));
    c.insert_cycles(2.0, 2);
    assert_eq!(sig(&c, 0).wave, "p.....");
    assert_eq!(sig(&c, 1).wave, "x=...x");
    assert_eq!(sig(&c, 1).node, ".a....");
    assert_eq!(sig(&c, 2).wave, "0.1");
    c.insert_cycles(0.0, 1);
    assert_eq!(sig(&c, 1).wave, "x.=...x");
    assert_eq!(sig(&c, 1).data, ["A"]);
    c.delete_cycles(0.0, 3); // removes the bus start: the label moves to the remaining cells
    assert_eq!(sig(&c, 1).wave, "=..x");
    assert_eq!(sig(&c, 1).data, ["A"]);
    assert_eq!(sig(&c, 0).wave, "p...");
    // the node was deleted with its cell: its edge goes too
    assert!(!sig(&c, 1).node.contains('a'));
    assert!(c.diagram().edge.is_empty());
}

#[test]
fn controller_reorder_and_groups() {
    let mut c =
        WaveEditController::new(parsed("{signal:[{name:'a',wave:'0'},{name:'b',wave:'1'},{name:'c',wave:'x'}]}"));
    assert!(c.move_lane(0, 2));
    assert_eq!(sig(&c, 2).name, "a");
    assert!(c.move_lane(2, 0));
    assert_eq!(sig(&c, 0).name, "a");
    assert!(c.group(1, 2, "G"));
    assert_eq!(c.diagram().signal.len(), 2);
    assert_eq!(c.group_depth(2), 1);
    assert_eq!(c.lane_count(), 3);
    let added = c.add_signal(Some(1), "new", "");
    assert_eq!(added, 2);
    assert_eq!(c.group_depth(2), 1); // inserted inside the group, after b
    assert_eq!(sig(&c, 2).wave, "0");
    assert!(c.rename_signal(2, "renamed"));
    assert!(!c.rename_signal(2, "renamed"));
    assert!(c.ungroup(1));
    assert_eq!(c.diagram().signal.len(), 4);
    assert!(c.remove_signal(2));
    assert_eq!(c.lane_count(), 3);
    let names: Vec<String> = (0..c.lane_count()).map(|i| sig(&c, i).name.clone()).collect();
    assert_eq!(names, ["a", "b", "c"]);
}

#[test]
fn controller_group_edge_cases() {
    let mut c =
        WaveEditController::new(parsed("{signal:[{name:'a',wave:'0'},{name:'b',wave:'1'},{name:'c',wave:'x'}]}"));
    // removing the last lane of a group removes the group
    assert!(c.group(2, 2, "solo"));
    assert!(c.remove_signal(2));
    assert_eq!(c.diagram().signal.len(), 2);
    // moving the only lane out of a group drops the group
    assert!(c.group(1, 1, "g"));
    assert!(c.move_lane(1, 0));
    assert_eq!(c.diagram().signal.len(), 2);
    assert!(c.diagram().signal.iter().all(|i| !i.is_group()));
    // a new signal at the end spans the diagram
    let mut c = WaveEditController::new(parsed("{signal:[{name:'a',wave:'0...1'}]}"));
    assert_eq!(c.add_signal(None, "z", ""), 1);
    assert_eq!(sig(&c, 1).wave, "0....");
}

#[test]
fn controller_edges() {
    let mut c = WaveEditController::new(parsed("{signal:[{name:'sda', wave:'1.0..'}, {name:'scl', wave:'1..0.'}]}"));
    let e = c.add_edge((0, 2), (1, 3), "<->", "tHD");
    assert_eq!(e, Some(0));
    assert_eq!(sig(&c, 0).node, "..a");
    assert_eq!(sig(&c, 1).node, "...b");
    assert_eq!(c.diagram().edge, ["a<->b tHD"]);
    // reusing a node
    assert_eq!(c.ensure_node(0, 2), Some('a'));
    assert!(c.set_edge_label(0, "tHD;STA"));
    assert!(c.set_edge_arrow(0, "~>"));
    assert_eq!(c.diagram().edge[0], "a~>b tHD;STA");
    // the edge is drawn between the node positions
    let st = WaveStyle::default();
    let l = layout_wave(c.diagram(), Rect::new(0.0, 0.0, 80.0, 20.0), &st);
    assert!(l.nodes.contains_key(&'a') && l.nodes.contains_key(&'b'));
    let edge_paths = build_wave_scene(c.diagram(), &l, &st).iter().filter(|p| p.role == WaveRole::Edge).count();
    assert!(edge_paths >= 2); // line + arrow head
    assert!(c.remove_edge(0));
    assert!(c.diagram().edge.is_empty());
    assert!(!c.remove_edge(0));
    assert_eq!(c.add_edge((0, 2), (0, 2), "->", ""), None); // the same node
}

#[test]
fn normalize_collapses_levels_not_buses() {
    let mut cells = diagcraft_wave::expand_wave(&WaveSignal::new("", "1103344"));
    normalize_wave_cells(&mut cells);
    let mut s = WaveSignal::default();
    diagcraft_wave::encode_wave(&cells, &mut s);
    assert_eq!(s.wave, "1.03344");
}

#[test]
fn hit_testing() {
    let d = parsed(
        "{signal:[{name:'clk', wave:'p...'}, {name:'d', wave:'0.1.', node:'..a.'}, {name:'e', wave:'0..1', node:'...b'}],\
         edge:['a<->b tX'], head:{text:'Title'}}",
    );
    let st = WaveStyle::default();
    let l = layout_wave(&d, Rect::new(0.0, 0.0, 80.0, 30.0), &st);
    let hit = |p: Point| wave_hit_test(&d, &l, &st, p, (0.5, 0.8));
    assert_eq!(hit(Point::new(-5.0, 10.0)).kind, WaveHitKind::Outside);
    assert_eq!(hit(Point::new(40.0, l.head_text_y)).kind, WaveHitKind::Header);
    let g = &l.lanes[1];
    let name = hit(Point::new(l.name_x + 0.5, g.y_mid));
    assert_eq!((name.kind, name.lane), (WaveHitKind::Name, Some(1)));
    let cell = hit(Point::new((l.cell_x0(1, 0) + l.cell_x1(1, 0)) / 2.0, g.y_low));
    assert_eq!((cell.kind, cell.lane, cell.cell), (WaveHitKind::Cell, Some(1), Some(0)));
    // the transition at the start of cell 2 of lane 1
    let tr = hit(Point::new(l.cell_x0(1, 2) + l.slope_mm / 2.0 + 0.3, g.y_high));
    assert_eq!((tr.kind, tr.lane, tr.cell), (WaveHitKind::Transition, Some(1), Some(2)));
    assert_eq!(nearest_boundary(&l, 1, l.cell_x0(1, 2) + 0.3), Some(2));
    // no transition between equal values
    let plain = hit(Point::new(l.cell_x0(1, 1), g.y_low));
    assert_eq!(plain.kind, WaveHitKind::Cell);
    // the edge label (drawn on top)
    let scene = build_wave_scene(&d, &l, &st);
    let label = scene.iter().find(|p| p.role == WaveRole::EdgeLabel && !p.text.is_empty()).unwrap();
    let e = hit(label.anchor);
    assert_eq!((e.kind, e.edge), (WaveHitKind::EdgeLabel, Some(0)));
    assert!(edge_label_rect(&d, &l, 0, &st).is_some_and(|r| r.contains(label.anchor)));
    let r = cell_rect(&l, 1, 2, 1).unwrap();
    assert!((r.x0 - l.cell_x0(1, 1)).abs() < 1e-9 && (r.x1 - l.cell_x1(1, 2)).abs() < 1e-9);
    assert_eq!((r.y0, r.y1), (g.top, g.bottom));
}

/// An edge label the renderer moved off the bus values is hit where it is drawn; the bus cells
/// under the edge's midpoint stay cells.
#[test]
fn moved_edge_labels_are_hit_where_drawn() {
    let d = parsed(
        "{signal:[{name:'addr', wave:'x=.=.=.x', data:['A0','A1','A2'], node:'.a.b.c'}],\
         edge:['a<->c address phase']}",
    );
    let st = WaveStyle::default();
    let size = natural_wave_size(&d, &st);
    let l = layout_wave(&d, Rect::from_origin_size(Point::ZERO, size), &st);
    let scene = build_wave_scene(&d, &l, &st);
    let label = scene.iter().find(|p| p.role == WaveRole::EdgeLabel && !p.text.is_empty()).unwrap();
    let mid = wave_edge_geometry(&l, &parse_edge(&d.edge[0])).unwrap().mid;
    assert!((label.anchor.y - mid.y).abs() > 0.1, "the label stays on the bus");
    let hit = |p: Point| wave_hit_test(&d, &l, &st, p, (0.5, 0.8));
    assert_eq!(hit(label.anchor).kind, WaveHitKind::EdgeLabel);
    assert!(!edge_label_rect(&d, &l, 0, &st).unwrap().contains(mid));
    assert_eq!(hit(Point::new(mid.x + l.cycle_w * 0.5, mid.y)).kind, WaveHitKind::Cell);
}
