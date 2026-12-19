use crate::cell::{Cell, CellValue, names};
use crate::geom::{GEOM_EPS, PathBuilder};
use crate::{Color, PassThrough};
use kurbo::{Affine, BezPath, Point, Rect, Size, Vec2};

/// How far a drop shadow lies right and down from its shape unless set, mm.
pub const DEFAULT_SHADOW_MM: f64 = 2.0;
/// The angle of a linear gradient unless set: top to bottom.
pub const DEFAULT_GRADIENT_ANGLE: f64 = 90.0;

/// A hatched fill: a [`FillPattern`](crate::patterns::FillPattern) in the fill colour over the
/// background colour (both through the fill transparency).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillHatch {
    pub pattern: crate::patterns::FillPattern,
    pub color: Color,
    pub background: Color,
}

/// A two-colour gradient fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillGradient {
    /// The colour at the start (linear) or the centre (radial).
    pub from: Color,
    /// The colour at the end (linear) or the rim (radial).
    pub to: Color,
    /// See [`names::FILL_GRADIENT_ANGLE`].
    pub angle_deg: f64,
    pub radial: bool,
}
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::fmt;
use uuid::Uuid;

/// A shape's stable identity, kept through save, load and copy within a document.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ShapeId(pub Uuid);

impl ShapeId {
    /// A new random id.
    pub fn new() -> Self {
        ShapeId(Uuid::new_v4())
    }

    /// Parses an id written with or without braces (`{…}` as Qt writes them).
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')).unwrap_or(text);
        Uuid::parse_str(text).ok().filter(|u| !u.is_nil()).map(ShapeId)
    }
}

impl Default for ShapeId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for ShapeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl fmt::Display for ShapeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// What a shape is. Library symbols are `Path` shapes carrying their geometry and pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    Ellipse,
    Diamond,
    Text,
    Connector,
    /// General geometry (drawn shapes, symbols, imported masters).
    Path,
    /// A WaveJSON timing diagram (payload in `User.ldWaveJSON`).
    Waveform,
    /// A group frame; members stay on the page and point to it through `GroupId`.
    Group,
}

impl ShapeKind {
    /// Every kind.
    pub const ALL: [ShapeKind; 8] = [
        ShapeKind::Rectangle,
        ShapeKind::Ellipse,
        ShapeKind::Diamond,
        ShapeKind::Text,
        ShapeKind::Connector,
        ShapeKind::Path,
        ShapeKind::Waveform,
        ShapeKind::Group,
    ];

    /// The stored name (`Rectangle`, ...).
    pub fn name(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "Rectangle",
            ShapeKind::Ellipse => "Ellipse",
            ShapeKind::Diamond => "Diamond",
            ShapeKind::Text => "Text",
            ShapeKind::Connector => "Connector",
            ShapeKind::Path => "Path",
            ShapeKind::Waveform => "Waveform",
            ShapeKind::Group => "Group",
        }
    }

    /// The kind named `name`, case-insensitively.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(name))
    }
}

/// How a connector end is attached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlueMode {
    /// Not glued; the end is at `point`.
    #[default]
    Free,
    /// Glued to `target` at arc-length parameter `t` of its outline (attach anywhere).
    Perimeter,
    /// Glued to `target`; the point is recomputed to face the other end.
    Dynamic,
    /// Glued to connection point `pin` of `target`.
    Pinned,
}

/// A connector end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Endpoint {
    pub mode: GlueMode,
    pub target: Option<ShapeId>,
    /// Perimeter parameter in [0, 1).
    pub t: f64,
    /// Page position of a free end (kept as the last known position when glued).
    pub point: Point,
    /// Connection point index on `target` (Pinned).
    pub pin: Option<usize>,
}

impl Endpoint {
    /// A free end at `point`.
    pub fn free(point: Point) -> Self {
        Endpoint { point, ..Endpoint::default() }
    }

    /// The glue target, when the end is glued.
    pub fn glued_to(&self) -> Option<ShapeId> {
        if self.mode == GlueMode::Free { None } else { self.target }
    }
}

