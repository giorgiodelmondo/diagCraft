//! Symbols, drawing items, pins and libraries; their JSON form (the lDiagrams library format) and
//! the consistency checks.

use crate::Error;
use crate::geometry::item_sections;
use diagcraft_model::kurbo::{Point, Rect, Shape as _, Size, Vec2};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

/// The drawing standard of a symbol variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Style {
    /// IEC 60617.
    #[default]
    Iec,
    /// IEEE 315 / ANSI.
    Ansi,
}

impl Style {
    /// `iec` or `ansi`.
    pub fn name(self) -> &'static str {
        match self {
            Style::Iec => "iec",
            Style::Ansi => "ansi",
        }
    }

    /// The style named `name` (`iec`, `ansi` or `ieee`, any case); `None` for anything else.
    pub fn from_name(name: &str) -> Option<Style> {
        match name.trim().to_lowercase().as_str() {
            "iec" => Some(Style::Iec),
            "ansi" | "ieee" => Some(Style::Ansi),
            _ => None,
        }
    }

    /// Like [`Style::from_name`], IEC for unknown names.
    pub fn from_name_or_iec(name: &str) -> Style {
        Style::from_name(name).unwrap_or(Style::Iec)
    }
}

/// KiCad-compatible electrical pin types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PinType {
    #[default]
    Passive,
    Input,
    Output,
    Bidirectional,
    TriState,
    PowerIn,
    PowerOut,
    OpenCollector,
    OpenEmitter,
    NoConnect,
    Unspecified,
}

const PIN_TYPES: [(PinType, &str); 11] = [
    (PinType::Passive, "passive"),
    (PinType::Input, "input"),
    (PinType::Output, "output"),
    (PinType::Bidirectional, "bidirectional"),
    (PinType::TriState, "tri_state"),
    (PinType::PowerIn, "power_in"),
    (PinType::PowerOut, "power_out"),
    (PinType::OpenCollector, "open_collector"),
    (PinType::OpenEmitter, "open_emitter"),
    (PinType::NoConnect, "no_connect"),
    (PinType::Unspecified, "unspecified"),
];

impl PinType {
    /// `passive`, `input`, ...
    pub fn name(self) -> &'static str {
        PIN_TYPES.iter().find(|(t, _)| *t == self).map_or("passive", |(_, n)| n)
    }

    /// The type named `name` (also `tristate`, `bidi`, `inout`, `free`), any case.
    pub fn from_name(name: &str) -> Option<PinType> {
        let n = name.trim().to_lowercase();
        let n = match n.as_str() {
            "tristate" => "tri_state",
            "bidi" | "inout" => "bidirectional",
            "free" => "unspecified",
            other => other,
        };
        PIN_TYPES.iter().find(|(_, name)| *name == n).map(|(t, _)| *t)
    }
}

/// A pin: a connection point with its number, name, electrical type and wire direction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pin {
    pub number: String,
    pub name: String,
    pub kind: PinType,
    /// The connection point, symbol-local mm.
    pub pos: Point,
    /// Unit vector: the direction in which a wire leaves the pin (y down).
    pub dir: Vec2,
    /// > 0: a pin line is drawn from `pos` towards the body (against `dir`).
    pub length: f64,
}

/// How a closed drawing item is filled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fill {
    /// Outline only.
    #[default]
    None,
    /// The shape's fill colour.
    Bg,
    /// The line colour, emulated by hatching so that it renders in every viewer.
    Solid,
}

impl Fill {
    /// `none`, `bg` or `solid`.
    pub fn name(self) -> &'static str {
        match self {
            Fill::None => "none",
            Fill::Bg => "bg",
            Fill::Solid => "solid",
        }
    }

    fn from_name(name: &str) -> Option<Fill> {
        match name {
            "none" => Some(Fill::None),
            "bg" => Some(Fill::Bg),
            "solid" => Some(Fill::Solid),
            _ => None,
        }
    }
}

/// Horizontal anchoring of a text item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    /// The anchor is the centre of the text line.
    #[default]
    Center,
    /// The anchor is the left end.
    Left,
    /// The anchor is the right end.
    Right,
}

