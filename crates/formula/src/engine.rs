//! Document-level formula engine: dependency graph per page, incremental recalculation, cycle
//! detection, theme resolution.
//!
//! Ported from formula/Engine.h and formula/Engine.cpp. The C++ engine was a `FormulaHook`
//! installed on the document and notified by commands; here the caller drives it explicitly:
//! [`Engine::recalc_page`] / [`Engine::recalc_all`] after loading, [`Engine::cells_changed`] after
//! every edit (the C++ `cellsChanged`), [`Engine::reset`] when the document is replaced.
//!
//! # Which cells are formulas
//! - shape cells whose [`Cell::formula`] is a real formula (not empty / `Inh` / `No Formula`);
//! - [`GeometryRow::formulas`](diagcraft_model::GeometryRow) (`Geometry<s>.<X|Y|A|B|C|D><r>`,
//!   1-based like VSDX editors);
//! - [`ConnectionPoint::formulas`](diagcraft_model::ConnectionPoint)
//!   (`Connections.<X|Y|DirX|DirY><i>`).
//!
//! Transform cells (PinX, PinY, Angle, LocPin*, Begin*, End*) keep their formula text for export
//! but are never driven by it: they are owned by the editor (groups are flattened, so the format's
//! parent-relative transform formulas do not apply). See [`Engine::is_passive_cell`].
//!
//! # Unit boundary
//! Formulas are ShapeSheet formulas and see ShapeSheet semantics: PinY is y-up from the page bottom, Angle
//! is counter-clockwise, geometry is local y-up. Model cells (Width, Height, LineWeight in mm,
//! CharSize in pt, colours `#rrggbb`) are converted on read and write; pass-through cells hold raw
//! VSDX values (inches, radians) and stay in those units.
//!
//! # Errors
//! Unknown functions/cells, type errors and cycles keep the cell's last value and record a
//! [`Diagnostic`] (cycles also set the error flag). Application-internal functions and THEMEVAL() with a
//! stored value keep the stored value silently.

use crate::evaluator::{EvalContext, evaluate, evaluate_formula};
use crate::functions::palette_color;
use crate::parser::{Node, Ref, Sheet, collect_refs, is_literal_formula, parse};
use crate::theme::{Theme, ThemeContext};
use crate::value::{Dim, ErrorCode, MM_PER_INCH, PI, Value, color_name, value_from_raw};
use base64::Engine as _;
use diagcraft_model::{
    Cell, CellValue, Color, Document, GeomRowType, Page, PageId, Shape, ShapeId, names, resolve_endpoint,
};
use std::collections::{HashMap, HashSet, VecDeque};

/// A formula that failed: unknown function/cell, type error, parse error or cycle.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub page: PageId,
    pub shape: ShapeId,
    /// Canonical cell name (`User.A`, `Geometry1.X2`, `Connections.X1`).
    pub cell: String,
    pub formula: String,
    pub message: String,
    pub code: ErrorCode,
}

/// A shape cell: shape + canonical cell name.
type Key = (ShapeId, String);
type DiagKey = (PageId, ShapeId, String);

const MODEL_LENGTH_CELLS: [&str; 3] = [names::WIDTH, names::HEIGHT, names::LINE_WEIGHT];
const MODEL_COLOR_CELLS: [&str; 3] = [names::FILL_FOREGND, names::LINE_COLOR, names::CHAR_COLOR];
const MODEL_SCALAR_CELLS: [&str; 6] =
    [names::FILL_PATTERN, names::LINE_PATTERN, names::BEGIN_ARROW, names::END_ARROW, names::FLIP_X, names::FLIP_Y];
/// Raw VSDX pass-through cells holding lengths (inches).
const RAW_LENGTH_CELLS: [&str; 18] = [
    "TxtPinX",
    "TxtPinY",
    "TxtWidth",
    "TxtHeight",
    "TxtLocPinX",
    "TxtLocPinY",
    "LeftMargin",
    "RightMargin",
    "TopMargin",
    "BottomMargin",
    "Rounding",
    "ShapeShdwOffsetX",
    "ShapeShdwOffsetY",
    "DefaultTabStop",
    "ShapeShdwBlur",
    "SketchAmount",
    "GlowSize",
    "SoftEdgesSize",
];
/// Raw VSDX pass-through cells holding angles (radians).
const RAW_ANGLE_CELLS: [&str; 4] = ["TxtAngle", "ShapeShdwObliqueAngle", "FillGradientAngle", "LineGradientAngle"];
/// Cells whose formulas are kept but never evaluated (plus every imported-id cell).
const PASSIVE_CELLS: [&str; 11] = [
    names::PIN_X,
    names::PIN_Y,
    names::ANGLE,
    "LocPinX",
    "LocPinY",
    "BeginX",
    "BeginY",
    "EndX",
    "EndY",
    names::ROUTE_STYLE,
    names::GROUP_ID,
];
const CONNECTION_FIELDS: [&str; 5] = ["X", "Y", "DirX", "DirY", "Type"];

fn raw_dim(cell: &str) -> Dim {
    if RAW_LENGTH_CELLS.contains(&cell) {
        return Dim::Length;
    }
    if RAW_ANGLE_CELLS.contains(&cell) {
        return Dim::Angle;
    }
    if cell.starts_with("Control.") && [".X", ".Y", ".XDyn", ".YDyn"].iter().any(|s| cell.ends_with(s)) {
        return Dim::Length;
    }
    Dim::Scalar
}

