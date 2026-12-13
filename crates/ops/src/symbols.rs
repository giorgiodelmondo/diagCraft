//! Library symbols: placement from the catalog and catalog search.

use crate::num2;
use crate::shapes::label_text;
use diagcraft_library::{Catalog, cells, create_instances};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{CellValue, Document, Shape, names};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// How a symbol is placed.
#[derive(Clone, Debug, Default)]
pub struct PlaceOptions {
    /// Generator parameters of parametric symbols.
    pub params: Map<String, Value>,
    /// The designator; empty = the next free one for the symbol's prefix on the page.
    pub ref_des: String,
    /// The value text; empty = the symbol's default value.
    pub value: String,
    /// Extra shape data (`Prop.<key>`) set on the instance.
    pub data: BTreeMap<String, CellValue>,
    /// Rotation, degrees clockwise on screen.
    pub angle: f64,
}

/// The label text a library symbol shows for its current designator and value, when it has a
/// label box (`User.ldTxtW`); `None` for shapes without one.
pub fn symbol_label(s: &Shape) -> Option<String> {
    s.has_cell(cells::TEXT_W).then(|| label_text(&s.text_value(cells::REF_DES), &s.text_value(cells::VALUE)))
}

/// The shapes of library symbol `symbol_id` centred at `center` on page `page_index` of `doc` (one
/// shape, or the copies of a stencil master's shapes). Not inserted: the caller adds them.
pub fn create_symbol(
    catalog: &Catalog,
    doc: &Document,
    page_index: usize,
    symbol_id: &str,
    center: Point,
    options: &PlaceOptions,
) -> Result<Vec<Shape>, String> {
    let Some(symbol) = catalog.find(symbol_id) else {
        return Err(format!("unknown symbol '{symbol_id}' (use search_symbols)"));
    };
    if !center.x.is_finite() || !center.y.is_finite() {
        return Err("position must be finite".to_owned());
    }
    let mut shapes =
        create_instances(catalog, symbol, doc, page_index, center, &options.params).map_err(|e| e.to_string())?;
    if let [s] = shapes.as_mut_slice() {
        if !options.ref_des.is_empty() {
            s.set_value(cells::REF_DES, options.ref_des.as_str());
        }
        if !options.value.is_empty() {
            s.set_value(cells::VALUE, options.value.as_str());
        }
        if (!options.ref_des.is_empty() || !options.value.is_empty())
            && let Some(text) = symbol_label(s)
        {
            s.text = text;
        }
        for (k, v) in &options.data {
            s.set_value(format!("Prop.{k}"), v.clone());
        }
        if options.angle != 0.0 {
            s.set_value(names::ANGLE, options.angle);
        }
    }
    Ok(shapes)
}

/// Catalog search, best first, at most `limit` hits (at least one):
/// `[{id, name, library, category, size: {w, h}, pins: [{number, type, name?}], description?,
/// prefix?, value?, data?, params?, stencil?}]`.
pub fn search_symbols(catalog: &Catalog, query: &str, limit: usize) -> Value {
    let hits = catalog.search(query, limit.max(1));
    Value::Array(
        hits.iter()
            .map(|h| {
                let s = h.symbol;
                let pins: Vec<Value> = s
                    .pins
                    .iter()
                    .map(|p| {
                        let mut o = Map::new();
                        o.insert("number".into(), Value::String(p.number.clone()));
                        o.insert("type".into(), Value::String(p.kind.name().into()));
                        if !p.name.is_empty() {
                            o.insert("name".into(), Value::String(p.name.clone()));
                        }
                        Value::Object(o)
                    })
                    .collect();
                let mut o = Map::new();
                o.insert("id".into(), Value::String(s.id.clone()));
                o.insert("name".into(), Value::String(s.name.clone()));
                o.insert("library".into(), Value::String(s.library.clone()));
                o.insert("category".into(), Value::String(s.category.clone()));
                o.insert("size".into(), json!({ "w": num2(s.size.width), "h": num2(s.size.height) }));
                o.insert("pins".into(), Value::Array(pins));
                let mut text = |key: &str, v: &str| {
                    if !v.is_empty() {
                        o.insert(key.into(), Value::String(v.to_owned()));
                    }
                };
                text("description", &s.description);
                text("prefix", &s.prefix);
                text("value", &s.value);
                if !s.data.is_empty() {
                    o.insert("data".into(), Value::Object(s.data.clone()));
                }
                if !s.generator.is_empty() {
                    o.insert("params".into(), Value::Object(s.params.clone()));
                }
                if s.master.is_some() {
                    o.insert("stencil".into(), Value::Bool(true));
                }
                Value::Object(o)
            })
            .collect(),
    )
}
