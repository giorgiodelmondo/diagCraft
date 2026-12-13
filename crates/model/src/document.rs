use crate::A4_LANDSCAPE;
use crate::shape::{Shape, ShapeId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A page's stable identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PageId(pub Uuid);

/// A page: its size and its shapes in Z order (first is lowest).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// The identity.
    pub id: PageId,
    /// The name shown on its tab.
    pub name: String,
    /// Width and height in millimetres.
    pub size: [f64; 2],
    /// Whether the page grows and shrinks by whole tiles to cover its content.
    pub auto_size: bool,
    /// The shapes, lowest first.
    #[serde(default)]
    pub shapes: Vec<Shape>,
}

impl Page {
    /// An empty A4 landscape page named `name`, with Auto Size on.
    pub fn new(name: impl Into<String>) -> Self {
        Page { id: PageId(Uuid::new_v4()), name: name.into(), size: A4_LANDSCAPE, auto_size: true, shapes: Vec::new() }
    }

    /// The shape with `id`.
    pub fn shape(&self, id: ShapeId) -> Option<&Shape> {
        self.shapes.iter().find(|shape| shape.id == id)
    }
}

/// A diagram document: its pages, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    /// The pages; never empty.
    pub pages: Vec<Page>,
}

impl Default for Document {
    fn default() -> Self {
        Document { pages: vec![Page::new("Page-1")] }
    }
}