/// `#rrggbb` of a colour value, `#...` string or palette index.
fn color_from_value(v: &Value) -> Option<String> {
    if let Some(c) = v.to_color() {
        return Some(color_name(c));
    }
    v.try_number().and_then(palette_color).map(color_name)
}

/// A result stored in a pass-through cell: raw VSDX units.
fn raw_from_value(v: &Value) -> CellValue {
    if v.is_string() {
        return CellValue::Text(v.str.clone());
    }
    if v.dim == Dim::Color {
        return CellValue::Text(v.to_string());
    }
    CellValue::Number(v.internal())
}

/// `s` split into a non-empty prefix and non-empty trailing ASCII digits.
fn split_trailing_digits(s: &str) -> Option<(&str, &str)> {
    let k = s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    (k > 0 && k < s.len()).then(|| s.split_at(k))
}

/// `Geometry2.X3` -> (section 1, field `X`, row 2).
fn parse_geometry_cell(c: &str) -> Option<(usize, String, usize)> {
    let rest = c.strip_prefix("Geometry")?;
    let (sec, rest) = rest.split_once('.')?;
    if sec.is_empty() || !sec.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (field, row) = split_trailing_digits(rest)?;
    if !field.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let sec: usize = sec.parse().ok()?;
    let row: usize = row.parse().ok()?;
    Some((sec.checked_sub(1)?, field.to_owned(), row.checked_sub(1)?))
}

/// `Connections.X2` -> (index 1, `X`); `Connections.Name.X` -> (index of the row named Name, `X`).
fn parse_connection_cell(s: &Shape, c: &str) -> Option<(usize, String)> {
    let rest = c.strip_prefix("Connections.")?;
    if let Some((field, n)) = split_trailing_digits(rest)
        && CONNECTION_FIELDS.contains(&field)
    {
        let n: usize = n.parse().ok()?;
        return Some((n.checked_sub(1)?, field.to_owned()));
    }
    let (name, field) = rest.split_once('.')?;
    if name.is_empty() || !CONNECTION_FIELDS.contains(&field) {
        return None;
    }
    let index = s.connections.iter().position(|cp| cp.name == name)?;
    Some((index, field.to_owned()))
}

/// Integer value of a cell, as `QVariant::toInt`.
fn cell_int(v: &CellValue) -> Option<i32> {
    match v {
        CellValue::Number(n) => Some(n.round() as i32),
        CellValue::Bool(b) => Some(i32::from(*b)),
        CellValue::Text(t) => t.trim().parse().ok(),
        CellValue::Empty => None,
    }
}

/// Scale from the geometry reference size to the current size, and the current height.
struct Scale {
    sx: f64,
    sy: f64,
    h: f64,
}

fn scale_of(s: &Shape) -> Scale {
    let size = s.size();
    let r = s.ref_size;
    Scale {
        sx: if r.width > 1e-9 { size.width / r.width } else { 1.0 },
        sy: if r.height > 1e-9 { size.height / r.height } else { 1.0 },
        h: size.height,
    }
}

struct FNode {
    shape: ShapeId,
    cell: String,
    formula: String,
    ast: Option<Node>,
    parse_error: String,
    deps: Vec<Key>,
    value: Value,
    evaluated: bool,
    error: bool,
}

#[derive(Default)]
struct PageGraph {
    signature: u64,
    by_id: HashMap<i32, ShapeId>,
    by_name: HashMap<String, ShapeId>,
    /// Position of each shape in `Page::shapes` when the graph was built.
    shape_index: HashMap<ShapeId, usize>,
    nodes: Vec<FNode>,
    index: HashMap<Key, usize>,
    dependents: HashMap<Key, Vec<usize>>,
    by_shape: HashMap<ShapeId, Vec<usize>>,
}

/// Where a reference points.
enum Target {
    Cell(Key),
    Page(String),
    Doc,
    Missing,
}

fn page_signature(page: &Page) -> u64 {
    let mut sig = page.shapes.len() as u64;
    for s in &page.shapes {
        let u = s.id.0.as_u128();
        sig = sig.wrapping_mul(1_099_511_628_211) ^ ((u >> 64) as u64 ^ u as u64);
    }
    sig
}

impl PageGraph {
    fn resolve_key(&self, self_id: Option<ShapeId>, r: &Ref) -> Target {
        let target = match r.sheet {
            Sheet::Local => self_id,
            Sheet::Id => self.by_id.get(&r.id).copied(),
            Sheet::Name => self.by_name.get(&r.sheet_name).copied(),
            Sheet::Page => return Target::Page(r.cell.clone()),
            Sheet::Doc => return Target::Doc,
        };
        match target {
            Some(id) => Target::Cell((id, Engine::canonical_cell(&r.cell))),
            None => Target::Missing,
        }
    }

    fn add_node(&mut self, s: ShapeId, cell: String, formula: &str) {
        let (ast, parse_error) = match parse(formula) {
            Ok(n) => (Some(n), String::new()),
            Err(e) => (None, e.message),
        };
        let idx = self.nodes.len();
        self.index.insert((s, cell.clone()), idx);
        self.by_shape.entry(s).or_default().push(idx);
        self.nodes.push(FNode {
            shape: s,
            cell,
            formula: formula.to_owned(),
            ast,
            parse_error,
            deps: Vec::new(),
            value: Value::default(),
            evaluated: false,
            error: false,
        });
    }

