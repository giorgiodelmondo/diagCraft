//! Net building: pins, ports, labels, power, buses, junction dots, automatic names, ERC.

use crate::{Fx, count_role, free_end, pin_set, pt, set};
use diagcraft_library::cells as lib_cells;
use diagcraft_model::kurbo::Vec2;
use diagcraft_model::names;
use diagcraft_routing::{RouteCache, RouterOptions};
use diagcraft_schematic::{BUS_WEIGHT, NetModel, Role, Severity, cells, duplicate_ref_des, label_name, net_role};

#[test]
fn nets_from_pins_and_ports() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(50.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(90.0, 50.0), Some("R2"));
    let gnd = f.place("electronics:ground", pt(120.0, 80.0), None);
    assert_eq!(net_role(f.s(gnd)), Role::Power);
    assert_eq!(f.s(gnd).text_value(names::NET_ROLE), "power");
    let w1 = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    f.wire(f.pin_no(r2, "2"), f.pin_end(gnd, 0));

    f.sync();
    let nets = &f.nets;
    let mid = nets.net_of_wire(0, w1).unwrap();
    assert_eq!(mid.name, "N$1");
    assert!(!mid.named);
    assert_eq!(pin_set(&f.doc, mid), set(&["R1.2", "R2.1"]));
    assert_eq!(nets.net_of_pin(0, r1, f.pin(r1, "2")), Some(mid));

    let g = nets.net("GND").unwrap();
    assert!(g.named && g.global);
    assert_eq!(pin_set(&f.doc, g), set(&["R2.2"]));
    assert_eq!(nets.net_of_shape(0, gnd), Some(g));
    // R1.1 is unconnected.
    assert_eq!(nets.unconnected_pins().len(), 1);
    assert_eq!(nets.unconnected_pins()[0].shape, r1);
    assert!(nets.junction_dots(0).is_empty());
}

#[test]
fn no_dot_at_four_way_crossing() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(30.0, 60.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(130.0, 60.0), Some("R2"));
    let r3 = f.place("electronics:resistor", pt(80.0, 20.0), Some("R3"));
    let r4 = f.place("electronics:resistor", pt(80.0, 110.0), Some("R4"));
    f.s_mut(r3).set_value(names::ANGLE, 90.0);
    f.s_mut(r4).set_value(names::ANGLE, 90.0);
    let h = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    let bottom3 = if f.cp(r3, 0).y > f.cp(r3, 1).y { 0 } else { 1 };
    let top4 = if f.cp(r4, 0).y < f.cp(r4, 1).y { 0 } else { 1 };
    let v = f.wire(f.pin_end(r3, bottom3), f.pin_end(r4, top4));

    f.sync();
    let nets = &f.nets;
    assert_ne!(nets.net_of_wire(0, h), nets.net_of_wire(0, v));
    assert!(nets.junction_dots(0).is_empty());
    assert_eq!(count_role(f.pg(0), Role::Junction), 0);
    // The crossing is drawn with a jump (default router setting), never a dot.
    let mut cache = RouteCache::new(RouterOptions::default());
    cache.update(f.pg(0));
    let jumps = |c: &RouteCache| c.route(h).unwrap().jumps.len() + c.route(v).unwrap().jumps.len();
    assert_eq!(jumps(&cache), 1);
    cache.set_options(RouterOptions { jumps: false, ..RouterOptions::default() });
    cache.update(f.pg(0));
    assert_eq!(jumps(&cache), 0);
}

