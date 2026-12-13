//! Netlist and BOM content.

use crate::{Fx, pt};
use diagcraft_library::cells as lib_cells;
use diagcraft_schematic::{bom_csv, components, csv_netlist, kicad_netlist, spice_netlist, write_text_file};

#[test]
fn exports_content() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let r2 = f.place("electronics:resistor", pt(100.0, 50.0), Some("R2"));
    let c1 = f.place("electronics:capacitor", pt(100.0, 90.0), Some("C1"));
    let u1 = f.place("electronics:opamp", pt(160.0, 60.0), Some("U1"));
    let gnd = f.place("electronics:ground", pt(130.0, 120.0), None);
    f.s_mut(r1).set_value("Prop.Footprint", "R_0603");
    f.s_mut(r2).set_value("Prop.Footprint", "R_0603");
    f.s_mut(c1).set_value(lib_cells::VALUE, "100n");
    f.wire(f.pin_no(r1, "2"), f.pin_no(r2, "1"));
    f.wire(f.pin_no(r2, "2"), f.pin_no(c1, "1"));
    f.wire(f.pin_no(c1, "2"), f.pin_end(gnd, 0));
    f.wire(f.pin_no(r2, "2"), f.pin_no(u1, "3"));
    f.sync();
    let (doc, nets) = (&f.doc, &f.nets);

    let kicad = kicad_netlist(doc, nets, "demo.ldgt");
    assert!(kicad.starts_with("(export (version \"E\")"));
    assert!(kicad.contains("(comp (ref \"R1\")\n      (value \"10k\")\n      (footprint \"R_0603\")"), "{kicad}");
    assert!(kicad.contains("(libsource (lib \"electronics\") (part \"opamp\")"));
    assert!(kicad.contains("(name \"GND\")\n      (node (ref \"C1\") (pin \"2\")"), "{kicad}");
    assert!(kicad.contains("(node (ref \"U1\") (pin \"3\")"));
    assert_eq!(kicad.matches("(net (code").count(), 3);

    let spice = spice_netlist(doc, nets, "demo");
    let n1 = &nets.net_of_pin(0, r1, f.pin(r1, "2")).unwrap().name;
    let n2 = &nets.net_of_pin(0, r2, f.pin(r2, "2")).unwrap().name;
    assert!(spice.contains(&format!("\nR1 NC_R1_1 {n1} 10k\n")), "{spice}");
    assert!(spice.contains(&format!("\nR2 {n1} {n2} 10k\n")));
    assert!(spice.contains(&format!("\nC1 {n2} 0 100n\n")));
    assert!(spice.contains("\nXU1 "));
    assert!(spice.trim().ends_with(".end"));

    let csv_net = csv_netlist(doc, nets);
    assert!(csv_net.starts_with("Net,Ref,Pin,PinName,PinType\n"));
    assert!(csv_net.contains("GND,C1,2,"));

    let bom = bom_csv(doc);
    let lines: Vec<&str> = bom.trim().split('\n').collect();
    assert!(lines[0].starts_with("Item,Qty,Reference,Value,Footprint,Symbol"));
    assert!(bom.contains(",2,\"R1, R2\",10k,R_0603,electronics:resistor"), "{bom}");
    assert!(bom.contains(",1,C1,100n,"));
    assert_eq!(lines.len(), 4); // header + R group + C + U

    let dir = std::env::temp_dir().join(format!("diagcraft-schematic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("x.net");
    write_text_file(&path, &kicad).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), kicad);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fields_quoting_and_subcircuits() {
    let mut f = Fx::new();
    let r1 = f.place("electronics:resistor", pt(40.0, 50.0), Some("R1"));
    let j1 = f.place("electronics:header_1x02", pt(100.0, 50.0), Some("J1"));
    f.s_mut(r1).set_value("Prop.MPN", "RC0603,1%");
    f.s_mut(r1).set_value(lib_cells::VALUE, "10 k");
    f.s_mut(r1).set_value("Prop.Description", "Res \"thick\"");
    f.s_mut(j1).set_value(lib_cells::VALUE, "");
    f.sync();
    let comps = components(&f.doc);
    assert_eq!(comps.iter().map(|c| c.reference.as_str()).collect::<Vec<_>>(), ["J1", "R1"]);
    assert_eq!(comps[1].fields.get("MPN").map(String::as_str), Some("RC0603,1%"));
    assert!(!comps[1].fields.contains_key("Description"));

    let kicad = kicad_netlist(&f.doc, &f.nets, "");
    assert!(kicad.contains("(description \"Res \\\"thick\\\"\")"), "{kicad}");
    assert!(kicad.contains("(property (name \"MPN\") (value \"RC0603,1%\"))"));
    let spice = spice_netlist(&f.doc, &f.nets, "");
    assert!(spice.starts_with("* netlist\n"));
    assert!(spice.contains("\nR1 NC_R1_1 NC_R1_2 {10 k}\n"), "{spice}");
    assert!(spice.contains("\nXJ1 NC_J1_1 NC_J1_2 header_1x02\n"), "{spice}");
    let bom = bom_csv(&f.doc);
    assert!(bom.starts_with("Item,Qty,Reference,Value,Footprint,Symbol,MPN\n"), "{bom}");
    assert!(bom.contains(",\"RC0603,1%\"\n"), "{bom}");
}
