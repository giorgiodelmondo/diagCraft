//! Connectivity survives the native, lDiagrams and Visio formats.

use crate::{Fx, near, pin_set, pt};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Document, connector_waypoints, is_junction};
use diagcraft_schematic::{NetModel, is_bus};

fn snapshot(doc: &Document, m: &NetModel) -> Vec<String> {
    let mut out: Vec<String> = m
        .nets()
        .iter()
        .map(|n| {
            let pins: Vec<String> = pin_set(doc, n).into_iter().collect();
            format!("{}:{} w{}", n.name, pins.join(","), n.wires.len())
        })
        .collect();
    out.push(format!("buses {}", m.buses().len()));
    out.push(format!("dots {}", m.junction_dots(0).len()));
    out.sort();
    out
}

fn waypoints(doc: &Document) -> Vec<Point> {
    doc.pages[0].shapes.iter().flat_map(connector_waypoints).collect()
}

fn top_left(p: &[Point]) -> Point {
    Point::new(p.iter().map(|p| p.x).fold(f64::MAX, f64::min), p.iter().map(|p| p.y).fold(f64::MAX, f64::min))
}

type RoundTrip = fn(&Document) -> Document;

fn via_diagcraft(d: &Document) -> Document {
    diagcraft_io::diagcraft::read(&diagcraft_io::diagcraft::write(d).unwrap()).unwrap()
}

fn via_ldgt(d: &Document) -> Document {
    diagcraft_io::ldgt::from_json(&diagcraft_io::ldgt::to_json(d)).unwrap()
}

fn via_vsdx(d: &Document) -> Document {
    diagcraft_vsdx::read::read(&diagcraft_vsdx::write::write(d).unwrap().0).unwrap().document
}

#[test]
fn persistence_round_trip() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(120.0, 50.0), Some("R2"));
    let r3 = f.place("electronics:resistor", pt(80.0, 100.0), Some("R3"));
    let g = f.place("electronics:ground", pt(150.0, 100.0), None);
    let lab = f.label("electronics:net_label", "OUT", pt(150.0, 30.0));
    let e1 = f.place("electronics:bus_entry", pt(30.0, 140.0), None);
    let e2 = f.place("electronics:bus_entry", pt(30.0, 160.0), None);
    let w =
        f.wire_full(f.pin_no(r1, "2"), f.pin_no(r2, "1"), &[pt(60.0, 50.0), pt(60.0, 35.0), pt(95.0, 35.0)], false, 0);
    f.wire_onto(f.pin_no(r3, "1"), w, pt(80.0, 35.0));
    f.wire(f.pin_no(r2, "2"), f.pin_end(lab, 0));
    f.wire(f.pin_no(r3, "2"), f.pin_end(g, 0));
    f.wire_full(f.pin_end(e1, 0), f.pin_end(e2, 0), &[], true, 0);

    f.sync();
    let before = snapshot(&f.doc, &f.nets);
    assert!(before.contains(&"GND:R3.2 w1".to_owned()), "{before:?}");
    assert!(before.contains(&"OUT:R2.2 w1".to_owned()));
    assert!(before.contains(&"dots 1".to_owned()));
    assert!(before.contains(&"buses 1".to_owned()));
    let wps_before = waypoints(&f.doc);
    assert_eq!(wps_before.len(), 3);

    let formats: [(&str, RoundTrip); 3] = [("diagcraft", via_diagcraft), ("ldgt", via_ldgt), ("vsdx", via_vsdx)];
    for (name, round_trip) in formats {
        let loaded = round_trip(&f.doc);
        let m2 = NetModel::from_document(&loaded);
        assert_eq!(snapshot(&loaded, &m2), before, "{name}");
        let wps = waypoints(&loaded);
        assert_eq!(wps.len(), wps_before.len(), "{name}");
        assert!(near(top_left(&wps), top_left(&wps_before), 1e-6), "{name}");
        let shapes = &loaded.pages[0].shapes;
        assert_eq!(shapes.iter().filter(|s| is_junction(s)).count(), 1, "{name}");
        assert_eq!(shapes.iter().filter(|s| is_bus(s)).count(), 1, "{name}");
    }
}
