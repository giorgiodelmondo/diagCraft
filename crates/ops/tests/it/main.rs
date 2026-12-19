//! Integration tests of diagcraft-ops: the lDiagrams `tests/test_scripting.cpp` and
//! `tests/test_ai.cpp` cases that exercise `scripting::ops` (and the helpers the tools and bindings
//! shared) directly.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test helpers fail loudly")]

mod connect;
mod describe;
mod export;
mod lookup;
mod pins;
mod shapes;
mod stencil;
mod symbols;
mod templates;

use diagcraft_library::{Catalog, LibraryKind};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Document, ShapeId};
use diagcraft_ops::{PlaceOptions, create_symbol};
use std::path::PathBuf;
use std::sync::OnceLock;

/// The repository's built-in libraries (loaded once).
pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut cat = Catalog::new();
        let mut errors = Vec::new();
        cat.load_root(
            &PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libs")),
            LibraryKind::Builtin,
            &mut errors,
        );
        cat
    })
}

/// Places `symbol_id` at (x, y) on page 0 of `doc` with `options`; returns the first shape's id.
pub fn place(doc: &mut Document, symbol_id: &str, x: f64, y: f64, options: &PlaceOptions) -> ShapeId {
    let shapes = create_symbol(catalog(), doc, 0, symbol_id, Point::new(x, y), options).unwrap();
    let id = shapes[0].id;
    for s in shapes {
        doc.pages[0].insert(s, None);
    }
    id
}

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A fresh, empty directory for files a test writes.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("diagcraft-ops-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
