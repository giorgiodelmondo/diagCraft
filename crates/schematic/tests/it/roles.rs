//! Roles, label names, pin metadata, bus names.

use diagcraft_model::kurbo::Point;
use diagcraft_model::{ConnectionPoint, Shape, ShapeKind, names};
use diagcraft_schematic::{Role, cells, expand_bus_name, label_name, net_role, pin_info};

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn bus_names() {
    assert_eq!(expand_bus_name("D[0..3]"), v(&["D0", "D1", "D2", "D3"]));
    assert_eq!(expand_bus_name("A[2..0]"), v(&["A2", "A1", "A0"]));
    assert_eq!(expand_bus_name("{SDA SCL}"), v(&["SDA", "SCL"]));
    assert_eq!(expand_bus_name("{SDA,SCL, CLK}"), v(&["SDA", "SCL", "CLK"]));
    // A range anywhere wins over a group (as in lDiagrams: the range pattern is tried first).
    assert_eq!(expand_bus_name("{SDA D[1..2]}"), v(&["{SDA D1}", "{SDA D2}"]));
    assert_eq!(expand_bus_name(" A[1 .. 2]_N "), v(&["A1_N", "A2_N"]));
    assert_eq!(expand_bus_name("X[1..2][3..4]"), v(&["X[1..2]3", "X[1..2]4"]));
    assert_eq!(expand_bus_name("CLK"), v(&["CLK"]));
    assert_eq!(expand_bus_name("D[0..9999]"), v(&["D[0..9999]"]));
    assert!(expand_bus_name("  ").is_empty());
}

#[test]
fn roles_and_names() {
    let mut s = Shape::new(ShapeKind::Path);
    assert_eq!(net_role(&s), Role::None);
    s.set_value(names::NET_ROLE, "busentry");
    assert_eq!(net_role(&s), Role::BusEntry);
    for r in [Role::Junction, Role::Label, Role::Power, Role::NoConnect, Role::BusEntry, Role::Flag] {
        assert_eq!(Role::from_name(r.name()), r);
    }
    // Older files: derived from the symbol id.
    let mut old = Shape::new(ShapeKind::Path);
    old.set_value(cells::SYMBOL, "electronics:net_label");
    assert_eq!(net_role(&old), Role::Label);
    old.set_value(cells::SYMBOL, "electronics:p5v");
    old.connections = vec![ConnectionPoint { pos: Point::ZERO, ..ConnectionPoint::default() }];
    old.set_value(cells::PINS, "1|+5V|power_in");
    old.set_value(cells::VALUE, "+5V");
    assert_eq!(net_role(&old), Role::Power);
    assert_eq!(label_name(&old), "+5V");
    old.text = " VCC \nsecond".into();
    assert_eq!(label_name(&old), "VCC");
    let mut wire = Shape::new(ShapeKind::Connector);
    wire.set_value(names::NET_ROLE, "label");
    assert_eq!(net_role(&wire), Role::None);
}

#[test]
fn pin_metadata() {
    let mut s = Shape::new(ShapeKind::Path);
    assert_eq!(pin_info(&s, 2).number, "3");
    s.set_value(cells::PINS, "A1|IN|input;|OUT|output");
    let p0 = pin_info(&s, 0);
    assert_eq!((p0.number.as_str(), p0.name.as_str(), p0.kind.as_str()), ("A1", "IN", "input"));
    let p1 = pin_info(&s, 1);
    assert_eq!((p1.number.as_str(), p1.name.as_str(), p1.kind.as_str()), ("2", "OUT", "output"));
    assert_eq!(pin_info(&s, 5).number, "6");
}
