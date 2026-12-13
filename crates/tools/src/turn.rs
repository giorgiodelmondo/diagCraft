//! A turn: several tool calls (an assistant turn) that become one undo step.
//!
//! The turn runs as the session's live preview: each call's result is shown at once (the canvas
//! draws the session's document), [`Turn::end`] keeps everything as one undo step and
//! [`Turn::rollback`] restores the drawing as it was. While a turn is open nothing else may edit
//! the session (an edit or a gesture would end the preview); the app refuses canvas input and
//! MCP calls meanwhile, as lDiagrams did.

use diagcraft_engine::Editor;
use diagcraft_model::{Document, Shape, ShapeId};
use std::collections::HashMap;

/// An open turn ([`crate::ToolSet::call_in_turn`]).
#[derive(Debug)]
pub struct Turn {
    label: String,
    /// The drawing when the turn started.
    before: Document,
    /// The drawing before each call of the turn that changed it.
    history: Vec<Document>,
}

/// What a turn added, changed and removed (the shapes of every page), for the change overlay.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnChanges {
    pub added: Vec<ShapeId>,
    pub changed: Vec<ShapeId>,
    pub removed: Vec<ShapeId>,
    /// Whether an undo step was recorded (the drawing differs from the turn's start).
    pub committed: bool,
}

impl TurnChanges {
    pub fn count(&self) -> usize {
        self.added.len() + self.changed.len() + self.removed.len()
    }
}

fn shapes(doc: &Document) -> HashMap<ShapeId, &Shape> {
    doc.pages.iter().flat_map(|p| p.shapes.iter()).map(|s| (s.id, s)).collect()
}

fn changes(before: &Document, after: &Document) -> TurnChanges {
    let (b, a) = (shapes(before), shapes(after));
    let order = |d: &Document| -> Vec<ShapeId> { d.pages.iter().flat_map(|p| p.shapes.iter().map(|s| s.id)).collect() };
    let mut out = TurnChanges::default();
    for id in order(after) {
        match b.get(&id) {
            None => out.added.push(id),
            Some(old) if a.get(&id).is_some_and(|new| new != old) => out.changed.push(id),
            Some(_) => {}
        }
    }
    out.removed = order(before).into_iter().filter(|id| !a.contains_key(id)).collect();
    out
}

impl Turn {
    /// Starts a turn on `editor` whose undo step will be labelled `label`. A gesture in progress
    /// is cancelled.
    pub fn begin(editor: &mut Editor, label: &str) -> Turn {
        editor.cancel();
        editor.session.begin_preview();
        Turn { label: label.to_owned(), before: editor.session.document().clone(), history: Vec::new() }
    }

    /// The tool calls of the turn that changed the drawing (and were not undone).
    pub fn calls(&self) -> usize {
        self.history.len()
    }

    /// What the turn has changed so far.
    pub fn changes(&self, editor: &Editor) -> TurnChanges {
        changes(&self.before, editor.session.document())
    }

    /// Keeps the turn's changes as one undo step.
    pub fn end(self, editor: &mut Editor) -> TurnChanges {
        let mut out = changes(&self.before, editor.session.document());
        out.committed = editor.session.commit_preview(&self.label);
        out
    }

    /// Restores the drawing as it was when the turn started; no undo step.
    pub fn rollback(self, editor: &mut Editor) {
        editor.session.cancel_preview();
    }

    /// A call changed the drawing from `current` to `doc`.
    pub(crate) fn push(&mut self, editor: &mut Editor, current: Document, doc: Document) {
        self.history.push(current);
        editor.session.preview_replace(doc);
    }

    /// Takes back the last call that changed the drawing; false when there is none.
    pub(crate) fn undo_call(&mut self, editor: &mut Editor) -> bool {
        let Some(previous) = self.history.pop() else { return false };
        editor.session.preview_replace(previous);
        true
    }

    /// After an undo or redo of the session's history while the turn had no changes: the turn now
    /// starts from the restored drawing.
    pub(crate) fn restart(&mut self, editor: &mut Editor) {
        editor.session.begin_preview();
        self.before = editor.session.document().clone();
    }
}
