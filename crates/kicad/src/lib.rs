//! KiCad symbol library (`.kicad_sym`, KiCad 6+ S-expression format) import, ported from
//! lDiagrams `src/library/KicadImport.{h,cpp}`.
//!
//! Supported: `symbol` (including `extends`), the properties Reference / Value / Description /
//! ki_description / ki_keywords / Datasheet / Footprint, `rectangle`, `polyline`, `circle`, `arc`
//! (start/mid/end and the legacy radius form), `bezier`, `text`, `pin` (type, orientation, length,
//! name, number, hide) and `pin_names` / `pin_numbers` (offset, hide). Units / De Morgan: unit 1
//! plus the shared unit 0, body style 1 (and 0). Coordinates are converted to symbol-local mm,
//! y-down, with the symbol box snapped outward to the 1.27 mm grid so pins on KiCad's grid stay on
//! grid. Other elements are skipped with a warning.
//!
//! The result is the DiagCraft / lDiagrams library JSON (`library.json` plus one category file),
//! returned as [`serde_json::Value`]s so this crate does not depend on the symbol types.

mod convert;
mod geom;
pub mod sexpr;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub use convert::sanitize_id;

/// Largest `.kicad_sym` file accepted (the biggest official KiCad libraries are a few MiB).
pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;

/// Panel order of imported libraries.
pub const IMPORTED_LIBRARY_ORDER: i64 = 300;

/// Id of the single category an imported library has.
pub const CATEGORY_ID: &str = "symbols";

/// Errors of the KiCad import.
#[derive(Debug, thiserror::Error)]
pub enum KicadError {
    /// Malformed S-expression.
    #[error("line {line}: {message}")]
    Parse { line: usize, message: String },
    /// The top-level list is not `kicad_symbol_lib`.
    #[error("not a KiCad symbol library (kicad_symbol_lib expected)")]
    NotASymbolLibrary,
    /// No symbol could be converted.
    #[error("no symbols found")]
    NoSymbols,
    /// The input exceeds [`MAX_INPUT_BYTES`].
    #[error("file too large ({size} bytes, at most {max})")]
    TooLarge { size: u64, max: usize },
    /// Reading the input or writing the library failed.
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// A converted library: `library.json`, its category files and the import warnings.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedLibrary {
    /// `library.json`: `{categories, id, name, order}`.
    pub library: Value,
    /// `(category id, category JSON {id, name, symbols})`; written as `<id>.json`.
    pub categories: Vec<(String, Value)>,
    /// Skipped elements and symbols.
    pub warnings: Vec<String>,
}

impl ImportedLibrary {
    /// Number of symbols over all categories.
    pub fn symbol_count(&self) -> usize {
        self.categories.iter().filter_map(|(_, c)| c.get("symbols").and_then(Value::as_array)).map(Vec::len).sum()
    }
}

/// Result of [`import_kicad_library_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    /// The library directory written.
    pub dir: PathBuf,
    /// Number of symbols imported.
    pub count: usize,
    /// Skipped elements and symbols.
    pub warnings: Vec<String>,
}

/// Library id for a `.kicad_sym` base name: `kicad_<sanitised name>`.
pub fn library_id_for(base_name: &str) -> String {
    format!("kicad_{}", sanitize_id(base_name))
}

