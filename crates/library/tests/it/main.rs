//! Integration tests of diagcraft-library (port of lDiagrams `tests/test_library.cpp`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test helpers fail loudly")]

mod builtin;
mod factory;
mod geometry;
mod golden;
mod masters;
mod my_shapes;
mod parametric;
mod search;
mod stencil;

use diagcraft_library::{Catalog, LibraryKind, create_instances};
use diagcraft_model::kurbo::{Point, Size, Vec2};
use diagcraft_model::{Document, Endpoint, GlueMode, Shape, ShapeKind};
use serde_json::{Map, Value};
use std::path::PathBuf;

/// The repository's built-in libraries.
pub fn libs_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libs"))
}

/// The built-in libraries and the load problems.
pub fn load() -> (Catalog, Vec<String>, usize) {
    let mut cat = Catalog::new();
    let mut errors = Vec::new();
    let n = cat.load_root(&libs_dir(), LibraryKind::Builtin, &mut errors);
    (cat, errors, n)
}

/// The built-in libraries, ignoring load problems.
pub fn catalog() -> Catalog {
    load().0
}

pub fn near(a: Point, b: Point, tol: f64) -> bool {
    (a.x - b.x).abs() < tol && (a.y - b.y).abs() < tol
}

pub fn near_v(a: Vec2, b: Vec2) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

/// Index of the connection point of pin `number`.
pub fn pin_index(s: &Shape, number: &str) -> Option<usize> {
    s.connections.iter().position(|c| c.name == format!("P{number}"))
}

/// Parameters from `(key, value)` pairs.
pub fn params(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect()
}

/// Places symbol `id` on page 0 and returns its index on the page.
pub fn place(doc: &mut Document, cat: &Catalog, id: &str, at: Point, p: &Map<String, Value>) -> usize {
    let sym = cat.find(id).unwrap_or_else(|| panic!("missing symbol {id}"));
    let shapes = create_instances(cat, sym, doc, 0, at, p).unwrap_or_else(|e| panic!("{id}: {e}"));
    assert_eq!(shapes.len(), 1);
    doc.pages[0].shapes.extend(shapes);
    doc.pages[0].shapes.len() - 1
}

/// A connector with both ends pinned.
pub fn pinned_connector(a: &Shape, pa: usize, b: &Shape, pb: usize) -> Shape {
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    c.ends[0] = Endpoint {
        mode: GlueMode::Pinned,
        target: Some(a.id),
        t: 0.0,
        point: a.connection_point_on_page(pa),
        pin: Some(pa),
    };
    c.ends[1] = Endpoint {
        mode: GlueMode::Pinned,
        target: Some(b.id),
        t: 0.0,
        point: b.connection_point_on_page(pb),
        pin: Some(pb),
    };
    c
}
