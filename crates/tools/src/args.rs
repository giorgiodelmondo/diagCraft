//! Reading tool arguments (already validated against the tool's schema) and the lookups they
//! name.

use crate::result::ToolError;
use diagcraft_model::{CellValue, Document, ShapeId};
use diagcraft_ops::{PageSpec, StyleOptions, data_from_json, find_page, find_shape};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub(crate) fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

pub(crate) fn num_arg(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(Value::as_f64)
}

pub(crate) fn int_arg(args: &Value, key: &str) -> Option<i64> {
    let v = args.get(key)?;
    v.as_i64().or_else(|| v.as_f64().filter(|d| d.fract() == 0.0 && d.abs() < 1e15).map(|d| d as i64))
}

pub(crate) fn bool_arg(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

pub(crate) fn obj_arg<'a>(args: &'a Value, key: &str) -> Option<&'a Map<String, Value>> {
    args.get(key).and_then(Value::as_object)
}

/// A pin given as a name or a number.
pub(crate) fn pin_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.as_i64().map_or_else(|| n.to_string(), |i| i.to_string())),
        _ => None,
    }
}

/// `page`: a 1-based index or a page name; `current` when absent.
pub(crate) fn page_arg(doc: &Document, args: &Value, current: usize) -> Result<usize, ToolError> {
    let spec = match args.get("page") {
        None | Some(Value::Null) => {
            return if current < doc.pages.len() {
                Ok(current)
            } else {
                Err(ToolError::not_found("the drawing has no pages"))
            };
        }
        Some(Value::String(name)) => PageSpec::Name(name),
        Some(_) => PageSpec::Index(int_arg(args, "page").unwrap_or(0)),
    };
    find_page(doc, spec).map_err(ToolError::not_found)
}

/// The page index and id of the shape whose id is `text`.
pub(crate) fn shape_arg(doc: &Document, text: &str) -> Result<(usize, ShapeId), ToolError> {
    find_shape(doc, text).map_err(ToolError::not_found)
}

/// The style keys of add_shape, update_shape and connect.
pub(crate) fn style_arg(args: &Value) -> StyleOptions {
    let text = |k: &str| str_arg(args, k).map(str::to_owned);
    let int = |k: &str| int_arg(args, k).and_then(|v| i32::try_from(v).ok());
    StyleOptions {
        fill: text("fill"),
        line: text("line"),
        text_color: text("text_color"),
        line_weight: num_arg(args, "line_weight"),
        text_size: num_arg(args, "text_size"),
        line_pattern: int("line_pattern"),
        fill_pattern: int("fill_pattern"),
    }
}

/// Shape data (`data`): values to set; nulls are left out (see [`removed_keys`]).
pub(crate) fn data_arg(args: &Value, key: &str) -> Result<BTreeMap<String, CellValue>, ToolError> {
    let Some(data) = obj_arg(args, key) else { return Ok(BTreeMap::new()) };
    let set: Map<String, Value> =
        data.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect();
    data_from_json(&set).map_err(ToolError::invalid)
}

/// The keys of object `key` whose value is null (removed fields).
pub(crate) fn removed_keys(args: &Value, key: &str) -> Vec<String> {
    obj_arg(args, key)
        .map(|o| o.iter().filter(|(_, v)| v.is_null()).map(|(k, _)| k.clone()).collect())
        .unwrap_or_default()
}

/// `v` rounded to two decimals, as a JSON number (integral values without a fraction).
pub(crate) fn num2(v: f64) -> Value {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 && r.abs() < 1e15 {
        Value::from(r as i64)
    } else {
        serde_json::Number::from_f64(r).map_or(Value::Null, Value::Number)
    }
}
