//! Golden check against lDiagrams: `tests/data/golden/*.ldgt` are the fixtures as lDiagrams'
//! VSDX reader imported them (`ldiagrams-cli --script noop.lua --in X.vsdx --out X.ldgt`). The
//! DiagCraft reader must produce the same pages, shapes, cells, geometry, connection points, glue
//! and pass-through (shape ids differ: they are matched by position).

#![allow(clippy::panic, reason = "test helpers fail loudly")]

use super::read::{fixture, load};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{CellValue, Document, GeometryRow, Shape, ShapeId};
use std::collections::HashMap;

const EPS: f64 = 1e-6;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= EPS * a.abs().max(b.abs()).max(1.0)
}

fn near_pt(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

/// Shape id -> position on its page, for comparing references.
fn positions(doc: &Document) -> HashMap<ShapeId, usize> {
    doc.pages.iter().flat_map(|p| p.shapes.iter().enumerate().map(|(i, s)| (s.id, i))).collect()
}

fn same_value(a: &CellValue, b: &CellValue) -> bool {
    match (a.to_number(), b.to_number()) {
        (Some(x), Some(y)) if !matches!(a, CellValue::Text(_)) && !matches!(b, CellValue::Text(_)) => near(x, y),
        _ => a == b,
    }
}

fn same_row(a: &GeometryRow, b: &GeometryRow) -> bool {
    a.kind == b.kind
        && [(a.x, b.x), (a.y, b.y), (a.a, b.a), (a.b, b.b), (a.c, b.c), (a.d, b.d)].iter().all(|(x, y)| near(*x, *y))
        && a.points.len() == b.points.len()
        && a.points.iter().zip(&b.points).all(|(p, q)| near_pt(*p, *q))
        && a.formulas == b.formulas
}

struct Cmp<'a> {
    ours: &'a HashMap<ShapeId, usize>,
    theirs: &'a HashMap<ShapeId, usize>,
    diffs: Vec<String>,
}

impl Cmp<'_> {
    fn check(&mut self, ok: bool, what: impl FnOnce() -> String) {
        if !ok {
            self.diffs.push(what());
        }
    }

    fn cells(&mut self, at: &str, a: &Shape, b: &Shape) {
        for (k, ca) in &a.cells {
            let Some(cb) = b.cells.get(k) else {
                self.diffs.push(format!("{at}: extra cell {k}"));
                continue;
            };
            if k == "GroupId" {
                let ia = ShapeId::parse(&ca.value.to_text()).and_then(|id| self.ours.get(&id));
                let ib = ShapeId::parse(&cb.value.to_text()).and_then(|id| self.theirs.get(&id));
                self.check(ia == ib, || format!("{at}: GroupId {ia:?} != {ib:?}"));
                continue;
            }
            self.check(same_value(&ca.value, &cb.value) && ca.formula == cb.formula, || {
                format!("{at}: cell {k} = {:?} [{}] != {:?} [{}]", ca.value, ca.formula, cb.value, cb.formula)
            });
        }
        for k in b.cells.keys().filter(|k| !a.cells.contains_key(*k)) {
            self.diffs.push(format!("{at}: missing cell {k}"));
        }
    }

    fn shape(&mut self, at: &str, a: &Shape, b: &Shape) {
        self.check(a.kind == b.kind, || format!("{at}: kind {:?} != {:?}", a.kind, b.kind));
        self.check(a.text == b.text, || format!("{at}: text {:?} != {:?}", a.text, b.text));
        self.cells(at, a, b);
        self.check(a.pass_through == b.pass_through, || {
            format!("{at}: pass-through {:?} != {:?}", a.pass_through, b.pass_through)
        });
        let geometry_ok = a.geometry.len() == b.geometry.len()
            && a.geometry.iter().zip(&b.geometry).all(|(x, y)| {
                (x.no_fill, x.no_line, x.no_show) == (y.no_fill, y.no_line, y.no_show)
                    && x.rows.len() == y.rows.len()
                    && x.rows.iter().zip(&y.rows).all(|(r, s)| same_row(r, s))
            });
        self.check(geometry_ok, || format!("{at}: geometry {:?} != {:?}", a.geometry, b.geometry));
        let ref_ok = near(a.ref_size.width, b.ref_size.width) && near(a.ref_size.height, b.ref_size.height);
        self.check(ref_ok, || format!("{at}: ref size {:?} != {:?}", a.ref_size, b.ref_size));
        let cps_ok = a.connections.len() == b.connections.len()
            && a.connections.iter().zip(&b.connections).all(|(x, y)| {
                near_pt(x.pos, y.pos)
                    && near(x.dir.x, y.dir.x)
                    && near(x.dir.y, y.dir.y)
                    && (x.kind, &x.name, &x.formulas) == (y.kind, &y.name, &y.formulas)
            });
        self.check(cps_ok, || format!("{at}: connections {:?} != {:?}", a.connections, b.connections));
        if a.is_connector() {
            for (i, (x, y)) in a.ends.iter().zip(&b.ends).enumerate() {
                let ta = x.target.and_then(|t| self.ours.get(&t));
                let tb = y.target.and_then(|t| self.theirs.get(&t));
                let ok = x.mode == y.mode && ta == tb && near(x.t, y.t) && near_pt(x.point, y.point) && x.pin == y.pin;
                self.check(ok, || format!("{at}: end {i} {x:?} (target #{ta:?}) != {y:?} (target #{tb:?})"));
            }
        }
    }
}

fn compare(name: &str) -> Vec<String> {
    let ours = load(&format!("{name}.vsdx")).document;
    let bytes = std::fs::read(fixture(&format!("golden/{name}.ldgt"))).unwrap_or_default();
    let theirs = match diagcraft_io::ldgt::read(&bytes) {
        Ok(d) => d,
        Err(e) => panic!("golden {name}: {e}"),
    };
    let (po, pt) = (positions(&ours), positions(&theirs));
    let mut c = Cmp { ours: &po, theirs: &pt, diffs: Vec::new() };
    c.check(ours.pass_through == theirs.pass_through, || format!("{name}: document pass-through differs"));
    c.check(ours.pages.len() == theirs.pages.len(), || format!("{name}: page count"));
    for (i, (a, b)) in ours.pages.iter().zip(&theirs.pages).enumerate() {
        let at = format!("{name} page {i}");
        let ok = a.name == b.name
            && near(a.size.width, b.size.width)
            && near(a.size.height, b.size.height)
            && near(a.tile_size().width, b.tile_size().width)
            && near(a.tile_size().height, b.tile_size().height)
            && near_pt(a.origin, b.origin)
            && a.auto_size == b.auto_size;
        c.check(ok, || format!("{at}: page {a:?} != {b:?}"));
        c.check(a.pass_through == b.pass_through, || format!("{at}: page pass-through differs"));
        c.check(a.shapes.len() == b.shapes.len(), || {
            format!("{at}: shape count {} != {}", a.shapes.len(), b.shapes.len())
        });
        for (j, (x, y)) in a.shapes.iter().zip(&b.shapes).enumerate() {
            c.shape(&format!("{at} shape {j} ({})", x.text_value("Visio.NameU")), x, y);
        }
    }
    c.diffs
}

#[test]
fn matches_ldiagrams() {
    let mut diffs = Vec::new();
    for name in ["shapes", "connectors", "themed"] {
        diffs.extend(compare(name));
    }
    assert!(diffs.is_empty(), "{} differences:\n{}", diffs.len(), diffs.join("\n"));
}
