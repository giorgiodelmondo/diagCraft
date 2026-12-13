//! The built-in library sources: running `build.rhai` and writing the library files (the port of
//! lDiagrams `ldlib generate`).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::{ScriptError, ScriptHost};

/// Operation budget of a library build (all libraries in one run).
pub const BUILD_OPERATION_LIMIT: u64 = 2_000_000_000;

/// Errors of [`generate_libraries`] / [`write_libraries`].
#[derive(Debug, thiserror::Error)]
pub enum GenerateError {
    #[error(transparent)]
    Script(#[from] ScriptError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Format(String),
}

/// One generated library: the content of `library.json` and of every `<category>.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedLibrary {
    /// Library id (its directory name).
    pub id: String,
    /// `library.json`: `{ id, name, order, categories: [category ids] }`.
    pub library: Value,
    /// `(category id, <category>.json)` in library order; each `{ id, name, symbols }`.
    pub categories: Vec<(String, Value)>,
}

fn io_err(path: &Path, source: std::io::Error) -> GenerateError {
    GenerateError::Io { path: path.to_path_buf(), source }
}

/// A host whose `include("name")` / `import "name"` read `<dir>/name.rhai`.
pub fn host_for_dir(dir: &Path) -> ScriptHost {
    let mut host = ScriptHost::new();
    let dir = dir.to_path_buf();
    host.set_include_resolver(Box::new(move |name: &str| {
        if name.contains("..") || name.contains(':') || name.starts_with('/') || name.starts_with('\\') {
            return Err("invalid name".into());
        }
        let file = if name.ends_with(".rhai") { name.to_string() } else { format!("{name}.rhai") };
        std::fs::read_to_string(dir.join(file)).map_err(|e| e.to_string())
    }));
    host
}

/// Runs `<src_dir>/build.rhai` (includes resolved in `src_dir`) and splits its result
/// `{ libraries: [{ id, name, order, categories: [{ id, name, symbols }] }] }` into the library files.
pub fn generate_libraries(src_dir: &Path) -> Result<Vec<GeneratedLibrary>, GenerateError> {
    let main = src_dir.join("build.rhai");
    let source = std::fs::read_to_string(&main).map_err(|e| io_err(&main, e))?;
    let mut host = host_for_dir(src_dir);
    host.set_operation_limit(BUILD_OPERATION_LIMIT);
    let result = host.run(&source, "build.rhai")?;
    split_libraries(&result)
}

fn str_field(o: &Map<String, Value>, key: &str, what: &str) -> Result<String, GenerateError> {
    match o.get(key) {
        Some(Value::String(s)) => Ok(s.clone()),
        _ => Err(GenerateError::Format(format!("{what}: missing string \"{key}\""))),
    }
}

fn field(o: &Map<String, Value>, key: &str) -> Value {
    o.get(key).cloned().unwrap_or(Value::Null)
}

/// Splits a build result into library files (see [`generate_libraries`]).
pub fn split_libraries(result: &Value) -> Result<Vec<GeneratedLibrary>, GenerateError> {
    let Some(libs) = result.get("libraries").and_then(Value::as_array) else {
        return Err(GenerateError::Format("build result: no \"libraries\" array".into()));
    };
    let mut out = Vec::with_capacity(libs.len());
    for lv in libs {
        let Some(lib) = lv.as_object() else {
            return Err(GenerateError::Format("build result: library is not an object".into()));
        };
        let id = str_field(lib, "id", "library")?;
        let mut categories = Vec::new();
        let mut cat_ids = Vec::new();
        for cv in lib.get("categories").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let Some(c) = cv.as_object() else {
                return Err(GenerateError::Format(format!("library {id}: category is not an object")));
            };
            let cid = str_field(c, "id", &format!("library {id} category"))?;
            let mut co = Map::new();
            co.insert("id".into(), Value::String(cid.clone()));
            co.insert("name".into(), field(c, "name"));
            co.insert("symbols".into(), field(c, "symbols"));
            cat_ids.push(Value::String(cid.clone()));
            categories.push((cid, Value::Object(co)));
        }
        let mut lo = Map::new();
        lo.insert("id".into(), Value::String(id.clone()));
        lo.insert("name".into(), field(lib, "name"));
        lo.insert("order".into(), field(lib, "order"));
        lo.insert("categories".into(), Value::Array(cat_ids));
        out.push(GeneratedLibrary { id, library: Value::Object(lo), categories });
    }
    Ok(out)
}

