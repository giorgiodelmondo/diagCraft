//! DiagCraft's own files.
//!
//! - `.diagcraft`: the native document, JSON, versioned with `craft-format` (`"format": "diagcraft1"`).
//! - `.ldgt`: lDiagrams documents (format versions 1 to 3), read only: they open as new documents.
//! - The shapes clipboard payload.
//!
//! Every reader takes bytes and every writer returns them; [`file`] adds atomic saving.
//! The JSON of pages and shapes is the one lDiagrams `.ldgt` v3 used (`schema`), so the two formats
//! share one reader.

pub mod clipboard;
pub mod diagcraft;
pub mod file;
pub mod ldgt;
mod schema;
pub mod table;

/// One shape's JSON as stored in a page (also the clipboard payload and library master shapes).
pub use schema::{shape_from_json, shape_to_json};

/// Why a file cannot be read or written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Not valid JSON.
    #[error("the file is damaged: {0}")]
    Json(#[from] serde_json::Error),
    /// Not a file of this kind, or one this build cannot read.
    #[error("{0}")]
    Format(String),
    /// A file system error.
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl From<craft::format::FormatError> for Error {
    fn from(error: craft::format::FormatError) -> Self {
        Error::Format(error.to_string())
    }
}

/// The result of the readers and writers.
pub type Result<T> = std::result::Result<T, Error>;
