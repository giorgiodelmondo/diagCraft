//! Cell values to and from JSON, and colours from friendly names.

use crate::num;
use diagcraft_model::{CellValue, Color};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::str::FromStr;

/// A cell value as JSON: numbers (integral ones without a fraction), booleans, strings; null when
/// empty.
pub fn cell_value_to_json(v: &CellValue) -> Value {
    match v {
        CellValue::Empty => Value::Null,
        CellValue::Number(n) => num(*n),
        CellValue::Bool(b) => Value::Bool(*b),
        CellValue::Text(s) => Value::String(s.clone()),
    }
}

/// A shape data value from JSON: a number, string or boolean (null = empty).
pub fn cell_value_from_json(v: &Value) -> Result<CellValue, String> {
    match v {
        Value::Null => Ok(CellValue::Empty),
        Value::Bool(b) => Ok(CellValue::Bool(*b)),
        Value::Number(n) => {
            n.as_f64().map(CellValue::Number).ok_or_else(|| "data values must be finite numbers".to_owned())
        }
        Value::String(s) => Ok(CellValue::Text(s.clone())),
        Value::Array(_) | Value::Object(_) => Err("data values must be numbers, strings or booleans".to_owned()),
    }
}

/// A colour cell value from `#rgb`, `#rrggbb`, `#aarrggbb` (alpha first, as the cells store it) or
/// a CSS / SVG colour name (`red`, `steelblue`, `rgb(…)`): the canonical `#rrggbb` /
/// `#aarrggbb`. `key` names the option in the error.
pub fn parse_color(text: &str, key: &str) -> Result<String, String> {
    let t = text.trim();
    if let Some(c) = Color::parse(t) {
        return Ok(c.to_string());
    }
    if !t.starts_with('#')
        && let Ok(c) = svgtypes::Color::from_str(t)
    {
        return Ok(Color { r: c.red, g: c.green, b: c.blue, a: c.alpha }.to_string());
    }
    Err(format!("{key}: invalid colour '{text}' (use #rrggbb or a CSS name)"))
}

/// Shape data (`Prop.<key>` values) from a JSON object of numbers, strings and booleans.
pub fn data_from_json(data: &Map<String, Value>) -> Result<BTreeMap<String, CellValue>, String> {
    data.iter().map(|(k, v)| cell_value_from_json(v).map(|v| (k.clone(), v))).collect()
}