    fn add_shape_nodes(&mut self, s: &Shape) {
        for (name, cell) in &s.cells {
            if is_literal_formula(&cell.formula) || Engine::is_passive_cell(name) {
                continue;
            }
            self.add_node(s.id, name.clone(), &cell.formula);
        }
        for (si, sec) in s.geometry.iter().enumerate() {
            for (ri, row) in sec.rows.iter().enumerate() {
                for (field, f) in row.formulas.iter().filter(|(_, f)| !is_literal_formula(f)) {
                    self.add_node(s.id, format!("Geometry{}.{}{}", si + 1, field, ri + 1), f);
                }
            }
        }
        for (i, cp) in s.connections.iter().enumerate() {
            for (field, f) in cp.formulas.iter().filter(|(_, f)| !is_literal_formula(f)) {
                self.add_node(s.id, format!("Connections.{}{}", field, i + 1), f);
            }
        }
    }

    /// Ported from `Engine::Impl::build`.
    fn build(page: &Page) -> PageGraph {
        let mut g = PageGraph { signature: page_signature(page), ..PageGraph::default() };
        for (i, s) in page.shapes.iter().enumerate() {
            g.shape_index.insert(s.id, i);
            if let Some(vid) = s.value("Visio.ID").and_then(cell_int).filter(|&v| v > 0) {
                g.by_id.entry(vid).or_insert(s.id);
            }
            let name_u = s.text_value("Visio.NameU");
            if !name_u.is_empty() {
                g.by_name.entry(name_u).or_insert(s.id);
            }
        }
        for s in &page.shapes {
            g.add_shape_nodes(s);
        }
        for i in 0..g.nodes.len() {
            let mut refs = Vec::new();
            if let Some(ast) = &g.nodes[i].ast {
                collect_refs(ast, &mut refs);
            }
            let shape = g.nodes[i].shape;
            let mut seen: HashSet<Key> = HashSet::new();
            let mut deps = Vec::new();
            for r in &refs {
                if let Target::Cell(k) = g.resolve_key(Some(shape), r)
                    && seen.insert(k.clone())
                {
                    deps.push(k);
                }
            }
            let cell = &g.nodes[i].cell;
            if cell.starts_with("Geometry") || cell.starts_with("Connections.") {
                // stored geometry is scaled by Width/Height: the conversion depends on the size
                for c in [names::WIDTH, names::HEIGHT] {
                    let k = (shape, c.to_owned());
                    if seen.insert(k.clone()) {
                        deps.push(k);
                    }
                }
            }
            for k in &deps {
                g.dependents.entry(k.clone()).or_default().push(i);
            }
            g.nodes[i].deps = deps;
        }
        g
    }

    fn shape<'p>(&self, page: &'p Page, id: ShapeId) -> Option<&'p Shape> {
        self.shape_index.get(&id).and_then(|&i| page.shapes.get(i)).filter(|s| s.id == id)
    }
}

// --- VSDX view of the model -------------------------------------------------------------------

fn page_cell(page: &Page, name: &str) -> Value {
    match name {
        "PageWidth" => Value::length_mm(page.size.width),
        "PageHeight" => Value::length_mm(page.size.height),
        "PageScale" | "DrawingScale" => Value::length_in(1.0),
        "DrawingSizeType" | "DrawingScaleType" => Value::scalar(0.0),
        _ => Value::error(ErrorCode::Ref, format!("unknown page cell ThePage!{name}")),
    }
}

/// Transform cells in VSDX coordinates (relative to the page's bottom-left corner, y up).
fn read_transform(page: &Page, s: &Shape, c: &str) -> Option<Value> {
    let page_h = page.origin.y + page.size.height;
    let ox = page.origin.x;
    if s.is_connector() {
        let b = resolve_endpoint(page, s, 0);
        let e = resolve_endpoint(page, s, 1);
        return Some(match c {
            "BeginX" => Value::length_mm(b.x - ox),
            "BeginY" => Value::length_mm(page_h - b.y),
            "EndX" => Value::length_mm(e.x - ox),
            "EndY" => Value::length_mm(page_h - e.y),
            names::PIN_X => Value::length_mm((b.x + e.x) / 2.0 - ox),
            names::PIN_Y => Value::length_mm(page_h - (b.y + e.y) / 2.0),
            names::WIDTH => Value::length_mm(e.x - b.x),
            names::HEIGHT => Value::length_mm(b.y - e.y),
            names::ANGLE => Value::angle_deg(0.0),
            _ => return None,
        });
    }
    let pin = s.pin();
    let size = s.size();
    Some(match c {
        names::PIN_X => Value::length_mm(pin.x - ox),
        names::PIN_Y => Value::length_mm(page_h - pin.y),
        names::ANGLE => Value::angle_deg(-s.angle()),
        "LocPinX" if !s.has_cell(c) => Value::length_mm(size.width / 2.0),
        "LocPinY" if !s.has_cell(c) => Value::length_mm(size.height / 2.0),
        _ => return None,
    })
}

