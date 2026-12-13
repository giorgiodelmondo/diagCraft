//! Scripting in the app (lDiagrams ScriptConsole, ScriptCommands): the Rhai runtime over the open
//! document, the Script Console panel, Run Script…, the startup scripts and the palette actions
//! scripts register.
//!
//! A run is one undo step. Scripts run on the UI thread, bounded by a time limit; the app's own
//! commands they trigger (`app.actions.trigger`) run at once when they only edit the document,
//! and after the run when they open a dialog or a panel.

use crate::app::editor_command;
use crate::commands::DiagCommand;
use crate::i18n::{tr, trf};
use craft::keymap::CommandRef;
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, LeastWidth, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::display::Text;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::primitives::SubmitKey;
use craft::ui::runtime::commands::CommandSet;
use craft::ui::sections::Panel;
use craft::ui::text::TextField;
use diagcraft_engine::{CommandSpec, Editor};
use diagcraft_library::Catalog;
use diagcraft_script::{Host, Limits, OutputKind, Permissions, Runtime, ScriptError, default_autoload_dirs};
use egui::Ui;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The palette's command for a script action: `{"id": <action id>}`.
pub const SCRIPT_ACTION: &str = "diag.scriptAction";
/// The console keeps this many lines.
const MAX_LINES: usize = 500;
/// A script run stops after this long (the UI waits for it).
const TIMEOUT_MS: u64 = 30_000;

/// A console line.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    text: String,
    kind: LineKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineKind {
    /// What the user ran.
    Input,
    /// `print`, the run's value.
    Output,
    /// A failure.
    Error,
    /// Notes and `debug`.
    Info,
}

/// What the runtime's callbacks and the host hand the app.
#[derive(Debug, Default)]
struct Shared {
    lines: Vec<Line>,
    errors: Vec<ScriptError>,
    /// App commands a script triggered that wait for the run to end.
    queued: Vec<DiagCommand>,
}

impl Shared {
    fn push(&mut self, text: &str, kind: LineKind) {
        self.lines.extend(text.lines().map(|l| Line { text: l.to_owned(), kind }));
        let over = self.lines.len().saturating_sub(MAX_LINES);
        self.lines.drain(..over);
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The app's side of the runtime: its commands, run by id.
struct AppHost {
    shared: Arc<Mutex<Shared>>,
}

impl Host for AppHost {
    fn commands(&self) -> Vec<CommandSpec> {
        app_commands()
    }

    fn trigger(&mut self, editor: &mut Editor, id: &str) -> bool {
        let Some(command) = DiagCommand::from_ref(&CommandRef::new(id)) else { return false };
        if !editor_command(editor, command) {
            lock(&self.shared).queued.push(command);
        }
        true
    }

    fn is_headless(&self) -> bool {
        false
    }
}

/// The app's commands, as scripts list them (`app.actions.list()`).
pub fn app_commands() -> Vec<CommandSpec> {
    let Ok(defs) = DiagCommand::defs() else { return Vec::new() };
    defs.iter()
        .filter_map(|def| {
            let command = DiagCommand::from_ref(&def.command)?;
            Some(CommandSpec::new(&def.command.id, &def.label, crate::palette::menu_of(command)))
        })
        .collect()
}

/// What the console asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleAction {
    /// Ask for a script file to run.
    RunFile,
}

/// The runtime and the console's state.
pub struct Scripting {
    runtime: Runtime,
    shared: Arc<Mutex<Shared>>,
    /// The console's input.
    input: String,
    /// What the console ran, oldest first.
    history: Vec<String>,
    /// The actions the palette shows.
    actions: Vec<CommandSpec>,
}

impl Scripting {
    /// A runtime over `catalog`. Scripts are the user's own (a drawing carries none), so they may
    /// read and write files as lDiagrams' did.
    pub fn new(catalog: Catalog) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let mut runtime = Runtime::with_permissions(Arc::new(catalog), Permissions::trusted());
        let sink = Arc::clone(&shared);
        runtime.set_output(move |text, kind| {
            let kind = match kind {
                OutputKind::Print => LineKind::Output,
                OutputKind::Error => LineKind::Error,
                OutputKind::Info => LineKind::Info,
            };
            lock(&sink).push(text, kind);
        });
        let errors = Arc::clone(&shared);
        runtime.set_error_handler(move |error| lock(&errors).errors.push(error.clone()));
        runtime.set_limits(Limits { timeout_ms: TIMEOUT_MS, ..Limits::default() });
        runtime.set_host(Box::new(AppHost { shared: Arc::clone(&shared) }));
        Scripting { runtime, shared, input: String::new(), history: Vec::new(), actions: Vec::new() }
    }

    /// Runs the startup scripts; returns how many failed.
    pub fn autoload(&mut self, editor: &mut Editor) -> usize {
        self.runtime.autoload(editor, &default_autoload_dirs())
    }

    /// The drawing's path, for scripts' relative paths.
    pub fn set_document_path(&mut self, path: Option<PathBuf>) {
        self.runtime.set_document_path(path);
    }