impl Align {
    /// `c`, `l` or `r`.
    pub fn name(self) -> &'static str {
        match self {
            Align::Center => "c",
            Align::Left => "l",
            Align::Right => "r",
        }
    }

    /// By the first letter (`l`, `r`), centre otherwise.
    pub fn from_name(name: &str) -> Align {
        match name.chars().next() {
            Some('l') => Align::Left,
            Some('r') => Align::Right,
            _ => Align::Center,
        }
    }
}

/// A text item drawn with the stroke font ([`crate::stroke_font`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TextItem {
    pub text: String,
    /// The anchor (see [`Align`]), vertically the middle of the cap height.
    pub at: Point,
    /// Cap height, mm.
    pub h: f64,
    pub align: Align,
    /// Rotation about the anchor, degrees clockwise on screen.
    pub rot: f64,
}

/// What a drawing item draws.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    /// An SVG path subset: `M L H V C Q A Z`, absolute and relative.
    Path(String),
    Circle {
        c: Point,
        r: f64,
    },
    /// A circle always filled solid.
    Dot {
        c: Point,
        r: f64,
    },
    Rect(Rect),
    Text(TextItem),
}

/// One drawing item.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    pub fill: Fill,
}

impl Item {
    /// An item without fill.
    pub fn new(kind: ItemKind) -> Self {
        Item { kind, fill: Fill::None }
    }
}

/// A library symbol, in symbol-local mm (y down, origin at the top left of the box `size`).
///
/// `graphics` are drawn in every style, `styles` adds the IEC or ANSI specific items. Both variants
/// share the box and the pins, so a document can switch style without breaking glue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Symbol {
    /// Globally unique: `<library>:<local id>`.
    pub id: String,
    pub local_id: String,
    pub library: String,
    pub category: String,
    pub name: String,
    pub description: String,
    pub keywords: Vec<String>,
    /// Reference designator prefix (`R`, `C`, `U`); empty = no designator.
    pub prefix: String,
    /// Default value text (`10k`, `LNA`, `+5V`).
    pub value: String,
    pub size: Size,
    pub graphics: Vec<Item>,
    pub styles: BTreeMap<Style, Vec<Item>>,
    pub pins: Vec<Pin>,
    /// Extra shape data, written as `Prop.<key>` cells.
    pub data: Map<String, Value>,
    /// Label placement: `below`, `above`, `right`, `left`, `inside` or `none`.
    pub label: String,
    /// Parametric symbols: the generator function of the library; empty for static symbols.
    pub generator: String,
    /// Generator parameters (the defaults, or those the symbol was resolved with).
    pub params: Map<String, Value>,
    /// Stencil masters (Open Stencil): the master's shapes, in master page coordinates (mm, y
    /// down); placing the symbol copies them ([`crate::instantiate_master`]).
    pub master: Option<std::sync::Arc<Vec<diagcraft_model::Shape>>>,
}

impl Symbol {
    /// Whether the symbol has IEC and ANSI variants.
    pub fn has_variants(&self) -> bool {
        self.styles.len() > 1
    }

    /// Whether a generator builds the symbol from parameters.
    pub fn is_parametric(&self) -> bool {
        !self.generator.is_empty()
    }

    /// The items specific to `style`: that variant, else the first one, else none.
    pub fn style_items(&self, style: Style) -> &[Item] {
        self.styles.get(&style).or_else(|| self.styles.values().next()).map_or(&[], Vec::as_slice)
    }
}

/// A category of a library: its symbols in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub symbol_ids: Vec<String>,
}

/// Where a library comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LibraryKind {
    /// Shipped with the application.
    #[default]
    Builtin,
    /// In the user's library folder (imports).
    User,
    /// Added in memory by the application.
    Memory,
    /// A Visio stencil opened as a library.
    Stencil,
}

/// A symbol library.
#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub id: String,
    pub name: String,
    /// Source directory; `None` for in-memory libraries.
    pub dir: Option<PathBuf>,
    pub kind: LibraryKind,
    /// Panel order (ascending).
    pub order: i64,
    /// Source of the library's `generators.rhai`.
    pub generators: Option<String>,
    pub categories: Vec<Category>,
}

impl Default for Library {
    fn default() -> Self {
        Library {
            id: String::new(),
            name: String::new(),
            dir: None,
            kind: LibraryKind::default(),
            order: 100,
            generators: None,
            categories: Vec::new(),
        }
    }
}

// --- JSON --------------------------------------------------------------------------------------

