//! Shape protection on the editor's selection: which locks the selected shapes have, and setting
//! them. The locks themselves are enforced where the edits are made (moves, transforms, deletes,
//! selection, text and format edits); see [`diagcraft_model::protection`].

use crate::Editor;
use diagcraft_model::protection::{Lock, has_lock, is_locked};
use diagcraft_model::{CellValue, ShapeId};

impl Editor {
    /// Whether a selected shape, or a group it is in, has `lock` (connectors count for the move,
    /// delete, select, text and format locks only).
    pub fn selection_locked(&self, lock: Lock) -> bool {
        let Some(page) = self.page() else { return false };
        let sized = matches!(lock, Lock::Width | Lock::Height | Lock::Aspect | Lock::Rotate);
        self.selection()
            .into_iter()
            .filter(|id| !sized || page.shape(*id).is_some_and(|s| !s.is_connector()))
            .any(|id| is_locked(page, id, lock))
    }

    /// The `lock` of the selected shapes themselves: `Some(on)` when they agree, `None` when some
    /// have it and others not (or nothing is selected).
    pub fn selection_lock(&self, lock: Lock) -> Option<bool> {
        let page = self.page()?;
        let mut states = self.selection().into_iter().filter_map(|id| page.shape(id)).map(|s| has_lock(s, lock));
        let first = states.next()?;
        states.all(|on| on == first).then_some(first)
    }

    /// Turns `lock` on or off for the selected shapes, as one undo step. Whether anything changed.
    pub fn set_selection_lock(&mut self, lock: Lock, on: bool) -> bool {
        let ids: Vec<ShapeId> = self.selection();
        if ids.is_empty() {
            return false;
        }
        let value = CellValue::from(if on { 1.0 } else { 0.0 });
        self.edit_page("Protection", |p| {
            let mut changed = false;
            for id in &ids {
                if let Some(s) = p.shape_mut(*id)
                    && has_lock(s, lock) != on
                {
                    s.set_value(lock.cell(), value.clone());
                    changed = true;
                }
            }
            changed
        })
        .unwrap_or(false)
    }

    /// Whether the text of shape `id` may be edited (it has no `LockTextEdit`).
    pub fn can_edit_text(&self, id: ShapeId) -> bool {
        self.page().is_some_and(|p| p.shape(id).is_some() && !is_locked(p, id, Lock::TextEdit))
    }
}
