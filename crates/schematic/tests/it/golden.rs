//! Golden checks against lDiagrams' own output: `tests/data/demo.ldgt` and the netlists, BOM and
//! ERC report lDiagrams wrote for it (its `test_schematic` demo, `LD_SCHEMATIC_DEMO_OUT`).

use crate::{data_dir, pin_set, set};
use diagcraft_schematic::{NetModel, bom_csv, csv_netlist, kicad_netlist, spice_netlist};

fn golden(name: &str) -> String {
    // lDiagrams wrote the files in text mode (CRLF on Windows).
    std::fs::read_to_string(data_dir().join(name)).unwrap().replace('\r', "")
}

/// The KiCad netlist with the `tstamps` ids blanked.
pub fn mask_tstamps(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("(tstamps \"") {
        let start = i + "(tstamps \"".len();
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find('"').unwrap_or(rest.len());
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn load() -> (diagcraft_model::Document, NetModel) {
    let bytes = std::fs::read(data_dir().join("demo.ldgt")).unwrap();
    let doc = diagcraft_io::ldgt::read(&bytes).unwrap();
    let nets = NetModel::from_document(&doc);
    (doc, nets)
}

#[test]
fn kicad_netlist_matches_ldiagrams() {
    let (doc, nets) = load();
    assert_eq!(kicad_netlist(&doc, &nets, "demo.ldgt"), golden("demo.net"));
}

#[test]
fn spice_netlist_matches_ldiagrams() {
    let (doc, nets) = load();
    assert_eq!(spice_netlist(&doc, &nets, "demo"), golden("demo.cir"));
}

#[test]
fn bom_matches_ldiagrams() {
    let (doc, _) = load();
    assert_eq!(bom_csv(&doc), golden("demo-bom.csv"));
}

#[test]
fn erc_matches_ldiagrams() {
    let (doc, nets) = load();
    let lines: Vec<String> = nets.erc(&doc).iter().map(|e| format!("{}: {}", e.code, e.message)).collect();
    assert_eq!(lines.join("\n") + "\n", golden("demo-erc.txt"));
}

#[test]
fn nets_of_the_ldiagrams_demo() {
    let (doc, nets) = load();
    let net = |name: &str| pin_set(&doc, nets.net(name).unwrap());
    assert_eq!(net("OUT"), set(&["U1.1", "R2.2", "C1.2", "J1.2"]));
    assert_eq!(net("N$1"), set(&["U1.2", "R1.2", "R2.1", "C1.1"]));
    assert_eq!(nets.junction_dots(0).len(), 4);
    assert_eq!(nets.buses().len(), 1);
    // The CSV netlist lists the same nodes as the KiCad one.
    let csv = csv_netlist(&doc, &nets);
    let kicad = kicad_netlist(&doc, &nets, "");
    assert_eq!(csv.lines().count() - 1, kicad.matches("(node ").count());
}
