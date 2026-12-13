//! The shapes clipboard payload: `{"format":"diagcraft-shapes","version":1,"units":"mm","shapes":[...]}`,
//! shapes in Z order with ids and glue as on the source page. lDiagrams' `ldiagrams-shapes`
//! payload (version up to 3) is read too.

use crate::{Error, Result, schema};
use diagcraft_model::Shape;
use serde_json::{Value, json};

/// The MIME type of the payload.
pub const MIME_TYPE: &str = "application/x-diagcraft-shapes";
/// lDiagrams' MIME type, read only.
pub const LDIAGRAMS_MIME_TYPE: &str = "application/x-ldiagrams-shapes";
const VERSION: i64 = 1;

/// The payload for `shapes`.
pub fn write<'a>(shapes: impl IntoIterator<Item = &'a Shape>) -> Vec<u8> {
    let shapes: Vec<Value> = shapes.into_iter().map(schema::shape_to_json).collect();
    let root = json!({"format": "diagcraft-shapes", "version": VERSION, "units": "mm", "shapes": shapes});
    serde_json::to_vec(&root).unwrap_or_default()
}

/// The shapes of a payload (DiagCraft's or lDiagrams').
pub fn read(bytes: &[u8]) -> Result<Vec<Shape>> {
    let not_shapes = || Error::Format("The clipboard does not hold DiagCraft shapes.".into());
    let root: Value = serde_json::from_slice(bytes).map_err(|_| not_shapes())?;
    let root = root.as_object().ok_or_else(not_shapes)?;
    let newest = match root.get("format").and_then(Value::as_str) {
        Some("diagcraft-shapes") => VERSION,
        Some("ldiagrams-shapes") => crate::ldgt::LATEST_VERSION,
        _ => return Err(not_shapes()),
    };
    if root.get("version").and_then(Value::as_i64).unwrap_or(0) > newest {
        return Err(Error::Format("The shapes come from a newer version.".into()));
    }
    let shapes = root.get("shapes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    Ok(shapes.iter().filter_map(Value::as_object).filter_map(schema::shape_from_json).collect())
}
