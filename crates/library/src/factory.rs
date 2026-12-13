//! Placing library symbols on a page and switching the document's symbol style.

use crate::Error;
use crate::catalog::Catalog;
use crate::geometry::{symbol_connection_points, symbol_sections};
use crate::symbol::{PinType, Style, Symbol};
use diagcraft_model::kurbo::{Point, Rect, Shape as _, Size};
use diagcraft_model::{CellValue, Document, Page, Shape, ShapeKind, names};
use diagcraft_model::{Endpoint, GlueMode, ShapeId, connector_waypoints, format_waypoints};
use serde_json::{Map, Value};
use std::collections::HashMap;

/// Cells written on symbol instances (the `User` rows survive the Visio round trip).
pub mod cells {
    /// The full symbol id.
    pub const SYMBOL: &str = "User.ldSymbol";
    /// `iec` / `ansi` of the current geometry (symbols with variants only).
    pub const STYLE: &str = "User.ldStyle";
    /// Compact JSON of the generator parameters (parametric symbols).
    pub const PARAMS: &str = "User.ldParams";
    /// `number|name|type;...` per connection point.
    pub const PINS: &str = "User.ldPins";
    /// The reference designator.
    pub const REF_DES: &str = "Prop.RefDes";
    /// The value text.
    pub const VALUE: &str = "Prop.Value";
    pub use diagcraft_labels::cells::{TEXT_H, TEXT_W, TEXT_X, TEXT_Y};
}

/// The document pass-through key of the symbol style of new instances (`iec` / `ansi`).
pub const DOCUMENT_STYLE_KEY: &str = "ld.symbolStyle";

/// Line height of the two-line label (7 pt text), mm.
const LABEL_LINE_H: f64 = 7.0;

/// The document's symbol style (IEC when unset).
pub fn document_style(doc: &Document) -> Style {
    doc.pass_through.get(DOCUMENT_STYLE_KEY).and_then(Value::as_str).map_or(Style::Iec, Style::from_name_or_iec)
}

/// Sets the document's symbol style (instances are not redrawn, see [`switch_style`]).
pub fn set_document_style(doc: &mut Document, style: Style) {
    doc.pass_through.insert(DOCUMENT_STYLE_KEY.into(), Value::String(style.name().into()));
}

/// The schematic role of a symbol (the instance's `User.ldNetRole`): `junction`, `noconnect`,
/// `label`, `busentry`, `flag` (PWR_FLAG), `power` (one power pin, no designator: GND, VCC, +5V;
/// the net name is the instance's value), or none.
pub fn net_role_for_symbol(s: &Symbol) -> Option<&'static str> {
    match s.local_id.as_str() {
        "junction" => Some("junction"),
        "no_connect" => Some("noconnect"),
        "net_label" | "global_label" => Some("label"),
        "bus_entry" => Some("busentry"),
        "power_flag" => Some("flag"),
        _ => (s.prefix.is_empty() && s.pins.len() == 1 && s.pins[0].kind == PinType::PowerIn && !s.value.is_empty())
            .then_some("power"),
    }
}

/// The next free designator `<prefix><n>` on `page` (highest existing number + 1); empty for an
/// empty prefix.
pub fn next_ref_des(page: &Page, prefix: &str) -> String {
    if prefix.is_empty() {
        return String::new();
    }
    let max = page
        .shapes
        .iter()
        .filter_map(|s| {
            let rd = s.text_value(cells::REF_DES);
            let digits = rd.strip_prefix(prefix)?;
            (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
                .then(|| digits.parse::<i64>().unwrap_or(0))
        })
        .fold(0, i64::max);
    format!("{prefix}{}", max + 1)
}

/// The label box (centre, size) in symbol-local mm, by the symbol's label placement.
fn label_box(s: &Symbol) -> Option<(Point, Size)> {
    let (w, h) = (s.size.width, s.size.height);
    let wide = Size::new((w + 6.0).max(18.0), LABEL_LINE_H);
    let side = Size::new(17.0, h.max(LABEL_LINE_H));
    match s.label.as_str() {
        "below" => Some((Point::new(w / 2.0, h + 3.8), wide)),
        "above" => Some((Point::new(w / 2.0, -3.8), wide)),
        "right" => Some((Point::new(w + 9.0, h / 2.0), side)),
        "left" => Some((Point::new(-9.0, h / 2.0), side)),
        "inside" => Some((Point::new(w / 2.0, h / 2.0), Size::new(w, h))),
        _ => None,
    }
}

fn pins_cell(s: &Symbol) -> String {
    let clean = |v: &str| v.replace('|', "/").replace(';', ",");
    s.pins
        .iter()
        .map(|p| format!("{}|{}|{}", clean(&p.number), clean(&p.name), p.kind.name()))
        .collect::<Vec<_>>()
        .join(";")
}

fn label_text(ref_des: &str, value: &str) -> String {
    match (ref_des.is_empty(), value.is_empty()) {
        (true, _) => value.to_owned(),
        (false, true) => ref_des.to_owned(),
        (false, false) => format!("{ref_des}\n{value}"),
    }
}

/// JSON with integral numbers written without a fraction (as Qt writes them).
fn integral(v: &Value) -> Value {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15 => Value::from(f as i64),
            _ => v.clone(),
        },
        Value::Array(a) => Value::Array(a.iter().map(integral).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), integral(v))).collect()),
        _ => v.clone(),
    }
}