/// Geometry row types (ShapeSheet Geometry section rows), in shape-local mm, y down, origin at the top
/// left of the unrotated, unflipped shape box.
///
/// - `MoveTo`, `LineTo`: (x, y)
/// - `ArcTo`: (x, y) end; `a` = bow in mm (> 0 counter-clockwise on screen)
/// - `EllipticalArcTo`: (x, y) end; (a, b) control point on the arc; `c` major-axis angle in
///   radians (clockwise on screen); `d` ratio major/minor
/// - `Ellipse`: (x, y) centre; (a, b) end of one axis; (c, d) end of the other (closed)
/// - `CubicTo`: (x, y) end; (a, b), (c, d) control points
/// - `QuadTo`: (x, y) end; (a, b) control point
/// - `PolylineTo`: (x, y) end; `points` intermediate vertices (NURBS and splines flattened)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeomRowType {
    MoveTo,
    LineTo,
    ArcTo,
    EllipticalArcTo,
    Ellipse,
    CubicTo,
    QuadTo,
    PolylineTo,
}

/// One geometry row.
#[derive(Clone, Debug, PartialEq)]
pub struct GeometryRow {
    pub kind: GeomRowType,
    pub x: f64,
    pub y: f64,
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub points: Vec<Point>,
    /// Formulas per ShapeSheet cell name (`X`, `Y`, `A`..`D`), in ShapeSheet semantics (local inches, y up).
    pub formulas: BTreeMap<String, String>,
}

impl GeometryRow {
    /// A row of `kind` ending at (x, y) with every other field zero.
    pub fn new(kind: GeomRowType, x: f64, y: f64) -> Self {
        GeometryRow { kind, x, y, a: 0.0, b: 0.0, c: 0.0, d: 0.0, points: Vec::new(), formulas: BTreeMap::new() }
    }

    /// A row with (a, b, c, d) set.
    pub fn with_abcd(kind: GeomRowType, x: f64, y: f64, a: f64, b: f64, c: f64, d: f64) -> Self {
        GeometryRow { a, b, c, d, ..Self::new(kind, x, y) }
    }
}

/// A geometry section: rows plus visibility flags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeometrySection {
    pub no_fill: bool,
    pub no_line: bool,
    pub no_show: bool,
    pub rows: Vec<GeometryRow>,
}

impl GeometrySection {
    /// The local path at the reference size (one or more subpaths).
    pub fn path(&self) -> BezPath {
        let mut b = PathBuilder::default();
        let mut started = false;
        for r in &self.rows {
            let end = Point::new(r.x, r.y);
            if r.kind == GeomRowType::Ellipse {
                if started {
                    b.close_if_back();
                }
                append_ellipse(&mut b, r);
                started = false;
                continue;
            }
            if r.kind == GeomRowType::MoveTo || !started {
                // A section that starts with a drawing row starts at that row's point.
                if started {
                    b.close_if_back();
                }
                b.move_to(end);
                started = true;
                continue;
            }
            match r.kind {
                GeomRowType::LineTo => b.line_to(end),
                GeomRowType::ArcTo => {
                    let s = b.current();
                    let dv = end - s;
                    let len = dv.hypot();
                    if r.a.abs() < GEOM_EPS || len < GEOM_EPS {
                        b.line_to(end);
                    } else {
                        let mid = s.midpoint(end) + r.a * Vec2::new(-dv.y, dv.x) / len;
                        b.arc_through(mid, end, Affine::IDENTITY);
                    }
                }
                GeomRowType::EllipticalArcTo => {
                    let ratio = if r.d.abs() < GEOM_EPS { 1.0 } else { r.d };
                    // Rotate by -c, then compress the major axis.
                    let to_circle = Affine::scale_non_uniform(1.0 / ratio, 1.0) * Affine::rotate(-r.c);
                    b.arc_through(Point::new(r.a, r.b), end, to_circle);
                }
                GeomRowType::CubicTo => b.curve_to(Point::new(r.a, r.b), Point::new(r.c, r.d), end),
                GeomRowType::QuadTo => b.quad_to(Point::new(r.a, r.b), end),
                GeomRowType::PolylineTo => {
                    for &p in &r.points {
                        b.line_to(p);
                    }
                    b.line_to(end);
                }
                GeomRowType::MoveTo | GeomRowType::Ellipse => {}
            }
        }
        if started {
            b.close_if_back();
        }
        b.path
    }

    /// Whether the section forms a closed region (ends where it starts, or is an ellipse).
    pub fn is_closed(&self) -> bool {
        let mut start = Point::ZERO;
        let mut cur = Point::ZERO;
        let mut started = false;
        let mut drawing = 0;
        for r in &self.rows {
            if r.kind == GeomRowType::Ellipse {
                return true;
            }
            if !started || r.kind == GeomRowType::MoveTo {
                start = Point::new(r.x, r.y);
                started = true;
            } else {
                drawing += 1;
            }
            cur = Point::new(r.x, r.y);
        }
        drawing > 0 && (cur.x - start.x).abs() < GEOM_EPS && (cur.y - start.y).abs() < GEOM_EPS
    }
}