#[test]
fn labels_and_global_power() {
    let mut f = Fx::new();
    f.doc.add_page();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(140.0, 120.0), Some("R2"));
    let l1 = f.label("electronics:net_label", "SIG", pt(70.0, 30.0));
    let l2 = f.label("electronics:net_label", "SIG", pt(170.0, 100.0));
    assert_eq!(net_role(f.s(l1)), Role::Label);
    assert_eq!(label_name(f.s(l1)), "SIG");
    f.wire(f.pin_no(r1, "2"), f.pin_end(l1, 0));
    f.wire(f.pin_no(r2, "2"), f.pin_end(l2, 0));
    f.sync();
    let sig = f.nets.net("SIG").unwrap();
    assert!(sig.named && !sig.global);
    assert_eq!(pin_set(&f.doc, sig), set(&["R1.2", "R2.2"]));

    // Labels are local to a page while power ports join across pages.
    let r3 = f.place_on("electronics:resistor", pt(40.0, 50.0), Some("R3"), 1);
    let g1 = f.place("electronics:ground", pt(80.0, 80.0), None);
    let g2 = f.place_on("electronics:ground", pt(80.0, 80.0), None, 1);
    f.wire(f.pin_no(r1, "1"), f.pin_end(g1, 0));
    f.wire_full(f.pin_no(r3, "1"), f.pin_end(g2, 0), &[], false, 1);
    f.sync();
    let gnd = f.nets.net("GND").unwrap();
    assert!(gnd.global);
    assert_eq!(pin_set(&f.doc, gnd), set(&["R1.1", "R3.1"]));

    let l3 = f.label_on("electronics:net_label", "LOCAL", pt(90.0, 30.0), 1);
    f.wire_full(f.pin_no(r3, "2"), f.pin_end(l3, 0), &[], false, 1);
    f.sync();
    let local = f.nets.net("LOCAL").unwrap();
    assert_eq!(pin_set(&f.doc, local), set(&["R3.2"]));

    // A power port placed directly on a pin (coinciding pins, no wire) joins it.
    let v5 = f.place("electronics:p5v", pt(0.0, 0.0), None);
    let r2p1 = f.cp(r2, f.pin(r2, "1"));
    f.move_pin_to(v5, 0, r2p1);
    f.sync();
    let p5 = f.nets.net("+5V").unwrap();
    assert_eq!(pin_set(&f.doc, p5), set(&["R2.1"]));

    // Shorting two power nets is an ERC error.
    f.wire(f.pin_no(r2, "1"), f.pin_end(g1, 0));
    f.sync();
    let erc = f.nets.erc(&f.doc);
    let shorted: Vec<_> = erc.iter().filter(|e| e.code == "shorted-power").collect();
    assert!(!shorted.is_empty());
    for e in shorted {
        assert_eq!(e.severity, Severity::Error);
        assert!(e.message.contains("+5V") && e.message.contains("GND"), "{}", e.message);
    }
    assert_eq!(f.nets.net_of_pin(0, r2, f.pin(r2, "1")).unwrap().name, "+5V"); // first power name
}

#[test]
fn no_connect_and_erc() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(100.0, 50.0), Some("R2"));
    let nc = f.place("electronics:no_connect", pt(0.0, 0.0), None);
    assert_eq!(net_role(f.s(nc)), Role::NoConnect);
    let r1p1 = f.cp(r1, f.pin(r1, "1"));
    f.move_pin_to(nc, 0, r1p1);
    f.wire(f.pin_no(r1, "2"), free_end(pt(70.0, 80.0)));

    f.sync();
    let erc = f.nets.erc(&f.doc);
    let codes: Vec<&str> = erc.iter().map(|e| e.code).collect();
    // R1.1 carries a no-connect marker: not reported. R2's pins are unconnected.
    assert_eq!(codes.iter().filter(|c| **c == "unconnected-pin").count(), 2);
    assert!(erc.iter().all(|e| !e.message.contains("R1.1")));
    assert!(codes.contains(&"single-pin-net"));
    assert!(codes.contains(&"dangling-wire"));
    // The issues carry the shapes to select.
    let unconnected = erc.iter().find(|e| e.code == "unconnected-pin").unwrap();
    assert_eq!(unconnected.shapes, vec![r2]);
    assert!(unconnected.pos.is_some());

    // Duplicate designators.
    f.s_mut(r2).set_value(lib_cells::REF_DES, "R1");
    f.sync();
    let erc = f.nets.erc(&f.doc);
    let dup = erc.iter().find(|e| e.code == "duplicate-refdes").unwrap();
    assert_eq!(dup.severity, Severity::Error);
    assert_eq!(erc[0].severity, Severity::Error); // errors first
    assert_eq!(dup.shapes.len(), 2);
    assert_eq!(duplicate_ref_des(&f.doc), vec!["R1".to_owned()]);
}

