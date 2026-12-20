use crate::cell::names;
use crate::data::{DataGraphics, DataLink};
use crate::geom::{bounds_of, union};
use crate::glue::connector_waypoints;
use crate::shape::{GlueMode, Shape, ShapeId};
use crate::{A4_LANDSCAPE, Layer, PassThrough, Unit};
use kurbo::{Point, Rect, Size};
use std::fmt;
use uuid::Uuid;

/// A page's stable identity.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageId(pub Uuid);

impl PageId {
    /// A new random id.
    pub fn new() -> Self {
        PageId(Uuid::new_v4())
    }
}

impl Default for PageId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for PageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A page: its rectangle, Auto Size state and shapes in Z order (back to front).
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub id: PageId,
    pub name: String,
    /// Width and height in mm.
    pub size: Size,
    /// The base tile of Auto Size; zero = the page size.
    pub tile: Size,
    /// Top-left corner; non-zero when Auto Size grew the page left or up.
    pub origin: Point,
    /// Auto Size (VSDX `DrawingResizeType` = 1): the page is the smallest grid of whole base tiles
    /// anchored at (0, 0) that holds the base tile and every shape. A pure function of the content.
    pub auto_size: bool,
    /// Shapes, back to front.
    pub shapes: Vec<Shape>,
    /// The page's layers; shapes name theirs by index (`LayerMember`).
    pub layers: Vec<Layer>,
    /// Drawing scale: drawing length per paper length (100 = 1:100).
    pub scale: f64,
    /// The units drawing lengths are shown in.
    pub units: Unit,
    /// A background page: drawn behind the pages that name it as their background, not printed or
    /// exported on its own when only foreground pages are asked for.
    pub background: bool,
    /// The background page drawn behind this one (which may have a background of its own).
    pub back_page: Option<PageId>,
    /// The tables the page's shape data was linked from (read again by Refresh Linked Data).
    pub data_links: Vec<DataLink>,
    /// How the page shows its shapes' data.
    pub data_graphics: DataGraphics,
    /// Opaque data kept from imported files (the raw VSDX PageSheet).
    pub pass_through: PassThrough,
}

impl Default for Page {
    fn default() -> Self {
        Page::new("")
    }
}

impl Page {
    /// An empty A4 landscape page named `name`, with Auto Size on.
    pub fn new(name: impl Into<String>) -> Self {
        Page {
            id: PageId::new(),
            name: name.into(),
            size: A4_LANDSCAPE,
            tile: A4_LANDSCAPE,
            origin: Point::ZERO,
            auto_size: true,
            shapes: Vec::new(),
            layers: Vec::new(),
            scale: 1.0,
            units: Unit::Millimetre,
            background: false,
            back_page: None,
            data_links: Vec::new(),
            data_graphics: DataGraphics::default(),
            pass_through: PassThrough::new(),
        }
    }

    /// Sets the manual page size; it also becomes the base tile.
    pub fn set_size(&mut self, size: Size) {
        self.size = size;
        self.tile = size;
    }

    /// The page rectangle.
    pub fn rect(&self) -> Rect {
        Rect::from_origin_size(self.origin, self.size)
    }

    /// The base tile of Auto Size.
    pub fn tile_size(&self) -> Size {
        if self.tile.width <= 0.0 || self.tile.height <= 0.0 { self.size } else { self.tile }
    }

    /// Tiles across and down (page size / tile size, rounded, at least 1).
    pub fn tile_count(&self) -> (u32, u32) {
        let t = self.tile_size();
        if t.width <= 0.0 || t.height <= 0.0 {
            return (1, 1);
        }
        let n = |page: f64, tile: f64| (page / tile).round().max(1.0) as u32;
        (n(self.size.width, t.width), n(self.size.height, t.height))
    }

    pub fn shape(&self, id: ShapeId) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    pub fn shape_mut(&mut self, id: ShapeId) -> Option<&mut Shape> {
        self.shapes.iter_mut().find(|s| s.id == id)
    }