fn append_ellipse(b: &mut PathBuilder, r: &GeometryRow) {
    let unit = Affine::new([r.a - r.x, r.b - r.y, r.c - r.x, r.d - r.y, r.x, r.y]);
    b.move_to(unit * Point::new(1.0, 0.0));
    b.circle_arc(Point::ZERO, 1.0, 0.0, 2.0 * PI, unit);
    b.close();
}

/// A connection point, local mm at the reference size, y down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConnectionPoint {
    pub pos: Point,
    /// Preferred exit direction (local, y down); zero for any.
    pub dir: Vec2,
    /// VSDX: 0 inward, 1 outward, 2 both.
    pub kind: i32,
    /// VSDX row name (named Connection rows); usually empty.
    pub name: String,
    /// Formulas per ShapeSheet cell (`X`, `Y`, `DirX`, `DirY`).
    pub formulas: BTreeMap<String, String>,
}

/// Fill and stroke paths of a shape in page coordinates.
#[derive(Clone, Debug, Default)]
pub struct ShapePaths {
    /// Closed regions to fill (even-odd).
    pub fill: BezPath,
    /// Everything to stroke, open and closed.
    pub stroke: BezPath,
}

/// A shape on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub id: ShapeId,
    pub kind: ShapeKind,
    /// The cells, by name.
    pub cells: BTreeMap<String, Cell>,
    /// The plain text.
    pub text: String,
    /// Connector ends: begin, end.
    pub ends: [Endpoint; 2],
    /// General geometry (Path and Group shapes; kept on others for pass-through).
    pub geometry: Vec<GeometrySection>,
    pub connections: Vec<ConnectionPoint>,
    /// The size at which geometry and connection points were captured; zero = the current size.
    pub ref_size: Size,
    /// Opaque data kept from imported files, namespaced by format (`vsdx.*`, `ld.picture`).
    pub pass_through: PassThrough,
}

impl Shape {
    /// An empty shape of `kind` with a new id.
    pub fn new(kind: ShapeKind) -> Self {
        Shape::with_id(kind, ShapeId::new())
    }

    /// An empty shape of `kind` with `id`.
    pub fn with_id(kind: ShapeKind, id: ShapeId) -> Self {
        Shape {
            id,
            kind,
            cells: BTreeMap::new(),
            text: String::new(),
            ends: [Endpoint::default(); 2],
            geometry: Vec::new(),
            connections: Vec::new(),
            ref_size: Size::ZERO,
            pass_through: PassThrough::new(),
        }
    }

    /// A new shape of `kind` centred on `pin` with `size` and the default style of new shapes.
    pub fn create(kind: ShapeKind, pin: Point, size: Size) -> Self {
        let mut s = Shape::new(kind);
        s.set_value(names::LINE_WEIGHT, 0.35);
        s.set_value(names::CHAR_SIZE, 10.0);
        s.set_value(names::CHAR_COLOR, "#1f2937");
        if kind == ShapeKind::Connector {
            s.set_value(names::LINE_COLOR, "#334155");
            s.set_value(names::LINE_PATTERN, 1);
            s.set_value(names::BEGIN_ARROW, 0);
            s.set_value(names::END_ARROW, 1);
            s.set_value(names::ROUTE_STYLE, "orthogonal");
            s.ends[0].point = pin - Vec2::new(size.width / 2.0, 0.0);
            s.ends[1].point = pin + Vec2::new(size.width / 2.0, 0.0);
            return s;
        }
        s.set_pin(pin);
        s.set_size(size);
        s.set_value(names::ANGLE, 0.0);
        match kind {
            ShapeKind::Text => {
                s.set_value(names::FILL_PATTERN, 0);
                s.set_value(names::LINE_PATTERN, 0);
            }
            ShapeKind::Waveform => {
                // Transparent background; line and text colours drive the waves and labels.
                s.set_value(names::FILL_PATTERN, 0);
                s.set_value(names::FILL_FOREGND, "#ffffff");
                s.set_value(names::LINE_PATTERN, 1);
                s.set_value(names::LINE_COLOR, "#1f2937");
                s.set_value(names::LINE_WEIGHT, 0.25);
                s.set_value(names::CHAR_SIZE, 8.0);
            }
            _ => {
                s.set_value(names::FILL_PATTERN, 1);
                s.set_value(names::LINE_PATTERN, 1);
                s.set_value(names::FILL_FOREGND, "#e8f0fe");
                s.set_value(names::LINE_COLOR, "#3b5bdb");
            }
        }
        s
    }

