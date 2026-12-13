//! Integration tests of diagcraft-schematic (port of lDiagrams `tests/test_schematic.cpp`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test helpers fail loudly")]

mod annotate;
mod demo;
mod export;
mod golden;
mod nets;
mod persistence;
mod roles;
mod wiring;

use diagcraft_library::{Catalog, LibraryKind, cells as lib_cells, create_instances};
use diagcraft_model::kurbo::{Point, Vec2};
use diagcraft_model::{Document, Endpoint, GlueMode, Page, Shape, ShapeId};
use diagcraft_schematic::{Net, NetModel, Role, WireEnd, WireSpec, add_wire, net_role, pin_info};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The built-in libraries, loaded once.
pub fn catalog() -> &'static Catalog {
    static CAT: OnceLock<Catalog> = OnceLock::new();
    CAT.get_or_init(|| {
        let mut cat = Catalog::new();
        let mut errors = Vec::new();
        let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libs"));
        assert!(cat.load_root(&root, LibraryKind::Builtin, &mut errors) >= 3);
        assert!(cat.find("electronics:bus_entry").is_some());
        cat
    })
}

/// Test data folder.
pub fn data_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data"))
}

pub fn near(a: Point, b: Point, tol: f64) -> bool {
    (a.x - b.x).abs() < tol && (a.y - b.y).abs() < tol
}

pub fn is_orthogonal(r: &[Point]) -> bool {
    r.windows(2).all(|w| (w[0].x - w[1].x).abs() <= 1e-6 || (w[0].y - w[1].y).abs() <= 1e-6)
}

pub fn free_end(p: Point) -> Endpoint {
    Endpoint::free(p)
}

/// A drawing under test: a document, its net model and the library.
pub struct Fx {
    pub doc: Document,
    pub nets: NetModel,
}

impl Default for Fx {
    fn default() -> Self {
        Fx::new()
    }
}

impl Fx {
    pub fn new() -> Self {
        Fx { doc: Document::default(), nets: NetModel::new() }
    }

    pub fn pg(&self, page: usize) -> &Page {
        &self.doc.pages[page]
    }

    pub fn s(&self, id: ShapeId) -> &Shape {
        self.doc.pages.iter().find_map(|p| p.shape(id)).expect("shape")
    }

    pub fn s_mut(&mut self, id: ShapeId) -> &mut Shape {
        self.doc.pages.iter_mut().find_map(|p| p.shape_mut(id)).expect("shape")
    }

    /// Brings the net model up to date.
    pub fn sync(&mut self) {
        self.nets.update(&self.doc);
    }

    /// Places a library symbol on `page`; `reference` overrides the designator.
    pub fn place_on(&mut self, id: &str, at: Point, reference: Option<&str>, page: usize) -> ShapeId {
        let cat = catalog();
        let sym = cat.find(id).unwrap_or_else(|| panic!("missing symbol {id}"));
        let mut shapes = create_instances(cat, sym, &self.doc, page, at, &sym.params).unwrap();
        let mut s = shapes.remove(0);
        if let Some(r) = reference {
            let old = s.text_value(lib_cells::REF_DES);
            s.set_value(lib_cells::REF_DES, r);
            if !s.text.is_empty() && !old.is_empty() {
                s.text = s.text.replace(&old, r);
            }
        }
        self.doc.pages[page].insert(s, None)
    }

    pub fn place(&mut self, id: &str, at: Point, reference: Option<&str>) -> ShapeId {
        self.place_on(id, at, reference, 0)
    }

    pub fn label_on(&mut self, symbol: &str, name: &str, at: Point, page: usize) -> ShapeId {
        let id = self.place_on(symbol, at, None, page);
        self.s_mut(id).text = name.to_owned();
        id
    }

    pub fn label(&mut self, symbol: &str, name: &str, at: Point) -> ShapeId {
        self.label_on(symbol, name, at, 0)
    }

    /// Index of the connection point of pin `number`.
    pub fn pin(&self, id: ShapeId, number: &str) -> usize {
        let name = format!("P{number}");
        self.s(id).connections.iter().position(|c| c.name == name).unwrap_or_else(|| panic!("no pin {number}"))
    }

    pub fn cp(&self, id: ShapeId, pin: usize) -> Point {
        self.s(id).connection_point_on_page(pin)
    }

    /// An end Pinned to connection point `pin` of `id`.
    pub fn pin_end(&self, id: ShapeId, pin: usize) -> Endpoint {
        Endpoint { mode: GlueMode::Pinned, target: Some(id), t: 0.0, point: self.cp(id, pin), pin: Some(pin) }
    }

    /// An end Pinned to pin `number` of `id`.
    pub fn pin_no(&self, id: ShapeId, number: &str) -> Endpoint {
        self.pin_end(id, self.pin(id, number))
    }

    pub fn wire_full(&mut self, a: Endpoint, b: Endpoint, waypoints: &[Point], bus: bool, page: usize) -> ShapeId {
        let mut spec = WireSpec::between(a, b);
        spec.waypoints = waypoints.to_vec();
        spec.bus = bus;
        add_wire(&mut self.doc.pages[page], &spec)
    }

    pub fn wire(&mut self, a: Endpoint, b: Endpoint) -> ShapeId {
        self.wire_full(a, b, &[], false, 0)
    }

    /// A wire from `a` dropped onto wire `onto` at `at` (T-junction).
    pub fn wire_onto(&mut self, a: Endpoint, onto: ShapeId, at: Point) -> ShapeId {
        let spec = WireSpec {
            ends: [
                WireEnd { endpoint: a, ..WireEnd::default() },
                WireEnd { endpoint: free_end(at), on_wire: Some(onto), wire_route: Vec::new() },
            ],
            ..WireSpec::default()
        };
        add_wire(&mut self.doc.pages[0], &spec)
    }

    /// Moves shapes of page 0 as the editor does.
    pub fn move_by(&mut self, ids: &[ShapeId], d: Vec2) {
        diagcraft_engine::edit::move_shapes(&mut self.doc.pages[0], ids, d);
    }

    /// Moves `id` so that its connection point `pin` lands on `to`.
    pub fn move_pin_to(&mut self, id: ShapeId, pin: usize, to: Point) {
        let d = to - self.cp(id, pin);
        self.move_by(&[id], d);
    }
}

/// `REF.number` of every pin of a net.
pub fn pin_set(doc: &Document, n: &Net) -> BTreeSet<String> {
    n.pins
        .iter()
        .map(|p| {
            let s = doc.pages[p.page].shape(p.shape).unwrap();
            format!("{}.{}", s.text_value(lib_cells::REF_DES), pin_info(s, p.pin).number)
        })
        .collect()
}

pub fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

pub fn count_role(page: &Page, r: Role) -> usize {
    page.shapes.iter().filter(|s| net_role(s) == r).count()
}

pub fn count_connectors(page: &Page) -> usize {
    page.shapes.iter().filter(|s| s.is_connector()).count()
}

pub fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}