/// Writes every library to `<libs_dir>/<id>/library.json` and `<libs_dir>/<id>/<category>.json`
/// (formatted by [`to_json_string`]). Other `*.json` files in a library directory are removed
/// first, like `ldlib generate`.
pub fn write_libraries(libs: &[GeneratedLibrary], libs_dir: &Path) -> Result<(), GenerateError> {
    for lib in libs {
        let dir = libs_dir.join(&lib.id);
        std::fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
        for entry in std::fs::read_dir(&dir).map_err(|e| io_err(&dir, e))? {
            let path = entry.map_err(|e| io_err(&dir, e))?.path();
            if path.is_file() && path.extension().is_some_and(|x| x == "json") {
                std::fs::remove_file(&path).map_err(|e| io_err(&path, e))?;
            }
        }
        for (cid, value) in &lib.categories {
            let path = dir.join(format!("{cid}.json"));
            std::fs::write(&path, to_json_string(value)).map_err(|e| io_err(&path, e))?;
        }
        let path = dir.join("library.json");
        std::fs::write(&path, to_json_string(&lib.library)).map_err(|e| io_err(&path, e))?;
    }
    Ok(())
}

/// JSON text formatted like the library files (Qt's `QJsonDocument::Indented`): 4-space
/// indentation, keys sorted, integral numbers without a decimal point, other numbers in their
/// shortest round-trip form, non-ASCII characters unescaped, a final newline.
pub fn to_json_string(v: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, v, 0);
    out.push('\n');
    out
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn write_value(out: &mut String, v: &Value, level: usize) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => write_number(out, n),
        Value::String(s) => write_string(out, s),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[\n");
                indent(out, level);
                out.push(']');
                return;
            }
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                indent(out, level + 1);
                write_value(out, x, level + 1);
                out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
            }
            indent(out, level);
            out.push(']');
        }
        Value::Object(o) => {
            if o.is_empty() {
                out.push_str("{\n");
                indent(out, level);
                out.push('}');
                return;
            }
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            out.push_str("{\n");
            for (i, k) in keys.iter().enumerate() {
                indent(out, level + 1);
                write_string(out, k);
                out.push_str(": ");
                write_value(out, &o[k.as_str()], level + 1);
                out.push_str(if i + 1 < keys.len() { ",\n" } else { "\n" });
            }
            indent(out, level);
            out.push('}');
        }
    }
}

fn write_number(out: &mut String, n: &serde_json::Number) {
    if let Some(i) = n.as_i64() {
        let _ = write!(out, "{i}");
        return;
    }
    if let Some(u) = n.as_u64() {
        let _ = write!(out, "{u}");
        return;
    }
    let d = n.as_f64().unwrap_or(0.0);
    if d.floor() == d && d.abs() < 1e15 {
        // integral, in range
        #[allow(clippy::cast_possible_truncation)]
        let i = d as i64;
        let _ = write!(out, "{i}");
        return;
    }
    let a = d.abs();
    if (1e-4..1e15).contains(&a) {
        let _ = write!(out, "{d}");
        return;
    }
    // exponent form like printf("%g"): 1e-05, 1.5e+20
    let s = format!("{d:e}");
    let (mant, exp) = s.split_once('e').unwrap_or((s.as_str(), "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let sign = if exp < 0 { '-' } else { '+' };
    let _ = write!(out, "{mant}e{sign}{:02}", exp.abs());
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
