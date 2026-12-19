//! Saving a copy of the drawing by extension.

use diagcraft_export::{ExportOptions, export_file};
use diagcraft_model::Document;
use std::path::Path;

/// The formats [`export_document`] writes, for messages.
const SUPPORTED: &str = ".diagcraft, .vsdx, .svg, .png, .jpg, .pdf, .html";

/// Saves a copy of `doc` at `path` by its extension (any case):
///
/// - `.diagcraft`: the native document;
/// - `.vsdx`: a VSDX drawing (warnings: the features the format cannot represent);
/// - `.pdf`, `.html`: every page in one PDF or web page;
/// - `.svg`, `.png`, `.jpg`: one file per page, `<stem>-<n>.<ext>` when there are several (a warning lists
///   the files).
///
/// `.ldgt` is refused: DiagCraft reads lDiagrams files but does not write them. Returns the
/// warnings. Nothing about the document (its file path, its modified state) changes.
pub fn export_document(doc: &Document, path: &Path) -> Result<Vec<String>, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        diagcraft_io::diagcraft::EXTENSION => {
            diagcraft_io::file::save(doc, path).map_err(|e| e.to_string())?;
            Ok(Vec::new())
        }
        diagcraft_io::ldgt::EXTENSION => Err(format!(
            "'.ldgt' (lDiagrams) can only be imported in DiagCraft, not written; export as .diagcraft or .vsdx \
             (supported: {SUPPORTED})"
        )),
        "vsdx" => diagcraft_vsdx::write::write_file(doc, path).map_err(|e| e.to_string()),
        "svg" | "png" | "jpg" | "jpeg" | "pdf" | "html" | "htm" => {
            let pages = doc.foreground_pages();
            let written = export_file(doc, &pages, path, &ExportOptions::default()).map_err(|e| e.to_string())?;
            if written.len() > 1 {
                let names: Vec<String> = written
                    .iter()
                    .map(|p| p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()))
                    .collect();
                return Ok(vec![format!("{} pages written as {}", written.len(), names.join(", "))]);
            }
            Ok(Vec::new())
        }
        "" => Err(format!("the path has no extension (supported: {SUPPORTED})")),
        other => Err(format!("unsupported format '.{other}' (supported: {SUPPORTED})")),
    }
}
