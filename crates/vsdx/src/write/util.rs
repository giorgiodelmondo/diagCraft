//! Small helpers of the writer: VSDX number text, cell value text, pass-through access.

use base64::Engine as _;
use diagcraft_model::{CellValue, Color, PassThrough};
use serde_json::Value;

pub(super) const MM_PER_INCH: f64 = 25.4;

/// Numbers as VSDX files write them: plain decimal notation, shortest round-trip digits; `0` for
/// non-finite values and values below 1e-12.
pub(super) fn num(v: f64) -> String {
    if !v.is_finite() || v.abs() < 1e-12 {
        return "0".to_owned();
    }
    format!("{v}")
}

/// A cell value as ShapeSheet cell text: numbers via [`num`], booleans as 1 / 0, text as it is.
pub(super) fn value_text(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => num(*n),
        CellValue::Bool(b) => if *b { "1" } else { "0" }.to_owned(),
        CellValue::Text(s) => s.clone(),
        CellValue::Empty => String::new(),
    }
}

/// Whether the value is a number (text never is, even when it parses).
pub(super) fn is_numeric(v: &CellValue) -> bool {
    matches!(v, CellValue::Number(_) | CellValue::Bool(_))
}

/// A VSDX string literal: `"text"` with inner quotes doubled.
pub(super) fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// The formula to write: the model's (already ShapeSheet syntax), minus `Inh` (master references are
/// never written).
pub(super) fn writable_formula(f: &str) -> String {
    let t = f.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("Inh") { String::new() } else { f.to_owned() }
}

/// `#rrggbb` (alpha dropped, as VSDX colour cells hold it).
pub(super) fn color_name(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// A string pass-through value (empty when absent or not a string).
pub(super) fn pt_str<'a>(pt: &'a PassThrough, key: &str) -> &'a str {
    pt.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A binary pass-through value: a base64 string (or `{"base64": "..."}`, as `.ldgt` files store
/// binaries). A string that is not base64 is taken as UTF-8 text (raw XML).
pub(super) fn bytes_of(v: &Value) -> Vec<u8> {
    let text = match v {
        Value::String(s) => s.as_str(),
        Value::Object(o) => o.get("base64").and_then(Value::as_str).unwrap_or_default(),
        _ => return Vec::new(),
    };
    let compact: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    match base64::engine::general_purpose::STANDARD.decode(compact.as_bytes()) {
        Ok(bytes) => bytes,
        Err(_) if matches!(v, Value::String(_)) => text.as_bytes().to_vec(),
        Err(_) => Vec::new(),
    }
}

/// [`bytes_of`] the value under `key`; empty when absent.
pub(super) fn pt_bytes(pt: &PassThrough, key: &str) -> Vec<u8> {
    pt.get(key).map(bytes_of).unwrap_or_default()
}

/// Escapes text for an attribute written by hand (single-quoted, as VSDX files write them).
pub(super) fn esc_attr_single(s: &str) -> String {
    craft::xml::esc_attr(s).replace('\'', "&apos;")
}