/// Compact JSON of generator parameters, keys sorted (the [`cells::PARAMS`] cell).
pub fn params_to_cell(params: &Map<String, Value>) -> String {
    let mut sorted: Vec<(&String, &Value)> = params.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let body: Vec<String> =
        sorted.into_iter().map(|(k, v)| format!("{}:{}", Value::String(k.clone()), integral(v))).collect();
    format!("{{{}}}", body.join(","))
}

/// The generator parameters stored on an instance (empty when absent or unreadable).
pub fn params_from_cell(shape: &Shape) -> Map<String, Value> {
    match serde_json::from_str::<Value>(&shape.text_value(cells::PARAMS)) {
        Ok(Value::Object(o)) => o,
        _ => Map::new(),
    }
}

fn data_value(v: &Value) -> CellValue {
    match v {
        Value::Null => CellValue::Empty,
        Value::Bool(b) => CellValue::Bool(*b),
        Value::Number(n) => n.as_f64().map_or(CellValue::Empty, CellValue::Number),
        Value::String(s) => CellValue::Text(s.clone()),
        other => CellValue::Text(other.to_string()),
    }
}

/// Replaces the geometry, connection points and style cell of an instance with `resolved` drawn
/// in `style`; position, size, rotation, data and text are kept.
pub fn apply_symbol_geometry(shape: &mut Shape, resolved: &Symbol, style: Style) {
    shape.geometry = symbol_sections(resolved, style);
    shape.ref_size = resolved.size;
    shape.connections = symbol_connection_points(resolved);
    if resolved.has_variants() {
        shape.set_value(cells::STYLE, style.name());
    } else {
        shape.remove_cell(cells::STYLE);
    }
}

/// A Path shape for a resolved symbol centred at `center` (page mm), with designator `ref_des`
/// (empty = none).
pub fn instantiate(s: &Symbol, style: Style, center: Point, ref_des: &str) -> Shape {
    let mut shape = Shape::new(ShapeKind::Path);
    shape.set_pin(center);
    shape.set_size(s.size);
    shape.set_value(names::ANGLE, 0.0);
    shape.set_value(names::LINE_WEIGHT, 0.25);
    shape.set_value(names::LINE_COLOR, "#1f2329");
    shape.set_value(names::LINE_PATTERN, 1);
    shape.set_value(names::FILL_FOREGND, "#ffffff");
    shape.set_value(names::FILL_PATTERN, 1);
    shape.set_value(names::CHAR_SIZE, 7.0);
    shape.set_value(names::CHAR_COLOR, "#1f2329");
    apply_symbol_geometry(&mut shape, s, style);

    shape.set_value(cells::SYMBOL, s.id.as_str());
    shape.set_value(names::PINS_ONLY, 1);
    if let Some(role) = net_role_for_symbol(s) {
        shape.set_value(names::NET_ROLE, role);
    }
    if !s.pins.is_empty() {
        shape.set_value(cells::PINS, pins_cell(s));
    }
    if s.is_parametric() && !s.params.is_empty() {
        shape.set_value(cells::PARAMS, params_to_cell(&s.params));
    }
    if !ref_des.is_empty() {
        shape.set_value(cells::REF_DES, ref_des);
    }
    if !s.value.is_empty() || !ref_des.is_empty() {
        shape.set_value(cells::VALUE, s.value.as_str());
    }
    for (k, v) in &s.data {
        shape.set_value(format!("Prop.{k}"), data_value(v));
    }
    if let Some((c, size)) = label_box(s) {
        shape.set_value(cells::TEXT_X, c.x);
        shape.set_value(cells::TEXT_Y, c.y);
        shape.set_value(cells::TEXT_W, size.width);
        shape.set_value(cells::TEXT_H, size.height);
        shape.text = label_text(ref_des, &s.value);
    }
    shape
}

