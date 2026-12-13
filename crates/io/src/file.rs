//! Opening and saving files: the kind by extension, saves atomic (`craft-atomic`), so a failed save
//! never leaves a truncated drawing.

use crate::{Error, Result, diagcraft, ldgt};
use diagcraft_model::Document;
use std::path::Path;

/// The kinds of document DiagCraft opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `.diagcraft`, read and written.
    DiagCraft,
    /// `.ldgt`, read only.
    Ldgt,
}

impl Kind {
    /// The kind of `path` by its extension (case-insensitive).
    pub fn of(path: &Path) -> Option<Kind> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            diagcraft::EXTENSION => Some(Kind::DiagCraft),
            ldgt::EXTENSION => Some(Kind::Ldgt),
            _ => None,
        }
    }

    /// Whether DiagCraft saves this kind in place.
    pub fn writable(self) -> bool {
        self == Kind::DiagCraft
    }
}

/// Reads the document at `path`.
pub fn open(path: &Path) -> Result<Document> {
    let kind =
        Kind::of(path).ok_or_else(|| Error::Format(format!("{} is not a drawing DiagCraft opens.", path.display())))?;
    let bytes = std::fs::read(path)?;
    match kind {
        Kind::DiagCraft => diagcraft::read(&bytes),
        Kind::Ldgt => ldgt::read(&bytes),
    }
}

/// Saves `doc` as `.diagcraft` at `path`, atomically.
pub fn save(doc: &Document, path: &Path) -> Result<()> {
    let bytes = diagcraft::write(doc)?;
    craft::atomic::atomic_write(path, &bytes)?;
    Ok(())
}
