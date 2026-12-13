//! Reference designator annotation.

use crate::{Fx, pt};
use diagcraft_library::cells as lib_cells;
use diagcraft_schematic::{AnnotateOptions, annotate, duplicate_ref_des, ref_des_less, ref_des_number, ref_des_prefix};

#[test]
fn ref_des_parts() {
    assert_eq!(ref_des_prefix("R12"), "R");
    assert_eq!(ref_des_prefix("R?"), "R");
    assert_eq!(ref_des_prefix("U3A"), "U");
    assert_eq!(ref_des_prefix(" #PWR01 "), "#PWR");
    assert_eq!(ref_des_prefix("12"), "");
    assert_eq!(ref_des_number("R12"), 12);
    assert_eq!(ref_des_number("R?"), 0);
    assert_eq!(ref_des_number("U3A"), 3);
    assert!(ref_des_less("R2", "R10"));
    assert!(ref_des_less("C9", "R1"));
    assert!(!ref_des_less("R10", "R2"));
}

#[test]
fn annotate_ordering() {
    let mut f = Fx::new();
    let a = f.place("electronics:resistor", pt(100.0, 20.0), Some("R?")); // row 1, right
    let b = f.place("electronics:resistor", pt(30.0, 20.0), Some("R?")); // row 1, left
    let c = f.place("electronics:resistor", pt(60.0, 80.0), Some("R?")); // row 2
    let u = f.place("electronics:opamp", pt(150.0, 80.0), Some("U?"));
    let d = f.place("electronics:capacitor", pt(60.0, 120.0), Some("C7"));
    let text_before = f.s(b).text.clone();
    assert!(text_before.starts_with("R?"));
    let before = f.doc.clone();
    let r = |f: &Fx, id| f.s(id).text_value(lib_cells::REF_DES);

    assert_eq!(annotate(&mut f.doc, AnnotateOptions::default()), 4);
    assert_eq!(r(&f, b), "R1");
    assert_eq!(r(&f, a), "R2");
    assert_eq!(r(&f, c), "R3");
    assert_eq!(r(&f, u), "U1");
    assert_eq!(r(&f, d), "C7"); // kept
    assert!(f.s(b).text.starts_with("R1\n"));

    // Keep existing: a new R? and a duplicate R2 get the lowest free numbers.
    let e = f.place("electronics:resistor", pt(10.0, 5.0), Some("R?"));
    let g = f.place("electronics:resistor", pt(200.0, 150.0), Some("R2"));
    assert_eq!(annotate(&mut f.doc, AnnotateOptions::default()), 2);
    assert_eq!(r(&f, e), "R4");
    assert_eq!(r(&f, a), "R2");
    assert_eq!(r(&f, g), "R5");
    assert!(duplicate_ref_des(&f.doc).is_empty());

    // Renumber all: reading order.
    let all = AnnotateOptions { keep_existing: false };
    annotate(&mut f.doc, all);
    assert_eq!(r(&f, e), "R1");
    assert_eq!(r(&f, b), "R2");
    assert_eq!(r(&f, a), "R3");
    assert_eq!(r(&f, c), "R4");
    assert_eq!(r(&f, g), "R5");
    assert_eq!(r(&f, d), "C1");
    assert_eq!(annotate(&mut f.doc, all), 0); // nothing left to do

    // The editor's undo restores the snapshot.
    f.doc = before;
    assert_eq!(r(&f, b), "R?");
    assert_eq!(f.s(b).text, text_before);
}

#[test]
fn annotate_skips_ports_and_hash_prefixes() {
    let mut f = Fx::new();
    let g = f.place("electronics:ground", pt(10.0, 10.0), None);
    f.s_mut(g).set_value(lib_cells::REF_DES, "#PWR?");
    let r = f.place("electronics:resistor", pt(50.0, 10.0), Some("R?"));
    assert_eq!(annotate(&mut f.doc, AnnotateOptions::default()), 1);
    assert_eq!(f.s(g).text_value(lib_cells::REF_DES), "#PWR?");
    assert_eq!(f.s(r).text_value(lib_cells::REF_DES), "R1");
}

#[test]
fn duplicates_across_pages() {
    let mut f = Fx::new();
    f.doc.add_page();
    f.place("electronics:resistor", pt(10.0, 10.0), Some("R10"));
    f.place_on("electronics:resistor", pt(10.0, 10.0), Some("R10"), 1);
    f.place("electronics:resistor", pt(40.0, 10.0), Some("R2"));
    f.place_on("electronics:resistor", pt(40.0, 10.0), Some("R2"), 1);
    f.place_on("electronics:resistor", pt(70.0, 10.0), Some("R?"), 1);
    f.place("electronics:resistor", pt(70.0, 10.0), Some("R?"));
    assert_eq!(duplicate_ref_des(&f.doc), vec!["R2".to_owned(), "R10".to_owned()]);
}