    pub fn is_connector(&self) -> bool {
        self.kind == ShapeKind::Connector
    }

    pub fn is_group(&self) -> bool {
        self.kind == ShapeKind::Group
    }

    // --- cells -------------------------------------------------------------------------------

    pub fn has_cell(&self, name: &str) -> bool {
        self.cells.contains_key(name)
    }

    pub fn cell(&self, name: &str) -> Option<&Cell> {
        self.cells.get(name)
    }

    pub fn set_cell(&mut self, name: impl Into<String>, cell: Cell) {
        self.cells.insert(name.into(), cell);
    }

    pub fn remove_cell(&mut self, name: &str) -> Option<Cell> {
        self.cells.remove(name)
    }

    /// The value of `name`, if the cell exists.
    pub fn value(&self, name: &str) -> Option<&CellValue> {
        self.cells.get(name).map(|c| &c.value)
    }

    /// The value of `name` as text; empty when absent.
    pub fn text_value(&self, name: &str) -> String {
        self.value(name).map(CellValue::to_text).unwrap_or_default()
    }

    /// The value of `name` as a number, or `fallback`.
    pub fn number_or(&self, name: &str, fallback: f64) -> f64 {
        self.value(name).and_then(CellValue::to_number).unwrap_or(fallback)
    }

    /// The value of `name` as a number, or 0.
    pub fn number(&self, name: &str) -> f64 {
        self.number_or(name, 0.0)
    }

    /// Sets the value of `name` and drops its formula.
    pub fn set_value(&mut self, name: impl Into<String>, value: impl Into<CellValue>) {
        self.cells.insert(name.into(), Cell::new(value));
    }

    /// Sets the value of `name`, keeping its (passive) formula text.
    pub fn set_value_keep_formula(&mut self, name: &str, value: impl Into<CellValue>) {
        match self.cells.get_mut(name) {
            Some(cell) => cell.value = value.into(),
            None => {
                self.cells.insert(name.to_owned(), Cell::new(value));
            }
        }
    }

    // --- box ---------------------------------------------------------------------------------

    pub fn pin(&self) -> Point {
        Point::new(self.number(names::PIN_X), self.number(names::PIN_Y))
    }

    pub fn set_pin(&mut self, p: Point) {
        self.set_value(names::PIN_X, p.x);
        self.set_value(names::PIN_Y, p.y);
    }

    pub fn size(&self) -> Size {
        Size::new(self.number(names::WIDTH), self.number(names::HEIGHT))
    }

    pub fn set_size(&mut self, s: Size) {
        self.set_value(names::WIDTH, s.width);
        self.set_value(names::HEIGHT, s.height);
    }

    /// Rotation in degrees, clockwise on screen.
    pub fn angle(&self) -> f64 {
        self.number(names::ANGLE)
    }

    pub fn flip_x(&self) -> bool {
        self.number(names::FLIP_X) != 0.0
    }

    pub fn flip_y(&self) -> bool {
        self.number(names::FLIP_Y) != 0.0
    }

    /// The unrotated box centred on the pin.
    pub fn local_rect(&self) -> Rect {
        Rect::from_center_size(self.pin(), self.size())
    }

    /// Rotation about the pin.
    pub fn rotation(&self) -> Affine {
        let a = self.angle();
        if a == 0.0 {
            return Affine::IDENTITY;
        }
        let c = self.pin().to_vec2();
        Affine::translate(c) * Affine::rotate(a.to_radians()) * Affine::translate(-c)
    }

    /// The axis-aligned page bounds of the rotated box.
    pub fn box_bounds(&self) -> Rect {
        crate::geom::map_rect(self.rotation(), self.local_rect())
    }

    /// Whether the fill shows: `FillPattern` is not 0.
    pub fn fills(&self) -> bool {
        self.number_or(names::FILL_PATTERN, 1.0) != 0.0
    }

    /// The line's pattern: 0 none, 1 solid, 2 and up the dashes.
    pub fn line_pattern(&self) -> i32 {
        self.number_or(names::LINE_PATTERN, 1.0) as i32
    }