    pub fn index_of(&self, id: ShapeId) -> Option<usize> {
        self.shapes.iter().position(|s| s.id == id)
    }

    /// Inserts `shape` at `index` (appends when out of range) and returns its id.
    pub fn insert(&mut self, shape: Shape, index: Option<usize>) -> ShapeId {
        let id = shape.id;
        match index {
            Some(i) if i <= self.shapes.len() => self.shapes.insert(i, shape),
            _ => self.shapes.push(shape),
        }
        id
    }

    /// Removes and returns the shape with `id`.
    pub fn take(&mut self, id: ShapeId) -> Option<Shape> {
        let i = self.index_of(id)?;
        Some(self.shapes.remove(i))
    }

    /// Reorders the shapes to follow `order`; shapes not listed keep their relative order at the end.
    pub fn reorder(&mut self, order: &[ShapeId]) {
        let mut rest = std::mem::take(&mut self.shapes);
        let mut out = Vec::with_capacity(rest.len());
        for id in order {
            if let Some(i) = rest.iter().position(|s| s.id == *id) {
                out.push(rest.remove(i));
            }
        }
        out.append(&mut rest);
        self.shapes = out;
    }

    /// The Z order, back to front.
    pub fn order(&self) -> Vec<ShapeId> {
        self.shapes.iter().map(|s| s.id).collect()
    }

    /// Connectors with at least one end glued to `id`.
    pub fn connectors_glued_to(&self, id: ShapeId) -> impl Iterator<Item = &Shape> {
        self.shapes.iter().filter(move |s| s.is_connector() && s.ends.iter().any(|e| e.glued_to() == Some(id)))
    }

    /// The bounds of the content: shape boxes, free connector ends and waypoints, plus whatever
    /// `extra` adds per shape (labels beside library symbols). `None` when the page is empty.
    pub fn content_bounds(&self, extra: &dyn Fn(&Shape) -> Option<Rect>) -> Option<Rect> {
        let mut bounds: Option<Rect> = None;
        let mut add = |r: Rect| bounds = Some(bounds.map_or(r, |b| union(b, r)));
        for s in &self.shapes {
            if s.is_connector() {
                let free = s.ends.iter().filter(|e| e.mode == GlueMode::Free).map(|e| e.point);
                let waypoints = if s.has_cell(names::WAYPOINTS) { connector_waypoints(s) } else { Vec::new() };
                if let Some(r) = bounds_of(free.chain(waypoints)) {
                    add(r);
                }
            } else {
                add(s.box_bounds());
                if let Some(r) = extra(s) {
                    add(r);
                }
            }
        }
        bounds
    }

    /// Applies Auto Size; returns whether the page rectangle changed. `extra` as in
    /// [`content_bounds`](Self::content_bounds).
    pub fn update_auto_size(&mut self, extra: &dyn Fn(&Shape) -> Option<Rect>) -> bool {
        if !self.auto_size {
            return false;
        }
        let t = self.tile_size();
        if t.width <= 0.0 || t.height <= 0.0 {
            return false;
        }
        let base = Rect::from_origin_size(Point::ZERO, t); // the base tile is always part of the page
        let u = self.content_bounds(extra).map_or(base, |c| union(base, c));
        const EPS: f64 = 1e-6; // touching a tile border does not add a tile
        let c0 = (u.x0 / t.width + EPS).floor() as i64;
        let c1 = (u.x1 / t.width - EPS).ceil() as i64;
        let r0 = (u.y0 / t.height + EPS).floor() as i64;
        let r1 = (u.y1 / t.height - EPS).ceil() as i64;
        let origin = Point::new(c0.min(0) as f64 * t.width, r0.min(0) as f64 * t.height);
        let size = Size::new((c1.max(1) - c0.min(0)) as f64 * t.width, (r1.max(1) - r0.min(0)) as f64 * t.height);
        if origin == self.origin && size == self.size {
            return false;
        }
        self.origin = origin;
        self.size = size;
        true
    }
}
