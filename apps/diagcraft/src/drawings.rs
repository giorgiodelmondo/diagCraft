//! The drawings open in the window: the one shown lives in the app's own fields, the others wait
//! here, parked, in the order of the drawing tabs.

use crate::canvas::CanvasState;
use crate::wavesource::WaveSource;
use diagcraft_engine::Editor;
use diagcraft_model::ShapeId;
use std::path::{Path, PathBuf};

/// A drawing that is open but not shown: what the app holds for the one it shows.
pub struct Parked {
    /// The drawing's id, stable while it is open (its autosave copy is kept under it).
    pub id: u64,
    pub editor: Editor,
    pub canvas: CanvasState,
    pub path: Option<PathBuf>,
    pub wave_source: WaveSource,
    pub painter: Option<ShapeId>,
}

impl Parked {
    pub fn modified(&self) -> bool {
        self.editor.session.is_modified()
    }
}

/// The name of a drawing at `path`, as its tab and the window title show it.
pub fn display_name(path: Option<&Path>) -> String {
    path.and_then(Path::file_name)
        .map_or_else(|| crate::i18n::tr("Untitled").to_owned(), |n| n.to_string_lossy().into_owned())
}

/// The open drawings, in tab order; the shown one's slot is empty while it is shown.
pub struct Drawings {
    slots: Vec<Option<Box<Parked>>>,
    active: usize,
    active_id: u64,
    next_id: u64,
}

impl Default for Drawings {
    fn default() -> Self {
        Drawings { slots: vec![None], active: 0, active_id: 1, next_id: 2 }
    }
}

impl Drawings {
    /// How many drawings are open, the shown one included.
    pub fn count(&self) -> usize {
        self.slots.len()
    }

    /// The tab index of the shown drawing.
    pub fn active(&self) -> usize {
        self.active
    }

    /// The id of the shown drawing.
    pub fn active_id(&self) -> u64 {
        self.active_id
    }

    /// The drawing at tab `index`; `None` for the shown one (or past the end).
    pub fn parked(&self, index: usize) -> Option<&Parked> {
        self.slots.get(index).and_then(|s| s.as_deref())
    }

    /// The parked drawings with their tab indices.
    pub fn others(&self) -> impl Iterator<Item = (usize, &Parked)> {
        self.slots.iter().enumerate().filter_map(|(i, slot)| slot.as_deref().map(|p| (i, p)))
    }

    /// The tab of the parked drawing saved at `path`.
    pub fn find(&self, path: &Path) -> Option<usize> {
        self.others().find(|(_, p)| p.path.as_deref() == Some(path)).map(|(i, _)| i)
    }

    /// The first parked drawing with unsaved changes.
    pub fn first_modified(&self) -> Option<usize> {
        self.others().find(|(_, p)| p.modified()).map(|(i, _)| i)
    }

    /// Parks `shown` and hands out the drawing at tab `index` to show instead; `shown` comes back
    /// as the error when `index` holds no parked drawing (it is the shown one's, or past the end).
    pub fn switch(&mut self, index: usize, shown: Box<Parked>) -> Result<Box<Parked>, Box<Parked>> {
        let Some(next) = self.slots.get_mut(index).and_then(Option::take) else { return Err(shown) };
        self.slots[self.active] = Some(shown);
        self.active = index;
        self.active_id = next.id;
        Ok(next)
    }

    /// Parks `shown` and makes room for a new drawing in the tab after it; the new drawing's id.
    pub fn push(&mut self, shown: Box<Parked>) -> u64 {
        self.slots[self.active] = Some(shown);
        self.active += 1;
        self.slots.insert(self.active, None);
        self.renew()
    }

    /// A new id for the shown drawing, which was replaced by another one.
    pub fn renew(&mut self) -> u64 {
        self.active_id = self.next_id;
        self.next_id += 1;
        self.active_id
    }

    /// Closes the shown drawing and hands out the one to show instead: the next tab, or the one
    /// before when it was the last. `None` when it was the only drawing (it stays, to be replaced).
    pub fn close(&mut self) -> Option<Box<Parked>> {
        if self.slots.len() == 1 {
            return None;
        }
        self.slots.remove(self.active);
        self.active = self.active.min(self.slots.len() - 1);
        let next = self.slots[self.active].take()?;
        self.active_id = next.id;
        Some(next)
    }

    /// Moves the drawing at tab `from` before tab `before` (last when `None`).
    pub fn reorder(&mut self, from: usize, before: Option<usize>) {
        let count = self.slots.len();
        let to = match before {
            Some(b) if b > from => b - 1,
            Some(b) => b,
            None => count - 1,
        };
        if from >= count || to >= count || to == from {
            return;
        }
        let slot = self.slots.remove(from);
        self.slots.insert(to, slot);
        if let Some(shown) = self.slots.iter().position(Option::is_none) {
            self.active = shown;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diagcraft_engine::Session;
    use diagcraft_model::Document;

    fn parked(id: u64, name: &str) -> Box<Parked> {
        Box::new(Parked {
            id,
            editor: Editor::new(Session::new(Document::default())),
            canvas: CanvasState::default(),
            path: Some(PathBuf::from(name)),
            wave_source: WaveSource::default(),
            painter: None,
        })
    }

    fn names(d: &Drawings) -> Vec<String> {
        (0..d.count())
            .map(|i| d.parked(i).map_or("*".into(), |p| p.path.clone().unwrap().display().to_string()))
            .collect()
    }

    #[test]
    fn drawings_open_switch_reorder_and_close() {
        let mut d = Drawings::default();
        assert_eq!((d.count(), d.active_id()), (1, 1));
        // a.diagcraft shown, then b opens after it, then c after b
        assert_eq!(d.push(parked(d.active_id(), "a")), 2);
        assert_eq!(d.push(parked(d.active_id(), "b")), 3);
        assert_eq!(names(&d), ["a", "b", "*"]);
        assert_eq!(d.find(Path::new("a")), Some(0));
        // show a, parking c
        let a = d.switch(0, parked(3, "c")).ok().unwrap();
        assert_eq!((a.id, d.active(), d.active_id()), (1, 0, 1));
        assert_eq!(names(&d), ["*", "b", "c"]);
        // the shown tab is no drawing to switch to
        assert!(d.switch(0, a).is_err());
        // a moves last
        d.reorder(0, None);
        assert_eq!((names(&d), d.active()), (vec!["b".into(), "c".into(), "*".to_string()], 2));
        // closing the last tab shows the one before
        let c = d.close().unwrap();
        assert_eq!((c.id, d.active(), d.count()), (3, 1, 2));
        let b = d.close().unwrap();
        assert_eq!((b.id, d.count()), (2, 1));
        // the only drawing stays, under a new id
        assert!(d.close().is_none());
        assert_eq!(d.renew(), 4);
    }
}
