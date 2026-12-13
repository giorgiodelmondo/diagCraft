//! Instances compared with lDiagrams: `tests/data/demo.ldgt` was written by lDiagrams'
//! `ldlib demo <libs> <out.ldgt>` (src/library/tool/ldlib.cpp); the same placements are replayed
//! here and every symbol shape must match (cells, text, geometry, connection points).

use crate::catalog;
use diagcraft_library::{Catalog, cells, create_instances};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{CellValue, Document, GeometryRow, Shape, ShapeKind, names};
use serde_json::Map;
use std::path::{Path, PathBuf};

/// lDiagrams and DiagCraft agree to 1e-12 mm on every static symbol; the tolerance leaves room for
/// libm differences between platforms.
const TOL: f64 = 1e-6;

/// (symbol id, centre, angle) in the order of ldlib's demo.
const PLACEMENTS: &[(&str, f64, f64, f64)] = &[
    ("rf:antenna", 22.0, 45.0 - 5.08 - 6.0, 0.0),
    ("rf:limiter", 42.0, 45.0, 0.0),
    ("rf:filter_bp", 62.0, 45.0, 0.0),
    ("rf:lna", 82.0, 45.0, 0.0),
    ("rf:mixer", 104.0, 45.0, 0.0),
    ("rf:vco", 104.0, 69.0, 0.0),
    ("rf:filter_saw", 126.0, 45.0, 0.0),
    ("rf:amplifier", 146.0, 45.0, 0.0),
    ("rf:switch_sp4t", 170.0, 45.0, 0.0),
    ("rf:adc", 196.0, 45.0 - 7.62, 0.0),
    ("rf:attenuator", 196.0, 57.0, 0.0),
    ("electronics:opamp", 110.0, 140.0, 0.0),
    ("electronics:resistor", 80.0, 140.0 - 2.54, 0.0),
    ("electronics:resistor", 105.0, 122.0, 0.0),
    ("electronics:capacitor", 60.0, 140.0 - 2.54, 0.0),
    ("electronics:ground", 95.0, 152.0, 0.0),
    ("electronics:vsource_ac", 40.0, 152.0, 0.0),
    ("electronics:ground", 40.0, 172.0, 0.0),
    ("electronics:resistor", 140.0, 155.0, 90.0),
    ("electronics:ground", 140.0, 172.0, 0.0),
    ("electronics:nand2", 215.0, 120.0, 0.0),
    ("electronics:xor2", 240.0, 120.0, 0.0),
    ("electronics:dff", 270.0, 125.0, 0.0),
    ("electrical:breaker", 215.0, 155.0, 0.0),
    ("electrical:transformer_power", 240.0, 155.0, 0.0),
    ("electrical:relay_51", 268.0, 155.0, 0.0),
    ("electronics:nmos", 215.0, 185.0, 0.0),
    ("electronics:led", 240.0, 185.0, 0.0),
    ("electronics:ic_dip8", 270.0, 188.0, 0.0),
];

/// The index of the feedback resistor, whose value the demo edits.
const RF_INDEX: usize = 13;

fn golden(path: &Path) -> Vec<Shape> {
    let bytes = std::fs::read(path).unwrap();
    let doc = diagcraft_io::ldgt::read(&bytes).unwrap();
    let shapes: Vec<Shape> = doc.pages[0].shapes.iter().filter(|s| s.kind == ShapeKind::Path).cloned().collect();
    assert_eq!(shapes.len(), PLACEMENTS.len());
    shapes
}

/// Replays the demo. Symbols for which `use_golden` holds are copied from the golden document
/// (designators keep their numbering).
fn replay(cat: &Catalog, gold: &[Shape], use_golden: &dyn Fn(&str) -> bool) -> Vec<Shape> {
    let mut doc = Document::default();
    for (i, &(id, x, y, angle)) in PLACEMENTS.iter().enumerate() {
        if use_golden(id) {
            doc.pages[0].shapes.push(gold[i].clone());
            continue;
        }
        let sym = cat.find(id).unwrap_or_else(|| panic!("missing {id}"));
        let mut shapes = create_instances(cat, sym, &doc, 0, Point::new(x, y), &Map::new()).unwrap();
        let mut s = shapes.remove(0);
        if angle != 0.0 {
            s.set_value(names::ANGLE, angle);
        }
        if i == RF_INDEX {
            s.set_value(cells::VALUE, "100k");
            s.text = "R2\n100k".into();
        }
        doc.pages[0].shapes.push(s);
    }
    doc.pages[0].shapes.clone()
}

fn same_value(a: &CellValue, b: &CellValue) -> bool {
    match (a.to_number(), b.to_number()) {
        (Some(x), Some(y)) if matches!(a, CellValue::Number(_)) || matches!(b, CellValue::Number(_)) => {
            (x - y).abs() < TOL
        }
        _ => a == b,
    }
}

fn row_diff(a: &GeometryRow, b: &GeometryRow) -> Option<String> {
    let fields = [(a.x, b.x), (a.y, b.y), (a.a, b.a), (a.b, b.b), (a.c, b.c), (a.d, b.d)];
    let off = fields.iter().any(|(p, q)| (p - q).abs() > TOL);
    (a.kind != b.kind || off).then(|| format!("{a:?}\n  vs lDiagrams {b:?}"))
}