fn read_geometry(s: &Shape, c: &str, sec: usize, field: &str, row: usize) -> Value {
    let Some(r) = s.geometry.get(sec).and_then(|g| g.rows.get(row)) else {
        return Value::error(ErrorCode::Ref, format!("no geometry row {c}"));
    };
    let k = scale_of(s);
    match (field, r.kind) {
        ("X", _) => Value::length_mm(r.x * k.sx),
        ("Y", _) => Value::length_mm(k.h - r.y * k.sy),
        ("A", GeomRowType::ArcTo) => Value::length_mm(r.a * (k.sx * k.sy).abs().sqrt()),
        ("A", GeomRowType::EllipticalArcTo | GeomRowType::Ellipse) => Value::length_mm(r.a * k.sx),
        ("B", GeomRowType::EllipticalArcTo | GeomRowType::Ellipse) => Value::length_mm(k.h - r.b * k.sy),
        ("C", GeomRowType::EllipticalArcTo) => Value::angle_rad(-r.c),
        ("D", GeomRowType::EllipticalArcTo) => Value::scalar(r.d),
        ("C", GeomRowType::Ellipse) => Value::length_mm(r.c * k.sx),
        ("D", GeomRowType::Ellipse) => Value::length_mm(k.h - r.d * k.sy),
        _ => Value::error(ErrorCode::Ref, format!("unsupported geometry cell {c}")),
    }
}

fn read_connection(s: &Shape, c: &str, idx: usize, field: &str) -> Value {
    let Some(p) = s.connections.get(idx) else {
        return Value::error(ErrorCode::Ref, format!("no connection row {c}"));
    };
    let k = scale_of(s);
    match field {
        "X" => Value::length_mm(p.pos.x * k.sx),
        "Y" => Value::length_mm(k.h - p.pos.y * k.sy),
        "DirX" => Value::scalar(p.dir.x),
        "DirY" => Value::scalar(-p.dir.y),
        _ => Value::scalar(f64::from(p.kind)),
    }
}

/// A pass-through cell: raw VSDX units.
fn read_raw(c: &str, v: &CellValue) -> Value {
    let num = match v {
        CellValue::Text(t) => return value_from_raw(t, raw_dim(c)),
        CellValue::Number(n) => *n,
        CellValue::Bool(b) => f64::from(u8::from(*b)),
        CellValue::Empty => return Value::string(""),
    };
    match raw_dim(c) {
        Dim::Length => Value::length_in(num),
        Dim::Angle => Value::angle_rad(num),
        _ => Value::scalar(num),
    }
}

/// Reads a cell with ShapeSheet semantics. Ported from `Engine::Impl::readCell`.
fn read_cell(page: &Page, s: &Shape, c: &str) -> Value {
    if let Some(v) = read_transform(page, s, c) {
        return v;
    }
    if MODEL_LENGTH_CELLS.contains(&c) {
        return Value::length_mm(s.number(c));
    }
    if c == names::CHAR_SIZE {
        return Value::length_mm(s.char_size() * MM_PER_INCH / 72.0);
    }
    if MODEL_COLOR_CELLS.contains(&c) {
        return match Color::parse(&s.text_value(c)) {
            Some(col) => Value::color(col),
            None => Value::error(ErrorCode::Value, "no colour"),
        };
    }
    if MODEL_SCALAR_CELLS.contains(&c) {
        return Value::scalar(s.number(c));
    }
    if let Some((sec, field, row)) = parse_geometry_cell(c) {
        return read_geometry(s, c, sec, &field, row);
    }
    if let Some((idx, field)) = parse_connection_cell(s, c) {
        return read_connection(s, c, idx, &field);
    }
    if let Some(v) = s.value(c) {
        return read_raw(c, v);
    }
    if c == "TheText" {
        return Value::string(s.text.clone());
    }
    Value::error(ErrorCode::Ref, format!("unknown cell {c}"))
}

fn set_model(s: &mut Shape, c: &str, value: CellValue, formula: &str) {
    s.set_cell(c, Cell::with_formula(value, formula));
}

fn write_geometry(s: &mut Shape, sec: usize, field: &str, row: usize, v: &Value) -> bool {
    let k = scale_of(s);
    let Some(r) = s.geometry.get_mut(sec).and_then(|g| g.rows.get_mut(row)) else { return false };
    if !v.is_number() {
        return false;
    }
    let ix = |mm: f64| if k.sx != 0.0 { mm / k.sx } else { mm };
    let iy = |mm: f64| if k.sy != 0.0 { (k.h - mm) / k.sy } else { k.h - mm };
    let mm = v.as_mm();
    match (field, r.kind) {
        ("X", _) => r.x = ix(mm),
        ("Y", _) => r.y = iy(mm),
        ("A", GeomRowType::ArcTo) => {
            let sc = (k.sx * k.sy).abs().sqrt();
            r.a = if sc > 0.0 { mm / sc } else { mm };
        }
        ("A", GeomRowType::EllipticalArcTo | GeomRowType::Ellipse) => r.a = ix(mm),
        ("B", GeomRowType::EllipticalArcTo | GeomRowType::Ellipse) => r.b = iy(mm),
        ("C", GeomRowType::EllipticalArcTo) => r.c = -(v.as_degrees() * PI / 180.0),
        ("D", GeomRowType::EllipticalArcTo) => r.d = v.to_number(),
        ("C", GeomRowType::Ellipse) => r.c = ix(mm),
        ("D", GeomRowType::Ellipse) => r.d = iy(mm),
        _ => return false,
    }
    true
}