fn str_or<'a>(o: &'a Map<String, Value>, key: &str, fallback: &'a str) -> &'a str {
    o.get(key).and_then(Value::as_str).unwrap_or(fallback)
}

fn f64_or(o: &Map<String, Value>, key: &str, fallback: f64) -> f64 {
    o.get(key).and_then(Value::as_f64).unwrap_or(fallback)
}

fn numbers<const N: usize>(o: &Map<String, Value>, key: &str) -> Option<[f64; N]> {
    let a = o.get(key)?.as_array()?;
    if a.len() != N {
        return None;
    }
    let mut out = [0.0; N];
    for (slot, v) in out.iter_mut().zip(a) {
        *slot = v.as_f64().unwrap_or(0.0);
    }
    Some(out)
}

fn string_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|x| x.as_str().unwrap_or_default().to_owned()).collect(),
        Some(Value::String(s)) => s.split(' ').filter(|w| !w.is_empty()).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

fn dir_from_json(v: Option<&Value>) -> Option<Vec2> {
    if let Some(Value::Array(a)) = v {
        let x = a.first().and_then(Value::as_f64).unwrap_or(0.0);
        let y = a.get(1).and_then(Value::as_f64).unwrap_or(0.0);
        let len = x.hypot(y);
        return (len >= 1e-9).then(|| Vec2::new(x / len, y / len));
    }
    let s = v.and_then(Value::as_str).unwrap_or_default().to_lowercase();
    match s.as_str() {
        "left" | "w" => Some(Vec2::new(-1.0, 0.0)),
        "right" | "e" => Some(Vec2::new(1.0, 0.0)),
        "up" | "n" => Some(Vec2::new(0.0, -1.0)),
        "down" | "s" => Some(Vec2::new(0.0, 1.0)),
        _ => None,
    }
}

fn dir_to_json(d: Vec2) -> Value {
    match (d.x, d.y) {
        (x, y) if x == -1.0 && y == 0.0 => json!("left"),
        (x, y) if x == 1.0 && y == 0.0 => json!("right"),
        (x, y) if x == 0.0 && y == -1.0 => json!("up"),
        (x, y) if x == 0.0 && y == 1.0 => json!("down"),
        (x, y) => json!([x, y]),
    }
}

fn item_kind_from_json(o: &Map<String, Value>) -> Result<ItemKind, String> {
    if let Some(d) = o.get("d") {
        return Ok(ItemKind::Path(d.as_str().unwrap_or_default().to_owned()));
    }
    if o.contains_key("circle") {
        let [x, y, r] = numbers::<3>(o, "circle").ok_or("circle needs [cx, cy, r]")?;
        return Ok(ItemKind::Circle { c: Point::new(x, y), r });
    }
    if o.contains_key("dot") {
        let [x, y, r] = numbers::<3>(o, "dot").ok_or("dot needs [cx, cy, r]")?;
        return Ok(ItemKind::Dot { c: Point::new(x, y), r });
    }
    if o.contains_key("rect") {
        let [x, y, w, h] = numbers::<4>(o, "rect").ok_or("rect needs [x, y, w, h]")?;
        return Ok(ItemKind::Rect(Rect::new(x, y, x + w, y + h)));
    }
    if let Some(t) = o.get("text") {
        let [x, y] = numbers::<2>(o, "at").ok_or("text needs \"at\": [x, y]")?;
        return Ok(ItemKind::Text(TextItem {
            text: t.as_str().unwrap_or_default().to_owned(),
            at: Point::new(x, y),
            h: f64_or(o, "h", 2.0),
            align: Align::from_name(str_or(o, "align", "c")),
            rot: f64_or(o, "rot", 0.0),
        }));
    }
    Err("drawing item without d/circle/dot/rect/text".into())
}

fn item_from_json(o: &Map<String, Value>) -> Result<Item, String> {
    let fill_name = str_or(o, "fill", "none");
    let fill = Fill::from_name(fill_name).ok_or_else(|| format!("unknown fill \"{fill_name}\""))?;
    Ok(Item { kind: item_kind_from_json(o)?, fill })
}

fn items_from_json(v: Option<&Value>, out: &mut Vec<Item>) -> Result<(), String> {
    let Some(Value::Array(a)) = v else { return Ok(()) };
    for x in a {
        match x {
            // Nested item lists (generators) are flattened.
            Value::Array(_) => items_from_json(Some(x), out)?,
            Value::Object(o) => out.push(item_from_json(o)?),
            _ => out.push(item_from_json(&Map::new())?),
        }
    }
    Ok(())
}

