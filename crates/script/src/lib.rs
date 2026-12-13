//! DiagCraft scripting: lDiagrams' Lua scripting (`src/scripting`: Engine, Bindings, Host,
//! ScriptCommands, ScriptPaths) ported to [Rhai](https://rhai.rs).
//!
//! A [`Runtime`] is one sandboxed Rhai engine with the lDiagrams object model (`doc`, `app`,
//! `selection`, `ld`, `Shape`, `Page`) bound to the headless editor ([`Editor`]). The caller lends
//! it the editor for each run:
//!
//! - [`Runtime::run`] / [`Runtime::run_file`]: a run is **one undo step** (labelled
//!   `Script: <name>`), rolled back completely when it fails; `ld.transaction(name, fn)` makes its
//!   own step (nested ones join their parent);
//! - [`Runtime::autoload`]: every `*.rhai` of the autoload folders ([`default_autoload_dirs`]);
//! - [`Runtime::actions`] / [`Runtime::run_action`]: palette actions scripts registered with
//!   `app.register_action`;
//! - events: [`Runtime::flush_events`] (call after the document or the selection may have
//!   changed: it compares and delivers `document_changed`, `selection_changed`, `shape_added`,
//!   `shape_removed`, coalesced) and [`Runtime::fire`] (explicit events such as `before_save`);
//! - output: [`Runtime::set_output`] (print, handler errors, export warnings) and
//!   [`Runtime::set_error_handler`] (failed actions and autoload scripts, for a message box);
//! - [`Runtime::stop_flag`]: set it (from any thread) to stop the running script; with
//!   [`Limits`] (operations, wall time, string / array / map sizes, call depth).
//!
//! # Sandbox
//!
//! Rhai's standard library has no file, network or process access; `eval` is disabled, and
//! `import` only reads modules from the script folders' `lib/`. The API grants what lDiagrams
//! grants: `doc.save(path)` / `doc.export(path)` write the drawing, `ld.run_script(path)` runs a
//! script below a script folder. Trusted runtimes ([`Permissions::trusted`]) also get
//! `ld.read_file`, `ld.write_file`, `ld.getenv` and absolute `ld.run_script` paths (lDiagrams'
//! `io` and `os` libraries). A Stop, the time limit and the operation limit cannot be caught by
//! `try` / `catch`.
//!
//! # From lDiagrams' Lua to Rhai
//!
//! | Lua (lDiagrams) | Rhai (DiagCraft) |
//! |---|---|
//! | `local p = app.page` | `let p = app.page;` |
//! | `p:add_shape{kind="ellipse", x=40, text="A", data={Gain=20}}` | `p.add_shape(#{kind: "ellipse", x: 40, text: "A", data: #{Gain: 20}})` |
//! | `p:add_shape{}` | `p.add_shape()` or `p.add_shape(#{})` |
//! | `s.x = 60; s.text = "LNA"` | `s.x = 60; s.text = "LNA";` |
//! | `s.data.Gain`, `s.data.Part = nil` | `s.data.Gain`, `s.data.Part = ();` |
//! | `for k, v in pairs(s.data) do` | `for k in s.data.keys() {` (or `s.data.to_map()`) |
//! | `for s in p:shapes() do` | `for s in p.shapes() {` |
//! | `p:connect(a, b, {mode="perimeter"})`, `{x=1, y=2}` | `p.connect(a, b, #{mode: "perimeter"})`, `#{x: 1, y: 2}` |
//! | `cells={Custom={3, "Width*2"}}` | `cells: #{Custom: [3, "Width*2"]}` |
//! | `local w, h = p:size()` | `let wh = p.size(); // [w, h]` |
//! | `selection:list()[1]` (1-based) | `selection.list()[0]` (Rhai arrays are 0-based; page and pin indices stay 1-based) |
//! | `#list` | `list.len()` |
//! | `nil`, `~=` | `()`, `!=` |
//! | `ld.on("shape_added", function(s) ... end)` | `ld.on("shape_added", \|s\| { ... });` |
//! | `ld.transaction("T", function() ... end)` | `ld.transaction("T", \|\| { ... });` |
//! | `pcall(f)`, `error("x")`, `error{message=m, user=true}` | `try { .. } catch (e) { .. }`, `throw "x"`, `throw #{message: m, user: true}` |
//! | `ld.user_error(msg)`; `tostring(err)` | `ld.user_error(msg)`; `err.message` |
//! | `local util = require("ld_util")`; `util.filter(...)` | `import "ld_util" as util;`; `util::filter(...)` |
//! | `string.format("%.2f", x)` | `x.to_string()`, string interpolation `` `${x}` `` |
//! | `print(a, b)` | `print(`${a}\t${b}`)` (one argument) |
//! | `os.time()`, `os.clock()` | `ld.time()`, `ld.clock()` |
//! | script arguments (`...`) | `ARGS` (an array of strings) |
//!
//! Functions defined with `fn` cannot see the caller's variables in Rhai; `doc`, `app`,
//! `selection` and `ld` are available everywhere. Closures (`|x| ...`) capture variables.
//! Top-level variables and functions persist from one run to the next (the console).

