//! My Shapes: the user's own library of shapes saved from drawings, in the folder
//! [`MY_SHAPES`] of the user library root. Each entry is a symbol holding copies of the shapes,
//! placed as a master ([`crate::instantiate_master`]).

use crate::{Error, sanitize_id};
use diagcraft_model::Shape;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The library's id and folder name.
pub const MY_SHAPES: &str = "my_shapes";
/// Its one category's id and file stem.
const CATEGORY: &str = "shapes";
/// Where it sits in the Shapes panel: before the built-in libraries.
const ORDER: i64 = 1;

/// The library's folder below the user library root.
pub fn dir(root: &Path) -> PathBuf {
    root.join(MY_SHAPES)
}

/// Adds `shapes` (copies, connectors glued among them) as an entry named `name`; returns the new
/// symbol's id (`my_shapes:<local id>`).
pub fn add(root: &Path, name: &str, shapes: &[Shape]) -> Result<String, Error> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Symbol("a shape needs a name".into()));
    }
    if shapes.is_empty() {
        return Err(Error::Symbol("nothing to save".into()));
    }
    let mut symbols = read(root)?;
    let base = match sanitize_id(&name.to_lowercase()) {
        id if id.is_empty() => "shape".to_owned(),
        id => id,
    };
    let taken = |id: &str| symbols.iter().any(|s| s.get("id").and_then(Value::as_str) == Some(id));
    let mut local = base.clone();
    let mut k = 1;
    while taken(&local) {
        k += 1;
        local = format!("{base}_{k}");
    }
    let mut o = Map::new();
    o.insert("id".into(), json!(local));
    o.insert("name".into(), json!(name));
    o.insert("keywords".into(), json!(name.to_lowercase()));
    o.insert("shapes".into(), Value::Array(shapes.iter().map(diagcraft_io::shape_to_json).collect()));
    symbols.push(Value::Object(o));
    write(root, &symbols)?;
    Ok(format!("{MY_SHAPES}:{local}"))
}

/// Renames entry `local` to `name`.
pub fn rename(root: &Path, local: &str, name: &str) -> Result<(), Error> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Symbol("a shape needs a name".into()));
    }
    let mut symbols = read(root)?;
    let entry = symbols
        .iter_mut()
        .find(|s| s.get("id").and_then(Value::as_str) == Some(local))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| Error::Symbol(format!("no shape \"{local}\" in My Shapes")))?;
    entry.insert("name".into(), json!(name));
    entry.insert("keywords".into(), json!(name.to_lowercase()));
    write(root, &symbols)
}

/// Removes entry `local`; the library goes with its last entry.
pub fn remove(root: &Path, local: &str) -> Result<(), Error> {
    let mut symbols = read(root)?;
    let before = symbols.len();
    symbols.retain(|s| s.get("id").and_then(Value::as_str) != Some(local));
    if symbols.len() == before {
        return Err(Error::Symbol(format!("no shape \"{local}\" in My Shapes")));
    }
    if symbols.is_empty() {
        let dir = dir(root);
        return std::fs::remove_dir_all(&dir).map_err(|e| Error::Io(format!("{}: {e}", dir.display())));
    }
    write(root, &symbols)
}

/// The entries saved so far (none before the first).
fn read(root: &Path) -> Result<Vec<Value>, Error> {
    let file = dir(root).join(format!("{CATEGORY}.json"));
    if !file.is_file() {
        return Ok(Vec::new());
    }
    let o = crate::catalog::read_json(&file)?;
    Ok(o.get("symbols").and_then(Value::as_array).cloned().unwrap_or_default())
}

/// Writes the library: its description and its one category with `symbols`.
fn write(root: &Path, symbols: &[Value]) -> Result<(), Error> {
    let dir = dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| Error::Io(format!("{}: {e}", dir.display())))?;
    let meta = json!({ "id": MY_SHAPES, "name": "My Shapes", "order": ORDER, "categories": [CATEGORY] });
    let category = json!({ "id": CATEGORY, "name": "My Shapes", "symbols": symbols });
    for (file, value) in [("library.json", meta), (&format!("{CATEGORY}.json") as &str, category)] {
        let path = dir.join(file);
        let text = serde_json::to_string_pretty(&value).map_err(|e| Error::Json(e.to_string()))?;
        craft::atomic::atomic_write(&path, text.as_bytes())
            .map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    }
    Ok(())
}