fn item_to_json(it: &Item) -> Value {
    let mut o = Map::new();
    match &it.kind {
        ItemKind::Path(d) => {
            o.insert("d".into(), json!(d));
        }
        ItemKind::Circle { c, r } => {
            o.insert("circle".into(), json!([c.x, c.y, r]));
        }
        ItemKind::Dot { c, r } => {
            o.insert("dot".into(), json!([c.x, c.y, r]));
        }
        ItemKind::Rect(r) => {
            o.insert("rect".into(), json!([r.x0, r.y0, r.width(), r.height()]));
        }
        ItemKind::Text(t) => {
            o.insert("text".into(), json!(t.text));
            o.insert("at".into(), json!([t.at.x, t.at.y]));
            o.insert("h".into(), json!(t.h));
            if t.align != Align::Center {
                o.insert("align".into(), json!(t.align.name()));
            }
            if t.rot != 0.0 {
                o.insert("rot".into(), json!(t.rot));
            }
        }
    }
    if it.fill != Fill::None {
        o.insert("fill".into(), json!(it.fill.name()));
    }
    Value::Object(o)
}

fn items_to_json(items: &[Item]) -> Value {
    Value::Array(items.iter().map(item_to_json).collect())
}

fn pin_from_json(po: &Map<String, Value>) -> Result<Pin, String> {
    let number = match po.get("number") {
        Some(Value::Number(n)) => format!("{}", n.as_f64().unwrap_or(0.0) as i64),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    let name = str_or(po, "name", &number).to_owned();
    let kind = PinType::from_name(str_or(po, "type", "passive")).ok_or(format!("pin {number}: unknown type"))?;
    let [x, y] = numbers::<2>(po, "at").ok_or(format!("pin {number}: \"at\" must be [x, y]"))?;
    let dir = dir_from_json(po.get("dir")).ok_or(format!("pin {number}: bad dir"))?;
    let length = f64_or(po, "length", 0.0);
    Ok(Pin { number, name, kind, pos: Point::new(x, y), dir, length })
}

/// Reads one symbol of a category file. `library` and `category` complete the ids.
pub fn symbol_from_json(o: &Map<String, Value>, library: &str, category: &str) -> Result<Symbol, Error> {
    let local_id = str_or(o, "id", "").to_owned();
    if local_id.is_empty() {
        return Err(Error::Symbol("symbol without id".into()));
    }
    let fail = |msg: String| Error::Symbol(format!("{local_id}: {msg}"));
    let object = |key: &str| o.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
    let mut s = Symbol {
        id: format!("{library}:{local_id}"),
        library: library.to_owned(),
        category: category.to_owned(),
        name: str_or(o, "name", &local_id).to_owned(),
        description: str_or(o, "description", "").to_owned(),
        keywords: string_list(o.get("keywords")),
        prefix: str_or(o, "prefix", "").to_owned(),
        value: str_or(o, "value", "").to_owned(),
        label: str_or(o, "label", "below").to_owned(),
        generator: str_or(o, "generator", "").to_owned(),
        params: object("params"),
        data: object("data"),
        local_id: local_id.clone(),
        ..Symbol::default()
    };
    if let Some([w, h]) = numbers::<2>(o, "size") {
        s.size = Size::new(w, h);
    }
    if let Some(shapes) = o.get("shapes") {
        let master = master_from_json(shapes).map_err(fail)?;
        s.size = master_size(&master);
        s.master = Some(std::sync::Arc::new(master));
        if !o.contains_key("label") {
            s.label = "none".into();
        }
        return Ok(s);
    }
    if s.is_parametric() && !o.contains_key("size") {
        return Ok(s); // filled in by the generator
    }
    items_from_json(o.get("graphics"), &mut s.graphics).map_err(fail)?;
    if let Some(styles) = o.get("styles").and_then(Value::as_object) {
        for (key, v) in styles {
            let style = Style::from_name(key).ok_or_else(|| fail(format!("unknown style \"{key}\"")))?;
            let mut items = Vec::new();
            items_from_json(Some(v), &mut items).map_err(fail)?;
            s.styles.insert(style, items);
        }
    }
    if let Some(Value::Array(pins)) = o.get("pins") {
        for pv in pins {
            let empty = Map::new();
            s.pins.push(pin_from_json(pv.as_object().unwrap_or(&empty)).map_err(fail)?);
        }
    }
    Ok(s)
}

/// The master shapes of a symbol's `shapes` array (the `.diagcraft` page format of each shape).
fn master_from_json(v: &Value) -> Result<Vec<diagcraft_model::Shape>, String> {
    let Value::Array(a) = v else { return Err("\"shapes\" must be an array".into()) };
    if a.is_empty() {
        return Err("\"shapes\" is empty".into());
    }
    a.iter()
        .enumerate()
        .map(|(i, x)| {
            x.as_object()
                .and_then(diagcraft_io::shape_from_json)
                .ok_or_else(|| format!("shape {}: not a shape (unknown kind?)", i + 1))
        })
        .collect()
}

/// The size of a master: the bounds of its shapes ([`crate::master_bounds`]), at least 1 mm each
/// way (a straight connector is flat); 20 mm square when they have none.
pub(crate) fn master_size(shapes: &[diagcraft_model::Shape]) -> Size {
    crate::factory::master_bounds(shapes)
        .map(|b| b.size())
        .filter(|s| s.width.is_finite() && s.height.is_finite() && s.width.max(s.height) > 0.0)
        .map_or(Size::new(20.0, 20.0), |s| Size::new(s.width.max(1.0), s.height.max(1.0)))
}

/// The JSON of one symbol, as in a category file.
pub fn symbol_to_json(s: &Symbol) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("id".into(), json!(s.local_id));
    o.insert("name".into(), json!(s.name));
    let mut text = |key: &str, v: &str| {
        if !v.is_empty() {
            o.insert(key.into(), json!(v));
        }
    };
    text("description", &s.description);
    text("keywords", &s.keywords.join(" "));
    text("prefix", &s.prefix);
    text("value", &s.value);
    if s.label != "below" {
        o.insert("label".into(), json!(s.label));
    }
    if s.is_parametric() {
        o.insert("generator".into(), json!(s.generator));
        o.insert("params".into(), Value::Object(s.params.clone()));
    }
    if !s.data.is_empty() {
        o.insert("data".into(), Value::Object(s.data.clone()));
    }
    if let Some(master) = &s.master {
        if s.label != "none" {
            o.insert("label".into(), json!(s.label));
        } else {
            o.remove("label");
        }
        o.insert("shapes".into(), Value::Array(master.iter().map(diagcraft_io::shape_to_json).collect()));
        return o;
    }
    if !s.size.is_zero_area() {
        o.insert("size".into(), json!([s.size.width, s.size.height]));
    }
    if !s.graphics.is_empty() {
        o.insert("graphics".into(), items_to_json(&s.graphics));
    }
    if !s.styles.is_empty() {
        let styles: Map<String, Value> =
            s.styles.iter().map(|(k, v)| (k.name().to_owned(), items_to_json(v))).collect();
        o.insert("styles".into(), Value::Object(styles));
    }
    let pins: Vec<Value> = s.pins.iter().map(pin_to_json).collect();
    if !pins.is_empty() {
        o.insert("pins".into(), Value::Array(pins));
    }
    o
}