#[test]
fn bus_member_resolution() {
    let mut f = Fx::new();
    let e1 = f.place("electronics:bus_entry", pt(60.0, 40.0), None);
    let e2 = f.place("electronics:bus_entry", pt(60.0, 60.0), None);
    assert_eq!(net_role(f.s(e1)), Role::BusEntry);
    let bus_label = f.label("electronics:net_label", "D[0..3]", pt(80.0, 20.0));
    // Bus: label -> entry 1 -> entry 2 (bus pins = pin 0).
    let b1 = f.wire_full(f.pin_end(bus_label, 0), f.pin_end(e1, 0), &[], true, 0);
    let b2 = f.wire_full(f.pin_end(e1, 0), f.pin_end(e2, 0), &[], true, 0);
    assert_eq!(f.s(b1).number(cells::BUS), 1.0);
    assert_eq!(f.s(b1).line_weight(), BUS_WEIGHT);

    let j1 = f.place("electronics:header_1x02", pt(140.0, 50.0), Some("J1"));
    let d1 = f.label("electronics:net_label", "D1", pt(100.0, 45.0));
    let d7 = f.label("electronics:net_label", "D7", pt(100.0, 70.0));
    f.wire(f.pin_end(e1, 1), f.pin_end(d1, 0));
    f.wire(f.pin_end(e2, 1), f.pin_end(d7, 0));
    // Elsewhere, a header pin with a D1 label joins the bus member net by name.
    let d1b = f.label("electronics:net_label", "D1", pt(160.0, 20.0));
    f.wire(f.pin_end(j1, 0), f.pin_end(d1b, 0));

    f.sync();
    let nets = &f.nets;
    assert_eq!(nets.buses().len(), 1);
    let bus = &nets.buses()[0];
    assert_eq!(bus.name, "D[0..3]");
    assert_eq!(bus.members.len(), 4);
    assert_eq!(bus.entries.len(), 2);
    assert_eq!(bus.wires.len(), 2);
    assert_eq!(nets.bus_of_wire(0, b2), Some(bus));
    assert!(nets.net_of_wire(0, b1).is_none()); // a bus is not a net

    let m1 = nets.net("D1").unwrap();
    assert_eq!(m1.bus, "D[0..3]");
    assert!(m1.bus_member);
    assert_eq!(pin_set(&f.doc, m1), set(&["J1.1"]));
    assert!(bus.member_nets.contains(&m1.index));
    let m7 = nets.net("D7").unwrap();
    assert!(!m7.bus_member);
    let codes: Vec<&str> = f.nets.erc(&f.doc).iter().map(|e| e.code).collect();
    assert!(codes.contains(&"bus-member"));
    assert!(!codes.contains(&"bus-unnamed"));
}

#[test]
fn auto_names_stable() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(100.0, 50.0), Some("R2"));
    let r3 = f.place("electronics:resistor", pt(40.0, 100.0), Some("R3"));
    let r4 = f.place("electronics:resistor", pt(100.0, 100.0), Some("R4"));
    let wb = f.wire(f.pin_no(r3, "2"), f.pin_no(r4, "1"));
    f.sync();
    let lower = f.nets.net_of_wire(0, wb).unwrap().name.clone();
    assert_eq!(lower, "N$1");
    // A new net above (earlier in reading order) does not steal the existing name.
    let wa = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    f.sync();
    assert_eq!(f.nets.net_of_wire(0, wb).unwrap().name, lower);
    f.sync();
    assert_eq!(f.nets.net_of_wire(0, wa).unwrap().name, "N$2");
    // Moving parts keeps names; extending a net keeps its name.
    f.move_by(&[r1], Vec2::new(0.0, 80.0));
    f.sync();
    assert_eq!(f.nets.net_of_wire(0, wb).unwrap().name, lower);
    f.wire(f.pin_no(r4, "2"), f.pin_no(r2, "2"));
    f.sync();
    assert_eq!(f.nets.net_of_wire(0, wa).unwrap().name, "N$2");
    // Hints persist names into a fresh model (e.g. after loading the file).
    f.s_mut(wa).set_value(cells::NET_HINT, "N$7");
    let fresh = NetModel::from_document(&f.doc);
    assert_eq!(fresh.net_of_wire(0, wa).unwrap().name, "N$7");
}

