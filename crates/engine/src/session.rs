//! The editing session: the document, snapshot undo/redo and the saved state.
//!
//! Every change goes through [`Session::edit`] (or [`Session::edit_page`]): the document before
//! and after is kept as one undo step, the same approach as lDiagrams' `PageEdit`, but over the
//! whole document so page commands need no special cases. An edit that changes nothing leaves no
//! step.
//!
//! The session also keeps formula cells current: after every edit and preview the formula engine
//! recalculates what depends on the cells that changed (undo and redo restore computed states).

use crate::formulas;
use diagcraft_formula::Engine;
use diagcraft_model::kurbo::Rect;
use diagcraft_model::{Document, Page, Shape};

/// One undo step.
#[derive(Clone, Debug)]
struct Step {
    label: String,
    before: Document,
    after: Document,
    /// The edit continues while this key repeats (a drag); `None` never merges.
    merge: Option<String>,
    /// The revision the document has after this step.
    revision: u64,
}

/// Extra page-coordinate bounds a shape covers beyond its box (text, labels), for Auto Size.
pub type ExtraBounds = fn(&Shape) -> Option<Rect>;

/// Auto Size counts symbol labels (text blocks beside the symbol) by default.
fn label_bounds(s: &Shape) -> Option<Rect> {
    diagcraft_labels::symbol_label_rect(s)
}

/// A document being edited.
pub struct Session {
    doc: Document,
    undo: Vec<Step>,
    redo: Vec<Step>,
    limit: usize,
    /// Bumped on every change, undo and redo; compared with `saved` for the modified flag.
    revision: u64,
    saved: Option<u64>,
    /// The revision before the oldest undo step.
    base_revision: u64,
    next_revision: u64,
    extra_bounds: ExtraBounds,
    /// The document at the start of a live gesture ([`Session::begin_preview`]).
    preview_base: Option<Document>,
    /// Bumped on every change of the document, previews included (render caches).
    generation: u64,
    /// The formula engine over the document.
    formulas: Engine,
}

impl Default for Session {
    fn default() -> Self {
        Session::new(Document::default())
    }
}

impl Session {
    /// The default undo depth.
    pub const DEFAULT_LIMIT: usize = 500;

    /// A session over `doc`, unmodified. Its formulas are evaluated first (with the document's
    /// theme), as lDiagrams did on opening.
    pub fn new(mut doc: Document) -> Self {
        let formulas = Engine::attach(&mut doc);
        Session {
            doc,
            undo: Vec::new(),
            redo: Vec::new(),
            limit: Self::DEFAULT_LIMIT,
            revision: 0,
            saved: Some(0),
            base_revision: 0,
            next_revision: 1,
            extra_bounds: label_bounds,
            preview_base: None,
            generation: 0,
            formulas,
        }
    }

    /// Sets the Auto Size extra bounds (text extents come from the scene).
    pub fn set_extra_bounds(&mut self, extra: ExtraBounds) {
        self.extra_bounds = extra;
    }

    /// Sets the undo depth (at least 1); older steps are dropped.
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit.max(1);
        self.trim();
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// Changes whenever the document changes (edits, previews, undo, redo, reset).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Starts a live gesture (a drag): [`Session::preview`] shows states derived from the document
    /// as it is now, [`Session::commit_preview`] keeps the last one as one undo step.
    pub fn begin_preview(&mut self) {
        if self.preview_base.is_none() {
            self.preview_base = Some(self.doc.clone());
        }
    }

    pub fn is_previewing(&self) -> bool {
        self.preview_base.is_some()
    }

    /// Replaces the shown document with `f` applied to the gesture's starting document. Starts a
    /// gesture when none is running.
    pub fn preview<R>(&mut self, f: impl FnOnce(&mut Document) -> R) -> R {
        self.begin_preview();
        let base = self.preview_base.clone().unwrap_or_default();
        let mut doc = base.clone();
        let result = f(&mut doc);
        formulas::update(&mut self.formulas, &base, &mut doc);
        doc.update_auto_size(&self.extra_bounds);
        if doc != self.doc {
            self.doc = doc;
            self.generation += 1;
        }
        result
    }

    /// The document the running gesture started from.
    pub fn preview_base(&self) -> Option<&Document> {
        self.preview_base.as_ref()
    }

    /// Shows `doc` as the running gesture's current state (starting one when none runs).
    pub fn preview_replace(&mut self, doc: Document) {
        self.preview(|d| *d = doc);
    }

    /// Ends the gesture keeping what it shows, as one undo step labelled `label` (none when the
    /// document is unchanged). Returns whether a step was recorded.
    pub fn commit_preview(&mut self, label: &str) -> bool {
        let Some(before) = self.preview_base.take() else { return false };
        if before == self.doc {
            return false;
        }
        self.push_step(label, before, None);
        true
    }

    /// Ends the gesture restoring the document it started from.
    pub fn cancel_preview(&mut self) {
        if let Some(base) = self.preview_base.take()
            && base != self.doc
        {
            self.doc = base;
            self.generation += 1;
            self.formulas.invalidate();
        }
    }

