//! Wires, T-junctions, junction clean-up; rubber-banding and waypoint routing of schematic wires.

use crate::{Fx, count_connectors, count_role, free_end, is_orthogonal, near, pin_set, pt, set};
use diagcraft_model::geom::distance_to_polyline;
use diagcraft_model::kurbo::{Point, Vec2};
use diagcraft_model::{Color, connector_waypoints, is_junction, names};
use diagcraft_routing::{RouteCache, RouterOptions};
use diagcraft_schematic::{
    END_TOLERANCE, NetModel, Role, WIRE_COLOR, WireEnd, WireSpec, add_wire, attach_to_wire, cells, cleanup_junctions,
    make_junction, make_wire, nearest_on_route, net_hint_for, net_role,
};

fn cache_of(f: &Fx) -> RouteCache {
    let mut cache = RouteCache::new(RouterOptions::default());
    cache.update(f.pg(0));
    cache
}

#[test]
fn wire_and_junction_shapes() {
    let w = make_wire(false);
    assert!(w.is_connector());
    assert_eq!(w.number(cells::WIRE), 1.0);
    assert!(!w.has_cell(cells::BUS));
    assert_eq!(w.number(names::END_ARROW), 0.0);
    assert_eq!(w.line_color(), WIRE_COLOR);
    let b = make_wire(true);
    assert_eq!(b.number(cells::BUS), 1.0);
    let j = make_junction(pt(10.0, 20.0), Color::rgb(1, 2, 3));
    assert!(is_junction(&j));
    assert_eq!(net_role(&j), Role::Junction);
    assert!(near(j.connection_point_on_page(0), pt(10.0, 20.0), 1e-9));
    assert_eq!(j.fill_color(), Color::rgb(1, 2, 3));
}

#[test]
fn nearest_on_route_arc() {
    let route = [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)];
    let (p, arc) = nearest_on_route(&route, pt(12.0, 4.0));
    assert!(near(p, pt(10.0, 4.0), 1e-9));
    assert!((arc - 14.0).abs() < 1e-9);
    assert_eq!(nearest_on_route(&[], pt(1.0, 2.0)), (pt(1.0, 2.0), 0.0));
}

#[test]
fn t_junction_auto_creation() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(120.0, 50.0), Some("R2"));
    let r3 = f.place("electronics:resistor", pt(80.0, 90.0), Some("R3"));
    f.s_mut(r3).set_value(names::ANGLE, 90.0); // vertical
    let a = f.cp(r1, f.pin(r1, "2"));
    let b = f.cp(r2, f.pin(r2, "1"));
    assert_eq!(a.y, b.y);
    let w = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    assert_eq!(count_connectors(f.pg(0)), 1);
    let before = f.doc.clone();

    // Drop a wire from R3 onto the middle of the horizontal wire: junction + split.
    let p3 = if f.cp(r3, 0).y < f.cp(r3, 1).y { 0 } else { 1 };
    let branch = f.wire_onto(f.pin_end(r3, p3), w, pt(80.0, a.y + 0.3));
    assert_eq!(count_role(f.pg(0), Role::Junction), 1);
    assert_eq!(count_connectors(f.pg(0)), 3);
    let jid = f.s(branch).ends[1].target.unwrap();
    assert!(is_junction(f.s(jid)));
    assert!(near(f.cp(jid, 0), pt(80.0, a.y), 1e-3));
    assert_eq!(f.pg(0).connectors_glued_to(jid).count(), 3);

    f.sync();
    let n = f.nets.net_of_wire(0, w).unwrap();
    assert_eq!(pin_set(&f.doc, n), set(&["R1.2", "R2.1", &format!("R3.{}", p3 + 1)]));
    assert_eq!(n.wires.len(), 3);
    let dots = f.nets.junction_dots(0);
    assert_eq!(dots.len(), 1);
    assert!(near(dots[0].pos, pt(80.0, a.y), 1e-3));
    assert_eq!(dots[0].color, WIRE_COLOR);
    assert!(f.nets.is_junction_visible(0, jid));

    // The junction is not an obstacle and the T routes meet at it.
    let cache = cache_of(&f);
    for s in f.pg(0).shapes.iter().filter(|s| s.is_connector()) {
        assert!(is_orthogonal(&cache.route(s.id).unwrap().points));
    }
    assert!(near(*cache.route(branch).unwrap().points.last().unwrap(), pt(80.0, a.y), 1e-3));

    // Undo (the editor's snapshot) restores the single wire, redo the T.
    let after = f.doc.clone();
    f.doc = before;
    assert_eq!(count_role(f.pg(0), Role::Junction), 0);
    assert_eq!(count_connectors(f.pg(0)), 1);
    assert_eq!(f.s(w).ends[1].target, Some(r2));
    f.sync();
    assert!(f.nets.junction_dots(0).is_empty());
    f.doc = after;
    f.sync();
    assert_eq!(f.nets.junction_dots(0).len(), 1);

    shared_pin_end(&mut f, r1);
}

