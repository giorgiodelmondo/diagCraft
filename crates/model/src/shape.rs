use crate::cell::Cell;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// A shape's stable identity, kept through save, load and copy within a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ShapeId(pub Uuid);

impl ShapeId {
    /// A new random id.
    pub fn new() -> Self {
        ShapeId(Uuid::new_v4())
    }
}

impl Default for ShapeId {
    fn default() -> Self {
        Self::new()
    }
}

/// What a shape is. Library symbols are `Path` shapes carrying their geometry and pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    /// An axis-aligned rectangle in local coordinates.
    Rectangle,
    /// An ellipse inscribed in the shape box.
    Ellipse,
    /// A diamond inscribed in the shape box.
    Diamond,
    /// A text-only shape.
    Text,
    /// A connector between two endpoints.
    Connector,
    /// Free geometry (drawn shapes, symbols, imported masters).
    Path,
    /// A WaveJSON timing diagram.
    Waveform,
    /// A group frame; members point to it through their `GroupId` cell.
    Group,
}

/// A shape on a page: its kind, its cells (by name) and its text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    /// The identity.
    pub id: ShapeId,
    /// The kind.
    pub kind: ShapeKind,
    /// The cells, by name (`PinX`, `Width`, `LineColor`, `Prop.Value`, `User.ldSymbol`, ...).
    #[serde(default)]
    pub cells: BTreeMap<String, Cell>,
    /// The plain text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

impl Shape {
    /// A shape of `kind` centred at `pin` with `size`, both in millimetres.
    pub fn new(kind: ShapeKind, pin: [f64; 2], size: [f64; 2]) -> Self {
        let mut cells = BTreeMap::new();
        cells.insert("PinX".to_owned(), Cell::number(pin[0]));
        cells.insert("PinY".to_owned(), Cell::number(pin[1]));
        cells.insert("Width".to_owned(), Cell::number(size[0]));
        cells.insert("Height".to_owned(), Cell::number(size[1]));
        Shape { id: ShapeId::new(), kind, cells, text: String::new() }
    }

    /// The numeric value of cell `name`, if it holds a number.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.cells.get(name).and_then(Cell::as_number)
    }
}
