//! Compact JSON descriptions of shapes and pages, for scripts and the AI tools.
//!
//! Ids are written as `ShapeId` displays them (hyphenated UUID, no braces), which
//! [`ShapeId::parse`](diagcraft_model::ShapeId::parse) reads back. Lengths are page mm, rounded to
//! two decimals; page indices are 1-based.

use crate::num2;
use crate::pins::pins;
use crate::values::cell_value_to_json;
use diagcraft_library::cells;
use diagcraft_model::{Document, GlueMode, Page, Shape, names, resolve_endpoint};
use diagcraft_wave::WAVE_JSON_CELL;
use serde_json::{Map, Value, json};

/// What [`describe_shape`] / [`describe_page`] include besides the essentials.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DescribeOptions {
    /// Every cell (`cells`, and the user cells as `user`); otherwise only the data (`Prop.*`).
    pub include_cells: bool,
    /// Pins with their page positions (`at`) and types; otherwise unnamed pins of shapes with more
    /// than 8 are left out.
    pub include_geometry: bool,
}

/// Internal bookkeeping cells that only add noise to a description.
fn hidden_user_cell(name: &str) -> bool {
    [
        cells::STYLE,
        cells::PINS,
        cells::TEXT_X,
        cells::TEXT_Y,
        cells::TEXT_W,
        cells::TEXT_H,
        names::PINS_ONLY,
        WAVE_JSON_CELL,
        cells::SYMBOL,
        cells::PARAMS,
    ]
    .contains(&name)
}

fn point(p: diagcraft_model::kurbo::Point) -> Value {
    json!({ "x": num2(p.x), "y": num2(p.y) })
}

fn glue_name(mode: GlueMode) -> &'static str {
    match mode {
        GlueMode::Free => "free",
        GlueMode::Perimeter => "perimeter",
        GlueMode::Dynamic => "dynamic",
        GlueMode::Pinned => "pinned",
    }
}

/// `{glue, at, shape?, t?, pin?}` of end `which` of connector `c`.
fn endpoint_json(page: &Page, c: &Shape, which: usize) -> Value {
    let ep = &c.ends[which];
    let mut o = Map::new();
    o.insert("glue".into(), Value::String(glue_name(ep.mode).into()));
    o.insert("at".into(), point(resolve_endpoint(page, c, which)));
    if let (true, Some(target)) = (ep.mode != GlueMode::Free, ep.target) {
        o.insert("shape".into(), Value::String(target.to_string()));
        if ep.mode == GlueMode::Perimeter {
            o.insert("t".into(), num2(ep.t));
        }
        if ep.mode == GlueMode::Pinned
            && let Some(t) = page.shape(target)
            && let Some(p) = pins(t).into_iter().find(|p| Some(p.index) == ep.pin)
        {
            o.insert("pin".into(), Value::String(p.label().to_owned()));
        }
    }
    Value::Object(o)
}

/// `data` (Prop.* without sub-keys) and `user` (User.* without bookkeeping) of `s`.
fn data_and_user(s: &Shape) -> (Map<String, Value>, Map<String, Value>) {
    let mut data = Map::new();
    let mut user = Map::new();
    for (name, cell) in &s.cells {
        if let Some(key) = name.strip_prefix("Prop.") {
            if !key.contains('.') {
                data.insert(key.to_owned(), cell_value_to_json(&cell.value));
            }
        } else if let Some(key) = name.strip_prefix("User.")
            && !hidden_user_cell(name)
        {
            user.insert(key.to_owned(), cell_value_to_json(&cell.value));
        }
    }
    (data, user)
}

/// Every cell but the Prop.* and User.* ones: the value, or `{value, formula}`.
fn other_cells(s: &Shape) -> Map<String, Value> {
    s.cells
        .iter()
        .filter(|(name, _)| !name.starts_with("Prop.") && !name.starts_with("User."))
        .map(|(name, cell)| {
            let v = cell_value_to_json(&cell.value);
            let v = if cell.formula.is_empty() { v } else { json!({ "value": v, "formula": cell.formula }) };
            (name.clone(), v)
        })
        .collect()
}