mod api;
mod error;
mod handles;
mod modules;
mod paths;
mod state;
mod values;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use diagcraft_engine::{CommandSpec, Editor};
use diagcraft_library::Catalog;
use diagcraft_model::{Document, ShapeId};
use rhai::{AST, Dynamic, Engine, EvalAltResult, Scope};

pub use error::{ErrorSource, RunResult, ScriptError, clean_error_message};
pub use handles::{PageRef, ShapeRef};
pub use paths::{default_autoload_dirs, default_script_roots, user_scripts_dir};

use crate::state::{Control, Events, Shared, State, lock};

/// What `print` and the runtime write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    /// `print` from a script.
    Print,
    /// A failed event handler, action or autoload script.
    Error,
    /// Notes (export warnings) and `debug` from a script.
    Info,
}

/// What a script may touch beyond the sandbox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Permissions {
    /// `ld.read_file`, `ld.write_file`, `ld.getenv` and absolute `ld.run_script` paths.
    pub files: bool,
}

impl Permissions {
    pub fn trusted() -> Self {
        Permissions { files: true }
    }
}

/// Stops runaway scripts. 0 = unlimited. Counted per top-level run (a run, an action, an event
/// handler); scripts started by `ld.run_script` and module bodies count their own operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Rhai operations (statements, expressions, loop turns, calls).
    pub max_operations: u64,
    /// Wall time of one run, ms.
    pub timeout_ms: u64,
    /// The longest string, bytes (lDiagrams bounded the Lua heap instead).
    pub max_string_size: usize,
    pub max_array_size: usize,
    pub max_map_size: usize,
    /// Script function calls inside each other.
    pub max_call_levels: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_operations: 0,
            timeout_ms: 0,
            max_string_size: 64 << 20,
            max_array_size: 4 << 20,
            max_map_size: 1 << 20,
            max_call_levels: 64,
        }
    }
}

/// What the scripting runtime needs from the application (lDiagrams `Host`): the command
/// palette's commands and a file dialog. The CLI and tests use [`HeadlessHost`].
pub trait Host: Send {
    /// The application's own commands (`app.actions.list()`).
    fn commands(&self) -> Vec<CommandSpec> {
        Vec::new()
    }

    /// Runs application command `id` (`app.actions.trigger`); false when it did nothing. Called
    /// between two undo steps of the running script, so it may record its own.
    fn trigger(&mut self, editor: &mut Editor, id: &str) -> bool {
        let _ = (editor, id);
        false
    }

    /// A modal "open file" dialog (`app.open_file_dialog`); `None` = cancelled or no UI.
    fn choose_open_file(&mut self, title: &str, filter: &str) -> Option<String> {
        let _ = (title, filter);
        None
    }

    /// A script registered (or replaced) a palette action, e.g. to bind its shortcut.
    fn action_registered(&mut self, spec: &CommandSpec) {
        let _ = spec;
    }

    fn is_headless(&self) -> bool {
        true
    }
}

/// The host without UI: no application commands, no dialogs.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeadlessHost;

impl Host for HeadlessHost {}

/// An event the application reports with [`Runtime::fire`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    DocumentChanged,
    SelectionChanged,
    ShapeAdded(ShapeId),
    ShapeRemoved(ShapeId),
    /// The document is about to be saved at this path.
    BeforeSave(String),
}

/// One sandboxed Rhai engine with the lDiagrams object model. Runs take turns (`&mut self`).
pub struct Runtime {
    engine: Engine,
    shared: Arc<Shared>,
    /// Top-level variables of earlier runs (the console keeps its state).
    scope: Scope<'static>,
    /// Functions defined by earlier runs.
    lib: AST,
    limits: Limits,
}

