//! The state shared between the [`Runtime`](crate::Runtime) and the API functions registered
//! with the Rhai engine (which must be `Send + Sync + 'static`, so they hold an `Arc<Shared>`).
//!
//! During a top-level run the caller's [`Editor`] lives in [`State::editor`]; the script's edits
//! go through [`State::mutate`] into the session's live preview, which the run commits as one
//! undo step (or cancels when it fails).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Instant;

use diagcraft_engine::{CommandSpec, Editor};
use diagcraft_library::Catalog;
use diagcraft_model::{Document, Page, PageId, Shape, ShapeId};
use rhai::{AST, FnPtr, Module};

use crate::handles::{PageRef, ShapeRef};
use crate::{Host, OutputKind, Permissions, ScriptError};

/// Where `print`, script errors and informational messages go.
pub(crate) type Sink = Arc<dyn Fn(&str, OutputKind) + Send + Sync>;
/// Where failures of actions and autoload scripts are reported (the GUI's message box).
pub(crate) type ErrorSink = Arc<dyn Fn(&ScriptError) + Send + Sync>;

/// A lock that a panic elsewhere can't poison for good.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A registered event handler.
#[derive(Clone)]
pub(crate) struct Handler {
    pub id: i64,
    pub f: FnPtr,
    /// The script that defined the function.
    pub ast: Arc<AST>,
}

/// A palette action registered by `app.register_action`.
#[derive(Clone)]
pub(crate) struct ScriptAction {
    pub spec: CommandSpec,
    pub f: FnPtr,
    pub ast: Arc<AST>,
}

/// Event bookkeeping: the handlers and what the last delivery saw.
#[derive(Default)]
pub(crate) struct Events {
    pub handlers: BTreeMap<String, Vec<Handler>>,
    pub next_id: i64,
    /// `shape_added` / `shape_removed` have handlers: keep `known` current.
    pub track_shapes: bool,
    pub known: HashSet<ShapeId>,
    /// The session generation and selection when events were last delivered.
    pub generation: Option<u64>,
    pub selection: Vec<ShapeId>,
    /// Handlers are running (their own changes are not reported again).
    pub dispatching: bool,
}

/// Why the running script must stop, checked by the progress hook.
#[derive(Default)]
pub(crate) struct Control {
    pub deadline: Option<(Instant, u64)>,
    /// Set once the run was stopped: every later operation raises it again.
    pub stopped: Option<String>,
}

pub(crate) struct State {
    pub editor: Option<Editor>,
    pub catalog: Arc<Catalog>,
    /// The current page and selection as the script sees them (applied to the editor when the
    /// run ends: switching pages in the editor would end its preview).
    pub page: usize,
    pub selection: Vec<ShapeId>,
    pub view_dirty: bool,
    /// The undo label of the running top-level run.
    pub label: String,
    /// Open `ld.transaction` calls.
    pub explicit: usize,
    /// A top-level run is in progress.
    pub running: bool,
    /// The script of the running evaluation (event handlers and actions it registers keep it).
    pub ast: Option<Arc<AST>>,
    pub path: Option<PathBuf>,
    pub roots: Vec<PathBuf>,
    pub permissions: Permissions,
    pub host: Box<dyn Host>,
    pub events: Events,
    pub actions: Vec<ScriptAction>,
}

pub(crate) struct Shared {
    pub state: Mutex<State>,
    pub output: RwLock<Option<Sink>>,
    pub errors: RwLock<Option<ErrorSink>>,
    pub stop: Arc<AtomicBool>,
    /// The run was stopped: the progress hook raises it on every operation.
    pub aborting: AtomicBool,
    pub control: Mutex<Control>,
    /// Modules loaded by `import`, by name.
    pub modules: Mutex<HashMap<String, rhai::Shared<Module>>>,
    /// For `ld.clock()`.
    pub started: Instant,
}

impl Shared {
    /// Sends a line to the output sink (stdout-less default: dropped).
    pub fn output(&self, text: &str, kind: OutputKind) {
        let sink = self.output.read().ok().and_then(|s| s.clone());
        if let Some(sink) = sink {
            sink(text, kind);
        }
    }