    /// Whether the shape shows arrow heads: a connector, or a drawn open line (one open geometry
    /// section).
    pub fn takes_arrows(&self) -> bool {
        self.is_connector()
            || (self.kind == ShapeKind::Path && matches!(self.geometry.as_slice(), [sec] if !sec.is_closed()))
    }

    pub fn fill_color(&self) -> Color {
        self.color_or(names::FILL_FOREGND, Color::WHITE)
    }

    pub fn line_color(&self) -> Color {
        self.color_or(names::LINE_COLOR, Color::BLACK)
    }

    /// The fill colour as drawn: [`fill_color`](Self::fill_color) through its transparency.
    pub fn fill_paint(&self) -> Color {
        self.fill_color().with_transparency(self.number_or(names::FILL_TRANS, 0.0))
    }

    /// The gradient fill, when the shape has one: its colours (through the fill transparency),
    /// its angle and whether it is radial.
    /// Patterns 25 to 40 of older drawings are gradients too.
    pub fn fill_gradient(&self) -> Option<FillGradient> {
        let trans = self.number_or(names::FILL_TRANS, 0.0);
        let to = self.color_or(names::FILL_BKGND, Color::WHITE).with_transparency(trans);
        if self.number_or(names::FILL_GRADIENT, 0.0) == 0.0 {
            let (angle_deg, radial) = crate::patterns::legacy_gradient(self.fill_pattern())?;
            return Some(FillGradient { from: self.fill_paint(), to, angle_deg, radial });
        }
        Some(FillGradient {
            from: self.fill_paint(),
            to,
            angle_deg: self.number_or(names::FILL_GRADIENT_ANGLE, DEFAULT_GRADIENT_ANGLE),
            radial: self.number_or(names::FILL_GRADIENT_DIR, 0.0) != 0.0,
        })
    }

    /// The `FillPattern` number: 0 no fill, 1 solid (the default), see [`crate::patterns`].
    pub fn fill_pattern(&self) -> i32 {
        self.number_or(names::FILL_PATTERN, 1.0).round() as i32
    }

    /// The hatched fill, when the shape has one and no gradient.
    pub fn fill_hatch(&self) -> Option<FillHatch> {
        if self.number_or(names::FILL_GRADIENT, 0.0) != 0.0 {
            return None;
        }
        let pattern = *crate::patterns::fill_pattern(self.fill_pattern())?;
        let trans = self.number_or(names::FILL_TRANS, 0.0);
        let background = self.color_or(names::FILL_BKGND, Color::WHITE).with_transparency(trans);
        Some(FillHatch { pattern, color: self.fill_paint(), background })
    }

    /// The line colour as drawn: [`line_color`](Self::line_color) through its transparency.
    pub fn line_paint(&self) -> Color {
        self.line_color().with_transparency(self.number_or(names::LINE_TRANS, 0.0))
    }

    /// The address of the shape's first hyperlink that has one (`Hyperlink.<row>.Address`).
    pub fn hyperlink_address(&self) -> Option<String> {
        self.cells
            .keys()
            .filter(|k| k.starts_with("Hyperlink.") && k.ends_with(".Address"))
            .map(|k| self.text_value(k).trim().to_owned())
            .find(|a| !a.is_empty())
    }

    /// The drop shadow, when the shape has one: its colour (through its transparency) and how far
    /// it lies from the shape (mm, y down; 2 mm right and down unless set).
    pub fn shadow(&self) -> Option<(Color, Vec2)> {
        if self.number_or(names::SHADOW_PATTERN, 0.0) == 0.0 {
            return None;
        }
        let color = self.color_or(names::SHADOW_COLOR, Color::rgb(128, 128, 128));
        let offset = Vec2::new(
            self.number_or(names::SHADOW_OFFSET_X, DEFAULT_SHADOW_MM),
            self.number_or(names::SHADOW_OFFSET_Y, DEFAULT_SHADOW_MM),
        );
        Some((color.with_transparency(self.number_or(names::SHADOW_TRANS, 0.0)), offset))
    }

    pub fn text_color(&self) -> Color {
        self.color_or(names::CHAR_COLOR, Color::BLACK)
    }

    /// Line weight in mm.
    pub fn line_weight(&self) -> f64 {
        self.number_or(names::LINE_WEIGHT, 0.35)
    }

    /// Text size in points.
    pub fn char_size(&self) -> f64 {
        self.number_or(names::CHAR_SIZE, 10.0)
    }