fn write_connection(s: &mut Shape, idx: usize, field: &str, v: &Value) -> bool {
    let k = scale_of(s);
    let Some(p) = s.connections.get_mut(idx) else { return false };
    if !v.is_number() {
        return false;
    }
    match field {
        "X" => p.pos.x = if k.sx != 0.0 { v.as_mm() / k.sx } else { v.as_mm() },
        "Y" => p.pos.y = if k.sy != 0.0 { (k.h - v.as_mm()) / k.sy } else { k.h - v.as_mm() },
        "DirX" => p.dir.x = v.to_number(),
        "DirY" => p.dir.y = -v.to_number(),
        _ => p.kind = v.to_number() as i32,
    }
    true
}

/// Writes an evaluated result. Returns false when the value cannot be stored in the cell.
/// Ported from `Engine::Impl::writeCell`.
fn write_cell(s: &mut Shape, c: &str, v: &Value, formula: &str) -> bool {
    if MODEL_LENGTH_CELLS.contains(&c) {
        if !v.is_number() {
            return false;
        }
        let mut mm = v.as_mm();
        if c != names::LINE_WEIGHT || mm >= 0.0 {
            if c == names::WIDTH || c == names::HEIGHT {
                mm = mm.abs();
            }
            set_model(s, c, CellValue::Number(mm), formula);
        }
        return true;
    }
    if c == names::CHAR_SIZE {
        if !v.is_number() {
            return false;
        }
        set_model(s, c, CellValue::Number(v.as_mm() * 72.0 / MM_PER_INCH), formula);
        return true;
    }
    if MODEL_COLOR_CELLS.contains(&c) {
        let Some(name) = color_from_value(v) else { return false };
        set_model(s, c, CellValue::Text(name), formula);
        return true;
    }
    if MODEL_SCALAR_CELLS.contains(&c) {
        if !v.is_number() {
            return false;
        }
        set_model(s, c, CellValue::Number(v.to_number()), formula);
        return true;
    }
    if let Some((sec, field, row)) = parse_geometry_cell(c) {
        return write_geometry(s, sec, &field, row, v);
    }
    if let Some((idx, field)) = parse_connection_cell(s, c) {
        return write_connection(s, idx, &field, v);
    }
    // pass-through cell: raw VSDX units
    set_model(s, c, raw_from_value(v), formula);
    true
}

/// Formula text of a node key in the model (empty if none / not a formula node).
fn model_formula(s: &Shape, c: &str) -> String {
    if let Some((sec, field, row)) = parse_geometry_cell(c) {
        return s
            .geometry
            .get(sec)
            .and_then(|g| g.rows.get(row))
            .and_then(|r| r.formulas.get(&field))
            .cloned()
            .unwrap_or_default();
    }
    if let Some((idx, field)) = parse_connection_cell(s, c) {
        return s.connections.get(idx).and_then(|p| p.formulas.get(&field)).cloned().unwrap_or_default();
    }
    if Engine::is_passive_cell(c) {
        return String::new();
    }
    s.cell(c).map(|cell| cell.formula.clone()).unwrap_or_default()
}

// --- evaluation --------------------------------------------------------------------------------

struct NodeContext<'a> {
    graph: &'a PageGraph,
    page: &'a Page,
    self_shape: Option<&'a Shape>,
    /// The evaluated cell (empty for ad-hoc evaluation).
    cell: &'a str,
    theme: &'a Theme,
}

impl EvalContext for NodeContext<'_> {
    fn reference(&mut self, r: &Ref) -> Value {
        let key = match self.graph.resolve_key(self.self_shape.map(|s| s.id), r) {
            Target::Cell(k) => k,
            Target::Page(cell) => return page_cell(self.page, &cell),
            Target::Doc => return Value::error(ErrorCode::Ref, "document cells are not supported"),
            Target::Missing => {
                return Value::error(ErrorCode::Ref, format!("unknown sheet in reference to {}", r.cell));
            }
        };
        if let Some(&i) = self.graph.index.get(&key) {
            let n = &self.graph.nodes[i];
            if n.evaluated && !n.value.is_error() {
                return n.value.clone();
            }
        }
        match self.graph.shape(self.page, key.0) {
            Some(s) => read_cell(self.page, s, &key.1),
            None => Value::error(ErrorCode::Ref, format!("unknown shape in reference to {}", r.cell)),
        }
    }

    fn theme_value(&mut self, ty: &str, fallback: Option<&Value>) -> Value {
        // A stored value is authoritative (the authoring application computed it with the full theme engine).
        if let Some(me) = self.self_shape
            && !self.cell.is_empty()
            && let Some(v) = me.value(self.cell)
            && *v != CellValue::Empty
            && v.to_text() != "Themed"
        {
            return Value::error(ErrorCode::Cached, "");
        }
        if let Some(me) = self.self_shape
            && self.theme.is_valid()
        {
            let t = if !ty.is_empty() {
                ty
            } else if self.cell == names::CHAR_COLOR {
                "Char.Color"
            } else {
                self.cell
            };
            if let Some(v) = self.theme.value(t, &theme_context(me)) {
                let s = v.to_text();
                if s.starts_with('#') {
                    return Value::color(Color::parse(&s).unwrap_or(Color::BLACK));
                }
                if t == names::LINE_WEIGHT {
                    return Value::length_in(v.to_number().unwrap_or(0.0));
                }
                return match v.to_number() {
                    Some(n) => Value::scalar(n),
                    None => Value::string(s),
                };
            }
        }
        fallback.cloned().unwrap_or_else(|| Value::error(ErrorCode::Cached, ""))
    }
}