    /// Changes the document as one undo step labelled `label`. Auto Size is re-applied after `f`.
    pub fn edit<R>(&mut self, label: &str, f: impl FnOnce(&mut Document) -> R) -> R {
        self.edit_inner(label, None, f)
    }

    /// Like [`Session::edit`], but consecutive edits with the same `key` become one step (a drag,
    /// typing into a field). [`Session::end_merge`] closes the step. A merged edit that brings the
    /// document back to where its step started drops the step.
    pub fn edit_merged<R>(&mut self, label: &str, key: &str, f: impl FnOnce(&mut Document) -> R) -> R {
        self.edit_inner(label, Some(key), f)
    }

    /// Ends merging: the next edit starts a new step even with the same key.
    pub fn end_merge(&mut self) {
        if let Some(step) = self.undo.last_mut() {
            step.merge = None;
        }
    }

    /// Changes page `index` as one undo step; `None` when there is no such page.
    pub fn edit_page<R>(&mut self, label: &str, index: usize, f: impl FnOnce(&mut Page) -> R) -> Option<R> {
        if index >= self.doc.pages.len() {
            return None;
        }
        Some(self.edit(label, |doc| f(&mut doc.pages[index])))
    }

    fn edit_inner<R>(&mut self, label: &str, merge: Option<&str>, f: impl FnOnce(&mut Document) -> R) -> R {
        self.cancel_preview();
        let before = self.doc.clone();
        let result = f(&mut self.doc);
        formulas::update(&mut self.formulas, &before, &mut self.doc);
        self.doc.update_auto_size(&self.extra_bounds);
        if self.doc != before {
            self.push_step(label, before, merge);
        }
        result
    }

    /// Records the change from `before` to the current document.
    fn push_step(&mut self, label: &str, before: Document, merge: Option<&str>) {
        self.generation += 1;
        let mergeable = merge.is_some()
            && self.redo.is_empty()
            && self.undo.last().is_some_and(|s| s.merge.as_deref() == merge && s.label == label);
        let revision = self.bump();
        match self.undo.last_mut().filter(|_| mergeable) {
            // a merged edit back where its step started (a drag returned to its start, a label
            // typed back to what it was) leaves no step, as lDiagrams' obsolete commands
            Some(step) if step.before == self.doc => {
                self.undo.pop();
                self.revision = self.undo.last().map_or(self.base_revision, |s| s.revision);
            }
            Some(step) => {
                step.after = self.doc.clone();
                step.revision = revision;
            }
            None => {
                self.undo.push(Step {
                    label: label.to_owned(),
                    before,
                    after: self.doc.clone(),
                    merge: merge.map(str::to_owned),
                    revision,
                });
                self.trim();
            }
        }
        self.redo.clear();
    }

    fn bump(&mut self) -> u64 {
        self.revision = self.next_revision;
        self.next_revision += 1;
        self.revision
    }

    fn trim(&mut self) {
        let excess = self.undo.len().saturating_sub(self.limit);
        if let Some(last) = self.undo.drain(..excess).next_back() {
            self.base_revision = last.revision;
        }
    }

    /// Undoes the last step; false when there is none.
    pub fn undo(&mut self) -> bool {
        self.cancel_preview();
        let Some(mut step) = self.undo.pop() else { return false };
        self.generation += 1;
        step.merge = None;
        self.doc = step.before.clone();
        self.formulas.invalidate(); // the formula texts may differ: graphs are rebuilt on next use
        self.revision = self.undo.last().map_or(self.base_revision, |s| s.revision);
        self.redo.push(step);
        true
    }

    /// Redoes the last undone step; false when there is none.
    pub fn redo(&mut self) -> bool {
        self.cancel_preview();
        let Some(step) = self.redo.pop() else { return false };
        self.generation += 1;
        self.doc = step.after.clone();
        self.formulas.invalidate();
        self.revision = step.revision;
        self.undo.push(step);
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The label of the step Undo would revert.
    pub fn undo_text(&self) -> Option<&str> {
        self.undo.last().map(|s| s.label.as_str())
    }

    /// The label of the step Redo would apply.
    pub fn redo_text(&self) -> Option<&str> {
        self.redo.last().map(|s| s.label.as_str())
    }

    /// Undo steps available.
    pub fn undo_count(&self) -> usize {
        self.undo.len()
    }

    /// Whether the document differs from the last saved (or opened) state.
    pub fn is_modified(&self) -> bool {
        self.saved != Some(self.revision)
    }

    /// Marks the document as never saved: modified whatever its state (a recovered copy).
    pub fn mark_unsaved(&mut self) {
        self.saved = None;
    }

    /// Marks the current state as saved.
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.revision);
    }

    /// Replaces the document (open, revert): history cleared, unmodified.
    pub fn reset(&mut self, doc: Document) {
        let generation = self.generation + 1;
        *self = Session { limit: self.limit, extra_bounds: self.extra_bounds, generation, ..Session::new(doc) };
    }
}
