//! Per-document opt-in: nothing about a drawing is sent to Claude unless the user allowed it for
//! that drawing (or allowed drawings by default in the settings). The choice is kept in the
//! document's pass-through data under [`CONSENT_KEY`], so it travels with the file and survives
//! "Save As"; an untitled drawing carries it as soon as the user opts in.
//!
//! The app shows the consent checkbox and refuses to send while [`assistant_allowed`] is false.

use diagcraft_model::Document;
use serde_json::Value;

/// The document pass-through key: `true` (allowed) or `false` (explicitly refused).
pub const CONSENT_KEY: &str = "ai.assistantAllowed";

/// The drawing's own choice: `Some(true)` allowed, `Some(false)` refused, `None` never asked.
pub fn document_consent(doc: &Document) -> Option<bool> {
    doc.pass_through.get(CONSENT_KEY).and_then(Value::as_bool)
}

/// Records the choice (`None` forgets it). Not an undoable edit: the app writes it straight to
/// the document and marks it modified.
pub fn set_document_consent(doc: &mut Document, allowed: Option<bool>) {
    match allowed {
        Some(a) => {
            doc.pass_through.insert(CONSENT_KEY.into(), Value::Bool(a));
        }
        None => {
            doc.pass_through.remove(CONSENT_KEY);
        }
    }
}

/// Whether the assistant may read `doc`: its own choice, else the app's "allow by default"
/// setting (off by default).
pub fn assistant_allowed(doc: &Document, allow_by_default: bool) -> bool {
    document_consent(doc).unwrap_or(allow_by_default)
}
