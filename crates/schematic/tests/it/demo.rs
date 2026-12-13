//! The demo schematic of lDiagrams' tests, built in code (end-to-end check): an inverting op-amp
//! low-pass filter with power ports, T-junctions, an IN / OUT net label pair to a connector, and a
//! D[0..3] bus to a header.

use crate::{Fx, is_orthogonal, pin_set, pt, set};
use diagcraft_model::kurbo::Vec2;
use diagcraft_model::{ShapeId, names};
use diagcraft_routing::{RouteCache, RouterOptions};
use diagcraft_schematic::{Severity, bom_csv, kicad_netlist, spice_netlist};

fn flip(f: &mut Fx, id: ShapeId) {
    f.s_mut(id).set_value(names::FLIP_X, 1);
}

fn header(f: &mut Fx, pins: usize, at: diagcraft_model::kurbo::Point, reference: &str) -> ShapeId {
    f.place(&format!("electronics:header_1x{pins:02}"), at, Some(reference))
}

struct Demo {
    f: Fx,
    u1: ShapeId,
    p_inv: usize,
}

/// The op-amp stage.
fn op_amp_stage(f: &mut Fx) -> (ShapeId, usize) {
    let u1 = f.place("electronics:opamp_supply", pt(150.0, 95.0), Some("U1"));
    let (p_out, p_inv, p_non) = (f.pin(u1, "1"), f.pin(u1, "2"), f.pin(u1, "3"));
    let (p_vm, p_vp) = (f.pin(u1, "4"), f.pin(u1, "5"));
    let inv = f.cp(u1, p_inv);
    let out = f.cp(u1, p_out);
    let r1 = f.place("electronics:resistor", pt(inv.x - 30.0, inv.y), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(150.0, 50.0), Some("R2"));
    let c1 = f.place("electronics:capacitor", pt(150.0, 35.0), Some("C1"));
    f.s_mut(r2).set_value(diagcraft_schematic::cells::VALUE, "47k");
    f.s_mut(r2).text = "R2\n47k".into();
    f.s_mut(c1).set_value(diagcraft_schematic::cells::VALUE, "2n2");
    f.s_mut(c1).text = "C1\n2n2".into();
    let vp = f.place("electronics:p12v", pt(0.0, 0.0), None);
    let to = f.cp(u1, p_vp) - Vec2::new(0.0, 8.0);
    f.move_pin_to(vp, 0, to);
    let vm = f.place("electronics:vee", pt(0.0, 0.0), None);
    f.s_mut(vm).text = "-12V".into();
    let to = f.cp(u1, p_vm) + Vec2::new(0.0, 8.0);
    f.move_pin_to(vm, 0, to);
    let g1 = f.place("electronics:ground", pt(0.0, 0.0), None);
    let to = f.cp(u1, p_non) + Vec2::new(-12.0, 12.0);
    f.move_pin_to(g1, 0, to);

    let in_l = f.label("electronics:net_label", "IN", pt(0.0, 0.0));
    flip(f, in_l);
    let to = f.cp(r1, f.pin(r1, "1")) - Vec2::new(12.0, 0.0);
    f.move_pin_to(in_l, 0, to);
    let out_l = f.label("electronics:net_label", "OUT", pt(0.0, 0.0));
    f.move_pin_to(out_l, 0, out + Vec2::new(30.0, 0.0));

    let w_in = f.wire(f.pin_no(r1, "2"), f.pin_end(u1, p_inv));
    f.wire(f.pin_end(in_l, 0), f.pin_no(r1, "1"));
    let w_out = f.wire(f.pin_end(u1, p_out), f.pin_end(out_l, 0));
    let (xl, xr) = (inv.x - 12.0, out.x + 12.0);
    let y_fb = f.cp(r2, 0).y;
    // Feedback network: T-junctions on the input and output wires, C1 joins the R2 branches.
    let fb_l = f.wire_onto(f.pin_no(r2, "1"), w_in, pt(xl, inv.y));
    let fb_r = f.wire_onto(f.pin_no(r2, "2"), w_out, pt(xr, out.y));
    f.wire_onto(f.pin_no(c1, "1"), fb_l, pt(xl, y_fb));
    f.wire_onto(f.pin_no(c1, "2"), fb_r, pt(xr, y_fb));
    let corner = pt(f.cp(g1, 0).x, f.cp(u1, p_non).y);
    f.wire_full(f.pin_end(u1, p_non), f.pin_end(g1, 0), &[corner], false, 0);
    f.wire(f.pin_end(u1, p_vp), f.pin_end(vp, 0));
    f.wire(f.pin_end(u1, p_vm), f.pin_end(vm, 0));
    (u1, p_inv)
}