/// The formula engine: one dependency graph per page, diagnostics, the theme.
#[derive(Default)]
pub struct Engine {
    graphs: HashMap<PageId, PageGraph>,
    theme: Theme,
    diags: HashMap<DiagKey, Diagnostic>,
    evaluations: u64,
}

impl Engine {
    /// An engine without a theme.
    pub fn new() -> Self {
        Self::default()
    }

    /// An engine resolving THEMEVAL() with `theme`.
    pub fn with_theme(theme: Theme) -> Self {
        Engine { theme, ..Self::default() }
    }

    /// A new engine for `doc`: loads the theme from the document's pass-through store
    /// ([`document_theme`]) and recalculates every page. Replaces the C++ `attach(doc)`.
    pub fn attach(doc: &mut Document) -> Self {
        let mut engine = Self::with_theme(document_theme(doc));
        engine.recalc_all(doc);
        engine
    }

    /// Rebuilds every page graph and evaluates every formula in dependency order.
    pub fn recalc_all(&mut self, doc: &mut Document) {
        self.graphs.clear();
        for page in &mut doc.pages {
            self.recalc_page(page);
        }
    }

    /// Rebuilds the page's graph and evaluates all its formulas in dependency order. Returns the
    /// page's diagnostics.
    pub fn recalc_page(&mut self, page: &mut Page) -> Vec<Diagnostic> {
        let mut g = PageGraph::build(page);
        let all: Vec<usize> = (0..g.nodes.len()).collect();
        self.run(page, &mut g, &all);
        self.graphs.insert(page.id, g);
        self.page_diagnostics(page.id)
    }

    /// Re-reads the page structure (after editing cells or formulas without notifying the engine).
    pub fn rebuild(&mut self, page: &Page) {
        self.graphs.insert(page.id, PageGraph::build(page));
    }

    /// Drops every graph; they are rebuilt on next use.
    pub fn invalidate(&mut self) {
        self.graphs.clear();
    }

    /// Drops every graph and diagnostic (the document was replaced).
    pub fn reset(&mut self) {
        self.graphs.clear();
        self.diags.clear();
    }

    /// Forgets a deleted page.
    pub fn remove_page(&mut self, page: PageId) {
        self.graphs.remove(&page);
        self.diags.retain(|k, _| k.0 != page);
    }

    /// The page's graph, rebuilt when the shapes changed; taken out of the map while in use.
    fn take_graph(&mut self, page: &Page) -> PageGraph {
        match self.graphs.remove(&page.id) {
            Some(g) if g.signature == page_signature(page) => g,
            _ => PageGraph::build(page),
        }
    }

    /// Recalculates the cells depending on `cells` (and `cells` themselves when they hold
    /// formulas). An empty cell name means the whole shape (added or replaced). New or changed
    /// formula texts rebuild the graph. Ported from `Engine::cellsChanged`.
    pub fn cells_changed(&mut self, page: &mut Page, cells: &[(ShapeId, &str)]) {
        let mut g = self.take_graph(page);
        // formula texts changed (or new formula cells) -> rebuild the graph
        let rebuild = cells.iter().filter(|(_, c)| !c.is_empty()).any(|&(id, c)| {
            let Some(s) = page.shape(id) else { return false };
            let f = model_formula(s, c);
            let node = g.index.get(&(id, c.to_owned())).map(|&i| &g.nodes[i]);
            let known = node.map_or("", |n| n.formula.as_str());
            (!is_literal_formula(&f) || node.is_some()) && f != known
        });
        if rebuild {
            g = PageGraph::build(page);
        }
        let mut seeds = Vec::new();
        for &(id, c) in cells {
            if page.shape(id).is_none() {
                continue;
            }
            if c.is_empty() {
                seeds.extend(g.by_shape.get(&id).into_iter().flatten().copied());
                continue;
            }
            let k = (id, c.to_owned());
            seeds.extend(g.index.get(&k).copied());
            seeds.extend(g.dependents.get(&k).into_iter().flatten().copied());
        }
        if !seeds.is_empty() {
            self.run(page, &mut g, &seeds);
        }
        self.graphs.insert(page.id, g);
    }

    /// Evaluates a formula in the context of `shape` (`None`: page context). No side effects on
    /// the page.
    pub fn evaluate(&mut self, page: &Page, shape: Option<ShapeId>, formula: &str) -> Value {
        let g = self.take_graph(page);
        let v = {
            let mut ctx = NodeContext {
                graph: &g,
                page,
                self_shape: shape.and_then(|id| page.shape(id)),
                cell: "",
                theme: &self.theme,
            };
            evaluate_formula(formula, &mut ctx)
        };
        self.graphs.insert(page.id, g);
        v
    }

    /// Reads a cell with ShapeSheet semantics (`Width`, `PinY`, `Geometry1.X2`, `User.Gain.Value`, ...).
    pub fn cell_value(&self, page: &Page, shape: &Shape, visio_cell: &str) -> Value {
        read_cell(page, shape, &Self::canonical_cell(visio_cell))
    }