    /// The colour in cell `name`, or `fallback` when it is missing or no colour.
    pub fn color_or(&self, name: &str, fallback: Color) -> Color {
        self.value(name).and_then(|v| Color::parse(&v.to_text())).unwrap_or(fallback)
    }

    // --- geometry ----------------------------------------------------------------------------

    /// Maps shape-local coordinates (mm at the reference size, y down) to page coordinates: scale
    /// to the current size, flip about the box centre, rotate about the pin, translate.
    pub fn local_to_page(&self) -> Affine {
        let s = self.size();
        let sx = if self.ref_size.width > GEOM_EPS { s.width / self.ref_size.width } else { 1.0 };
        let sy = if self.ref_size.height > GEOM_EPS { s.height / self.ref_size.height } else { 1.0 };
        let mut t = Affine::translate(self.pin().to_vec2());
        let a = self.angle();
        if a != 0.0 {
            t *= Affine::rotate(a.to_radians());
        }
        t * Affine::scale_non_uniform(if self.flip_x() { -1.0 } else { 1.0 }, if self.flip_y() { -1.0 } else { 1.0 })
            * Affine::translate(Vec2::new(-s.width / 2.0, -s.height / 2.0))
            * Affine::scale_non_uniform(sx, sy)
    }

    /// The page position of connection point `index`; the pin when out of range.
    pub fn connection_point_on_page(&self, index: usize) -> Point {
        match self.connections.get(index) {
            Some(cp) => self.local_to_page() * cp.pos,
            None => self.pin(),
        }
    }

    /// The closed outline in page coordinates, from the top centre, clockwise on screen. Empty for
    /// connectors. Path and Group shapes: the first visible closed section, else the first visible
    /// open one, else the shape box.
    pub fn outline(&self) -> BezPath {
        if self.is_connector() {
            return BezPath::new();
        }
        if matches!(self.kind, ShapeKind::Path | ShapeKind::Group) {
            let visible = || self.geometry.iter().filter(|s| !s.no_show && !s.rows.is_empty());
            if let Some(best) = visible().find(|s| s.is_closed()).or_else(|| visible().next()) {
                return self.local_to_page() * best.path();
            }
        }
        let r = self.local_rect();
        let c = r.center();
        let mut b = PathBuilder::default();
        match self.kind {
            ShapeKind::Ellipse => {
                let map = Affine::translate(c.to_vec2()) * Affine::scale_non_uniform(r.width() / 2.0, r.height() / 2.0);
                b.move_to(Point::new(c.x, r.y0));
                b.circle_arc(Point::ZERO, 1.0, -PI / 2.0, 2.0 * PI, map);
                b.close();
            }
            ShapeKind::Diamond => {
                b.move_to(Point::new(c.x, r.y0));
                b.line_to(Point::new(r.x1, c.y));
                b.line_to(Point::new(c.x, r.y1));
                b.line_to(Point::new(r.x0, c.y));
                b.close();
            }
            _ => {
                b.move_to(Point::new(c.x, r.y0));
                b.line_to(Point::new(r.x1, r.y0));
                b.line_to(Point::new(r.x1, r.y1));
                b.line_to(Point::new(r.x0, r.y1));
                b.line_to(Point::new(r.x0, r.y0));
                b.close();
            }
        }
        if self.angle() != 0.0 { self.rotation() * b.path } else { b.path }
    }

    /// Everything to draw for the body, in page coordinates. Path and Group shapes: the visible
    /// sections (no-fill and open sections stroke only, no-line sections fill only). Other kinds:
    /// fill = stroke = outline. Empty for connectors.
    pub fn draw_paths(&self) -> ShapePaths {
        let mut out = ShapePaths::default();
        if self.is_connector() {
            return out;
        }
        if !matches!(self.kind, ShapeKind::Path | ShapeKind::Group) {
            out.fill = self.outline();
            out.stroke = out.fill.clone();
            return out;
        }
        let t = self.local_to_page();
        for sec in self.geometry.iter().filter(|s| !s.no_show) {
            let p = t * sec.path();
            if !sec.no_line {
                out.stroke.extend(p.iter());
            }
            if !sec.no_fill && sec.is_closed() {
                out.fill.extend(p.iter());
            }
        }
        out
    }

    /// The id of the group the shape belongs to.
    pub fn parent_group_id(&self) -> Option<ShapeId> {
        ShapeId::parse(&self.text_value(names::GROUP_ID))
    }
}