/// `[{number, name?, at?, type?}]` of the pins of `s`; `None` when there are none to list.
fn pins_json(s: &Shape, options: &DescribeOptions) -> Option<Value> {
    let list = pins(s);
    let many = list.len() > 8;
    let arr: Vec<Value> = list
        .iter()
        .filter(|p| options.include_geometry || !p.name.is_empty() || !many)
        .map(|p| {
            let mut o = Map::new();
            o.insert("number".into(), Value::String(p.number.clone()));
            if !p.name.is_empty() {
                o.insert("name".into(), Value::String(p.name.clone()));
            }
            if options.include_geometry {
                o.insert("at".into(), point(s.connection_point_on_page(p.index)));
                if !p.kind.is_empty() {
                    o.insert("type".into(), Value::String(p.kind.clone()));
                }
            }
            Value::Object(o)
        })
        .collect();
    (!arr.is_empty()).then_some(Value::Array(arr))
}

/// One shape: `{id, kind, text?}` plus, for connectors, `from`, `to` (`{glue, at, shape?, t?,
/// pin?}`) and `route?`; for other shapes `x`, `y` (the pin), `w`, `h`, `angle?`, `symbol?`; then
/// `data?`, `user?` / `cells` (with `include_cells`) and `pins?`.
pub fn describe_shape(page: &Page, s: &Shape, options: &DescribeOptions) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), Value::String(s.id.to_string()));
    o.insert("kind".into(), Value::String(s.kind.name().to_lowercase()));
    if !s.text.is_empty() {
        o.insert("text".into(), Value::String(s.text.clone()));
    }
    if s.is_connector() {
        o.insert("from".into(), endpoint_json(page, s, 0));
        o.insert("to".into(), endpoint_json(page, s, 1));
        let route = s.text_value(names::ROUTE_STYLE);
        if !route.is_empty() {
            o.insert("route".into(), Value::String(route));
        }
    } else {
        let (pin, size) = (s.pin(), s.size());
        o.insert("x".into(), num2(pin.x));
        o.insert("y".into(), num2(pin.y));
        o.insert("w".into(), num2(size.width));
        o.insert("h".into(), num2(size.height));
        if s.angle() != 0.0 {
            o.insert("angle".into(), num2(s.angle()));
        }
        let symbol = s.text_value(cells::SYMBOL);
        if !symbol.is_empty() {
            o.insert("symbol".into(), Value::String(symbol));
        }
    }
    let (data, user) = data_and_user(s);
    if !data.is_empty() {
        o.insert("data".into(), Value::Object(data));
    }
    if options.include_cells {
        if !user.is_empty() {
            o.insert("user".into(), Value::Object(user));
        }
        o.insert("cells".into(), Value::Object(other_cells(s)));
    }
    if !s.is_connector()
        && let Some(pins) = pins_json(s, options)
    {
        o.insert("pins".into(), pins);
    }
    Value::Object(o)
}

/// Page `page_index` (0-based) of `doc`: `{id, name, index (1-based), width, height, units,
/// shapes: [...], connectors: [...]}`; `None` when there is no such page.
pub fn describe_page(doc: &Document, page_index: usize, options: &DescribeOptions) -> Option<Value> {
    let page = doc.pages.get(page_index)?;
    let (connectors, shapes): (Vec<&Shape>, Vec<&Shape>) = page.shapes.iter().partition(|s| s.is_connector());
    let list = |v: Vec<&Shape>| Value::Array(v.into_iter().map(|s| describe_shape(page, s, options)).collect());
    Some(json!({
        "id": page.id.0.to_string(),
        "name": page.name,
        "index": page_index + 1,
        "width": num2(page.size.width),
        "height": num2(page.size.height),
        "units": "mm, origin top-left, y down",
        "shapes": list(shapes),
        "connectors": list(connectors),
    }))
}

/// Every page: `[{index (1-based), name, id, width, height, shapes, connectors}]` (counts).
pub fn list_pages(doc: &Document) -> Value {
    Value::Array(
        doc.pages
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let connectors = p.shapes.iter().filter(|s| s.is_connector()).count();
                json!({
                    "index": i + 1,
                    "name": p.name,
                    "id": p.id.0.to_string(),
                    "width": num2(p.size.width),
                    "height": num2(p.size.height),
                    "shapes": p.shapes.len() - connectors,
                    "connectors": connectors,
                })
            })
            .collect(),
    )
}
