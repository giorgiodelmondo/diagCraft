//! Which reader and writer a drawing's file goes through: the native formats (`diagcraft-io`) or
//! VSDX packages (`diagcraft-vsdx`), the latter imported on open and written by Save As.

use crate::i18n::trf;
use diagcraft_model::Document;
use std::path::Path;

/// The VSDX extensions Save As writes: a drawing and a template.
pub const VSDX: &str = "vsdx";
pub const VSTX: &str = "vstx";

/// The extensions Open accepts, the native ones first.
pub const OPEN_EXTENSIONS: [&str; 8] =
    [diagcraft_io::diagcraft::EXTENSION, diagcraft_io::ldgt::EXTENSION, "vsdx", "vsdm", "vssx", "vssm", "vstx", "vstm"];

/// An opened drawing and what its import could not keep.
pub struct Opened {
    pub document: Document,
    pub warnings: Vec<String>,
}

/// Whether Open reads `path` (by extension).
pub fn is_drawing(path: &Path) -> bool {
    path.extension().is_some_and(|e| OPEN_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Whether `path` is a VSDX package (by extension).
pub fn is_visio(path: &Path) -> bool {
    diagcraft_vsdx::is_visio_file(path)
}

/// Whether Save writes `path` in place: `.diagcraft`, `.vsdx` and `.vstx` (the others are imports).
pub fn writable(path: &Path) -> bool {
    diagcraft_io::file::Kind::of(path).is_some_and(diagcraft_io::file::Kind::writable) || is_vsdx(path)
}

fn is_vsdx(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(VSDX) || e.eq_ignore_ascii_case(VSTX))
}

/// Whether `path` is a VSDX template, which opens as a new drawing (by extension).
pub fn is_template(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(VSTX) || e.eq_ignore_ascii_case("vstm"))
}

/// Reads the drawing at `path`. The waveforms' connection points are synced with their payloads
/// (the readers keep them as stored).
pub fn open(path: &Path) -> Result<Opened, String> {
    let mut opened = read(path)?;
    diagcraft_wave::sync_document_waveforms(&mut opened.document);
    Ok(opened)
}

fn read(path: &Path) -> Result<Opened, String> {
    if is_visio(path) {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let imported = diagcraft_vsdx::read::read(&bytes).map_err(|e| e.to_string())?;
        return Ok(Opened { document: imported.document, warnings: imported.warnings });
    }
    let document = diagcraft_io::file::open(path).map_err(|e| e.to_string())?;
    Ok(Opened { document, warnings: Vec::new() })
}

/// Saves `doc` at `path`, as `.vsdx` or `.diagcraft` by the extension, atomically; returns what
/// the VSDX writer could not keep.
pub fn save(doc: &Document, path: &Path) -> Result<Vec<String>, String> {
    if is_vsdx(path) {
        let written = if is_template(path) {
            diagcraft_vsdx::write::write_template(doc)
        } else {
            diagcraft_vsdx::write::write(doc)
        };
        let (bytes, warnings) = written.map_err(|e| e.to_string())?;
        craft::atomic::atomic_write(path, &bytes).map_err(|e| e.to_string())?;
        return Ok(warnings);
    }
    diagcraft_io::file::save(doc, path).map_err(|e| e.to_string())?;
    Ok(Vec::new())
}

/// `warnings` as one status line: the count and the first.
pub fn warnings_note(warnings: &[String]) -> String {
    match warnings {
        [] => String::new(),
        [one] => trf(" (1 warning: {warning})", &[("warning", one)]),
        [first, ..] => {
            trf(" ({count} warnings; first: {warning})", &[("count", &warnings.len().to_string()), ("warning", first)])
        }
    }
}