    pub fn report(&self, error: &ScriptError) {
        let sink = self.errors.read().ok().and_then(|s| s.clone());
        if let Some(sink) = sink {
            sink(error);
        }
    }
}

impl State {
    pub fn editor(&self) -> Result<&Editor, String> {
        self.editor.as_ref().ok_or_else(|| "no document (no script run in progress)".to_owned())
    }

    pub fn editor_mut(&mut self) -> Result<&mut Editor, String> {
        self.editor.as_mut().ok_or_else(|| "no document (no script run in progress)".to_owned())
    }

    pub fn doc(&self) -> Result<&Document, String> {
        Ok(self.editor()?.session.document())
    }

    /// Changes the document: `f` works on a copy, which replaces the shown document when it
    /// succeeds (the session's live preview: formulas recalculated, one undo step at the end).
    pub fn mutate<R>(&mut self, f: impl FnOnce(&mut Document) -> Result<R, String>) -> Result<R, String> {
        let ed = self.editor_mut()?;
        let mut doc = ed.session.document().clone();
        let r = f(&mut doc)?;
        ed.session.preview_replace(doc);
        Ok(r)
    }

    /// Commits what the run changed so far as one undo step and starts a new one.
    pub fn commit_implicit(&mut self) -> Result<(), String> {
        let label = self.label.clone();
        let ed = self.editor_mut()?;
        ed.session.commit_preview(&label);
        ed.session.begin_preview();
        Ok(())
    }

    pub fn page_index(&self, id: PageId) -> Result<usize, String> {
        self.doc()?.page_index(id).ok_or_else(|| "page no longer exists".to_owned())
    }

    pub fn page(&self, r: PageRef) -> Result<(usize, &Page), String> {
        let i = self.page_index(r.id)?;
        Ok((i, &self.doc()?.pages[i]))
    }

    /// The page index, page and shape of `r`.
    pub fn resolve(&self, r: ShapeRef) -> Result<(usize, &Page, &Shape), String> {
        let doc = self.doc()?;
        doc.page_index(r.page)
            .and_then(|i| doc.pages[i].shape(r.id).map(|s| (i, &doc.pages[i], s)))
            .ok_or_else(|| format!("shape {} no longer exists", r.id))
    }

    pub fn exists(&self, r: ShapeRef) -> bool {
        self.resolve(r).is_ok()
    }

    /// The handle of shape `id` on whatever page holds it.
    pub fn shape_by_id(&self, id: ShapeId) -> Option<ShapeRef> {
        let doc = self.doc().ok()?;
        doc.pages.iter().find(|p| p.shape(id).is_some()).map(|p| ShapeRef { page: p.id, id })
    }

    /// The current page (as the script sees it), `None` without pages.
    pub fn current_page(&self) -> Option<PageRef> {
        let doc = self.doc().ok()?;
        doc.pages.get(self.page.min(doc.pages.len().saturating_sub(1))).map(|p| PageRef { id: p.id })
    }

    pub fn current_page_index(&self) -> Option<usize> {
        let doc = self.doc().ok()?;
        (!doc.pages.is_empty()).then(|| self.page.min(doc.pages.len() - 1))
    }

    /// The selection that still exists on the current page, in page order.
    pub fn selection(&self) -> Vec<ShapeId> {
        let Some(i) = self.current_page_index() else { return Vec::new() };
        let Ok(doc) = self.doc() else { return Vec::new() };
        doc.pages[i].shapes.iter().map(|s| s.id).filter(|id| self.selection.contains(id)).collect()
    }

    pub fn set_page(&mut self, index: usize) {
        if index != self.page {
            self.selection.clear();
        }
        self.page = index;
        self.view_dirty = true;
    }

    /// Every shape id of the document.
    pub fn all_shapes(&self) -> HashSet<ShapeId> {
        self.doc().map(|d| d.pages.iter().flat_map(|p| p.shapes.iter().map(|s| s.id)).collect()).unwrap_or_default()
    }
}