#[test]
fn update_is_incremental() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(100.0, 50.0), Some("R2"));
    f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    assert!(f.nets.update(&f.doc));
    let rev = f.nets.revision();
    // Nothing changed, or only a non-topological cell: no rebuild.
    assert!(!f.nets.update(&f.doc));
    f.s_mut(r1).set_value(names::FILL_FOREGND, "#ff0000");
    assert!(!f.nets.update(&f.doc));
    assert_eq!(f.nets.revision(), rev);
    // Moving a glued component moves its pins: rebuild.
    f.move_by(&[r2], Vec2::new(5.0, 0.0));
    assert!(f.nets.update(&f.doc));
    assert_eq!(f.nets.revision(), rev + 1);
}

#[test]
fn highlight_and_panel_helpers() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(100.0, 50.0), Some("R2"));
    let lab = f.label("electronics:net_label", "OUT", pt(130.0, 30.0));
    let w = f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    f.wire(f.pin_no(r2, "2"), f.pin_end(lab, 0));
    f.sync();
    let nets = &f.nets;
    let page = &f.doc.pages[0];
    let mid = nets.net_of_wire(0, w).unwrap();
    let out = nets.net("OUT").unwrap();

    use diagcraft_schematic::Highlight;
    assert_eq!(nets.highlight_of_selection(0, f.s(w)), Highlight::Net(mid.index));
    assert_eq!(nets.highlight_of_selection(0, f.s(lab)), Highlight::Net(out.index));
    assert_eq!(nets.highlight_of_selection(0, f.s(r1)), Highlight::None);
    let p = f.cp(r2, f.pin(r2, "2"));
    assert_eq!(nets.highlight_of_shape(0, f.s(r2), p, 0.5), Highlight::Net(out.index));
    let mut cache = RouteCache::new(RouterOptions::default());
    cache.update(page);
    let route_of = |s: &diagcraft_model::Shape| cache.points(page, s);
    let wire_route = cache.route(w).unwrap().points.clone();
    let on_wire = wire_route[0].midpoint(wire_route[1]);
    assert_eq!(nets.highlight_at(0, page, on_wire, 0.5, &route_of), Highlight::Net(mid.index));
    assert_eq!(nets.highlight_at(0, page, pt(250.0, 190.0), 0.5, &route_of), Highlight::None);

    let items = nets.highlight_items(0, page, Highlight::Net(out.index));
    assert_eq!(items.ports, vec![lab]);
    assert_eq!(items.pins.len(), 1);
    assert_eq!(items.wires.len(), 1);
    assert_eq!(mid.pin_labels(&f.doc), vec!["R1.2".to_owned(), "R2.1".to_owned()]);
    assert_eq!(mid.select_target(), (0, vec![w]));
}

#[test]
fn a_line_between_plain_shapes_is_no_net() {
    use diagcraft_schematic::Highlight;
    let mut f = Fx::new();
    let w = f.wire(free_end(pt(20.0, 20.0)), free_end(pt(60.0, 20.0)));
    f.sync();
    let net = f.nets.net_of_wire(0, w).unwrap();
    assert!(!net.is_electrical());
    assert_eq!(f.nets.highlight_of_selection(0, f.s(w)), Highlight::None);
}