fn pin_to_json(p: &Pin) -> Value {
    let mut po = Map::new();
    po.insert("number".into(), json!(p.number));
    po.insert("at".into(), json!([p.pos.x, p.pos.y]));
    po.insert("dir".into(), dir_to_json(p.dir));
    if p.name != p.number {
        po.insert("name".into(), json!(p.name));
    }
    if p.kind != PinType::Passive {
        po.insert("type".into(), json!(p.kind.name()));
    }
    if p.length > 0.0 {
        po.insert("length".into(), json!(p.length));
    }
    Value::Object(po)
}

// --- validation --------------------------------------------------------------------------------

const LABELS: [&str; 6] = ["below", "above", "right", "left", "inside", "none"];

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn check_items(s: &Symbol, items: &[Item], where_: &str, add: &mut dyn FnMut(String)) {
    const TOL: f64 = 0.6;
    for it in items {
        let (secs, err) = item_sections(it);
        if let Some(err) = err {
            add(format!("{where_}: {err}"));
        }
        let outside = secs.iter().any(|sec| {
            let b = sec.path().bounding_box();
            b.x0 < -TOL || b.y0 < -TOL || b.x1 > s.size.width + TOL || b.y1 > s.size.height + TOL
        });
        if outside {
            add(format!("{where_}: item extends outside the symbol box"));
        }
    }
}

