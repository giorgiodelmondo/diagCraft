//! Autosave and crash recovery: while the drawing has unsaved changes it is copied to the recovery
//! folder every minute; the copy goes when the drawing is saved, replaced or the window closes, and
//! the copies a run that ended otherwise left are offered at the next launch.

use craft::platform::autosave::{
    Autosave, AutosaveDoc, RecoveryEntry, RecoveryMeta, RecoveryStore, SettingsMode, recovery_dir,
};
use craft::ui::dialog::{RecoveredDocument, RecoveryAnswer, RecoveryDialog};
use diagcraft_model::Document;
use egui::Ui;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// The id of the one drawing a window holds.
const DOC: u64 = 1;
/// How often a drawing with unsaved changes is copied.
const INTERVAL: Duration = Duration::from_secs(60);
/// The copies' extension.
const EXTENSION: &str = "diagcraft";

/// The drawing being autosaved, as [`Recovery::tick`] reads it.
pub struct Autosaved<'a> {
    pub document: &'a Document,
    /// Bumped on every change.
    pub revision: u64,
    pub dirty: bool,
    pub name: String,
    pub original: Option<&'a Path>,
}

/// What the offer of a copy came to this pass.
pub enum Recovered {
    Nothing,
    /// Open `document` as an unsaved drawing of `original`; then [`Recovery::adopt`] the entry.
    Open {
        document: Document,
        entry: Box<RecoveryEntry>,
    },
    Failed(String),
}

/// The recovery folder, the autosave timer and the copies offered at launch.
pub struct Recovery {
    /// `None` when the folder cannot be found or opened: nothing is autosaved.
    store: Option<RecoveryStore>,
    timer: Autosave,
    /// The copies an earlier run left, offered one at a time.
    offered: Vec<RecoveryEntry>,
}

impl Recovery {
    /// The recovery folder of the platform, and the copies left in it.
    pub fn open() -> Self {
        let dir =
            recovery_dir(crate::APP_NAME, crate::APP_ID, None, SettingsMode::Platform, |key| std::env::var_os(key));
        let store = dir.and_then(|dir| match RecoveryStore::open(&dir) {
            Ok(store) => Some(store),
            Err(error) => {
                log::warn!("recovery folder {}: {error}", dir.display());
                None
            }
        });
        let mut offered = store.as_ref().map(RecoveryStore::leftovers).unwrap_or_default();
        offered.retain(|entry| entry.meta.extension == EXTENSION);
        offered.sort_by_key(|entry| std::cmp::Reverse(entry.saved));
        Recovery { timer: Autosave::new(store.as_ref().map(|_| INTERVAL)), store, offered }
    }

    /// Writes or discards the copy when the timer says so; the status text of a failed write.
    pub fn tick(&mut self, now: Instant, drawing: Autosaved<'_>) -> Option<String> {
        let store = self.store.as_ref()?;
        let doc = AutosaveDoc { id: DOC, revision: drawing.revision, dirty: drawing.dirty };
        let due = self.timer.due(now, [doc]);
        for id in due.discard {
            let result = store.discard(id).map_err(|e| e.to_string());
            self.timer.discarded(id, result);
        }
        let mut failed = None;
        for id in due.save {
            let meta = RecoveryMeta {
                name: drawing.name.clone(),
                original: drawing.original.map(Path::to_path_buf),
                extension: EXTENSION.to_owned(),
                revision: drawing.revision,
                protected: false,
            };
            let result = diagcraft_io::diagcraft::write(drawing.document)
                .map_err(|e| e.to_string())
                .and_then(|bytes| store.write(id, &meta, &bytes).map_err(|e| e.to_string()));
            failed = failed.or(self.timer.finished(id, drawing.revision, result));
        }
        failed
    }

    /// When the next autosave is due, for a repaint; `None` while nothing waits.
    pub fn deadline(&self) -> Option<Instant> {
        self.timer.deadline()
    }

    /// The drawing was saved, replaced or closed: its copy goes.
    pub fn forget(&mut self) {
        self.timer.forget(DOC);
        if let Some(store) = &self.store {
            let result = store.discard(DOC).map_err(|e| e.to_string());
            self.timer.discarded(DOC, result);
        }
    }

    /// The drawing now open was recovered from `entry` at `revision`: its autosaves replace that
    /// copy, which stays until the drawing is saved or closed.
    pub fn adopt(&mut self, entry: &RecoveryEntry, revision: u64) {
        if let Some(store) = &self.store {
            store.adopt(DOC, entry);
            self.timer.mark_autosaved(DOC, revision);
        }
    }

    /// Whether a copy is waiting to be offered.
    pub fn offering(&self) -> bool {
        !self.offered.is_empty()
    }

    /// Offers the next copy an earlier run left. A window holds one drawing, so after a Recover the
    /// other copies wait for the next launch, as they do when the offer is dismissed.
    pub fn offer(&mut self, ui: &mut Ui) -> Recovered {
        let Some(entry) = self.offered.first() else { return Recovered::Nothing };
        let age = SystemTime::now().duration_since(entry.saved).unwrap_or_default();
        let mut shown = RecoveredDocument::new(entry.key.clone(), entry.meta.name.clone(), age);
        if let Some(original) = &entry.meta.original {
            shown = shown.location(original.display().to_string());
        }
        let out = RecoveryDialog::new(shown).remaining(self.offered.len()).show(ui);
        let Some(choice) = out.answer else {
            if out.closed.is_some() {
                self.offered.clear();
            }
            return Recovered::Nothing;
        };
        match choice.answer {
            RecoveryAnswer::Discard => {
                let gone =
                    if choice.apply_to_all { std::mem::take(&mut self.offered) } else { vec![self.offered.remove(0)] };
                for entry in gone {
                    if let Some(store) = &self.store
                        && let Err(error) = store.remove(&entry)
                    {
                        log::warn!("recovery copy {} in {}: {error}", entry.key, store.dir().display());
                    }
                }
                Recovered::Nothing
            }
            RecoveryAnswer::Recover => {
                let entry = self.offered.remove(0);
                self.offered.clear();
                match std::fs::read(&entry.path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| diagcraft_io::diagcraft::read(&bytes).map_err(|e| e.to_string()))
                {
                    Ok(document) => Recovered::Open { document, entry: Box::new(entry) },
                    Err(error) => Recovered::Failed(format!("{}: {error}", entry.path.display())),
                }
            }
            _ => Recovered::Nothing,
        }
    }
}