/// `code` without a leading `#!` line.
pub(crate) fn strip_shebang(code: &str) -> &str {
    if code.starts_with("#!") { code.find('\n').map_or("", |i| &code[i..]) } else { code }
}

impl Runtime {
    /// A runtime placing symbols from `catalog`, untrusted, with the default limits and no script
    /// folders.
    pub fn new(catalog: Arc<Catalog>) -> Self {
        Runtime::with_permissions(catalog, Permissions::default())
    }

    pub fn with_permissions(catalog: Arc<Catalog>, permissions: Permissions) -> Self {
        let state = State {
            editor: None,
            catalog,
            page: 0,
            selection: Vec::new(),
            view_dirty: false,
            label: String::new(),
            explicit: 0,
            running: false,
            ast: None,
            path: None,
            roots: Vec::new(),
            permissions,
            host: Box::new(HeadlessHost),
            events: Events::default(),
            actions: Vec::new(),
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            output: RwLock::new(None),
            errors: RwLock::new(None),
            stop: Arc::new(AtomicBool::new(false)),
            aborting: AtomicBool::new(false),
            control: Mutex::new(Control::default()),
            modules: Mutex::new(std::collections::HashMap::new()),
            started: Instant::now(),
        });
        let limits = Limits::default();
        let engine = make_engine(&shared, &limits);
        Runtime { engine, shared, scope: Scope::new(), lib: AST::empty(), limits }
    }

    // --- configuration -------------------------------------------------------------------------

    /// Where `print`, handler errors and notes go (default: dropped).
    pub fn set_output(&mut self, sink: impl Fn(&str, OutputKind) + Send + Sync + 'static) {
        if let Ok(mut s) = self.shared.output.write() {
            *s = Some(Arc::new(sink));
        }
    }

    /// Failures of actions and autoload scripts (in addition to the output); the GUI shows them.
    pub fn set_error_handler(&mut self, handler: impl Fn(&ScriptError) + Send + Sync + 'static) {
        if let Ok(mut s) = self.shared.errors.write() {
            *s = Some(Arc::new(handler));
        }
    }

    pub fn set_limits(&mut self, limits: Limits) {
        apply_limits(&mut self.engine, &limits);
        self.limits = limits;
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    pub fn set_host(&mut self, host: Box<dyn Host>) {
        lock(&self.shared.state).host = host;
    }

    /// Folders holding `lib/` (for `import`), `autoload/`, `examples/`; also searched by
    /// `ld.run_script`.
    pub fn set_script_roots(&mut self, roots: Vec<PathBuf>) {
        lock(&self.shared.state).roots = roots;
        lock(&self.shared.modules).clear();
    }

    pub fn script_roots(&self) -> Vec<PathBuf> {
        lock(&self.shared.state).roots.clone()
    }

    /// The drawing's file (`doc.path`, the default of `doc.save()`).
    pub fn set_document_path(&mut self, path: Option<PathBuf>) {
        lock(&self.shared.state).path = path;
    }

    pub fn document_path(&self) -> Option<PathBuf> {
        lock(&self.shared.state).path.clone()
    }

    /// Set to stop the running script (it is cleared when the next run starts).
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.shared.stop)
    }

    pub fn permissions(&self) -> Permissions {
        lock(&self.shared.state).permissions
    }

    /// The version of the scripting language (`app.version` is DiagCraft's).
    pub fn rhai_version() -> &'static str {
        "1.27"
    }

    // --- running -----------------------------------------------------------------------------

    /// Runs `code` (the console, a chunk named `chunk`) as one undo step. Its value is returned
    /// as text.
    pub fn run(&mut self, editor: &mut Editor, code: &str, chunk: &str) -> RunResult {
        self.run_code(editor, code, chunk, &format!("Script: {chunk}"))
    }

    /// Runs a script file as one undo step.
    pub fn run_file(&mut self, editor: &mut Editor, path: &Path) -> RunResult {
        self.run_file_with_args(editor, path, &[])
    }

    /// Runs a script file with `ARGS` set to `args`.
    pub fn run_file_with_args(&mut self, editor: &mut Editor, path: &Path, args: &[String]) -> RunResult {
        let code = match std::fs::read_to_string(path) {
            Ok(code) => code,
            Err(e) => {
                let msg = format!("Cannot open {}: {e}", path.display());
                return RunResult::failure(msg.clone(), msg, false);
            }
        };
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let args: rhai::Array = args.iter().map(|a| Dynamic::from(a.clone())).collect();
        self.scope.set_or_push("ARGS", args);
        self.run_code(editor, &code, &name, &format!("Script: {name}"))
    }

    fn run_code(&mut self, editor: &mut Editor, code: &str, chunk: &str, label: &str) -> RunResult {
        let mut ast = match self.engine.compile(strip_shebang(code)) {
            Ok(ast) => ast,
            Err(e) => return RunResult::syntax(chunk, &e),
        };
        ast.set_source(chunk);
        let mut ast = self.lib.merge(&ast);
        ast.set_source(chunk);
        let ast = Arc::new(ast);
        self.enter(editor, label, &ast);
        let result = self.engine.eval_ast_with_scope::<Dynamic>(&mut self.scope, &ast);
        let rr = self.result(chunk, &result);
        self.leave(editor, rr.ok);
        self.lib = ast.clone_functions_only();
        self.flush_events(editor);
        rr
    }

    /// The run result of `result` (handles described while their document is at hand).
    fn result(&self, chunk: &str, result: &Result<Dynamic, Box<EvalAltResult>>) -> RunResult {
        match result {
            Ok(v) if v.is_unit() => RunResult::success(Vec::new()),
            Ok(v) => RunResult::success(vec![api::display(&lock(&self.shared.state), v)]),
            Err(e) => {
                let mut rr = RunResult::from_eval(chunk, e);
                if matches!(e.unwrap_inner(), EvalAltResult::ErrorTooManyOperations(_)) {
                    let msg = format!("script stopped: operation limit ({}) exceeded", self.limits.max_operations);
                    rr.error = rr.error.replacen(&rr.message, &msg, 1);
                    rr.message = msg;
                }
                rr
            }
        }
    }

    /// Starts a top-level run: the editor moves into the shared state, its live preview collects
    /// the run's changes.
    fn enter(&mut self, editor: &mut Editor, label: &str, ast: &Arc<AST>) {
        let mut ed = std::mem::take(editor);
        ed.cancel();
        ed.session.begin_preview();
        {
            let mut c = lock(&self.shared.control);
            c.stopped = None;
            let ms = self.limits.timeout_ms;
            c.deadline = (ms > 0).then(|| (Instant::now() + Duration::from_millis(ms), ms));
        }
        self.shared.stop.store(false, Ordering::SeqCst);
        self.shared.aborting.store(false, Ordering::SeqCst);
        let mut st = lock(&self.shared.state);
        if st.events.generation.is_none() {
            st.events.generation = Some(ed.session.generation());
            st.events.selection = ed.selection();
        }
        st.page = ed.page_index();
        st.selection = ed.selection();
        st.view_dirty = false;
        label.clone_into(&mut st.label);
        st.explicit = 0;
        st.running = true;
        st.ast = Some(Arc::clone(ast));
        st.editor = Some(ed);
    }

    /// Ends a top-level run: commits its changes as one undo step (or rolls them back), applies
    /// the page and selection it chose, and gives the editor back.
    fn leave(&mut self, editor: &mut Editor, ok: bool) {
        let mut st = lock(&self.shared.state);
        st.running = false;
        st.explicit = 0;
        st.ast = None;
        let Some(mut ed) = st.editor.take() else { return };
        if ok {
            ed.session.commit_preview(&st.label);
        } else {
            ed.session.cancel_preview();
        }
        if st.view_dirty {
            ed.set_page(st.page);
            ed.set_selection(&st.selection);
        }
        *editor = ed;
    }

    /// Calls a stored script function as a top-level run.
    fn call_stored(
        &mut self,
        editor: &mut Editor,
        label: &str,
        f: &rhai::FnPtr,
        ast: &Arc<AST>,
        args: Vec<Dynamic>,
    ) -> RunResult {
        self.enter(editor, label, ast);
        let result = f.call::<Dynamic>(&self.engine, ast, args);
        let rr = self.result(label, &result);
        self.leave(editor, rr.ok);
        rr
    }

    /// Runs every `*.rhai` in `dirs` (sorted by name). Failures go to the output and the error
    /// handler; returns how many failed.
    pub fn autoload(&mut self, editor: &mut Editor, dirs: &[PathBuf]) -> usize {
        let mut failures = 0;
        for file in dirs.iter().flat_map(|d| paths::scripts_in(d)) {
            let r = self.run_file(editor, &file);
            if !r.ok {
                failures += 1;
                self.shared.output(&format!("Autoload {} failed: {}", file.display(), r.error), OutputKind::Error);
                let name = file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let id = file.display().to_string();
                self.shared.report(&ScriptError::new(
                    &format!("Startup script {name}"),
                    &r,
                    ErrorSource::Autoload,
                    &id,
                ));
            }
        }
        failures
    }

    // --- actions -------------------------------------------------------------------------------

    /// The palette actions scripts registered.
    pub fn actions(&self) -> Vec<CommandSpec> {
        lock(&self.shared.state).actions.iter().map(|a| a.spec.clone()).collect()
    }

    /// Runs script action `id` as one undo step labelled with its title; `None` when there is no
    /// such action. Failures go to the output and the error handler.
    pub fn run_action(&mut self, editor: &mut Editor, id: &str) -> Option<RunResult> {
        let action = lock(&self.shared.state).actions.iter().find(|a| a.spec.id == id).cloned()?;
        let title = action.spec.title.clone();
        let r = self.call_stored(editor, &title, &action.f, &action.ast, Vec::new());
        if !r.ok {
            self.shared.output(&format!("[{title}] {}", r.error), OutputKind::Error);
            self.shared.report(&ScriptError::new(&title, &r, ErrorSource::Action, id));
        }
        self.flush_events(editor);
        Some(r)
    }

    // --- events --------------------------------------------------------------------------------

    /// Whether any handler listens to `event`.
    pub fn has_handlers(&self, event: &str) -> bool {
        lock(&self.shared.state).events.handlers.get(event).is_some_and(|l| !l.is_empty())
    }

    /// Delivers what changed since the last delivery: `shape_added` / `shape_removed` (when
    /// someone listens), then `document_changed` once, then `selection_changed`. Runs call it
    /// themselves when they end; the application calls it after its own edits and selection
    /// changes (e.g. once per frame).
    pub fn flush_events(&mut self, editor: &mut Editor) {
        let (doc_changed, sel_changed, added, removed) = {
            let mut st = lock(&self.shared.state);
            if st.events.dispatching || st.running {
                return;
            }
            let generation = editor.session.generation();
            let selection = editor.selection();
            let Some(last) = st.events.generation else {
                st.events.generation = Some(generation);
                st.events.selection = selection;
                return;
            };
            let doc_changed = generation != last;
            let sel_changed = selection != st.events.selection;
            let (added, removed) = if doc_changed && st.events.track_shapes {
                shape_diff(editor.session.document(), &st.events.known)
            } else {
                (Vec::new(), Vec::new())
            };
            (doc_changed, sel_changed, added, removed)
        };
        if !(doc_changed || sel_changed) {
            return;
        }
        self.begin_dispatch();
        for r in added {
            self.dispatch(editor, "shape_added", vec![Dynamic::from(r)]);
        }
        for id in removed {
            self.dispatch(editor, "shape_removed", vec![Dynamic::from(id.to_string())]);
        }
        if doc_changed {
            self.dispatch(editor, "document_changed", Vec::new());
        }
        if sel_changed {
            self.dispatch(editor, "selection_changed", Vec::new());
        }
        self.end_dispatch(editor);
    }

    /// Delivers `event` now (`before_save` from the application's save, or a change it wants
    /// reported at once). Not while a script runs.
    pub fn fire(&mut self, editor: &mut Editor, event: Event) {
        {
            let st = lock(&self.shared.state);
            if st.events.dispatching || st.running {
                return;
            }
        }
        let page = editor.page().map(|p| p.id);
        let (name, args) = match event {
            Event::DocumentChanged => ("document_changed", Vec::new()),
            Event::SelectionChanged => ("selection_changed", Vec::new()),
            Event::ShapeAdded(id) => {
                ("shape_added", page.map(|page| vec![Dynamic::from(ShapeRef { page, id })]).unwrap_or_default())
            }
            Event::ShapeRemoved(id) => ("shape_removed", vec![Dynamic::from(id.to_string())]),
            Event::BeforeSave(path) => ("before_save", vec![Dynamic::from(path)]),
        };
        self.begin_dispatch();
        self.dispatch(editor, name, args);
        self.end_dispatch(editor);
    }

    /// `selection_changed` now.
    pub fn notify_selection_changed(&mut self, editor: &mut Editor) {
        self.fire(editor, Event::SelectionChanged);
    }

    /// `before_save(path)` now.
    pub fn notify_before_save(&mut self, editor: &mut Editor, path: &str) {
        self.fire(editor, Event::BeforeSave(path.to_owned()));
    }

    fn begin_dispatch(&mut self) {
        lock(&self.shared.state).events.dispatching = true;
    }

    /// After handlers ran: what they changed is not reported again.
    fn end_dispatch(&mut self, editor: &Editor) {
        let mut st = lock(&self.shared.state);
        st.events.dispatching = false;
        st.events.generation = Some(editor.session.generation());
        st.events.selection = editor.selection();
        if st.events.track_shapes {
            st.events.known =
                editor.session.document().pages.iter().flat_map(|p| p.shapes.iter().map(|s| s.id)).collect();
        }
    }

    /// Calls every handler of `event`, each as its own run; errors go to the output.
    fn dispatch(&mut self, editor: &mut Editor, event: &str, args: Vec<Dynamic>) {
        let handlers = lock(&self.shared.state).events.handlers.get(event).cloned().unwrap_or_default();
        for h in handlers {
            let r = self.call_stored(editor, &format!("Script: {event}"), &h.f, &h.ast, args.clone());
            if !r.ok {
                self.shared.output(&format!("[{event} handler] {}", r.error), OutputKind::Error);
            }
        }
    }
}