/// Converts the symbols of a `.kicad_sym` file to library JSON in the [`library_id`] ids space.
///
/// `library_name` is the display base name (normally the file name without extension): like
/// lDiagrams, the library is named `"<library_name> (KiCad)"` and its single category
/// ([`CATEGORY_ID`]) `"<library_name>"`. Symbols that cannot be converted are skipped with a
/// warning; an error is returned when nothing could be converted.
///
/// [`library_id`]: library_id_for
pub fn convert_kicad_sym(text: &str, library_id: &str, library_name: &str) -> Result<ImportedLibrary, KicadError> {
    if text.len() > MAX_INPUT_BYTES {
        return Err(KicadError::TooLarge { size: text.len() as u64, max: MAX_INPUT_BYTES });
    }
    let root = sexpr::parse(text)?;
    if root.head != "kicad_symbol_lib" {
        return Err(KicadError::NotASymbolLibrary);
    }
    let order: Vec<&sexpr::Node> = root.children("symbol").collect();
    let by_name: HashMap<&str, &sexpr::Node> = order.iter().map(|s| (s.arg(0), *s)).collect();
    let mut warnings = Vec::new();
    let mut ids = HashSet::new();
    let mut next_suffix: HashMap<String, usize> = HashMap::new();
    let mut symbols = Vec::new();
    for s in order {
        let Some(mut sym) = convert::convert(s.arg(0), s, &by_name, &mut warnings) else { continue };
        if ids.contains(&sym.local_id) {
            let base = sym.local_id.clone();
            let k = next_suffix.entry(base.clone()).or_insert(2);
            while ids.contains(&format!("{base}_{k}")) {
                *k += 1;
            }
            sym.local_id = format!("{base}_{k}");
        }
        ids.insert(sym.local_id.clone());
        symbols.push(sym.to_json());
    }
    if symbols.is_empty() {
        return Err(KicadError::NoSymbols);
    }
    let mut library = serde_json::Map::new();
    library.insert("categories".to_owned(), Value::Array(vec![Value::from(CATEGORY_ID)]));
    library.insert("id".to_owned(), Value::from(library_id));
    library.insert("name".to_owned(), Value::from(format!("{library_name} (KiCad)")));
    library.insert("order".to_owned(), Value::from(IMPORTED_LIBRARY_ORDER));
    let mut category = serde_json::Map::new();
    category.insert("id".to_owned(), Value::from(CATEGORY_ID));
    category.insert("name".to_owned(), Value::from(library_name));
    category.insert("symbols".to_owned(), Value::Array(symbols));
    Ok(ImportedLibrary {
        library: Value::Object(library),
        categories: vec![(CATEGORY_ID.to_owned(), Value::Object(category))],
        warnings,
    })
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> KicadError + '_ {
    move |source| KicadError::Io { path: path.to_owned(), source }
}

/// JSON text as lDiagrams writes it (`QJsonDocument::Indented`: 4-space indent, `"key": value`,
/// keys in map order, trailing newline).
pub fn to_library_json_text(v: &Value) -> String {
    let mut out = String::new();
    write_json(v, 0, &mut out);
    out.push('\n');
    out
}

fn write_json_string(s: &str, out: &mut String) {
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
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json(v: &Value, indent: usize, out: &mut String) {
    let pad = |n: usize, out: &mut String| out.extend(std::iter::repeat_n(' ', 4 * n));
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => out.push_str(&geom::qt_json_double(f)),
            _ => out.push_str(&n.to_string()),
        },
        Value::String(s) => write_json_string(s, out),
        Value::Array(a) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                pad(indent + 1, out);
                write_json(x, indent + 1, out);
                out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
            }
            pad(indent, out);
            out.push(']');
        }
        Value::Object(o) => {
            out.push_str("{\n");
            for (i, (k, x)) in o.iter().enumerate() {
                pad(indent + 1, out);
                write_json_string(k, out);
                out.push_str(": ");
                write_json(x, indent + 1, out);
                out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
            }
            pad(indent, out);
            out.push('}');
        }
    }
}

/// Writes `contents` to `path` through a temporary file, replacing it atomically.
fn write_atomic(path: &Path, contents: &str) -> Result<(), KicadError> {
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);
    let result = fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(contents.as_bytes()).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(io_err(path))
}

/// Writes an [`ImportedLibrary`] to `dir` (`library.json` + `<category>.json`), creating it.
pub fn write_library(dir: &Path, lib: &ImportedLibrary) -> Result<(), KicadError> {
    fs::create_dir_all(dir).map_err(io_err(dir))?;
    write_atomic(&dir.join("library.json"), &to_library_json_text(&lib.library))?;
    for (id, cat) in &lib.categories {
        write_atomic(&dir.join(format!("{id}.json")), &to_library_json_text(cat))?;
    }
    Ok(())
}

/// Imports `path` as a library below `out_root`: the directory is named after the library id
/// (`kicad_<file name>`), the library `"<file name> (KiCad)"`.
pub fn import_kicad_library_file(path: &Path, out_root: &Path) -> Result<ImportReport, KicadError> {
    let size = fs::metadata(path).map_err(io_err(path))?.len();
    if size > MAX_INPUT_BYTES as u64 {
        return Err(KicadError::TooLarge { size, max: MAX_INPUT_BYTES });
    }
    let bytes = fs::read(path).map_err(io_err(path))?;
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(KicadError::TooLarge { size: bytes.len() as u64, max: MAX_INPUT_BYTES });
    }
    let text = String::from_utf8_lossy(&bytes);
    let base = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let id = library_id_for(&base);
    let lib = convert_kicad_sym(&text, &id, &base)?;
    let dir = out_root.join(&id);
    write_library(&dir, &lib)?;
    Ok(ImportReport { count: lib.symbol_count(), dir, warnings: lib.warnings })
}