/// The differences between our instance and lDiagrams'.
fn compare(mine: &Shape, gold: &Shape) -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in &gold.cells {
        match mine.cells.get(k) {
            None => out.push(format!("missing cell {k}")),
            Some(c) if !same_value(&c.value, &v.value) => out.push(format!("cell {k}: {:?} vs {:?}", c.value, v.value)),
            Some(_) => {}
        }
    }
    out.extend(mine.cells.keys().filter(|k| !gold.cells.contains_key(*k)).map(|k| format!("extra cell {k}")));
    if mine.text != gold.text {
        out.push(format!("text {:?} vs {:?}", mine.text, gold.text));
    }
    if (mine.ref_size.width - gold.ref_size.width).abs() > TOL
        || (mine.ref_size.height - gold.ref_size.height).abs() > TOL
    {
        out.push(format!("ref size {:?} vs {:?}", mine.ref_size, gold.ref_size));
    }
    if mine.connections.len() != gold.connections.len() {
        out.push(format!("{} vs {} connection points", mine.connections.len(), gold.connections.len()));
    }
    for (a, b) in mine.connections.iter().zip(&gold.connections) {
        if (a.pos - b.pos).hypot() > TOL || (a.dir - b.dir).hypot() > TOL || a.name != b.name || a.kind != b.kind {
            out.push(format!("connection point {a:?} vs {b:?}"));
        }
    }
    if mine.geometry.len() != gold.geometry.len() {
        out.push(format!("{} vs {} sections", mine.geometry.len(), gold.geometry.len()));
    }
    for (i, (a, b)) in mine.geometry.iter().zip(&gold.geometry).enumerate() {
        if (a.no_fill, a.no_line, a.no_show) != (b.no_fill, b.no_line, b.no_show) {
            out.push(format!("section {i} flags"));
        }
        if a.rows.len() != b.rows.len() {
            out.push(format!("section {i}: {} vs {} rows", a.rows.len(), b.rows.len()));
            continue;
        }
        out.extend(a.rows.iter().zip(&b.rows).filter_map(|(p, q)| row_diff(p, q)).map(|d| format!("section {i}: {d}")));
    }
    out
}

fn demo_path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/demo.ldgt"))
}

fn check(cat: &Catalog, select: &dyn Fn(&str) -> bool, use_golden: &dyn Fn(&str) -> bool) -> usize {
    check_file(cat, &demo_path(), select, use_golden)
}

fn check_file(cat: &Catalog, path: &Path, select: &dyn Fn(&str) -> bool, use_golden: &dyn Fn(&str) -> bool) -> usize {
    let gold = golden(path);
    let mine = replay(cat, &gold, use_golden);
    let mut report = Vec::new();
    let mut checked = 0;
    for (i, &(id, ..)) in PLACEMENTS.iter().enumerate() {
        if !select(id) {
            continue;
        }
        checked += 1;
        let diffs = compare(&mine[i], &gold[i]);
        if !diffs.is_empty() {
            report.push(format!("{id} (#{i}):\n  {}", diffs[..diffs.len().min(8)].join("\n  ")));
        }
    }
    assert!(report.is_empty(), "{}:\n{}", path.display(), report.join("\n"));
    checked
}

fn is_parametric(cat: &Catalog, id: &str) -> bool {
    // Parametric symbols are not in the catalog while their generators are missing.
    cat.find(id).is_none_or(|s| s.is_parametric())
}

#[test]
fn golden_static_symbols() {
    let cat = catalog();
    let checked = check(&cat, &|id| !is_parametric(&cat, id), &|id| is_parametric(&cat, id));
    assert_eq!(checked, 26);
}

#[test]
fn golden_parametric_symbols() {
    let cat = catalog();
    for id in ["rf:switch_sp4t", "electrical:relay_51", "electronics:ic_dip8"] {
        assert!(cat.find(id).is_some(), "{id} needs the library generators");
    }
    let checked = check(&cat, &|id| is_parametric(&cat, id), &|_| false);
    assert_eq!(checked, 3);
}

/// Every static symbol of the built-in libraries, in both styles, against lDiagrams. The batches
/// are made outside the repository: `DIAGCRAFT_LDLIB_GOLDEN` names a folder of `batch_*` folders,
/// each with `libs/` (library folders whose symbols carry the ids of the demo placements) and
/// `demo.ldgt` (`ldlib demo <batch>/libs <batch>/demo.ldgt`), as made by
/// `python tests/data/mkgolden.py <libs> <out dir> <path of ldlib.exe>`. Run with `--ignored`.
#[test]
#[ignore = "needs lDiagrams batches in DIAGCRAFT_LDLIB_GOLDEN"]
fn golden_full_library() {
    let root = PathBuf::from(std::env::var("DIAGCRAFT_LDLIB_GOLDEN").expect("DIAGCRAFT_LDLIB_GOLDEN"));
    let mut batches: Vec<PathBuf> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().path()).collect();
    batches.sort();
    let mut total = 0;
    for batch in batches.iter().filter(|b| b.join("demo.ldgt").is_file()) {
        let mut cat = Catalog::new();
        let mut errors = Vec::new();
        cat.load_root(&batch.join("libs"), diagcraft_library::LibraryKind::Builtin, &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        total += check_file(&cat, &batch.join("demo.ldgt"), &|_| true, &|_| false);
    }
    assert!(total > 0);
}