/// Dropping onto a wire end that is glued to a pin shares the pin (pin + 2 wires: dot).
fn shared_pin_end(f: &mut Fx, r1: diagcraft_model::ShapeId) {
    let r4 = f.place("electronics:resistor", pt(40.0, 120.0), Some("R4"));
    let r1p1 = f.cp(r1, f.pin(r1, "1"));
    let w2 = f.wire(f.pin_no(r4, "1"), f.pin_no(r1, "1"));
    let w3 = f.wire_onto(f.pin_no(r4, "2"), w2, r1p1);
    assert_eq!(f.s(w3).ends[1].target, Some(r1));
    assert_eq!(count_role(f.pg(0), Role::Junction), 1);
    f.sync();
    assert_eq!(f.nets.junction_dots(0).len(), 2);
}

#[test]
fn attach_to_free_wire_end_makes_junction() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r1p2 = f.cp(r1, f.pin(r1, "2"));
    let w = f.wire(f.pin_no(r1, "2"), free_end(pt(80.0, r1p2.y)));
    let route = vec![r1p2, pt(80.0, r1p2.y)];
    let ep = attach_to_wire(&mut f.doc.pages[0], w, pt(80.0 - END_TOLERANCE / 2.0, r1p2.y), &route);
    let jid = ep.target.unwrap();
    assert!(is_junction(f.s(jid)));
    assert!(near(f.cp(jid, 0), pt(80.0, r1p2.y), 1e-9));
    assert_eq!(f.s(w).ends[1], ep);
    assert_eq!(count_connectors(f.pg(0)), 1); // no split
    // Not a wire: a free end at the point.
    let p = pt(1.0, 2.0);
    assert_eq!(attach_to_wire(&mut f.doc.pages[0], r1, p, &[]), free_end(p));
}

#[test]
fn both_ends_on_the_same_wire() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(140.0, 50.0), Some("R2"));
    let w = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    let y = f.cp(r1, f.pin(r1, "2")).y;
    let spec = WireSpec {
        ends: [
            WireEnd { endpoint: free_end(pt(70.0, y)), on_wire: Some(w), wire_route: Vec::new() },
            WireEnd { endpoint: free_end(pt(110.0, y)), on_wire: Some(w), wire_route: Vec::new() },
        ],
        waypoints: vec![pt(70.0, y + 20.0), pt(110.0, y + 20.0)],
        ..WireSpec::default()
    };
    let id = add_wire(&mut f.doc.pages[0], &spec);
    assert_eq!(count_role(f.pg(0), Role::Junction), 2);
    assert_eq!(count_connectors(f.pg(0)), 4); // three pieces + the new wire
    let [a, b] = f.s(id).ends;
    assert_ne!(a.target, b.target);
    f.sync();
    let n = f.nets.net_of_wire(0, id).unwrap();
    assert_eq!(n.wires.len(), 4);
    assert_eq!(pin_set(&f.doc, n), set(&["R1.2", "R2.1"]));
    assert_eq!(f.nets.junction_dots(0).len(), 2);
}

#[test]
fn net_hints() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(100.0, 50.0), Some("R2"));
    let w = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    f.sync();
    let spec = WireSpec::between(f.pin_no(r2, "1"), free_end(pt(100.0, 90.0)));
    assert_eq!(net_hint_for(&f.nets, 0, &spec).as_deref(), Some("N$1"));
    let onto = WireSpec {
        ends: [WireEnd::default(), WireEnd { on_wire: Some(w), ..WireEnd::default() }],
        ..WireSpec::default()
    };
    assert_eq!(net_hint_for(&f.nets, 0, &onto).as_deref(), Some("N$1"));
    assert_eq!(net_hint_for(&f.nets, 0, &WireSpec { bus: true, ..spec.clone() }), None);
    assert!(WireSpec::between(free_end(pt(1.0, 1.0)), free_end(pt(1.0, 1.0))).is_degenerate());
    assert!(!spec.is_degenerate());
    let mut hinted = spec;
    hinted.net_hint = "N$1".into();
    let id = add_wire(&mut f.doc.pages[0], &hinted);
    assert_eq!(f.s(id).text_value(cells::NET_HINT), "N$1");
}

#[test]
fn rubber_banding_keeps_glue_and_orthogonality() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(110.0, 80.0), Some("R2"));
    let w = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    let ends = f.s(w).ends;
    let mut total = Vec2::ZERO;
    for d in [Vec2::new(12.0, 7.0), Vec2::new(-30.0, 25.0), Vec2::new(5.0, -40.0)] {
        f.move_by(&[r2], d);
        total += d;
        let r = cache_of(&f).route(w).unwrap().points.clone();
        assert!(is_orthogonal(&r));
        assert!(near(r[0], f.cp(r1, f.pin(r1, "2")), 1e-3));
        assert!(near(*r.last().unwrap(), f.cp(r2, f.pin(r2, "1")), 1e-3));
        assert_eq!(f.s(w).ends, ends); // glue untouched
    }
    f.move_by(&[r2], -total);
    assert!(near(f.s(r2).pin(), pt(110.0, 80.0), 1e-9));
}