    /// Every current diagnostic, ordered by shape and cell.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut out: Vec<Diagnostic> = self.diags.values().cloned().collect();
        out.sort_by(|a, b| (a.shape, &a.cell).cmp(&(b.shape, &b.cell)));
        out
    }

    /// The diagnostics of one page, ordered by shape and cell.
    pub fn page_diagnostics(&self, page: PageId) -> Vec<Diagnostic> {
        let mut out = self.diagnostics();
        out.retain(|d| d.page == page);
        out
    }

    /// True when the last evaluation of the cell failed (cycle or error); its value is the last
    /// good one.
    pub fn has_error(&self, shape: ShapeId, cell: &str) -> bool {
        let key = (shape, Self::canonical_cell(cell));
        self.graphs.values().find_map(|g| g.index.get(&key).map(|&i| g.nodes[i].error)).unwrap_or(false)
    }

    /// Number of node evaluations since construction (tests/benchmarks).
    pub fn evaluation_count(&self) -> u64 {
        self.evaluations
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Canonical model name of a ShapeSheet cell reference: `Char.Size` -> `CharSize`, `User.X.Value`
    /// -> `User.X`, `Controls.Row_1.Y` -> `Control.Row_1.Y`, `Controls.X1` -> `Control.0.X`,
    /// `Scratch.X1` -> `Scratch.0.X`.
    pub fn canonical_cell(c: &str) -> String {
        if c == "Char.Size" {
            return names::CHAR_SIZE.to_owned();
        }
        if c == "Char.Color" {
            return names::CHAR_COLOR.to_owned();
        }
        if (c.starts_with("User.") || c.starts_with("Prop."))
            && c.ends_with(".Value")
            && c.matches('.').count() == 2
            && let Some(base) = c.strip_suffix(".Value")
        {
            return base.to_owned();
        }
        if c.starts_with("Controls.") {
            let parts: Vec<&str> = c.split('.').collect();
            if let [_, row] = parts[..] {
                if let Some((field, n)) = split_trailing_digits(row)
                    && ["X", "Y", "XDyn", "YDyn"].contains(&field)
                    && let Ok(n) = n.parse::<i64>()
                {
                    return format!("Control.{}.{}", n - 1, field);
                }
                return format!("Control.{row}.X");
            }
            if let [_, row, field] = parts[..] {
                return format!("Control.{row}.{field}");
            }
        }
        if let Some(rest) = c.strip_prefix("Scratch.")
            && let Some((field, n)) = split_trailing_digits(rest)
            && field.bytes().all(|b| b.is_ascii_uppercase())
            && let Ok(n) = n.parse::<i64>()
        {
            return format!("Scratch.{}.{}", n - 1, field);
        }
        c.to_owned()
    }

    /// Cells whose formulas are kept but never evaluated: PinX, PinY, Angle, LocPinX, LocPinY,
    /// BeginX, BeginY, EndX, EndY, RouteStyle, GroupId and every imported-id cell.
    pub fn is_passive_cell(c: &str) -> bool {
        PASSIVE_CELLS.contains(&c) || c.starts_with("Visio.")
    }

    fn record(&mut self, key: DiagKey, formula: &str, code: ErrorCode, message: String) {
        let d =
            Diagnostic { page: key.0, shape: key.1, cell: key.2.clone(), formula: formula.to_owned(), message, code };
        self.diags.insert(key, d);
    }

    /// Ported from `Engine::Impl::evalNode`.
    fn eval_node(&mut self, page: &mut Page, g: &mut PageGraph, i: usize) {
        self.evaluations += 1;
        let shape_id = g.nodes[i].shape;
        let Some(si) = g.shape_index.get(&shape_id).copied().filter(|&si| page.shapes.get(si).is_some()) else {
            return;
        };
        let cell = g.nodes[i].cell.clone();
        let formula = g.nodes[i].formula.clone();
        let dk: DiagKey = (page.id, shape_id, cell.clone());
        let result = {
            let n = &g.nodes[i];
            n.ast.as_ref().map(|ast| {
                let mut ctx =
                    NodeContext { graph: g, page, self_shape: page.shapes.get(si), cell: &cell, theme: &self.theme };
                evaluate(ast, &mut ctx)
            })
        };
        let Some(v) = result else {
            let kept = read_cell(page, &page.shapes[si], &cell);
            let n = &mut g.nodes[i];
            n.value = kept;
            n.evaluated = true;
            n.error = true;
            let msg = format!("parse error: {}", n.parse_error);
            self.record(dk, &formula, ErrorCode::Name, msg);
            return;
        };
        g.nodes[i].evaluated = true;
        if v.is_error() {
            g.nodes[i].value = read_cell(page, &page.shapes[si], &cell); // keep the last value
            g.nodes[i].error = v.error != ErrorCode::Cached;
            if v.error == ErrorCode::Cached {
                self.diags.remove(&dk);
            } else {
                let msg = if v.str.is_empty() { v.error.name().to_owned() } else { v.str.clone() };
                self.record(dk, &formula, v.error, msg);
            }
            return;
        }
        if !write_cell(&mut page.shapes[si], &cell, &v, &formula) {
            g.nodes[i].value = read_cell(page, &page.shapes[si], &cell);
            g.nodes[i].error = true;
            self.record(dk, &formula, ErrorCode::Value, format!("result {v} cannot be stored in {cell}"));
            return;
        }
        g.nodes[i].value = v;
        g.nodes[i].error = false;
        self.diags.remove(&dk);
    }

    /// Evaluates `seeds` and everything depending on them, in dependency order; whatever sits on
    /// (or behind) a cycle keeps its last value and is flagged. Ported from `Engine::Impl::run`.
    fn run(&mut self, page: &mut Page, g: &mut PageGraph, seeds: &[usize]) {
        let affected = affected_nodes(g, seeds);
        let order = topological_order(g, &affected);
        for &i in &order {
            g.nodes[i].evaluated = false;
        }
        for &i in &order {
            self.eval_node(page, g, i);
        }
        let affected_count = affected.iter().filter(|&&a| a).count();
        if order.len() == affected_count {
            return;
        }
        let mut done = vec![false; g.nodes.len()];
        for &i in &order {
            done[i] = true;
        }
        for i in 0..g.nodes.len() {
            if !affected[i] || done[i] {
                continue;
            }
            let shape_id = g.nodes[i].shape;
            if let Some(s) = g.shape(page, shape_id) {
                g.nodes[i].value = read_cell(page, s, &g.nodes[i].cell);
            }
            g.nodes[i].evaluated = true;
            g.nodes[i].error = true;
            let n = &g.nodes[i];
            let key = (page.id, shape_id, n.cell.clone());
            let formula = n.formula.clone();
            self.record(key, &formula, ErrorCode::Cycle, "circular reference".to_owned());
        }
    }
}