fn check_pins(s: &Symbol, grid: f64, add: &mut dyn FnMut(String)) {
    const EPS: f64 = 1e-3;
    let mut numbers = HashSet::new();
    for p in &s.pins {
        if p.number.is_empty() {
            add("pin without number".into());
        }
        if !numbers.insert(p.number.as_str()) {
            add(format!("duplicate pin number {}", p.number));
        }
        if (p.dir.hypot() - 1.0).abs() > 1e-6 {
            add(format!("pin {}: direction is not a unit vector", p.number));
        }
        if p.pos.x < -EPS || p.pos.y < -EPS || p.pos.x > s.size.width + EPS || p.pos.y > s.size.height + EPS {
            add(format!("pin {} outside the symbol box", p.number));
        }
        if grid > 0.0 {
            let on_grid = |v: f64| (v / grid - (v / grid).round()).abs() < 1e-3;
            if !on_grid(p.pos.x) || !on_grid(p.pos.y) {
                add(format!("pin {} at ({}, {}) is off the {grid} mm grid", p.number, p.pos.x, p.pos.y));
            }
        }
    }
}

/// Checks of master shapes: at least one shape, finite boxes, `GroupId` and glue inside the master.
fn check_master(master: &[diagcraft_model::Shape], add: &mut dyn FnMut(String)) {
    if master.is_empty() {
        add("master without shapes".into());
    }
    let ids: HashSet<diagcraft_model::ShapeId> = master.iter().map(|m| m.id).collect();
    if ids.len() != master.len() {
        add("master shapes with the same id".into());
    }
    for (i, m) in master.iter().enumerate() {
        let n = i + 1;
        if m.is_connector() {
            let finite = m.ends.iter().all(|e| e.point.x.is_finite() && e.point.y.is_finite());
            if !finite {
                add(format!("shape {n}: connector end not finite"));
            }
            if m.ends.iter().filter_map(|e| e.glued_to()).any(|t| !ids.contains(&t)) {
                add(format!("shape {n}: glued outside the master"));
            }
        } else {
            let (p, size) = (m.pin(), m.size());
            if !(p.x.is_finite() && p.y.is_finite() && size.width.is_finite() && size.height.is_finite()) {
                add(format!("shape {n}: box not finite"));
            }
            if !(size.width > 0.0 && size.height > 0.0) && !m.is_group() {
                add(format!("shape {n}: size must be positive"));
            }
        }
        if let Some(g) = m.parent_group_id()
            && !master.iter().any(|x| x.id == g && x.is_group())
        {
            add(format!("shape {n}: GroupId names no group of the master"));
        }
    }
}

/// Consistency checks: id and name, positive size, label placement, parseable items inside the box,
/// both or no style variants, unique pin numbers, unit pin directions, pins inside the box. `grid`
/// > 0 also requires pins on that grid (mm). Each problem reads `<symbol id>: <problem>`.
pub fn validate_symbol(s: &Symbol, grid: f64) -> Vec<String> {
    let mut problems = Vec::new();
    let mut add = |msg: String| problems.push(format!("{}: {msg}", s.id));
    if s.local_id.is_empty() {
        add("empty id".into());
    }
    if !valid_id(&s.local_id) {
        add("id contains invalid characters".into());
    }
    if s.name.trim().is_empty() {
        add("empty name".into());
    }
    if !(s.size.width > 0.0 && s.size.height > 0.0) {
        add("size must be positive".into());
    }
    if !LABELS.contains(&s.label.as_str()) {
        add(format!("unknown label placement \"{}\"", s.label));
    }
    if let Some(master) = &s.master {
        check_master(master, &mut add);
        return problems;
    }
    if s.graphics.is_empty() && s.styles.is_empty() && s.pins.is_empty() {
        add("no graphics".into());
    }
    if s.styles.len() == 1 {
        add("a single style variant (declare both iec and ansi or none)".into());
    }
    check_items(s, &s.graphics, "graphics", &mut add);
    for (style, items) in &s.styles {
        check_items(s, items, style.name(), &mut add);
    }
    check_pins(s, grid, &mut add);
    problems
}