/// The shapes of `doc` not in `known` (document order) and the ids of `known` no longer there.
fn shape_diff(doc: &Document, known: &HashSet<ShapeId>) -> (Vec<ShapeRef>, Vec<ShapeId>) {
    let mut now = HashSet::new();
    let mut added = Vec::new();
    for p in &doc.pages {
        for s in &p.shapes {
            now.insert(s.id);
            if !known.contains(&s.id) {
                added.push(ShapeRef { page: p.id, id: s.id });
            }
        }
    }
    let mut removed: Vec<ShapeId> = known.iter().filter(|id| !now.contains(id)).copied().collect();
    removed.sort();
    (added, removed)
}

fn apply_limits(engine: &mut Engine, limits: &Limits) {
    engine.set_max_operations(limits.max_operations);
    engine.set_max_string_size(limits.max_string_size);
    engine.set_max_array_size(limits.max_array_size);
    engine.set_max_map_size(limits.max_map_size);
    engine.set_max_call_levels(limits.max_call_levels);
}

/// How often (in operations) the progress hook looks at Stop and the clock.
const CHECK_EVERY: u64 = 256;

/// Whether the run must stop now; the reason once it must (kept: every later operation fails
/// again, so `try` cannot swallow it).
fn check_progress(sh: &Shared, ops: u64) -> Option<Dynamic> {
    if !sh.aborting.load(Ordering::Relaxed) && !ops.is_multiple_of(CHECK_EVERY) {
        return None;
    }
    let mut c = lock(&sh.control);
    if c.stopped.is_none() {
        if sh.stop.load(Ordering::Relaxed) {
            c.stopped = Some("script stopped".to_owned());
        } else if let Some((at, ms)) = c.deadline
            && Instant::now() >= at
        {
            c.stopped = Some(format!("script stopped: time limit ({ms} ms) exceeded"));
        }
    }
    let reason = c.stopped.clone()?;
    sh.aborting.store(true, Ordering::Relaxed);
    Some(Dynamic::from(reason))
}