/// Connector J1: IN / OUT / GND (partners of the label pair).
fn connector(f: &mut Fx) {
    let j1 = header(f, 3, pt(265.0, 70.0), "J1");
    let in_l2 = f.label("electronics:net_label", "IN", pt(0.0, 0.0));
    flip(f, in_l2);
    let to = f.cp(j1, 0) - Vec2::new(10.0, 0.0);
    f.move_pin_to(in_l2, 0, to);
    let out_l2 = f.label("electronics:net_label", "OUT", pt(0.0, 0.0));
    flip(f, out_l2);
    let to = f.cp(j1, 1) - Vec2::new(10.0, 0.0);
    f.move_pin_to(out_l2, 0, to);
    let g2 = f.place("electronics:ground", pt(0.0, 0.0), None);
    let to = f.cp(j1, 2) + Vec2::new(-10.0, 8.0);
    f.move_pin_to(g2, 0, to);
    f.wire(f.pin_end(in_l2, 0), f.pin_end(j1, 0));
    f.wire(f.pin_end(out_l2, 0), f.pin_end(j1, 1));
    f.wire(f.pin_end(g2, 0), f.pin_end(j1, 2));
}

/// D[0..3] bus from header J2 (labels on its pins) to header J3 through bus entries.
fn bus(f: &mut Fx) {
    let j2 = header(f, 4, pt(40.0, 165.0), "J2");
    let j3 = header(f, 4, pt(265.0, 165.0), "J3");
    let bus_x = 215.0;
    let mut prev: Option<ShapeId> = None;
    let mut top: Option<ShapeId> = None;
    for k in 0..4 {
        let name = format!("D{k}");
        let a = f.label("electronics:net_label", &name, pt(0.0, 0.0));
        if f.cp(j2, k).x < f.s(j2).pin().x {
            flip(f, a);
        }
        let to = f.cp(j2, k);
        f.move_pin_to(a, 0, to);
        let b = f.label("electronics:net_label", &name, pt(0.0, 0.0));
        if f.cp(j3, k).x < f.s(j3).pin().x {
            flip(f, b);
        }
        let to = f.cp(j3, k);
        f.move_pin_to(b, 0, to);
        let e = f.place("electronics:bus_entry", pt(0.0, 0.0), None);
        let to = pt(bus_x + 2.54, f.cp(j3, k).y);
        f.move_pin_to(e, 1, to);
        f.wire(f.pin_end(e, 1), f.pin_end(j3, k));
        if let Some(p) = prev {
            f.wire_full(f.pin_end(p, 0), f.pin_end(e, 0), &[], true, 0);
        }
        top.get_or_insert(e);
        prev = Some(e);
    }
    let top = top.unwrap();
    let bus_label = f.label("electronics:net_label", "D[0..3]", pt(0.0, 0.0));
    flip(f, bus_label);
    let to = f.cp(top, 0) - Vec2::new(0.0, 12.0);
    f.move_pin_to(bus_label, 0, to);
    f.wire_full(f.pin_end(bus_label, 0), f.pin_end(top, 0), &[], true, 0);
}

fn build() -> Demo {
    let mut f = Fx::new();
    let (u1, p_inv) = op_amp_stage(&mut f);
    connector(&mut f);
    bus(&mut f);
    f.sync();
    Demo { f, u1, p_inv }
}

#[test]
fn demo_schematic() {
    let Demo { f, u1, p_inv } = build();
    let (doc, nets) = (&f.doc, &f.nets);
    let net = |name: &str| pin_set(doc, nets.net(name).unwrap_or_else(|| panic!("no net {name}")));
    assert_eq!(net("OUT"), set(&["U1.1", "R2.2", "C1.2", "J1.2"]));
    assert_eq!(net("IN"), set(&["R1.1", "J1.1"]));
    assert_eq!(net("GND"), set(&["U1.3", "J1.3"]));
    assert_eq!(net("+12V"), set(&["U1.5"]));
    let sum = nets.net_of_pin(0, u1, p_inv).unwrap();
    assert_eq!(pin_set(doc, sum), set(&["U1.2", "R1.2", "R2.1", "C1.1"]));
    assert_eq!(nets.buses().len(), 1);
    assert_eq!(nets.buses()[0].name, "D[0..3]");
    for k in 1..=4 {
        let d = nets.net(&format!("D{}", k - 1)).unwrap();
        assert!(d.bus_member);
        assert_eq!(pin_set(doc, d), set(&[&format!("J2.{k}"), &format!("J3.{k}")]));
    }
    assert_eq!(nets.junction_dots(0).len(), 4);
    for e in nets.erc(doc) {
        assert_ne!(e.severity, Severity::Error, "{}", e.message);
    }
    let mut cache = RouteCache::new(RouterOptions::default());
    cache.update(&doc.pages[0]);
    for s in doc.pages[0].shapes.iter().filter(|s| s.is_connector()) {
        assert!(is_orthogonal(&cache.route(s.id).unwrap().points));
    }
}

/// The demo built here exports the same netlists and BOM as lDiagrams' own demo (component ids and
/// the order of components on the page differ, so the KiCad time stamps are masked).
#[test]
fn demo_matches_ldiagrams_output() {
    let Demo { f, .. } = build();
    let golden = |name: &str| std::fs::read_to_string(crate::data_dir().join(name)).unwrap().replace('\r', "");
    let mask = crate::golden::mask_tstamps;
    assert_eq!(mask(&kicad_netlist(&f.doc, &f.nets, "demo.ldgt")), mask(&golden("demo.net")));
    assert_eq!(spice_netlist(&f.doc, &f.nets, "demo"), golden("demo.cir"));
    assert_eq!(bom_csv(&f.doc), golden("demo-bom.csv"));
    assert!(f.nets.erc(&f.doc).is_empty());
}
