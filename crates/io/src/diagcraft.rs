//! The native `.diagcraft` document: JSON with a `craft-format` tag (`"format": "diagcraft1"`), then
//! the body of `schema` (units, pages, pass-through).
//!
//! Format history: 1 = the lDiagrams `.ldgt` v3 body under the DiagCraft tag.

use crate::{Error, Result, schema};
use craft::format::{Family, Formats};
use diagcraft_model::Document;
use serde_json::Value;

/// The file extension.
pub const EXTENSION: &str = "diagcraft";

/// The `.diagcraft` family: no upgrade steps yet (format 1 is the first).
pub static FAMILY: Family<'static, Error> = Family {
    app: "DiagCraft",
    noun: "drawing",
    prefix: "diagcraft",
    legacy_prefix: None,
    untagged: None,
    aliases: &[],
    formats: Formats { hand: &[], folded: &[], pending: &[] },
};

/// The document as `.diagcraft` JSON.
pub fn to_json(doc: &Document) -> Value {
    let mut root = serde_json::Map::new();
    root.insert("format".into(), Value::String(FAMILY.format_string(FAMILY.current())));
    let pending = FAMILY.pending_names();
    if !pending.is_empty() {
        root.insert("format_pending".into(), pending.into_iter().map(Value::String).collect());
    }
    root.extend(schema::document_body(doc));
    Value::Object(root)
}

/// A document from `.diagcraft` JSON. A file a newer DiagCraft saved is refused, naming the
/// format: the reader cannot know what it would drop.
pub fn from_json(mut value: Value) -> Result<Document> {
    let (version, applied) = FAMILY.take_version(&mut value)?;
    if let Some(newer) = FAMILY.newer(version, applied.as_deref()) {
        return Err(Error::Format(format!(
            "This drawing was saved by a newer DiagCraft (format {}; this version reads up to {}).",
            newer.format, newer.reads_up_to
        )));
    }
    FAMILY.upgrade(&mut value, version, applied.as_deref())?;
    let root = value.as_object().ok_or_else(|| Error::Format("not a DiagCraft drawing".into()))?;
    Ok(schema::document_from_body(root))
}

/// The document as pretty-printed `.diagcraft` bytes (diff-friendly).
pub fn write(doc: &Document) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(&to_json(doc))?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// A document from `.diagcraft` bytes.
pub fn read(bytes: &[u8]) -> Result<Document> {
    from_json(serde_json::from_slice(bytes)?)
}