    /// Runs `path`; the status bar's message.
    pub fn run_file(&mut self, editor: &mut Editor, path: &Path) -> String {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        lock(&self.shared).push(&format!("> run {}", path.display()), LineKind::Input);
        let r = self.runtime.run_file(editor, path);
        if r.ok {
            trf("Script {name} ran", &[("name", &name)])
        } else {
            lock(&self.shared).push(&r.error, LineKind::Error);
            let error = if r.message.is_empty() { &r.error } else { &r.message };
            trf("Script {name} failed: {error}", &[("name", &name), ("error", error)])
        }
    }

    /// Runs the palette action `id`.
    pub fn run_action(&mut self, editor: &mut Editor, id: &str) {
        let _ = self.runtime.run_action(editor, id);
    }

    /// Reports the document's and the selection's changes to the scripts' handlers.
    pub fn flush(&mut self, editor: &mut Editor) {
        if !editor.session.is_previewing() {
            self.runtime.flush_events(editor);
        }
    }

    /// `before_save(path)`.
    pub fn before_save(&mut self, editor: &mut Editor, path: &Path) {
        self.runtime.notify_before_save(editor, &path.display().to_string());
    }

    /// The app commands the last run triggered and left for the app.
    pub fn take_queued(&mut self) -> Vec<DiagCommand> {
        std::mem::take(&mut lock(&self.shared).queued)
    }

    /// The failed actions and startup scripts since the last call.
    pub fn take_errors(&mut self) -> Vec<ScriptError> {
        std::mem::take(&mut lock(&self.shared).errors)
    }

    /// The registered actions, when they changed since the last call.
    pub fn changed_actions(&mut self) -> Option<&[CommandSpec]> {
        let actions = self.runtime.actions();
        if actions == self.actions {
            return None;
        }
        self.actions = actions;
        Some(&self.actions)
    }

    /// Runs the console's input.
    fn run_input(&mut self, editor: &mut Editor) {
        let code = std::mem::take(&mut self.input);
        if code.trim().is_empty() {
            return;
        }
        lock(&self.shared).push(&format!("> {code}"), LineKind::Input);
        if self.history.last() != Some(&code) {
            self.history.push(code.clone());
        }
        let r = self.runtime.run(editor, &code, "console");
        let mut shared = lock(&self.shared);
        if r.ok {
            for value in &r.values {
                shared.push(value, LineKind::Output);
            }
        } else {
            shared.push(&r.error, LineKind::Error);
        }
    }

    /// The Script Console panel.
    /// `runs`: scripts may run now (not while the assistant edits the drawing).
    pub fn panel(&mut self, ui: &mut Ui, editor: &mut Editor, runs: bool) -> Option<ConsoleAction> {
        let mut clicked = None;
        let mut submitted = false;
        let lines = lock(&self.shared).lines.clone();
        let input = &mut self.input;
        let history = &self.history;
        let _ = Panel::new(tr("Script Console"))
            .titled()
            .sizing(Sizing::RoleWidth(LeastWidth::DockColumn))
            .footer(|ui, _| {
                let _ = Stack::new().sizing(Sizing::FillWidth).show(ui, |ui, _| {
                    let field = TextField::new("Rhai", Bind::bound(input))
                        .mono()
                        .lines(3)
                        .max_lines(12)
                        .tab_inserts(true)
                        .submits()
                        .submit_key(SubmitKey::Enter)
                        .placeholder(tr("Rhai: Enter runs, Shift+Enter starts a new line"))
                        .show(ui);
                    submitted = field.submitted;
                    let _ = Row::new().show(ui, |ui, _| {
                        if Button::new(tr("Run")).show(ui).clicked() {
                            submitted = true;
                        }
                        if Button::new(tr("Previous")).enabled(!history.is_empty()).show(ui).clicked() {
                            clicked = Some(Clicked::Previous);
                        }
                        if Button::new(tr("Clear")).show(ui).clicked() {
                            clicked = Some(Clicked::Clear);
                        }
                        if Button::new(tr("Run File…")).show(ui).clicked() {
                            clicked = Some(Clicked::RunFile);
                        }
                    });
                });
            })
            .show(ui, |ui, _| {
                if lines.is_empty() {
                    Text::new(tr(
                        "print() output and errors show here. doc, app, selection and ld are the drawing's API.",
                    ))
                    .show(ui);
                }
                for line in &lines {
                    let text = Text::new(line.text.clone()).role(TypeRole::Mono);
                    let text = match line.kind {
                        LineKind::Input => text.tone(Tone::Accent),
                        LineKind::Output => text,
                        LineKind::Error => text.tone(Tone::Bad),
                        LineKind::Info => text.tone(Tone::Info),
                    };
                    text.show(ui);
                }
            });
        if submitted && runs {
            self.run_input(editor);
        }
        match clicked? {
            Clicked::Previous => {
                // the entry before the one shown, else the newest
                let at = self.history.iter().rposition(|h| *h == self.input).unwrap_or(self.history.len());
                if let Some(previous) = at.checked_sub(1).and_then(|i| self.history.get(i)) {
                    self.input.clone_from(previous);
                }
                None
            }
            Clicked::Clear => {
                lock(&self.shared).lines.clear();
                None
            }
            Clicked::RunFile => Some(ConsoleAction::RunFile),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clicked {
    Previous,
    Clear,
    RunFile,
}