/// `seeds` plus everything depending on them (transitively).
fn affected_nodes(g: &PageGraph, seeds: &[usize]) -> Vec<bool> {
    let mut affected = vec![false; g.nodes.len()];
    let mut queue = VecDeque::new();
    for &i in seeds {
        if !affected[i] {
            affected[i] = true;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let n = &g.nodes[i];
        let Some(deps) = g.dependents.get(&(n.shape, n.cell.clone())) else { continue };
        for &j in deps {
            if !affected[j] {
                affected[j] = true;
                queue.push_back(j);
            }
        }
    }
    affected
}

/// Kahn's algorithm restricted to the affected nodes; nodes on or behind a cycle are left out.
fn topological_order(g: &PageGraph, affected: &[bool]) -> Vec<usize> {
    let mut indeg = vec![0usize; g.nodes.len()];
    let mut queue = VecDeque::new();
    for i in (0..g.nodes.len()).filter(|&i| affected[i]) {
        for k in &g.nodes[i].deps {
            match g.index.get(k) {
                Some(&j) if j == i => indeg[i] += 1 << 20, // self reference
                Some(&j) if affected[j] => indeg[i] += 1,
                _ => {}
            }
        }
        if indeg[i] == 0 {
            queue.push_back(i);
        }
    }
    let mut order = Vec::new();
    while let Some(i) = queue.pop_front() {
        order.push(i);
        let n = &g.nodes[i];
        let Some(deps) = g.dependents.get(&(n.shape, n.cell.clone())) else { continue };
        for &j in deps {
            if affected[j] && j != i {
                indeg[j] -= 1;
                if indeg[j] == 0 {
                    queue.push_back(j);
                }
            }
        }
    }
    order
}

/// Theme context (QuickStyle cells) of a shape from its cells; defaults otherwise.
pub fn theme_context(s: &Shape) -> ThemeContext {
    let mut tc = ThemeContext::default();
    let get = |name: &str, out: &mut i32| {
        if let Some(v) = s.value(name).and_then(cell_int) {
            *out = v;
        }
    };
    get("QuickStyleLineColor", &mut tc.line_color);
    get("QuickStyleFillColor", &mut tc.fill_color);
    get("QuickStyleShadowColor", &mut tc.shadow_color);
    get("QuickStyleFontColor", &mut tc.font_color);
    get("QuickStyleLineMatrix", &mut tc.line_matrix);
    get("QuickStyleFillMatrix", &mut tc.fill_matrix);
    get("QuickStyleEffectsMatrix", &mut tc.effects_matrix);
    get("QuickStyleFontMatrix", &mut tc.font_matrix);
    get("VariationColorIndex", &mut tc.variation_color_index);
    get("VariationStyleIndex", &mut tc.variation_style_index);
    if tc.variation_color_index >= 65534 {
        tc.variation_color_index = 0;
    }
    if tc.variation_style_index >= 65534 {
        tc.variation_style_index = 0;
    }
    tc.connector = s.is_connector();
    tc
}

/// The theme stored in a document's pass-through data by the VSDX reader: `vsdx.theme` names the
/// part, `vsdx.parts` maps part names to their XML (a string, or `{"base64": "..."}`). The default
/// (invalid) theme when there is none or it does not parse.
pub fn document_theme(doc: &Document) -> Theme {
    let Some(part) = doc.pass_through.get("vsdx.theme").and_then(serde_json::Value::as_str) else {
        return Theme::default();
    };
    if part.is_empty() {
        return Theme::default();
    }
    let Some(data) = doc.pass_through.get("vsdx.parts").and_then(|p| p.get(part)) else {
        return Theme::default();
    };
    let xml: Vec<u8> = match data {
        serde_json::Value::String(s) => s.as_bytes().to_vec(),
        serde_json::Value::Object(m) => {
            let Some(b64) = m.get("base64").and_then(serde_json::Value::as_str) else { return Theme::default() };
            match base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                Ok(bytes) => bytes,
                Err(_) => return Theme::default(),
            }
        }
        _ => return Theme::default(),
    };
    if xml.is_empty() {
        return Theme::default();
    }
    Theme::parse(&xml).unwrap_or_default()
}