#[allow(deprecated)] // `on_var` is marked volatile, not deprecated
fn make_engine(shared: &Arc<Shared>, limits: &Limits) -> Engine {
    let mut engine = Engine::new();
    engine.set_module_resolver(modules::LibModules(Arc::clone(shared)));
    engine.disable_symbol("eval");
    apply_limits(&mut engine, limits);
    engine.set_max_expr_depths(256, 128);
    engine.set_max_modules(256);
    let s = Arc::clone(shared);
    engine.on_print(move |text| s.output(text, OutputKind::Print));
    let s = Arc::clone(shared);
    engine.on_debug(move |text, _, _| s.output(text, OutputKind::Info));
    let s = Arc::clone(shared);
    engine.on_progress(move |ops| check_progress(&s, ops));
    // The globals of lDiagrams scripts, visible in functions too; a variable of that name wins.
    engine.on_var(|name, _, ctx| {
        let v = match name {
            "doc" => Dynamic::from(handles::DocRef),
            "app" => Dynamic::from(handles::AppRef),
            "selection" => Dynamic::from(handles::SelectionRef),
            "ld" => Dynamic::from(handles::LdRef),
            _ => return Ok(None),
        };
        Ok((!ctx.scope().contains(name)).then_some(v))
    });
    api::register(&mut engine, shared);
    engine
}
