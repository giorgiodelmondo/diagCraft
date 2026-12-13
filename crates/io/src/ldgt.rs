//! lDiagrams `.ldgt` documents (format versions 1 to 3), read only. Version 1 had the built-in kinds
//! only, version 2 added geometry and connection points, version 3 formulas, connection point names
//! and pass-through data; the shared reader takes every field as optional, so all three read alike.

use crate::{Error, Result, schema};
use diagcraft_model::Document;
use serde_json::Value;

/// The file extension.
pub const EXTENSION: &str = "ldgt";
/// The newest `.ldgt` version lDiagrams wrote.
pub const LATEST_VERSION: i64 = 3;

/// A document from `.ldgt` JSON.
pub fn from_json(value: &Value) -> Result<Document> {
    let root = value.as_object().filter(|o| o.get("format").and_then(Value::as_str) == Some("ldiagrams"));
    let root = root.ok_or_else(|| Error::Format("Not an lDiagrams document.".into()))?;
    let version = root.get("version").and_then(Value::as_i64).unwrap_or(0);
    if !(1..=LATEST_VERSION).contains(&version) {
        return Err(Error::Format(format!("Unsupported lDiagrams document version {version}.")));
    }
    Ok(schema::document_from_body(root))
}

/// A document from `.ldgt` bytes.
pub fn read(bytes: &[u8]) -> Result<Document> {
    from_json(&serde_json::from_slice(bytes)?)
}

/// The document as `.ldgt` v3 JSON. For tests and for comparing with lDiagrams output; DiagCraft
/// saves `.diagcraft`.
pub fn to_json(doc: &Document) -> Value {
    let mut root = serde_json::Map::new();
    root.insert("format".into(), Value::from("ldiagrams"));
    root.insert("version".into(), Value::from(LATEST_VERSION));
    root.extend(schema::document_body(doc));
    Value::Object(root)
}