/// Resolves `base` (parametric symbols with `params`) and creates the shapes to place on page
/// `page_index` of `doc`: the designator is numbered per prefix on that page, the geometry is drawn
/// in the document style. The shapes are not inserted.
pub fn create_instances(
    catalog: &Catalog,
    base: &Symbol,
    doc: &Document,
    page_index: usize,
    center: Point,
    params: &Map<String, Value>,
) -> Result<Vec<Shape>, Error> {
    let page = doc.pages.get(page_index).ok_or_else(|| Error::Page("No page.".into()))?;
    if base.master.is_some() {
        return Ok(instantiate_master(base, center));
    }
    let resolved;
    let s = if base.is_parametric() && !params.is_empty() {
        resolved = catalog.resolve(base, params)?;
        &resolved
    } else {
        base
    };
    Ok(vec![instantiate(s, document_style(doc), center, &next_ref_des(page, &s.prefix))])
}

/// Copies of a stencil master's shapes (new ids, glue between them kept) centred at `center`;
/// empty for symbols that are not masters.
pub fn instantiate_master(s: &Symbol, center: Point) -> Vec<Shape> {
    let Some(master) = &s.master else { return Vec::new() };
    let delta = center - master_bounds(master).map_or(Point::ZERO, |b| b.center());
    let ids: HashMap<ShapeId, ShapeId> = master.iter().map(|m| (m.id, ShapeId::new())).collect();
    master
        .iter()
        .map(|m| {
            let mut c = m.clone();
            c.id = ids.get(&m.id).copied().unwrap_or_default();
            if c.is_connector() {
                let waypoints = connector_waypoints(&c);
                if !waypoints.is_empty() {
                    let moved: Vec<Point> = waypoints.into_iter().map(|p| p + delta).collect();
                    c.set_value(names::WAYPOINTS, format_waypoints(&moved));
                }
                for end in &mut c.ends {
                    end.point += delta;
                    if end.mode == GlueMode::Free {
                        continue;
                    }
                    match end.target.and_then(|t| ids.get(&t).copied()) {
                        Some(t) => end.target = Some(t),
                        None => *end = Endpoint::free(end.point),
                    }
                }
                c.remove_cell(names::GROUP_ID);
            } else {
                c.set_pin(m.pin() + delta);
                // members point to the copy of their group; a group outside the master is dropped
                if let Some(g) = m.parent_group_id() {
                    match ids.get(&g) {
                        Some(new) => c.set_value(names::GROUP_ID, new.to_string()),
                        None => {
                            c.remove_cell(names::GROUP_ID);
                        }
                    }
                }
            }
            c
        })
        .collect()
}

/// The bounds of a master's shapes (their outlines and boxes), connectors left out (mm); for a master
/// of connectors only, the bounds of their stored ends.
pub fn master_bounds(shapes: &[Shape]) -> Option<Rect> {
    let drawn = shapes
        .iter()
        .filter(|s| !s.is_connector())
        .map(|s| s.outline().bounding_box().union(s.box_bounds()))
        .reduce(|a, b| a.union(b));
    drawn.or_else(|| {
        shapes
            .iter()
            .filter(|s| s.is_connector())
            .flat_map(|s| s.ends.iter().map(|e| e.point))
            .map(|p| Rect::from_points(p, p))
            .reduce(|a, b| a.union(b))
    })
}

/// The symbol an instance shows, resolved with its stored parameters; `None` for shapes that are
/// not library instances or whose symbol is unknown or fails to resolve.
pub fn instance_symbol(catalog: &Catalog, shape: &Shape) -> Option<Symbol> {
    let id = shape.text_value(cells::SYMBOL);
    if id.is_empty() {
        return None;
    }
    let base = catalog.find(&id)?;
    if base.is_parametric() { catalog.resolve(base, &params_from_cell(shape)).ok() } else { Some(base.clone()) }
}

/// Switches the document style: sets it and redraws every library instance (all pages) whose
/// symbol has style variants and is not drawn in `style` yet; edited instances (pin count changed)
/// are left alone. Returns the number of redrawn shapes. Undo is the caller's (a session snapshot).
pub fn switch_style(doc: &mut Document, catalog: &Catalog, style: Style) -> usize {
    let mut changed = 0;
    for page in &mut doc.pages {
        for shape in &mut page.shapes {
            let Some(s) = instance_symbol(catalog, shape) else { continue };
            if !s.has_variants()
                || shape.text_value(cells::STYLE) == style.name()
                || s.pins.len() != shape.connections.len()
            {
                continue;
            }
            apply_symbol_geometry(shape, &s, style);
            changed += 1;
        }
    }
    set_document_style(doc, style);
    changed
}