#[test]
fn waypoint_constrained_routing() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(120.0, 60.0), Some("R2"));
    let p1 = f.cp(r1, f.pin(r1, "2"));
    let wps = vec![pt(70.0, p1.y), pt(70.0, 100.0), pt(100.0, 100.0)];
    let w = f.wire_full(f.pin_no(r1, "2"), f.pin_no(r2, "1"), &wps, false, 0);
    assert_eq!(connector_waypoints(f.s(w)), wps);

    let r = cache_of(&f).route(w).unwrap().points.clone();
    assert!(is_orthogonal(&r));
    let mut prev_arc = -1.0;
    for &wp in &wps {
        assert!(distance_to_polyline(&r, wp) < 1e-6, "{wp:?}");
        let (_, arc) = nearest_on_route(&r, wp);
        assert!(arc > prev_arc);
        prev_arc = arc;
    }
    assert!(r.iter().map(|p| p.y).fold(f64::MIN, f64::max) >= 100.0 - 1e-6);

    // Moving R1 vertically: the straight first leg follows (waypoint 1 shifts in y), the others stay.
    let before = f.doc.clone();
    f.move_by(&[r1], Vec2::new(0.0, 10.0));
    let moved = connector_waypoints(f.s(w));
    assert_eq!(moved.len(), 3);
    assert!(near(moved[0], pt(70.0, p1.y + 10.0), 1e-3));
    assert!(near(moved[1], wps[1], 1e-3));
    let r = cache_of(&f).route(w).unwrap().points.clone();
    assert!(is_orthogonal(&r));
    for &wp in &moved {
        assert!(distance_to_polyline(&r, wp) < 1e-6);
    }
    f.doc = before.clone();

    // Moving both ends together translates every waypoint.
    f.move_by(&[r1, r2], Vec2::new(5.0, 5.0));
    assert!(near(connector_waypoints(f.s(w))[2], wps[2] + Vec2::new(5.0, 5.0), 1e-3));
}

#[test]
fn junction_cleanup_merges_wires() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(120.0, 50.0), Some("R2"));
    let r3 = f.place("electronics:resistor", pt(80.0, 100.0), Some("R3"));
    let wps = vec![pt(60.0, 50.0), pt(60.0, 30.0), pt(100.0, 30.0), pt(100.0, 50.0)];
    let w = f.wire_full(f.pin_no(r1, "2"), f.pin_no(r2, "1"), &wps, false, 0);
    let br = f.wire_onto(f.pin_no(r3, "1"), w, pt(80.0, 30.0));
    assert_eq!(count_connectors(f.pg(0)), 3);
    // The split shared the waypoints between the halves.
    let jid = f.s(br).ends[1].target.unwrap();
    let all: Vec<Point> =
        f.pg(0).shapes.iter().filter(|s| s.is_connector() && s.id != br).flat_map(connector_waypoints).collect();
    assert_eq!(all.len(), 4);

    // Delete the branch, then clean up (the editor does both in one undo step).
    diagcraft_engine::edit::remove_shapes(&mut f.doc.pages[0], &[br]);
    assert!(cleanup_junctions(&mut f.doc.pages[0]));
    assert_eq!(count_connectors(f.pg(0)), 1);
    assert!(f.pg(0).shape(jid).is_none());
    let merged = f.pg(0).shape(w).unwrap();
    assert_eq!(merged.ends[0].target, Some(r1));
    assert_eq!(merged.ends[1].target, Some(r2));
    assert_eq!(connector_waypoints(merged), wps);
    // Nothing left to do.
    assert!(!cleanup_junctions(&mut f.doc.pages[0]));
}

#[test]
fn junction_cleanup_keeps_real_junctions_and_removes_unused() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(120.0, 50.0), Some("R2"));
    let r3 = f.place("electronics:resistor", pt(80.0, 100.0), Some("R3"));
    let w = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    let y = f.cp(r1, f.pin(r1, "2")).y;
    f.wire_onto(f.pin_no(r3, "1"), w, pt(80.0, y));
    assert!(!cleanup_junctions(&mut f.doc.pages[0])); // a real T
    let lone = f.doc.pages[0].insert(make_junction(pt(10.0, 10.0), WIRE_COLOR), None);
    assert!(cleanup_junctions(&mut f.doc.pages[0]));
    assert!(f.pg(0).shape(lone).is_none());
    assert_eq!(count_role(f.pg(0), Role::Junction), 1);
    let _ = NetModel::from_document(&f.doc);
}
