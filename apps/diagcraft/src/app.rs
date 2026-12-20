//! The app state the shell drives: the open document's editor, the canvas, the file and its dialogs,
//! the menus, the status bar and the command handling.

use crate::canvas::{self, CanvasState, Look, Zoom};
use crate::commands::{DiagCommand, Tool};
use crate::drawings::{Drawings, Parked};
use crate::files::{After, Files, Step};
use crate::i18n::{tr, trf};
use crate::inspector;
use crate::palette::Palette;
use crate::recovery::{Autosaved, Recovered, Recovery};
use crate::shapes::{Shapes, ShapesAction};
use crate::side::Edge;
use craft::behavior::IconId;
use craft::behavior::edit_history::Step as HistoryStep;
use craft::platform::clipboard::{Flavor, TEXT};
use craft::ui::bars::{Bar, BarItem, BarItems, BarKind};
use craft::ui::buttons::IconButton;
use craft::ui::canvas::ViewCommands;
use craft::ui::contract::Tracked;
use craft::ui::contract::{BodyCx, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Divider, Text};
use craft::ui::menu::{Menu, MenuBar, MenuItem, MenuTitle};
use craft::ui::runtime::commands::{
    ClipItem, ClipboardHandle, CommandInput, CommandSet as _, CommandState, CommandStates, Commands as _, EditCommands,
    FirePhase,
};
use craft::ui::runtime::env::{RootEnv, WindowKey};
use craft::ui::runtime::frame::{FrameInput, FrameOutput};
use craft::ui::runtime::windows::{WindowAction, WindowHost};
use craft::ui::shell::app::ShellApp;
use craft::ui::shell::embed::CloseDecision;
use craft::ui::shell::{AppShell, Slot, SlotSize, Title, TitleBar};
use craft::ui::tabs::{DocumentTab, DocumentTabs, DocumentTabsEvent};
use diagcraft_engine::boolean::ShapeOp;
use diagcraft_engine::edit::{Align, Axis, ZOrder};
use diagcraft_engine::{Editor, Session};
use diagcraft_io::clipboard;
use diagcraft_library::{Catalog, LibraryKind, Style, create_instances, document_style, switch_style};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Document, Shape, ShapeId};
use egui::{Context, Ui, ViewportId};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The themes, as commands, by theme name.
const THEMES: [(DiagCommand, &str); 6] = [
    (DiagCommand::ThemeClassic, "Classic"),
    (DiagCommand::ThemeSlate, "Slate"),
    (DiagCommand::ThemeForest, "Forest"),
    (DiagCommand::ThemeSunset, "Sunset"),
    (DiagCommand::ThemeOcean, "Ocean"),
    (DiagCommand::ThemeMono, "Mono"),
];

/// The quick styles, as commands: strength and accent.
const QUICK_STYLES: [(DiagCommand, (diagcraft_engine::themes::Strength, usize)); 6] = {
    use diagcraft_engine::themes::Strength::{Intense, Moderate, Subtle};
    [
        (DiagCommand::QuickSubtle1, (Subtle, 0)),
        (DiagCommand::QuickModerate1, (Moderate, 0)),
        (DiagCommand::QuickIntense1, (Intense, 0)),
        (DiagCommand::QuickSubtle2, (Subtle, 1)),
        (DiagCommand::QuickModerate2, (Moderate, 1)),
        (DiagCommand::QuickIntense2, (Intense, 1)),
    ]
};

fn theme_of(command: DiagCommand) -> Option<diagcraft_engine::themes::Theme> {
    THEMES.iter().find(|(c, _)| *c == command).and_then(|(_, name)| diagcraft_engine::themes::Theme::named(name))
}

fn quick_style_of(command: DiagCommand) -> Option<diagcraft_engine::themes::QuickStyle> {
    QUICK_STYLES
        .iter()
        .find(|(c, _)| *c == command)
        .map(|(_, (strength, accent))| diagcraft_engine::themes::QuickStyle { strength: *strength, accent: *accent })
}

/// The shape operations, as commands.
pub const SHAPE_OPS: [(DiagCommand, ShapeOp); 5] = [
    (DiagCommand::Union, ShapeOp::Union),
    (DiagCommand::Combine, ShapeOp::Combine),
    (DiagCommand::Fragment, ShapeOp::Fragment),
    (DiagCommand::Intersect, ShapeOp::Intersect),
    (DiagCommand::Subtract, ShapeOp::Subtract),
];

/// The grid step, mm.
/// The grid spacings offered, mm, with their commands.
const GRID_SPACINGS: [(DiagCommand, f64); 4] = [
    (DiagCommand::GridSpacing1, 1.0),
    (DiagCommand::GridSpacing2, 2.0),
    (DiagCommand::GridSpacing5, 5.0),
    (DiagCommand::GridSpacing10, 10.0),
];
/// A side panel's width until the user drags it, points.
const SIDE_WIDTH: f32 = 280.0;
/// Screen points per millimetre at 100 % zoom (96 points per inch).
const POINTS_PER_MM: f64 = 96.0 / 25.4;
/// How many drawings File > Open Recent lists.
const RECENT_FILES: usize = 10;

/// The running app.
pub struct DiagCraft {
    env: RootEnv,
    /// The command states handed to the runtime each frame (toolbar and menu checks).
    states: Tracked<CommandStates>,
    editor: Editor,
    canvas: CanvasState,
    files: Files,
    recovery: Recovery,
    palette: Palette,
    tool: Tool,
    show_grid: bool,
    /// AutoConnect's arrows show around shapes.
    auto_connect: bool,
    show_rulers: bool,
    snap: bool,
    show_inspector: bool,
    show_shapes: bool,
    /// The About dialog, while it is open.
    about: Option<crate::about::About>,
    export: crate::export::Export,
    page_setup: crate::pagesetup::PageSetupDialog,
    data_graphics: crate::datagraphics::DataGraphicsDialog,
    find: crate::findreplace::FindReplace,
    printing: crate::print::Printing,
    /// The font families of the format bar, read when it first shows.
    fonts: Option<crate::formatbar::Fonts>,
    /// The PDF Save as PDF waits to write.
    print_pdf: Option<Vec<u8>>,
    /// The symbol libraries and the Shapes panel.
    shapes: Shapes,
    /// Schematic mode: the nets, the highlight, the Schematic panel.
    schematic: crate::schematic::Schematic,
    show_schematic: bool,
    /// The WaveJSON Source panel.
    wave_source: crate::wavesource::WaveSource,
    show_wave_source: bool,
    /// The Rhai runtime and the Script Console.
    scripting: crate::scripting::Scripting,
    show_console: bool,
    /// The Assistant panel and its conversation.
    assistant: crate::assistant::AssistantPanel,
    show_assistant: bool,
    /// AI agents in this window (attach mode) and the app-wide consent.
    agents: crate::agents::Agents,
    /// The Inspector's page name field takes the focus in its next pass (a double click on a page tab).
    rename_page: bool,
    /// The Format Painter's source: its format goes to the next shapes selected.
    painter: Option<ShapeId>,
    /// The status bar's message.
    status: Option<String>,
    /// The last shapes payload copied, kept for when the system clipboard cannot be written.
    clip: Option<Vec<u8>>,
    /// The system clipboard, opened on the first copy or paste: shapes go on it with their text,
    /// and pictures, picture files and text from other applications paste from it. (The shell's
    /// `run` installs egui's clipboard, which cannot read.)
    system_clip: Option<craft::platform::clipboard::Clipboard>,
    /// The library a Save as Stencil asked from the Shapes panel writes; `None`: the shown page.
    stencil_from: Option<String>,
    /// Close the window on the next `logic`.
    close_now: bool,
    /// The interface preferences (`ui.json`): the language.
    ui_prefs: crate::i18n::UiPrefs,
    /// The ribbon's tab and context.
    ribbon: crate::ribbon::RibbonState,
    /// The open drawings other than the shown one, and the tabs' order.
    drawings: Drawings,
}

impl DiagCraft {
    /// The app over `document` read from its path, or one new, empty document.
    pub fn new(document: Option<(Document, PathBuf)>) -> Self {
        let (document, path) = match document {
            Some((document, path)) => (document, Some(path)),
            None => (Document::default(), None),
        };
        let ui_prefs = diagcraft_agents::settings_dir().map(|dir| crate::i18n::load(&dir)).unwrap_or_default();
        crate::i18n::apply(&ui_prefs.language);
        let mut editor = editor_over(document, Some(ui_prefs.grid_step));
        editor.snap_shapes = ui_prefs.snap_shapes;
        let catalog = load_catalog().0;
        let mut scripting = crate::scripting::Scripting::new(load_catalog().0);
        scripting.set_document_path(path.clone());
        let failed = scripting.autoload(&mut editor);
        editor.session.mark_saved(); // the startup scripts' edits are not the user's changes
        let mut palette = Palette::new();
        let mut startup_notes = Vec::new();
        if let Some(actions) = scripting.changed_actions() {
            startup_notes = palette.set_script_actions(actions);
        }
        let mut app = DiagCraft {
            env: RootEnv::default(),
            states: Tracked::default(),
            editor,
            canvas: CanvasState::default(),
            files: Files::new(path),
            recovery: Recovery::open(),
            palette,
            tool: Tool::Pointer,
            show_grid: true,
            show_rulers: true,
            snap: true,
            show_inspector: true,
            show_shapes: true,
            about: None,
            export: crate::export::Export::default(),
            page_setup: crate::pagesetup::PageSetupDialog::default(),
            data_graphics: crate::datagraphics::DataGraphicsDialog::default(),
            find: crate::findreplace::FindReplace::default(),
            printing: crate::print::Printing::default(),
            fonts: None,
            print_pdf: None,
            shapes: Shapes::new(catalog),
            schematic: crate::schematic::Schematic::default(),
            show_schematic: false,
            wave_source: crate::wavesource::WaveSource::default(),
            show_wave_source: false,
            scripting,
            show_console: false,
            assistant: crate::assistant::AssistantPanel::new(load_catalog().0),
            show_assistant: false,
            agents: crate::agents::Agents::new(),
            auto_connect: true,
            rename_page: false,
            painter: None,
            status: if failed > 0 {
                let args = [("failed", failed.to_string())];
                Some(trf("{failed} startup script(s) failed: see the Script Console", &args_of(&args)))
            } else {
                startup_notes.pop()
            },
            clip: None,
            system_clip: None,
            stencil_from: None,
            close_now: false,
            ribbon: crate::ribbon::RibbonState::new(crate::ribbon::TabId::from_key(&ui_prefs.ribbon_tab)),
            drawings: Drawings::default(),
            ui_prefs,
        };
        if let Some(path) = app.files.path.clone() {
            app.remember_recent(&path);
        }
        app
    }

    fn modified(&self) -> bool {
        self.editor.session.is_modified()
    }

    fn window_title(&self) -> String {
        let mark = if self.modified() { "• " } else { "" };
        format!("{mark}{} — {}", self.files.display_name(), crate::APP_NAME)
    }

    fn page_count(&self) -> usize {
        self.editor.session.document().pages.len()
    }

    fn after(&mut self, then: After) {
        match then {
            After::Nothing => {}
            After::CloseDrawing => self.close_drawing(),
            After::CloseWindow => {
                self.close_drawing();
                // asks about the next drawing with unsaved changes, or closes
                self.close_now = true;
            }
        }
    }

    /// Whether the shown drawing is a new one nothing was done to: what opens next replaces it.
    fn untouched(&self) -> bool {
        self.files.path.is_none()
            && !self.modified()
            && self.editor.session.document().pages.iter().all(|p| p.shapes.is_empty())
    }

    /// Shows `document` in a drawing of its own, in a tab after the shown one (which stays open,
    /// unless it is [untouched](Self::untouched)).
    fn show_document(&mut self, document: Document, path: Option<PathBuf>) {
        if self.untouched() {
            self.replace(document, path);
            return;
        }
        self.assistant.abort(&mut self.editor);
        let shown = self.park();
        self.drawings.push(shown);
        self.load(document, path);
    }

    /// Puts `document` in the shown drawing's place, which goes.
    fn replace(&mut self, document: Document, path: Option<PathBuf>) {
        self.assistant.abort(&mut self.editor);
        self.recovery.forget(self.drawings.active_id());
        self.drawings.renew();
        self.load(document, path);
    }

    /// Takes the shown drawing out of the app's fields, to park it.
    fn park(&mut self) -> Box<Parked> {
        let mut stand_in = editor_over(Document::default(), None);
        stand_in.glue = self.editor.glue;
        stand_in.auto_anchors = self.editor.auto_anchors;
        Box::new(Parked {
            id: self.drawings.active_id(),
            editor: std::mem::replace(&mut self.editor, stand_in),
            canvas: std::mem::take(&mut self.canvas),
            path: self.files.path.take(),
            wave_source: std::mem::take(&mut self.wave_source),
            painter: self.painter.take(),
        })
    }

    /// Shows a parked drawing, with the window's current preferences.
    fn unpark(&mut self, drawing: Box<Parked>) {
        let (glue, anchors) = (self.editor.glue, self.editor.auto_anchors);
        let drawing = *drawing;
        self.editor = drawing.editor;
        self.editor.glue = glue;
        self.editor.auto_anchors = anchors;
        self.editor.grid = self.snap.then_some(self.ui_prefs.grid_step);
        self.editor.snap_shapes = self.ui_prefs.snap_shapes;
        self.canvas = drawing.canvas;
        self.wave_source = drawing.wave_source;
        self.painter = drawing.painter;
        self.schematic.reset();
        self.scripting.set_document_path(drawing.path.clone());
        self.files.path = drawing.path;
    }

    /// Shows the drawing of tab `index` (not while a file dialog is open: its answer is for the
    /// drawing shown now).
    fn show_drawing(&mut self, index: usize) {
        if index == self.drawings.active() || index >= self.drawings.count() || self.files.is_open() {
            return;
        }
        self.assistant.abort(&mut self.editor);
        let shown = self.park();
        match self.drawings.switch(index, shown) {
            Ok(next) | Err(next) => self.unpark(next),
        }
    }

    /// Shows the drawing `step` tabs on (back when negative), round the ends.
    fn cycle_drawing(&mut self, step: isize) {
        let count = self.drawings.count() as isize;
        if count > 1 {
            let index = (self.drawings.active() as isize + step).rem_euclid(count);
            self.show_drawing(index as usize);
        }
    }

    /// Closes the shown drawing, asking about its unsaved changes first.
    fn close_guarded(&mut self) {
        if self.modified() {
            self.files.ask_unsaved(After::CloseDrawing);
        } else {
            self.close_drawing();
        }
    }

    /// Closes the shown drawing without asking; the next one shows, or a new, empty one when it
    /// was the only drawing.
    fn close_drawing(&mut self) {
        self.assistant.abort(&mut self.editor);
        self.recovery.forget(self.drawings.active_id());
        match self.drawings.close() {
            Some(next) => self.unpark(next),
            None => {
                self.drawings.renew();
                self.load(Document::default(), None);
            }
        }
    }

    /// Puts `document` in the shown drawing's fields: a fresh editor, view and panels.
    fn load(&mut self, document: Document, path: Option<PathBuf>) {
        let (glue, anchors) = (self.editor.glue, self.editor.auto_anchors);
        self.editor = editor_over(document, self.snap.then_some(self.ui_prefs.grid_step));
        self.editor.glue = glue;
        self.editor.auto_anchors = anchors;
        self.editor.snap_shapes = self.ui_prefs.snap_shapes;
        self.canvas = CanvasState::default();
        self.wave_source = crate::wavesource::WaveSource::default();
        self.schematic.reset();
        self.scripting.set_document_path(path.clone());
        self.files.path = path;
        self.painter = None;
    }

    fn open(&mut self, path: PathBuf) {
        // a drawing already open shows
        if let Some(index) = self.drawings.find(&path) {
            self.show_drawing(index);
            return;
        }
        if self.files.path.as_deref() == Some(path.as_path()) {
            return;
        }
        // a template opens as a new drawing made from it
        if crate::docfile::is_template(&path) {
            self.new_from_file(&path);
            self.remember_recent(&path);
            return;
        }
        match crate::docfile::open(&path) {
            Ok(opened) => {
                let warnings = crate::docfile::warnings_note(&opened.warnings);
                let shown = path.display().to_string();
                self.status = Some(trf("Opened {path}{warnings}", &[("path", &shown), ("warnings", &warnings)]));
                self.remember_recent(&path);
                self.show_document(opened.document, Some(path));
            }
            Err(error) => {
                self.forget_recent(&path);
                self.files.tell_error(tr("Open"), format!("{}: {error}", path.display()));
            }
        }
    }

    /// Runs a search or a replacement; the status line telling what it did.
    fn found(&mut self, asked: crate::findreplace::Asked) -> String {
        use crate::findreplace::Asked;
        match asked {
            Asked::Find { text, options } => match self.editor.find(&text, options) {
                Some((_, n)) => {
                    let page = self.editor.page().map(|p| p.name.clone()).unwrap_or_default();
                    trf(
                        "{count} shape(s) with “{text}” on {page}",
                        &[("count", &n.to_string()), ("text", &text), ("page", &page)],
                    )
                }
                None => trf("“{text}” was not found", &[("text", &text)]),
            },
            Asked::Replace { text, with, options } => {
                let n = self.editor.replace_all(&text, &with, options);
                trf("{count} replacement(s) of “{text}”", &[("count", &n.to_string()), ("text", &text)])
            }
        }
    }

    /// A new drawing from a template picked in File > New from Template.
    fn new_from_pick(&mut self, pick: TemplatePick) {
        match pick {
            TemplatePick::Builtin(id) => self.new_from_template(id),
            TemplatePick::User(path) => self.new_from_file(&path),
        }
    }

    /// A new, untitled drawing that starts as a copy of the drawing at `path` (a user template).
    fn new_from_file(&mut self, path: &Path) {
        match crate::docfile::open(path) {
            Ok(opened) => {
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                self.show_document(opened.document, None);
                self.status = Some(trf("New drawing from the {name} template", &[("name", &name)]));
            }
            Err(error) => self.files.tell_error(tr("New from Template"), format!("{}: {error}", path.display())),
        }
    }

    /// Writes a VSDX stencil to `path`: the masters of the library asked for, else of the shown
    /// page's shapes.
    fn save_stencil(&mut self, path: &Path) {
        use diagcraft_ops::stencil::{library_masters, page_masters, save_stencil};
        let masters = match self.stencil_from.take() {
            Some(library) => library_masters(&self.shapes.catalog, &library),
            None => self.editor.page().map(page_masters).unwrap_or_default(),
        };
        match save_stencil(&masters, path) {
            Ok(()) => {
                let args = [("count", masters.len().to_string()), ("path", path.display().to_string())];
                self.status = Some(trf("Saved {count} masters to {path}", &args_of(&args)));
            }
            Err(error) => self.files.tell_error(tr("Save as Stencil"), error),
        }
    }

    /// Writes a copy of the drawing to `path` as a template; the drawing keeps its own file.
    fn save_template(&mut self, path: &Path) {
        match crate::docfile::save(self.editor.session.document(), path) {
            Ok(_) => {
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                self.status =
                    Some(trf("Saved the template {name}: File > New from Template starts from it", &[("name", &name)]));
            }
            Err(error) => self.files.tell_error(tr("Save as Template"), format!("{}: {error}", path.display())),
        }
    }

    fn new_from_template(&mut self, id: &str) {
        let Some(template) = diagcraft_ops::templates::TEMPLATES.iter().find(|t| t.id == id) else { return };
        match diagcraft_ops::templates::build(&self.shapes.catalog, id) {
            Ok(document) => {
                self.show_document(document, None);
                self.status = Some(trf("New drawing from the {name} template", &[("name", tr(template.name))]));
            }
            Err(message) => {
                self.status = Some(trf("The template could not be made: {message}", &[("message", &message)]));
            }
        }
    }

    /// Puts `path` first in the recent files.
    fn remember_recent(&mut self, path: &Path) {
        let shown = path.display().to_string();
        self.ui_prefs.recent.retain(|p| *p != shown);
        self.ui_prefs.recent.insert(0, shown);
        self.ui_prefs.recent.truncate(RECENT_FILES);
        self.save_prefs();
    }

    /// Takes `path` out of the recent files (it no longer opens).
    fn forget_recent(&mut self, path: &Path) {
        let shown = path.display().to_string();
        if self.ui_prefs.recent.contains(&shown) {
            self.ui_prefs.recent.retain(|p| *p != shown);
            self.save_prefs();
        }
    }

    /// Opens a drawing dropped on the window, or a stencil as a library.
    fn take_dropped(&mut self, ctx: &Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect()
        });
        let extension =
            |p: &Path| p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
        for path in dropped {
            match extension(&path).as_str() {
                "vssx" | "vssm" => self.open_stencil(&path),
                e if crate::files::PICTURE_EXTENSIONS.contains(&e) => self.insert_picture(&path),
                e if crate::docfile::OPEN_EXTENSIONS.contains(&e) => self.open(path),
                _ => {
                    let shown = path.display().to_string();
                    self.status = Some(trf("{path} is not a drawing DiagCraft opens", &[("path", &shown)]));
                }
            }
        }
    }

    /// Saves to the document's own file, or asks for one (a new or an imported drawing).
    fn save(&mut self, then: After) {
        match self.files.path.clone() {
            Some(path) if self.files.saves_in_place() => self.save_to(path, then),
            _ => self.files.ask_save_as(then),
        }
    }

    fn save_to(&mut self, path: PathBuf, then: After) {
        self.scripting.before_save(&mut self.editor, &path);
        match crate::docfile::save(self.editor.session.document(), &path) {
            Ok(warnings) => {
                self.editor.session.mark_saved();
                self.recovery.forget(self.drawings.active_id());
                let warnings = crate::docfile::warnings_note(&warnings);
                let shown = path.display().to_string();
                self.status = Some(trf("Saved {path}{warnings}", &[("path", &shown), ("warnings", &warnings)]));
                self.scripting.set_document_path(Some(path.clone()));
                self.remember_recent(&path);
                self.files.path = Some(path);
                self.after(then);
            }
            Err(error) => self.files.tell_error(tr("Save"), format!("{}: {error}", path.display())),
        }
    }

    fn answer(&mut self, step: Step) {
        match step {
            Step::Open(path) => self.open(path),
            Step::SaveTo(path, then) => self.save_to(path, then),
            Step::SaveTemplate(path) => self.save_template(&path),
            Step::SaveStencil(path) => self.save_stencil(&path),
            Step::Save(then) => self.save(then),
            Step::Continue(then) => self.after(then),
            Step::ImportKicad(path) => self.import_kicad(&path),
            Step::InsertPicture(path) => self.insert_picture(&path),
            Step::OpenStencil(path) => self.open_stencil(&path),
            Step::ExportTo(path, settings) => self.export_to(&path, settings),
            Step::SavePdf(path) => self.save_print_pdf(&path),
            Step::Netlist(path, format) => self.export_netlist(&path, format),
            Step::ImportWave(path) => self.import_wave(&path),
            Step::LinkData(path) => self.link_data(&path),
            Step::ExportWaveSvg(path) => self.export_wave_svg(&path),
            Step::RunScript(path) => {
                self.status = Some(self.scripting.run_file(&mut self.editor, &path));
                self.show_console = true;
            }
            Step::Failed(why) => self.status = Some(why),
        }
    }

    /// Imports a KiCad symbol library into the user library folder and loads it.
    fn import_kicad(&mut self, path: &std::path::Path) {
        let Some(root) = Catalog::user_library_root() else {
            self.files.tell_error(tr("Import KiCad Symbol Library"), tr("No folder for user libraries").into());
            return;
        };
        match diagcraft_kicad::import_kicad_library_file(path, &root) {
            Ok(report) => {
                if let Err(error) = self.shapes.catalog.load_library(&report.dir, LibraryKind::User) {
                    self.files.tell_error(tr("Import KiCad Symbol Library"), error.to_string());
                    return;
                }
                self.shapes.reloaded();
                let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let warned = if report.warnings.is_empty() {
                    String::new()
                } else {
                    trf(" ({count} warnings)", &[("count", &report.warnings.len().to_string())])
                };
                let args = [("count", report.count.to_string()), ("name", name), ("warnings", warned)];
                self.status = Some(trf("Imported {count} symbols from {name}{warnings}", &args_of(&args)));
            }
            Err(error) => self.files.tell_error(tr("Import KiCad Symbol Library"), error.to_string()),
        }
    }

    fn save_print_pdf(&mut self, path: &std::path::Path) {
        let Some(pdf) = self.print_pdf.take() else { return };
        match craft::atomic::atomic_write(path, &pdf) {
            Ok(()) => self.status = Some(trf("Saved {path}", &[("path", &path.display().to_string())])),
            Err(error) => self.files.tell_error(tr("Save as PDF"), format!("{}: {error}", path.display())),
        }
    }

    fn print_action(&mut self, action: crate::print::PrintAction) {
        match action {
            crate::print::PrintAction::SavePdf(pdf) => {
                self.print_pdf = Some(pdf);
                self.files.ask_save_pdf();
            }
            crate::print::PrintAction::Status(text) => self.status = Some(text),
        }
    }

    fn export_netlist(&mut self, path: &std::path::Path, format: crate::schematic::NetFormat) {
        self.schematic.sync(&self.editor);
        let doc = self.editor.session.document();
        match crate::schematic::export(doc, &self.schematic.nets, format, path) {
            Ok(()) => self.status = Some(format!("Exported {}", path.display())),
            Err(error) => self.files.tell_error(format.file().0, format!("{}: {error}", path.display())),
        }
    }

    /// Places a default waveform (clock, data bus, enable) in the middle of the view, selected.
    fn insert_waveform(&mut self) {
        self.canvas.finish_wave(&mut self.editor);
        let center = self.canvas.view.visible().center();
        let center = match self.editor.grid {
            Some(step) => Point::new((center.x / step).round() * step, (center.y / step).round() * step),
            None => center,
        };
        self.editor.add_shapes("Insert Waveform", vec![diagcraft_wave::make_default_waveform_shape(center)]);
        self.set_tool(Tool::Pointer);
        self.status = Some(tr("Waveform inserted: double-click it to edit").into());
    }

    /// Puts the picture in `path` in the middle of the view, at 96 dots per inch but no larger than
    /// half the view.
    fn insert_picture(&mut self, path: &Path) {
        const LARGEST: u64 = 64 << 20;
        let read = std::fs::metadata(path)
            .map_err(|e| e.to_string())
            .and_then(|m| if m.len() > LARGEST { Err(tr("The picture is too large").to_owned()) } else { Ok(()) })
            .and_then(|()| std::fs::read(path).map_err(|e| e.to_string()));
        let view = self.canvas.view.visible();
        let shape = read.and_then(|bytes| {
            diagcraft_scene::picture::placed_picture(&bytes, view.size() * 0.5, view.center())
                .map_err(|why| tr(why).to_owned())
        });
        match shape {
            Ok(s) => {
                self.canvas.finish_wave(&mut self.editor);
                self.editor.add_shapes("Insert Picture", vec![s]);
                self.set_tool(Tool::Pointer);
            }
            Err(error) => self.files.tell_error(tr("Insert Picture"), error),
        }
    }

    /// Links the rows of a table file to the shapes they describe: the selected shapes, or every
    /// shape of the page when none is selected. The page remembers the table for Refresh.
    fn link_data(&mut self, path: &std::path::Path) {
        let table = match read_table_file(path, None) {
            Ok(table) => table,
            Err(error) => {
                self.files.tell_error(tr("Link Data to Shapes"), format!("{}: {error}", path.display()));
                return;
            }
        };
        let shown = path.to_string_lossy();
        let report = self.editor.link_data(&shown, table.sheet.as_deref(), &table.columns, &table.rows);
        self.status = Some(if report.shapes == 0 {
            trf("No row of {path} names a shape on this page", &[("path", &path.display().to_string())])
        } else {
            trf(
                "Linked {rows} rows to {shapes} shapes by \"{key}\" ({unmatched} rows matched no shape)",
                &[
                    ("rows", &report.matched_rows.to_string()),
                    ("shapes", &report.shapes.to_string()),
                    ("key", &report.key),
                    ("unmatched", &report.unmatched_rows.to_string()),
                ],
            )
        });
    }

    /// Reads the linked tables again into the shapes they were linked to.
    fn refresh_linked_data(&mut self) {
        let read = |link: &diagcraft_model::data::DataLink| {
            read_table_file(std::path::Path::new(&link.path), link.sheet.as_deref()).map(|t| (t.columns, t.rows))
        };
        match self.editor.refresh_linked_data(&read) {
            Ok(report) if report.links == 0 => {
                self.status = Some(tr("No data is linked to the shapes of this drawing").to_owned());
            }
            Ok(report) => {
                self.status = Some(trf(
                    "Refreshed linked data: {shapes} shapes changed",
                    &[("shapes", &report.shapes.to_string())],
                ));
            }
            Err(error) => self.files.tell_error(tr("Refresh Linked Data"), error.to_string()),
        }
    }

    /// Shows or hides the shown page's data graphics.
    fn toggle_data_graphics(&mut self) {
        let Some(mut graphics) = self.editor.page().map(|p| p.data_graphics.clone()) else { return };
        graphics.show = !graphics.show;
        self.editor.set_data_graphics(graphics);
    }

    /// Reads a WaveJSON file into the waveform the source panel shows (or a new one).
    fn import_wave(&mut self, path: &std::path::Path) {
        let read = std::fs::read(path).map_err(|e| e.to_string()).and_then(|bytes| {
            diagcraft_wave::parse_wave_json(&String::from_utf8_lossy(&bytes)).map_err(|e| e.to_string())
        });
        match read {
            Ok(d) => {
                let center = self.canvas.view.visible().center();
                self.wave_source.replace_or_place(&mut self.editor, &d, "Import WaveJSON", center);
                self.show_wave_source = true;
                self.status = Some(trf("Imported {path}", &[("path", &path.display().to_string())]));
            }
            Err(error) => self.files.tell_error(tr("Import WaveJSON"), format!("{}: {error}", path.display())),
        }
    }

    /// Writes the waveform the source panel shows as SVG.
    fn export_wave_svg(&mut self, path: &std::path::Path) {
        let Some(svg) = self.wave_source.svg(&self.editor) else {
            self.status = Some(tr("Export SVG: no waveform selected").into());
            return;
        };
        match craft::atomic::atomic_write(path, svg.as_bytes()) {
            Ok(()) => self.status = Some(format!("Exported {}", path.display())),
            Err(error) => self.files.tell_error(tr("Export Waveform as SVG"), format!("{}: {error}", path.display())),
        }
    }

    /// The WaveJSON Source panel.
    fn wave_source_panel(&mut self, ui: &mut Ui) {
        let editing = self.canvas.wave.as_ref().map(crate::waveedit::WaveEditing::id);
        let center = self.canvas.view.visible().center();
        match self.wave_source.panel(ui, &mut self.editor, editing, center) {
            Some(crate::wavesource::SourceAction::Status(text)) => self.status = Some(text),
            Some(crate::wavesource::SourceAction::Import) => self.files.ask_import_wave(),
            Some(crate::wavesource::SourceAction::ExportSvg) => self.files.ask_export_wave_svg(),
            None => {}
        }
    }

    /// The waveform bar or the menu asked for the source panel.
    fn take_source_request(&mut self) {
        if let Some(w) = self.canvas.wave.as_mut()
            && std::mem::take(&mut w.source_requested)
        {
            self.show_wave_source = true;
        }
    }

    /// Places net symbol `name` of the electronics library in the middle of the view.
    fn place_net_symbol(&mut self, name: &str) {
        self.place_symbol(&format!("electronics:{name}"), &serde_json::Map::new(), None);
    }

    fn toggle_line_jumps(&mut self) {
        let mut options = self.editor.router_options();
        options.jumps = !options.jumps;
        self.editor.set_router_options(options);
        // the scene draws the jumps: build it again
        self.canvas.invalidate_scene();
    }

    fn export_to(&mut self, path: &std::path::Path, settings: crate::export::Settings) {
        match crate::export::run(&self.editor, settings, path) {
            Ok(files) => {
                self.status = Some(match files.as_slice() {
                    [one] => trf("Exported {path}", &[("path", &one.display().to_string())]),
                    _ => {
                        let folder = path.parent().unwrap_or(path).display().to_string();
                        let args = [("count", files.len().to_string()), ("folder", folder)];
                        trf("Exported {count} files to {folder}", &args_of(&args))
                    }
                });
            }
            Err(error) => self.files.tell_error(tr("Export"), format!("{}: {error}", path.display())),
        }
    }

    /// Opens a VSDX stencil as a library of the Shapes panel (until the libraries reload).
    fn open_stencil(&mut self, path: &std::path::Path) {
        match diagcraft_vsdx::read::read_stencil_file(path) {
            Ok((masters, warnings)) => {
                let masters: Vec<diagcraft_library::StencilMaster> = masters
                    .into_iter()
                    .map(|m| diagcraft_library::StencilMaster {
                        name_u: m.name_u,
                        name: m.name,
                        prompt: m.prompt,
                        shapes: m.page.shapes,
                    })
                    .collect();
                let count = masters.len();
                let name = path.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                self.shapes.catalog.add_stencil(&name, masters);
                self.shapes.reloaded();
                self.show_shapes = true;
                let warnings = crate::docfile::warnings_note(&warnings);
                let args = [("name", name), ("count", count.to_string()), ("warnings", warnings)];
                self.status = Some(trf("Opened stencil {name}: {count} masters{warnings}", &args_of(&args)));
            }
            Err(error) => self.files.tell_error(tr("Open Stencil"), format!("{}: {error}", path.display())),
        }
    }

    /// Places library symbol `id` centred at `at` (the middle of the view when `None`).
    fn place_symbol(&mut self, id: &str, params: &serde_json::Map<String, serde_json::Value>, at: Option<Point>) {
        let catalog = &self.shapes.catalog;
        let Some(symbol) = catalog.find(id) else { return };
        let center = at.unwrap_or_else(|| self.canvas.view.visible().center());
        let center = match self.editor.grid {
            Some(step) => Point::new((center.x / step).round() * step, (center.y / step).round() * step),
            None => center,
        };
        let document = self.editor.session.document();
        match create_instances(catalog, symbol, document, self.editor.page_index(), center, params) {
            Ok(shapes) => {
                let name = symbol.name.clone();
                self.editor.add_shapes("Place Symbol", shapes);
                self.set_tool(Tool::Pointer);
                self.status = Some(trf("Placed {name}", &[("name", &name)]));
            }
            Err(error) => self.status = Some(format!("{id}: {error}")),
        }
    }

    /// Redraws the library symbols of the document in `style`, as one step.
    fn switch_symbol_style(&mut self, style: Style) {
        let catalog = &self.shapes.catalog;
        let label = match style {
            Style::Iec => "Symbol Style: IEC 60617",
            Style::Ansi => "Symbol Style: ANSI / IEEE 315",
        };
        let changed = self.editor.session.edit(label, |doc| switch_style(doc, catalog, style));
        self.status =
            Some(trf("{style}: {count} symbols redrawn", &[("style", tr(label)), ("count", &changed.to_string())]));
    }

    fn reload_libraries(&mut self) {
        let (catalog, errors) = load_catalog();
        self.shapes.catalog = catalog;
        self.shapes.reloaded();
        self.agents.libraries_changed();
        self.assistant.libraries_changed(load_catalog().0);
        if !errors.is_empty() {
            self.files.tell_error(tr("Reload Symbol Libraries"), errors.join("\n"));
        }
    }

    /// Offers the next copy an earlier run left; a recovered copy opens as an unsaved drawing.
    fn recover(&mut self, ui: &mut Ui) {
        match self.recovery.offer(ui) {
            Recovered::Nothing => {}
            Recovered::Open { document, entry } => {
                self.show_document(document, entry.meta.original.clone());
                self.editor.session.mark_unsaved();
                self.recovery.adopt(self.drawings.active_id(), &entry, self.editor.session.generation());
                self.status = Some(trf("Recovered {name}", &[("name", &entry.meta.name)]));
            }
            Recovered::Failed(why) => self.files.tell_error(tr("Recover"), why),
        }
    }

    /// After the frame's edits: the scripts' event handlers, the app commands they left, their
    /// failures and their palette actions.
    fn pump_scripts(&mut self) {
        self.scripting.flush(&mut self.editor);
        for command in self.scripting.take_queued() {
            self.command(command);
        }
        if let Some(error) = self.scripting.take_errors().pop() {
            self.status =
                Some(trf("{title} failed: {message}", &[("title", &error.title), ("message", &error.message)]));
        }
        if let Some(actions) = self.scripting.changed_actions()
            && let Some(note) = self.palette.set_script_actions(actions).pop()
        {
            self.status = Some(note);
        }
    }

    fn set_tool(&mut self, tool: Tool) {
        if tool != self.tool {
            self.canvas.finish_wave(&mut self.editor);
            self.canvas.draft.clear();
            self.canvas.wire.clear();
            self.tool = tool;
        }
    }

    fn command(&mut self, command: DiagCommand) {
        // with a shape's text open, Bold, Italic and Underline format the selected characters
        let bit = match command {
            DiagCommand::Bold => Some(1),
            DiagCommand::Italic => Some(2),
            DiagCommand::Underline => Some(4),
            _ => None,
        };
        if let (Some(bit), Some(edit)) = (bit, self.canvas.text_edit.as_mut()) {
            edit.style = Some(bit);
            return;
        }
        if editor_command(&mut self.editor, command) {
            return;
        }
        let editor = &mut self.editor;
        match command {
            DiagCommand::New => {
                self.show_document(Document::default(), None);
                self.status = Some(tr("New drawing").into());
            }
            DiagCommand::Open => self.files.ask_open(),
            DiagCommand::CloseDrawing => self.close_guarded(),
            DiagCommand::NextDrawing => self.cycle_drawing(1),
            DiagCommand::PreviousDrawing => self.cycle_drawing(-1),
            DiagCommand::Save => self.save(After::Nothing),
            DiagCommand::SaveAs => self.files.ask_save_as(After::Nothing),
            DiagCommand::SaveAsTemplate => self.files.ask_save_template(),
            DiagCommand::SaveAsStencil => {
                self.stencil_from = None;
                let name = editor.page().map_or_else(String::new, |p| p.name.clone());
                self.files.ask_save_stencil(&name);
            }
            DiagCommand::AddToMyShapes => {
                let shapes = editor.page().map(|p| diagcraft_engine::edit::copy_shapes(p, &editor.selection()));
                if let Some(shapes) = shapes.filter(|s| !s.is_empty()) {
                    self.show_shapes = true;
                    self.shapes.ask_add(shapes);
                }
            }
            DiagCommand::Export => self.export.asking = true,
            DiagCommand::Find => self.find.open_find(),
            DiagCommand::Replace => self.find.open_replace(),
            DiagCommand::PageSetup => {
                if let Some(page) = self.editor.page() {
                    self.page_setup.open(page);
                }
            }
            DiagCommand::Print => self.printing.open(&self.editor, false),
            DiagCommand::PrintPreview => self.printing.open(&self.editor, true),
            DiagCommand::FormatPainter => match editor.selection().as_slice() {
                [source] => {
                    self.painter = Some(*source);
                    self.status = Some(tr("Format Painter: select the shapes to format").into());
                }
                _ => self.status = Some(tr("Format Painter: select one shape to copy its format").into()),
            },
            DiagCommand::Grid => self.show_grid = !self.show_grid,
            DiagCommand::AutoConnect => self.auto_connect = !self.auto_connect,
            DiagCommand::Rulers => self.show_rulers = !self.show_rulers,
            DiagCommand::Inspector => self.show_inspector = !self.show_inspector,
            DiagCommand::ShapesPanel => self.show_shapes = !self.show_shapes,
            DiagCommand::SymbolStyleIec => self.switch_symbol_style(Style::Iec),
            command if theme_of(command).is_some() => {
                if let Some(theme) = theme_of(command) {
                    self.editor.apply_theme(&theme);
                }
            }
            command if quick_style_of(command).is_some() => {
                if let Some(style) = quick_style_of(command) {
                    self.editor.apply_quick_style(style);
                }
            }
            DiagCommand::SymbolStyleAnsi => self.switch_symbol_style(Style::Ansi),
            DiagCommand::ImportKicad => self.files.ask_import_kicad(),
            DiagCommand::OpenStencil => self.files.ask_open_stencil(),
            DiagCommand::ReloadLibraries => self.reload_libraries(),
            DiagCommand::ScriptConsole => self.show_console = !self.show_console,
            DiagCommand::AssistantPanel => self.show_assistant = !self.show_assistant,
            DiagCommand::AgentAccess => {
                let on = !self.agents.own_consent();
                self.status = Some(self.agents.set_own_consent(on));
            }
            DiagCommand::RunScript => self.files.ask_run_script(),
            DiagCommand::About => self.about = Some(crate::about::About::new()),
            DiagCommand::UserManual => {
                if let Err(error) = crate::manual::open() {
                    self.status = Some(error);
                }
            }
            DiagCommand::ReloadScripts => {
                let failed = self.scripting.autoload(&mut self.editor);
                self.status = Some(match failed {
                    0 => tr("Startup scripts reloaded").to_owned(),
                    n => {
                        trf("{failed} startup script(s) failed: see the Script Console", &[("failed", &n.to_string())])
                    }
                });
            }
            DiagCommand::Palette => self.palette.open = true,
            DiagCommand::Annotate => self.status = Some(crate::schematic::annotate_document(editor, true)),
            DiagCommand::AnnotateAll => self.status = Some(crate::schematic::annotate_document(editor, false)),
            DiagCommand::Erc => {
                self.status = Some(self.schematic.run_erc(&self.editor));
                self.show_schematic = true;
            }
            DiagCommand::SchematicPanel => self.show_schematic = !self.show_schematic,
            DiagCommand::CleanUpJunctions => self.status = Some(crate::schematic::clean_up_junctions(editor)),
            DiagCommand::LineJumps => self.toggle_line_jumps(),
            DiagCommand::PlaceNetLabel => self.place_net_symbol("net_label"),
            DiagCommand::PlaceGround => self.place_net_symbol("ground"),
            DiagCommand::PlaceVcc => self.place_net_symbol("vcc"),
            DiagCommand::PlaceNoConnect => self.place_net_symbol("no_connect"),
            DiagCommand::PlaceBusEntry => self.place_net_symbol("bus_entry"),
            DiagCommand::PlaceJunction => self.place_net_symbol("junction"),
            DiagCommand::NetlistKicad => self.files.ask_netlist(crate::schematic::NetFormat::Kicad),
            DiagCommand::NetlistSpice => self.files.ask_netlist(crate::schematic::NetFormat::Spice),
            DiagCommand::NetlistCsv => self.files.ask_netlist(crate::schematic::NetFormat::Csv),
            DiagCommand::ExportBom => self.files.ask_netlist(crate::schematic::NetFormat::Bom),
            DiagCommand::InsertWaveform => self.insert_waveform(),
            DiagCommand::InsertPicture => self.files.ask_insert_picture(),
            DiagCommand::LinkData => self.files.ask_link_data(),
            DiagCommand::RefreshLinkedData => self.refresh_linked_data(),
            DiagCommand::DataGraphics => self.data_graphics.open(),
            DiagCommand::ShowDataGraphics => self.toggle_data_graphics(),
            DiagCommand::InsertContainer => {
                let view = self.canvas.view.visible();
                self.editor.insert_container(view.center(), Size::new(120.0, 80.0));
            }
            DiagCommand::InsertCallout => {
                if self.editor.insert_callout().is_none() {
                    self.status = Some(tr("Select one shape to add a callout to").into());
                }
            }
            DiagCommand::WaveSource => self.show_wave_source = !self.show_wave_source,
            DiagCommand::ToggleRibbon => {
                self.ui_prefs.ribbon_minimised = !self.ui_prefs.ribbon_minimised;
                self.save_prefs();
            }
            DiagCommand::ClassicToolbars => {
                self.ui_prefs.classic_toolbars = !self.ui_prefs.classic_toolbars;
                self.save_prefs();
            }
            DiagCommand::ZoomActualSize => self.canvas.zoom(&self.editor, Zoom::ActualSize, POINTS_PER_MM),
            DiagCommand::ZoomPageWidth => self.canvas.zoom(&self.editor, Zoom::PageWidth, POINTS_PER_MM),
            DiagCommand::ZoomToSelection => self.canvas.zoom(&self.editor, Zoom::Selection, POINTS_PER_MM),
            DiagCommand::SnapToShapes => {
                self.ui_prefs.snap_shapes = !self.ui_prefs.snap_shapes;
                self.editor.snap_shapes = self.ui_prefs.snap_shapes;
                self.save_prefs();
            }
            command if GRID_SPACINGS.iter().any(|(c, _)| *c == command) => {
                let step = GRID_SPACINGS.iter().find(|(c, _)| *c == command).map_or(5.0, |(_, s)| *s);
                self.ui_prefs.grid_step = step;
                self.editor.grid = self.snap.then_some(step);
                self.show_grid = true;
                self.save_prefs();
            }
            DiagCommand::SnapToGrid => {
                self.snap = !self.snap;
                editor.grid = self.snap.then_some(self.ui_prefs.grid_step);
            }
            _ => {}
        }
    }

    fn edit_command(&mut self, ctx: &Context, command: EditCommands) {
        match command {
            EditCommands::Cut | EditCommands::Copy => {
                let shapes = self.editor.copy_selection(command == EditCommands::Cut, signature);
                if shapes.is_empty() {
                    return;
                }
                let bytes = clipboard::write(&shapes);
                // the shapes' text goes too, for other applications
                let text: Vec<&str> = shapes.iter().map(|s| s.text.trim()).filter(|t| !t.is_empty()).collect();
                let mut flavors = vec![Flavor::new(clipboard::MIME_TYPE, bytes.clone())];
                if !text.is_empty() {
                    flavors.push(Flavor::new(TEXT, text.join("\n").into_bytes()));
                }
                if self.system_clipboard().write(&flavors).is_err() {
                    // no system clipboard: the shapes still paste here
                    let _ = ClipboardHandle::of(ctx).offer(&[ClipItem::custom(clipboard::MIME_TYPE, bytes.clone())]);
                }
                self.clip = Some(bytes);
            }
            EditCommands::Paste => self.paste(),
            EditCommands::SelectAll => self.editor.select_all(),
            // junctions no wire needs any more go with the deleted wires
            EditCommands::Delete => self.editor.delete_selection_then(|page| {
                diagcraft_schematic::cleanup_junctions(page);
            }),
            _ => {}
        }
    }

    /// Pastes what was copied last: shapes (from DiagCraft, kept while nothing newer was copied),
    /// else picture files, a picture or text copied in another application.
    fn paste(&mut self) {
        let board = self.system_clipboard();
        let theirs = board.read(&[clipboard::MIME_TYPE, clipboard::LDIAGRAMS_MIME_TYPE]).ok().flatten();
        let ours_kept = board.holds_ours();
        let shapes = theirs.map(|flavor| flavor.data).or_else(|| self.clip.clone().filter(|_| ours_kept));
        if let Some(bytes) = shapes {
            self.paste_shapes(&bytes);
            return;
        }
        if self.paste_from_other_apps() {
            return;
        }
        match self.clip.clone() {
            Some(bytes) => self.paste_shapes(&bytes),
            None => self.status = Some(tr("Paste: the clipboard holds nothing DiagCraft pastes").into()),
        }
    }

    /// The system clipboard, opened on first use.
    fn system_clipboard(&mut self) -> &mut craft::platform::clipboard::Clipboard {
        self.system_clip.get_or_insert_with(|| {
            craft::platform::clipboard::Clipboard::new(craft::platform::clipboard::SystemClipboard::new())
        })
    }

    fn paste_shapes(&mut self, bytes: &[u8]) {
        match clipboard::read(bytes) {
            Ok(shapes) => {
                let signature = String::from_utf8_lossy(bytes).into_owned();
                self.editor.paste(shapes, &signature, None);
            }
            Err(error) => self.status = Some(trf("Paste: {error}", &[("error", &error.to_string())])),
        }
    }

    /// Copied picture files, a picture or text from another application, placed in the middle of
    /// the view; whether there was any.
    fn paste_from_other_apps(&mut self) -> bool {
        const LARGEST: u64 = 64 << 20;
        let view = self.canvas.view.visible();
        let room = view.size() * 0.5;
        let board = self.system_clipboard();
        let files = board.read_files().ok().flatten().unwrap_or_default();
        let image = board.read_image().ok().flatten();
        let text = board.read_text().ok().flatten();
        let mut pictures = Vec::new();
        for (n, path) in files.iter().enumerate() {
            let small = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= LARGEST);
            let Some(bytes) = small.then(|| std::fs::read(path).ok()).flatten() else { continue };
            let at = view.center()
                + diagcraft_model::kurbo::Vec2::splat(diagcraft_engine::ops::PASTE_STEP * pictures.len() as f64);
            if let Ok(s) = diagcraft_scene::picture::placed_picture(&bytes, room, at) {
                pictures.push(s);
            } else if n == 0 && files.len() == 1 {
                break; // one file that is no picture: its name may be pasted as text below
            }
        }
        if pictures.is_empty()
            && let Some(image) = image
            && let Some(png) = diagcraft_scene::picture::png_from_rgba(image.width, image.height, &image.rgba)
            && let Ok(s) = diagcraft_scene::picture::placed_picture(&png, room, view.center())
        {
            pictures.push(s);
        }
        if !pictures.is_empty() {
            self.canvas.finish_wave(&mut self.editor);
            self.editor.add_shapes("Paste Picture", pictures);
            self.set_tool(Tool::Pointer);
            return true;
        }
        let Some(text) = text else { return false };
        if self.editor.paste_text(&text, view.center()).is_none() {
            return false;
        }
        self.set_tool(Tool::Pointer);
        true
    }

    /// The Format Painter's second step: once other shapes are selected, they take the source's
    /// format.
    /// The checked and enabled states of the commands the toolbar, the status bar and the menus show.
    fn command_states(&self) -> CommandStates {
        let editor = &self.editor;
        let selected = editor.selection().len();
        let mut s = CommandStates::new();
        for tool in Tool::ALL {
            s.set(tool, CommandState::new().checked(self.tool == tool));
        }
        let toggles = [
            (DiagCommand::Grid, self.show_grid),
            (DiagCommand::Rulers, self.show_rulers),
            (DiagCommand::SnapToGrid, self.snap),
            (DiagCommand::SnapToShapes, editor.snap_shapes),
            (DiagCommand::GridSpacing1, self.ui_prefs.grid_step == 1.0),
            (DiagCommand::GridSpacing2, self.ui_prefs.grid_step == 2.0),
            (DiagCommand::GridSpacing5, self.ui_prefs.grid_step == 5.0),
            (DiagCommand::GridSpacing10, self.ui_prefs.grid_step == 10.0),
            (DiagCommand::Glue, editor.glue),
            (DiagCommand::AutoAnchors, editor.auto_anchors),
            (DiagCommand::AutoConnect, self.auto_connect),
            (DiagCommand::ShapesPanel, self.show_shapes),
            (DiagCommand::Inspector, self.show_inspector),
            (DiagCommand::SchematicPanel, self.show_schematic),
            (DiagCommand::WaveSource, self.show_wave_source),
            (DiagCommand::ScriptConsole, self.show_console),
            (DiagCommand::AssistantPanel, self.show_assistant),
            (DiagCommand::LineJumps, editor.router_options().jumps),
            (DiagCommand::BackgroundPage, editor.page().is_some_and(|p| p.background)),
            (DiagCommand::ShowDataGraphics, editor.page().is_some_and(|p| p.data_graphics.show)),
        ];
        for (command, on) in toggles {
            s.set(command, CommandState::new().checked(on));
        }
        let agents = CommandState::new().checked(self.agents.checked()).enabled(!self.agents.launcher_decides());
        s.set(DiagCommand::AgentAccess, agents);
        s.set(EditCommands::Undo, CommandState::new().enabled(editor.session.can_undo()));
        s.set(EditCommands::Redo, CommandState::new().enabled(editor.session.can_redo()));
        for command in [EditCommands::Cut, EditCommands::Copy, EditCommands::Delete] {
            s.set(command, CommandState::new().enabled(selected > 0));
        }
        s.set(DiagCommand::Group, CommandState::new().enabled(selected > 1));
        s.set(DiagCommand::InsertCallout, CommandState::new().enabled(selected == 1));
        s.set(DiagCommand::RefreshLinkedData, CommandState::new().enabled(editor.has_linked_data()));
        let shape_ops = selected > 1 && editor.can_shape_op();
        for command in SHAPE_OPS.map(|(c, _)| c) {
            s.set(command, CommandState::new().enabled(shape_ops));
        }
        let first = editor.selection().first().and_then(|id| editor.page().and_then(|p| p.shape(*id)));
        let checks = crate::formatbar::checks(first);
        if checks.is_empty() {
            for command in crate::formatbar::COMMANDS {
                s.set(command, CommandState::new().enabled(false));
            }
        }
        for (command, on) in checks {
            s.set(command, CommandState::new().checked(on));
        }
        for command in [
            DiagCommand::Duplicate,
            DiagCommand::Ungroup,
            DiagCommand::BringToFront,
            DiagCommand::BringForward,
            DiagCommand::SendBackward,
            DiagCommand::SendToBack,
            DiagCommand::RotateRight,
            DiagCommand::RotateLeft,
            DiagCommand::FlipHorizontal,
            DiagCommand::FlipVertical,
        ] {
            s.set(command, CommandState::new().enabled(selected > 0));
        }
        for command in [
            DiagCommand::AlignLeft,
            DiagCommand::AlignCenter,
            DiagCommand::AlignRight,
            DiagCommand::AlignTop,
            DiagCommand::AlignMiddle,
            DiagCommand::AlignBottom,
        ] {
            s.set(command, CommandState::new().enabled(selected > 1));
        }
        for command in [DiagCommand::DistributeHorizontally, DiagCommand::DistributeVertically] {
            s.set(command, CommandState::new().enabled(selected > 2));
        }
        let connectors = editor.page().map_or(0, |p| {
            editor.selection().iter().filter(|id| p.shape(**id).is_some_and(|s| s.is_connector())).count()
        });
        for command in [
            DiagCommand::ResetRoute,
            DiagCommand::RightAngleConnector,
            DiagCommand::StraightConnector,
            DiagCommand::CurvedConnector,
        ] {
            s.set(command, CommandState::new().enabled(connectors > 0));
        }
        let (pages, page) = (self.page_count(), editor.page_index());
        s.set(DiagCommand::DeletePage, CommandState::new().enabled(pages > 1));
        for command in [DiagCommand::MovePageLeft, DiagCommand::PreviousPage] {
            s.set(command, CommandState::new().enabled(page > 0));
        }
        for command in [DiagCommand::MovePageRight, DiagCommand::NextPage] {
            s.set(command, CommandState::new().enabled(page + 1 < pages));
        }
        for command in [DiagCommand::NextDrawing, DiagCommand::PreviousDrawing] {
            s.set(command, CommandState::new().enabled(self.drawings.count() > 1));
        }
        s.set(DiagCommand::ZoomToSelection, CommandState::new().enabled(selected > 0));
        s.set(DiagCommand::AddToMyShapes, CommandState::new().enabled(selected > 0));
        s.set(DiagCommand::FormatPainter, CommandState::new().enabled(selected == 1).checked(self.painter.is_some()));
        let style = document_style(editor.session.document());
        s.set(DiagCommand::SymbolStyleIec, CommandState::new().checked(style == Style::Iec));
        let theme = diagcraft_engine::themes::document_theme(editor.session.document());
        for (command, t) in THEMES {
            s.set(command, CommandState::new().checked(t == theme.name));
        }
        for (command, _) in QUICK_STYLES {
            s.set(command, CommandState::new().enabled(selected > 0));
        }
        s.set(DiagCommand::SymbolStyleAnsi, CommandState::new().checked(style == Style::Ansi));
        s.set(DiagCommand::ToggleRibbon, CommandState::new().checked(self.ui_prefs.ribbon_minimised));
        s.set(DiagCommand::ClassicToolbars, CommandState::new().checked(self.ui_prefs.classic_toolbars));
        translate_titles(&mut s);
        s
    }

    /// The side panels shown, by key, in the order they show.
    fn shown_sides(&self) -> Vec<&'static str> {
        [
            ("shapes", self.show_shapes),
            ("schematic", self.show_schematic),
            ("wavesource", self.show_wave_source),
            ("assistant", self.show_assistant),
            ("console", self.show_console),
            ("inspector", self.show_inspector),
        ]
        .into_iter()
        .filter_map(|(key, shown)| shown.then_some(key))
        .collect()
    }

    /// Shows the side panel `key` with `add` in it, at the width the user gave it as far as the
    /// panels shown with it leave room for the drawing; keeps the width the user drags its inner
    /// edge to.
    fn side(&mut self, ui: &mut Ui, key: &str, edge: Edge, scroll: bool, add: impl FnOnce(&mut Ui, &mut Self)) {
        let shown = self.shown_sides();
        let wanted: Vec<f32> =
            shown.iter().map(|k| self.ui_prefs.panel_widths.get(*k).copied().unwrap_or(SIDE_WIDTH)).collect();
        let fitted = crate::side::fit_widths(&wanted, ui.ctx().content_rect().width());
        let width = shown.iter().position(|k| *k == key).and_then(|at| fitted.get(at).copied()).unwrap_or(SIDE_WIDTH);
        let resized = crate::side::panel(ui, key, width, edge, scroll, |ui| add(ui, self));
        if let Some(width) = resized.width {
            self.ui_prefs.panel_widths.insert(key.to_owned(), width);
        }
        if resized.reset {
            self.ui_prefs.panel_widths.remove(key);
        }
        if resized.released
            && let Some(dir) = diagcraft_agents::settings_dir()
            && let Err(error) = crate::i18n::save(&dir, &self.ui_prefs)
        {
            self.status = Some(error);
        }
    }

    /// Shows the interface in `choice` ([`crate::i18n::AUTO`] or a language code) and keeps it.
    fn set_language(&mut self, choice: &str) {
        crate::i18n::apply(choice);
        self.ui_prefs.language = choice.to_owned();
        self.palette.language_changed();
        if let Some(fonts) = &mut self.fonts {
            fonts.language_changed();
        }
        self.save_prefs();
    }

    /// Writes the interface preferences.
    fn save_prefs(&mut self) {
        if let Some(dir) = diagcraft_agents::settings_dir()
            && let Err(error) = crate::i18n::save(&dir, &self.ui_prefs)
        {
            self.status = Some(error);
        }
    }

    /// Shows the ribbon in the toolbars' place.
    fn ribbon(&mut self, ui: &mut Ui) {
        let editor = &self.editor;
        let connectors = editor.page().map_or(0, |p| {
            editor.selection().iter().filter(|id| p.shape(**id).is_some_and(|s| s.is_connector())).count()
        });
        let fonts = self.fonts.get_or_insert_with(crate::formatbar::Fonts::default);
        let cx = crate::ribbon::Context {
            editor: &mut self.editor,
            fonts,
            wave: &mut self.canvas.wave,
            kept: crate::ribbon::TabId::from_key(&self.ui_prefs.ribbon_tab),
            minimised: &mut self.ui_prefs.ribbon_minimised,
            connectors,
        };
        let shown = crate::ribbon::show(ui, &mut self.ribbon, cx);
        self.take_source_request();
        if let Some(tab) = shown.picked_fixed {
            self.ui_prefs.ribbon_tab = tab.key().to_owned();
        }
        if shown.picked_fixed.is_some() || shown.minimised_changed {
            self.save_prefs();
        }
    }

    fn paint_format(&mut self) {
        let Some(source) = self.painter else { return };
        let selection = self.editor.selection();
        if selection.is_empty() || selection == [source] {
            return;
        }
        self.painter = None;
        self.editor.apply_format_from(source);
        self.status = Some(tr("Format applied").into());
    }
}

/// Gives every command whose label has a translation its translated title.
fn translate_titles(states: &mut CommandStates) {
    let sets = [DiagCommand::defs(), Tool::defs(), EditCommands::defs(), ViewCommands::defs()];
    for def in sets.into_iter().flatten().flatten() {
        let title = crate::i18n::tr_str(&def.label);
        if title != def.label {
            let state = states.remove(&def.command).unwrap_or_default();
            states.set(def.command, state.title(title));
        }
    }
}

/// `trf` arguments borrowed from owned values.
fn args_of<'a>(args: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
    args.iter().map(|(name, value)| (*name, value.as_str())).collect()
}

/// The clipboard signature of `shapes`: their payload.
/// Runs `command` when it only edits the document or the editor's settings (the commands a script
/// can trigger in the middle of its run); false for the commands of the app (dialogs, panels).
pub fn editor_command(editor: &mut Editor, command: DiagCommand) -> bool {
    let pages = editor.session.document().pages.len();
    let page = editor.page_index();
    match command {
        DiagCommand::Bold
        | DiagCommand::Italic
        | DiagCommand::Underline
        | DiagCommand::TextLeft
        | DiagCommand::TextCenter
        | DiagCommand::TextRight
        | DiagCommand::TextJustify
        | DiagCommand::TextTop
        | DiagCommand::TextMiddle
        | DiagCommand::TextBottom
        | DiagCommand::Bullets => {
            crate::formatbar::run(editor, command);
        }
        DiagCommand::Duplicate => {
            editor.duplicate_selection();
        }
        DiagCommand::Group => {
            editor.group_selection();
        }
        DiagCommand::Ungroup => {
            editor.ungroup_selection();
        }
        DiagCommand::LayoutTopToBottom => {
            editor.layout_selection(diagcraft_engine::layout::Direction::TopToBottom);
        }
        DiagCommand::LayoutLeftToRight => {
            editor.layout_selection(diagcraft_engine::layout::Direction::LeftToRight);
        }
        DiagCommand::Union
        | DiagCommand::Combine
        | DiagCommand::Fragment
        | DiagCommand::Intersect
        | DiagCommand::Subtract => {
            if let Some((_, op)) = SHAPE_OPS.into_iter().find(|(c, _)| *c == command) {
                editor.shape_op_selection(op);
            }
        }
        DiagCommand::BringToFront => editor.order_selection(ZOrder::BringToFront),
        DiagCommand::SendToBack => editor.order_selection(ZOrder::SendToBack),
        DiagCommand::BringForward => editor.order_selection(ZOrder::BringForward),
        DiagCommand::SendBackward => editor.order_selection(ZOrder::SendBackward),
        DiagCommand::AlignLeft => editor.align_selection(Align::Left, false),
        DiagCommand::AlignCenter => editor.align_selection(Align::Center, false),
        DiagCommand::AlignRight => editor.align_selection(Align::Right, false),
        DiagCommand::AlignTop => editor.align_selection(Align::Top, false),
        DiagCommand::AlignMiddle => editor.align_selection(Align::Middle, false),
        DiagCommand::AlignBottom => editor.align_selection(Align::Bottom, false),
        DiagCommand::DistributeHorizontally => editor.distribute_selection(Axis::Horizontal),
        DiagCommand::DistributeVertically => editor.distribute_selection(Axis::Vertical),
        DiagCommand::RotateRight => editor.rotate_selection(90.0),
        DiagCommand::RotateLeft => editor.rotate_selection(-90.0),
        DiagCommand::FlipHorizontal => editor.flip_selection(Axis::Horizontal),
        DiagCommand::FlipVertical => editor.flip_selection(Axis::Vertical),
        DiagCommand::InsertPage => editor.add_page(),
        DiagCommand::DuplicatePage => editor.duplicate_page(),
        DiagCommand::DeletePage => {
            editor.delete_page();
        }
        DiagCommand::BackgroundPage => {
            let on = editor.page().is_some_and(|p| p.background);
            editor.set_background_page(!on);
        }
        DiagCommand::MovePageLeft if page > 0 => editor.move_page(page, page - 1),
        DiagCommand::MovePageRight if page + 1 < pages => editor.move_page(page, page + 1),
        DiagCommand::PreviousPage if page > 0 => editor.set_page(page - 1),
        DiagCommand::NextPage if page + 1 < pages => editor.set_page(page + 1),
        DiagCommand::Glue => editor.glue = !editor.glue,
        DiagCommand::AutoAnchors => editor.auto_anchors = !editor.auto_anchors,
        DiagCommand::ResetRoute => {
            editor.reset_route();
        }
        DiagCommand::RightAngleConnector => editor.set_route_style("orthogonal"),
        DiagCommand::StraightConnector => editor.set_route_style("straight"),
        DiagCommand::CurvedConnector => editor.set_route_style("curved"),
        _ => return false,
    }
    true
}

/// Commands that show or hide parts of the window: they run while the assistant edits.
fn is_view_command(command: DiagCommand) -> bool {
    use DiagCommand::*;
    matches!(
        command,
        Grid | Rulers
            | Inspector
            | ShapesPanel
            | SchematicPanel
            | WaveSource
            | ScriptConsole
            | AssistantPanel
            | Palette
            | UserManual
            | About
    )
}

/// The Data Graphics dialogs over the shown page; a change is applied as one step.
fn show_data_graphics(ui: &mut Ui, app: &mut DiagCraft) {
    let shown_page = app.editor.page();
    let graphics = shown_page.map(|p| p.data_graphics.clone()).unwrap_or_default();
    let fields = shown_page.map(crate::datagraphics::page_fields).unwrap_or_default();
    if let Some(changed) = app.data_graphics.show(ui, &graphics, &fields) {
        app.editor.set_data_graphics(changed);
    }
}

/// Reads a table file (the workbook sheet `sheet`, else its first): its columns, rows and the
/// sheet read.
fn read_table_file(path: &std::path::Path, sheet: Option<&str>) -> Result<diagcraft_io::table::Table, String> {
    const LARGEST: u64 = 64 << 20;
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    std::fs::metadata(path)
        .map_err(|e| e.to_string())
        .and_then(|m| if m.len() > LARGEST { Err(tr("The file is too large").to_owned()) } else { Ok(()) })
        .and_then(|()| std::fs::read(path).map_err(|e| e.to_string()))
        .and_then(|bytes| diagcraft_io::table::read_table_sheet(&bytes, &extension, sheet).map_err(|e| e.to_string()))
}

fn signature(shapes: &[Shape]) -> String {
    String::from_utf8_lossy(&clipboard::write(shapes)).into_owned()
}

/// The built-in libraries and the user's, with the problems met loading them.
pub(crate) fn load_catalog() -> (Catalog, Vec<String>) {
    let (catalog, errors) = Catalog::load_default();
    for error in &errors {
        log::warn!("symbol libraries: {error}");
    }
    (catalog, errors)
}

fn editor_over(document: Document, grid: Option<f64>) -> Editor {
    let mut editor = Editor::new(Session::new(document));
    editor.grid = grid;
    editor.auto_anchors = true;
    editor
}

impl ShellApp for DiagCraft {
    fn frame_input(&mut self) -> FrameInput {
        let states = self.command_states();
        if *self.states != states {
            self.states.edit(|s| *s = states);
        }
        FrameInput::new(self.env.clone()).commands(CommandInput::new().states(&self.states))
    }

    fn logic(&mut self, ctx: &Context) {
        self.files.pump(ctx);
        for step in self.files.take_answers() {
            self.answer(step);
        }
        if !self.editor.session.is_previewing() {
            let shown = Autosaved {
                id: self.drawings.active_id(),
                document: self.editor.session.document(),
                revision: self.editor.session.generation(),
                dirty: self.modified(),
                name: self.files.display_name(),
                original: self.files.path.as_deref(),
            };
            let parked = self.drawings.others().map(|(_, p)| Autosaved {
                id: p.id,
                document: p.editor.session.document(),
                revision: p.editor.session.generation(),
                dirty: p.modified(),
                name: crate::drawings::display_name(p.path.as_deref()),
                original: p.path.as_deref(),
            });
            let drawings: Vec<Autosaved<'_>> = std::iter::once(shown).chain(parked).collect();
            if let Some(failed) = self.recovery.tick(Instant::now(), &drawings) {
                self.status = Some(failed);
            }
        }
        if let Some(deadline) = self.recovery.deadline() {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }
        if let Some(status) = self.assistant.pump(ctx, &mut self.editor, &self.agents) {
            self.status = Some(status);
        }
        if !self.assistant.busy() {
            if !self.editor.session.is_previewing()
                && let Some(id) = self.palette.pressed_script_key(ctx)
            {
                self.scripting.run_action(&mut self.editor, &id);
            }
            self.pump_scripts();
        }
        let busy = if self.assistant.busy() {
            Some("the Assistant is changing the drawing")
        } else if self.editor.session.is_previewing() {
            Some("an edit is under way in the window")
        } else {
            None
        };
        if let Some(status) = self.agents.frame(ctx, &mut self.editor, busy) {
            self.status = Some(status);
        }
        self.take_dropped(ctx);
        if std::mem::take(&mut self.close_now) {
            WindowHost::of(ctx).act(ViewportId::ROOT, WindowAction::Close);
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let title = self.window_title();
        let classic = self.ui_prefs.classic_toolbars;
        AppShell::new(WindowKey::main())
            .window_title(title)
            .title_bar(
                |_| None,
                |ui, _, app: &mut DiagCraft| match title_bar(ui, app) {
                    Some(MenuPick::Language(choice)) => app.set_language(&choice),
                    Some(MenuPick::Recent(path)) => app.open(path),
                    Some(MenuPick::Template(pick)) => app.new_from_pick(pick),
                    Some(MenuPick::BackPage(back)) => app.editor.set_back_page(back),
                    None => {}
                },
            )
            .status(true, |_| None, |ui, _, app: &mut DiagCraft| status_bar(ui, app))
            .top(
                Slot::new("ribbon").visible(!classic).size(SlotSize::Content),
                |_| None,
                |ui, _, app: &mut DiagCraft| app.ribbon(ui),
            )
            .top(
                Slot::new("toolbar").visible(classic),
                |_| None,
                |ui, _, _: &mut DiagCraft| crate::toolbar::main_toolbar(ui),
            )
            .top(
                Slot::new("format").visible(classic),
                |_| None,
                |ui, _, app: &mut DiagCraft| {
                    // the waveform bar takes the format bar's place while a waveform is edited
                    if app.canvas.wave.is_some() {
                        crate::waveedit::toolbar(ui, &mut app.editor, &mut app.canvas.wave);
                        app.take_source_request();
                        return;
                    }
                    let fonts = app.fonts.get_or_insert_with(crate::formatbar::Fonts::default);
                    crate::formatbar::show(ui, &mut app.editor, fonts);
                },
            )
            .top(
                Slot::new("drawings").visible(self.drawings.count() > 1).size(SlotSize::Content),
                |_| None,
                |ui, _, app: &mut DiagCraft| drawing_tabs(ui, app),
            )
            .bottom(Slot::new("pages"), |_| None, |ui, _, app: &mut DiagCraft| page_tabs(ui, app))
            .start(
                Slot::new("shapes").visible(self.show_shapes).size(SlotSize::Content),
                |_| None,
                |ui, _, app: &mut DiagCraft| {
                    app.side(ui, "shapes", Edge::Start, false, |ui, app| {
                        app.shapes.style = document_style(app.editor.session.document());
                        match app.shapes.show(ui) {
                            Some(ShapesAction::Place { id, params }) => app.place_symbol(&id, &params, None),
                            Some(ShapesAction::MyShapesChanged { status, reveal }) => {
                                app.reload_libraries();
                                if let Some(id) = reveal {
                                    app.shapes.reveal(&id);
                                }
                                app.status = Some(status);
                            }
                            Some(ShapesAction::Failed(why)) => app.files.tell_error(tr("My Shapes"), why),
                            Some(ShapesAction::SaveStencil { library, name }) => {
                                app.stencil_from = Some(library);
                                app.files.ask_save_stencil(&name);
                            }
                            None => {}
                        }
                    });
                },
            )
            .end(
                Slot::new("schematic").visible(self.show_schematic).size(SlotSize::Content),
                |_| None,
                |ui, _, app: &mut DiagCraft| {
                    app.side(ui, "schematic", Edge::End, false, |ui, app| app.schematic.panel(ui, &mut app.editor));
                },
            )
            .end(
                Slot::new("wavesource").visible(self.show_wave_source).size(SlotSize::Content),
                |_| None,
                |ui, _, app: &mut DiagCraft| {
                    app.side(ui, "wavesource", Edge::End, false, |ui, app| app.wave_source_panel(ui))
                },
            )
            .end(
                Slot::new("assistant").visible(self.show_assistant).size(SlotSize::Content),
                |_| None,
                |ui, _, app: &mut DiagCraft| {
                    app.side(ui, "assistant", Edge::End, false, |ui, app| {
                        let (allowed, can_allow) = (app.agents.allowed(), !app.agents.launcher_decides());
                        if app.assistant.panel(ui, &mut app.editor, allowed, can_allow) {
                            app.status = Some(app.agents.set_own_consent(true));
                        }
                    });
                },
            )
            .end(
                Slot::new("console").visible(self.show_console).size(SlotSize::Content),
                |_| None,
                |ui, _, app: &mut DiagCraft| {
                    app.side(ui, "console", Edge::End, false, |ui, app| {
                        let runs = !app.assistant.busy();
                        let action = app.scripting.panel(ui, &mut app.editor, runs);
                        if action == Some(crate::scripting::ConsoleAction::RunFile) {
                            app.files.ask_run_script();
                        }
                    });
                },
            )
            .end(
                Slot::new("inspector").visible(self.show_inspector).size(SlotSize::Content),
                |_| None,
                |ui, _, app: &mut DiagCraft| {
                    app.side(ui, "inspector", Edge::End, false, |ui, app| {
                        inspector::show(ui, &mut app.editor, &app.shapes.catalog, &mut app.rename_page);
                    });
                },
            )
            .body_label(tr("Diagram"))
            .body(body)
            .show(ui, self);
    }

    /// Commands fired after the body took its own (the status bar's toggles, drawn after the body).
    fn output(&mut self, output: FrameOutput) {
        for fired in output.fired {
            if fired.phase != FirePhase::Press {
                continue;
            }
            if let Some(command) = DiagCommand::from_ref(&fired.command) {
                self.command(command);
            } else if let Some(tool) = Tool::from_ref(&fired.command) {
                self.set_tool(tool);
            }
        }
    }

    fn close_requested(&mut self) -> CloseDecision {
        self.assistant.abort(&mut self.editor);
        // each drawing with unsaved changes is shown and asked about in turn
        if self.modified() || self.drawings.first_modified().is_some() {
            if !self.files.is_open() {
                if !self.modified()
                    && let Some(index) = self.drawings.first_modified()
                {
                    self.show_drawing(index);
                }
                self.files.ask_unsaved(After::CloseWindow);
            }
            return CloseDecision::Hold;
        }
        let ids: Vec<u64> =
            std::iter::once(self.drawings.active_id()).chain(self.drawings.others().map(|(_, p)| p.id)).collect();
        for id in ids {
            self.recovery.forget(id);
        }
        self.assistant.close(&mut self.editor);
        self.agents.close();
        CloseDecision::Close
    }
}

/// A pick in the title bar's menus that no command carries.
enum MenuPick {
    /// A language in View > Language: [`crate::i18n::AUTO`] or a code.
    Language(String),
    /// A drawing in File > Open Recent.
    Recent(PathBuf),
    /// A template in File > New from Template.
    Template(TemplatePick),
    /// A background in Page > Background: a page index, or none.
    BackPage(Option<usize>),
}

/// A template picked in File > New from Template.
#[derive(Clone, Debug, PartialEq)]
enum TemplatePick {
    /// A built-in template by id.
    Builtin(&'static str),
    /// A drawing in the templates folder.
    User(PathBuf),
}

/// The title bar with the menus; what was picked in them that no command carries.
fn title_bar(ui: &mut Ui, app: &DiagCraft) -> Option<MenuPick> {
    let picked = std::cell::RefCell::new(None);
    let name = app.files.display_name();
    let title = if app.modified() { Title::unsaved(name) } else { Title::new(name) };
    let editor = &app.editor;
    let selected = editor.selection().len();
    let connectors = editor
        .page()
        .map_or(0, |p| editor.selection().iter().filter(|id| p.shape(**id).is_some_and(|s| s.is_connector())).count());
    let pages = app.page_count();
    let page = editor.page_index();
    TitleBar::new().show_titled(
        ui,
        title,
        |ui, _| {
            let titles = vec![
                MenuTitle::new(tr("&File"), |ui| {
                    for command in crate::ribbon::FILE_COMMANDS {
                        MenuItem::command(command).show(ui);
                        if command == DiagCommand::New
                            && let Some(pick) = template_menu(ui)
                        {
                            *picked.borrow_mut() = Some(MenuPick::Template(pick));
                        }
                        if command == DiagCommand::Open
                            && let Some(path) = recent_menu(ui, &app.ui_prefs.recent)
                        {
                            *picked.borrow_mut() = Some(MenuPick::Recent(path));
                        }
                    }
                }),
                MenuTitle::new(tr("&Edit"), |ui| {
                    MenuItem::command(EditCommands::Undo).label(tr("Undo")).enabled(editor.session.can_undo()).show(ui);
                    MenuItem::command(EditCommands::Redo).label(tr("Redo")).enabled(editor.session.can_redo()).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(EditCommands::Cut).enabled(selected > 0).show(ui);
                    MenuItem::command(EditCommands::Copy).enabled(selected > 0).show(ui);
                    MenuItem::command(EditCommands::Paste).show(ui);
                    MenuItem::command(DiagCommand::Duplicate).enabled(selected > 0).show(ui);
                    MenuItem::command(EditCommands::Delete).enabled(selected > 0).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(EditCommands::SelectAll).show(ui);
                    MenuItem::command(DiagCommand::Find).show(ui);
                    MenuItem::command(DiagCommand::Replace).show(ui);
                    MenuItem::command(DiagCommand::FormatPainter)
                        .enabled(selected == 1)
                        .check(app.painter.is_some())
                        .show(ui);
                }),
                MenuTitle::new(tr("&Arrange"), |ui| {
                    MenuItem::command(DiagCommand::Group).enabled(selected > 1).show(ui);
                    MenuItem::command(DiagCommand::Ungroup).enabled(selected > 0).show(ui);
                    Divider::horizontal().show(ui);
                    for command in [DiagCommand::LayoutTopToBottom, DiagCommand::LayoutLeftToRight] {
                        MenuItem::command(command).show(ui);
                    }
                    Divider::horizontal().show(ui);
                    let shape_ops = selected > 1 && app.editor.can_shape_op();
                    for (command, _) in SHAPE_OPS {
                        MenuItem::command(command).enabled(shape_ops).show(ui);
                    }
                    Divider::horizontal().show(ui);
                    for command in [
                        DiagCommand::BringToFront,
                        DiagCommand::BringForward,
                        DiagCommand::SendBackward,
                        DiagCommand::SendToBack,
                    ] {
                        MenuItem::command(command).enabled(selected > 0).show(ui);
                    }
                    Divider::horizontal().show(ui);
                    for command in [
                        DiagCommand::AlignLeft,
                        DiagCommand::AlignCenter,
                        DiagCommand::AlignRight,
                        DiagCommand::AlignTop,
                        DiagCommand::AlignMiddle,
                        DiagCommand::AlignBottom,
                    ] {
                        MenuItem::command(command).enabled(selected > 1).show(ui);
                    }
                    for command in [DiagCommand::DistributeHorizontally, DiagCommand::DistributeVertically] {
                        MenuItem::command(command).enabled(selected > 2).show(ui);
                    }
                    Divider::horizontal().show(ui);
                    for command in [
                        DiagCommand::RotateRight,
                        DiagCommand::RotateLeft,
                        DiagCommand::FlipHorizontal,
                        DiagCommand::FlipVertical,
                    ] {
                        MenuItem::command(command).enabled(selected > 0).show(ui);
                    }
                    Divider::horizontal().show(ui);
                    for command in [
                        DiagCommand::ResetRoute,
                        DiagCommand::RightAngleConnector,
                        DiagCommand::StraightConnector,
                        DiagCommand::CurvedConnector,
                    ] {
                        MenuItem::command(command).enabled(connectors > 0).show(ui);
                    }
                }),
                MenuTitle::new(tr("&Page"), |ui| {
                    MenuItem::command(DiagCommand::InsertPage).show(ui);
                    MenuItem::command(DiagCommand::PageSetup).show(ui);
                    MenuItem::command(DiagCommand::DuplicatePage).show(ui);
                    MenuItem::command(DiagCommand::DeletePage).enabled(pages > 1).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::BackgroundPage)
                        .check(editor.page().is_some_and(|p| p.background))
                        .show(ui);
                    if let Some(back) = back_page_menu(ui, editor.session.document(), page) {
                        *picked.borrow_mut() = Some(MenuPick::BackPage(back));
                    }
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::MovePageLeft).enabled(page > 0).show(ui);
                    MenuItem::command(DiagCommand::MovePageRight).enabled(page + 1 < pages).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::PreviousPage).enabled(page > 0).show(ui);
                    MenuItem::command(DiagCommand::NextPage).enabled(page + 1 < pages).show(ui);
                }),
                MenuTitle::new(tr("F&ormat"), |ui| {
                    for (n, command) in crate::formatbar::COMMANDS.into_iter().enumerate() {
                        if n == 3 || n == 7 || n == 10 {
                            Divider::horizontal().show(ui);
                        }
                        MenuItem::command(command).enabled(selected > 0).show(ui);
                    }
                }),
                MenuTitle::new(tr("&View"), |ui| {
                    // The canvas's own commands are scoped: their rows take the translated label here.
                    for (command, label) in [
                        (ViewCommands::FitOnScreen, tr("Fit on Screen")),
                        (ViewCommands::ZoomIn, tr("Zoom In")),
                        (ViewCommands::ZoomOut, tr("Zoom Out")),
                    ] {
                        MenuItem::command(command).label(label).show(ui);
                    }
                    for command in
                        [DiagCommand::ZoomActualSize, DiagCommand::ZoomPageWidth, DiagCommand::ZoomToSelection]
                    {
                        MenuItem::command(command).show(ui);
                    }
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::Rulers).check(app.show_rulers).show(ui);
                    MenuItem::command(DiagCommand::Grid).check(app.show_grid).show(ui);
                    Menu::submenu_row(ui, tr("Grid Spacing"), |ui, _| {
                        for (command, _) in GRID_SPACINGS {
                            MenuItem::command(command).show(ui);
                        }
                    });
                    MenuItem::command(DiagCommand::SnapToGrid).check(app.snap).show(ui);
                    MenuItem::command(DiagCommand::SnapToShapes).show(ui);
                    MenuItem::command(DiagCommand::Glue).check(app.editor.glue).show(ui);
                    MenuItem::command(DiagCommand::AutoAnchors).check(app.editor.auto_anchors).show(ui);
                    MenuItem::command(DiagCommand::AutoConnect).check(app.auto_connect).show(ui);
                    MenuItem::command(DiagCommand::ShapesPanel).check(app.show_shapes).show(ui);
                    MenuItem::command(DiagCommand::Inspector).check(app.show_inspector).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::AssistantPanel).check(app.show_assistant).show(ui);
                    MenuItem::command(DiagCommand::Palette).show(ui);
                    MenuItem::command(DiagCommand::ToggleRibbon).show(ui);
                    MenuItem::command(DiagCommand::ClassicToolbars).show(ui);
                    Divider::horizontal().show(ui);
                    if let Some(choice) = language_menu(ui, &app.ui_prefs.language) {
                        *picked.borrow_mut() = Some(MenuPick::Language(choice));
                    }
                }),
                MenuTitle::new(tr("&Tools"), |ui| {
                    for tool in Tool::ALL {
                        MenuItem::command(tool).check(app.tool == tool).show(ui);
                    }
                    MenuItem::command(DiagCommand::InsertPicture).show(ui);
                    MenuItem::command(DiagCommand::LinkData).show(ui);
                    MenuItem::command(DiagCommand::RefreshLinkedData).enabled(editor.has_linked_data()).show(ui);
                    MenuItem::command(DiagCommand::DataGraphics).show(ui);
                    let shown = editor.page().is_some_and(|p| p.data_graphics.show);
                    MenuItem::command(DiagCommand::ShowDataGraphics).check(shown).show(ui);
                    MenuItem::command(DiagCommand::InsertContainer).show(ui);
                    MenuItem::command(DiagCommand::InsertCallout).enabled(selected == 1).show(ui);
                    Divider::horizontal().show(ui);
                    let style = document_style(editor.session.document());
                    MenuItem::command(DiagCommand::SymbolStyleIec).check(style == Style::Iec).show(ui);
                    MenuItem::command(DiagCommand::SymbolStyleAnsi).check(style == Style::Ansi).show(ui);
                    MenuItem::command(DiagCommand::ImportKicad).show(ui);
                    MenuItem::command(DiagCommand::OpenStencil).show(ui);
                    MenuItem::command(DiagCommand::AddToMyShapes).enabled(selected > 0).show(ui);
                    MenuItem::command(DiagCommand::ReloadLibraries).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::ScriptConsole).check(app.show_console).show(ui);
                    MenuItem::command(DiagCommand::RunScript).show(ui);
                    MenuItem::command(DiagCommand::ReloadScripts).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::AgentAccess)
                        .check(app.agents.checked())
                        .enabled(!app.agents.launcher_decides())
                        .show(ui);
                }),
                MenuTitle::new(tr("&Schematic"), |ui| {
                    MenuItem::command(Tool::Wire).check(app.tool == Tool::Wire).show(ui);
                    MenuItem::command(Tool::Bus).check(app.tool == Tool::Bus).show(ui);
                    Divider::horizontal().show(ui);
                    for command in [
                        DiagCommand::PlaceNetLabel,
                        DiagCommand::PlaceGround,
                        DiagCommand::PlaceVcc,
                        DiagCommand::PlaceNoConnect,
                        DiagCommand::PlaceBusEntry,
                        DiagCommand::PlaceJunction,
                    ] {
                        MenuItem::command(command).show(ui);
                    }
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::Annotate).show(ui);
                    MenuItem::command(DiagCommand::AnnotateAll).show(ui);
                    MenuItem::command(DiagCommand::Erc).show(ui);
                    MenuItem::command(DiagCommand::CleanUpJunctions).show(ui);
                    MenuItem::command(DiagCommand::LineJumps).check(editor.router_options().jumps).show(ui);
                    MenuItem::command(DiagCommand::SchematicPanel).check(app.show_schematic).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::InsertWaveform).show(ui);
                    MenuItem::command(DiagCommand::WaveSource).check(app.show_wave_source).show(ui);
                    Divider::horizontal().show(ui);
                    for command in [
                        DiagCommand::NetlistKicad,
                        DiagCommand::NetlistSpice,
                        DiagCommand::NetlistCsv,
                        DiagCommand::ExportBom,
                    ] {
                        MenuItem::command(command).show(ui);
                    }
                }),
                MenuTitle::new(tr("&Help"), |ui| {
                    MenuItem::command(DiagCommand::UserManual).show(ui);
                    MenuItem::command(DiagCommand::Palette).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(DiagCommand::About).show(ui);
                }),
            ];
            MenuBar::new(tr("Main menu"), titles).show(ui);
            if !app.ui_prefs.classic_toolbars {
                // the quick access bar: what the toolbar's first buttons were
                let quick = vec![
                    BarItem::new(DiagCommand::Save),
                    BarItem::new(EditCommands::Undo),
                    BarItem::new(EditCommands::Redo),
                ];
                let _ = BarItems::new(quick).show(ui);
            }
        },
        |_, _| {},
    );
    picked.into_inner()
}

/// The Open Recent submenu: the recent drawings by name, numbered, with their folder.
/// The File > New from Template submenu: the built-in templates, then the user's (the drawings in
/// the templates folder); the one picked.
fn template_menu(ui: &mut Ui) -> Option<TemplatePick> {
    let mut picked = None;
    Menu::submenu_row(ui, tr("New from Template"), |ui, _| {
        for t in diagcraft_ops::templates::TEMPLATES {
            if MenuItem::new(tr(t.name)).show(ui).ran {
                picked = Some(TemplatePick::Builtin(t.id));
            }
        }
        let mine = crate::files::user_templates();
        if !mine.is_empty() {
            Divider::horizontal().show(ui);
        }
        for (name, path) in mine {
            if MenuItem::new(name).show(ui).ran {
                picked = Some(TemplatePick::User(path));
            }
        }
    });
    picked
}

/// Page > Background: the background pages the shown page can be drawn on; the one picked.
fn back_page_menu(ui: &mut Ui, doc: &diagcraft_model::Document, page: usize) -> Option<Option<usize>> {
    let mut picked = None;
    let current = doc.pages.get(page).and_then(|p| p.back_page);
    Menu::submenu_row(ui, tr("Background"), |ui, _| {
        if MenuItem::new(tr("None")).check(current.is_none()).show(ui).ran {
            picked = Some(None);
        }
        // a background cannot sit on itself, nor on a page that sits on it
        let candidates =
            doc.background_pages().into_iter().filter(|&i| i != page && !doc.background_chain(i).contains(&page));
        for i in candidates {
            let p = &doc.pages[i];
            if MenuItem::new(p.name.clone()).check(current == Some(p.id)).show(ui).ran {
                picked = Some(Some(i));
            }
        }
    });
    picked
}

fn recent_menu(ui: &mut Ui, recent: &[String]) -> Option<PathBuf> {
    let mut picked = None;
    Menu::submenu_row(ui, tr("Open Recent"), |ui, _| {
        if recent.is_empty() {
            MenuItem::new(tr("No recent drawings")).enabled(false).show(ui);
        }
        for (n, shown) in recent.iter().enumerate() {
            let path = Path::new(shown);
            let name = path.file_name().map_or_else(|| shown.clone(), |n| n.to_string_lossy().into_owned());
            let folder = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
            let label = format!("&{} {name}  —  {folder}", (n + 1) % 10);
            if MenuItem::new(label).show(ui).ran {
                picked = Some(path.to_path_buf());
            }
        }
    });
    picked
}

/// The Language submenu: Automatic (the system's language), then each language in its own name.
/// The choice picked, [`crate::i18n::AUTO`] or a code.
fn language_menu(ui: &mut Ui, current: &str) -> Option<String> {
    let mut picked = None;
    Menu::submenu_row(ui, tr("Language"), |ui, _| {
        let automatic = MenuItem::new(tr("Automatic")).radio_mark(current == crate::i18n::AUTO);
        if automatic.show(ui).ran {
            picked = Some(crate::i18n::AUTO.to_owned());
        }
        for (code, name) in crate::i18n::languages() {
            if MenuItem::new(name).radio_mark(current == code).show(ui).ran {
                picked = Some(code);
            }
        }
    });
    picked
}

/// The page tabs: a click shows the page, a drag reorders the pages, the + adds one.
/// The tabs of the open drawings, shown while more than one is open.
fn drawing_tabs(ui: &mut Ui, app: &mut DiagCraft) {
    let tabs: Vec<DocumentTab<usize>> = (0..app.drawings.count())
        .map(|i| {
            let (name, modified, path) = match app.drawings.parked(i) {
                Some(p) => (crate::drawings::display_name(p.path.as_deref()), p.modified(), p.path.clone()),
                None => (app.files.display_name(), app.modified(), app.files.path.clone()),
            };
            let tab = DocumentTab::new(i, name).modified(modified).closable(true).movable(true);
            match path {
                Some(path) => tab.tooltip(path.display().to_string()),
                None => tab,
            }
        })
        .collect();
    let out = DocumentTabs::new(tr("Drawings"), &tabs)
        .selected(app.drawings.active())
        .reorderable(true)
        .tear_off(false)
        .trailing(|ui| {
            let _ = IconButton::command(IconId::new("plus"), DiagCommand::New).show(ui);
        })
        .show(ui);
    for event in out.events {
        match event {
            DocumentTabsEvent::Selected(i) | DocumentTabsEvent::Picked(i) | DocumentTabsEvent::Activated(i) => {
                app.show_drawing(i);
            }
            DocumentTabsEvent::CloseRequested(i) => {
                app.show_drawing(i);
                if app.drawings.active() == i {
                    app.close_guarded();
                }
            }
            DocumentTabsEvent::Reordered { documents, before, .. } => {
                if let [from] = documents.as_slice() {
                    app.drawings.reorder(*from, before);
                }
            }
            _ => {}
        }
    }
}

fn page_tabs(ui: &mut Ui, app: &mut DiagCraft) {
    let editor = &app.editor;
    let tabs: Vec<DocumentTab<usize>> = editor
        .session
        .document()
        .pages
        .iter()
        .enumerate()
        .map(|(i, page)| DocumentTab::new(i, page.name.clone()).closable(false).movable(true))
        .collect();
    let out = DocumentTabs::new(tr("Pages"), &tabs)
        .selected(editor.page_index())
        .reorderable(true)
        .tear_off(false)
        .trailing(|ui| {
            let _ = IconButton::command(IconId::new("plus"), DiagCommand::InsertPage).show(ui);
        })
        .show(ui);
    for event in out.events {
        match event {
            DocumentTabsEvent::Selected(i) | DocumentTabsEvent::Picked(i) => app.editor.set_page(i),
            // a double click renames the page, in the Inspector's Name field
            DocumentTabsEvent::Activated(i) => {
                app.editor.set_page(i);
                app.editor.clear_selection();
                app.show_inspector = true;
                app.rename_page = true;
            }
            DocumentTabsEvent::Reordered { documents, before, .. } => {
                let count = app.page_count();
                if let [from] = documents.as_slice() {
                    let to = match before {
                        Some(b) if b > *from => b - 1,
                        Some(b) => b,
                        None => count - 1,
                    };
                    if to != *from {
                        app.editor.move_page(*from, to);
                    }
                }
            }
            _ => {}
        }
    }
}

fn status_bar(ui: &mut Ui, app: &DiagCraft) {
    let editor = &app.editor;
    let page_name = editor.page().map(|p| p.name.clone()).unwrap_or_default();
    let args = [
        ("number", (editor.page_index() + 1).to_string()),
        ("count", app.page_count().to_string()),
        ("name", page_name),
    ];
    let page = trf("Page {number} of {count}: {name}", &args_of(&args));
    let selected = editor.selection().len();
    let selection = if selected == 0 {
        tr("No selection").to_owned()
    } else {
        trf("{count} selected", &[("count", &selected.to_string())])
    };
    let net = app.schematic.status(editor);
    let zoom = format!("{:.0}%", app.canvas.view.zoom / POINTS_PER_MM * 100.0);
    let agents = app.agents.status();
    let _ = Bar::new(tr("Status"), BarKind::Status).show(ui, |ui, _| {
        Text::new(page.clone()).show(ui);
        Divider::vertical().show(ui);
        Text::new(if app.canvas.wave.is_some() { tr("Waveform") } else { tr(app.tool.name()) }).show(ui);
        Divider::vertical().show(ui);
        Text::new(selection.clone()).show(ui);
        if let Some(net) = &net {
            Divider::vertical().show(ui);
            Text::new(net.clone()).show(ui);
        }
        Divider::vertical().show(ui);
        Text::new(zoom.clone()).show(ui);
        Divider::vertical().show(ui);
        crate::toolbar::drawing_aids(ui);
        if app.canvas.wave.is_some() {
            Divider::vertical().show(ui);
            Text::new(crate::waveedit::hint()).show(ui);
        } else if let Some(message) = &app.status {
            Divider::vertical().show(ui);
            Text::new(message.clone()).show(ui);
        }
        if let Some(agents) = &agents {
            Divider::vertical().show(ui);
            Text::new(agents.clone()).show(ui);
        }
    });
}

fn body(ui: &mut Ui, cx: &mut BodyCx<'_>, app: &mut DiagCraft) {
    if app.recovery.offering() {
        app.recover(ui);
    }
    if let Some(about) = &app.about {
        let mut open = true;
        about.show(ui, &mut open);
        if !open {
            app.about = None;
        }
    }
    if let Some(id) = app.palette.show(ui) {
        app.scripting.run_action(&mut app.editor, &id);
    }
    let has_selection = !app.editor.selection().is_empty();
    if let Some(settings) = app.export.show(ui, has_selection) {
        app.files.ask_export(settings);
    }
    if let Some(asked) = app.find.show(ui) {
        app.status = Some(app.found(asked));
    }
    show_data_graphics(ui, app);
    if let Some(chosen) = app.page_setup.show(ui) {
        if chosen.all_pages {
            app.editor.page_setup_all(chosen.setup);
        } else {
            app.editor.page_setup(chosen.setup);
        }
        app.canvas.fit_next();
    }
    if let Some(action) = app.printing.poll(ui.ctx()) {
        app.print_action(action);
    }
    if let Some(action) = app.printing.show(ui, &app.editor) {
        app.print_action(action);
    }
    if app.assistant.busy() {
        // the drawing is the assistant's until its turn ends: drop the edits, keep the panels
        let mut refused = false;
        while cx.take_step(false, false).is_some() {
            refused = true;
        }
        while cx.take_command::<EditCommands>().is_some() {
            refused = true;
        }
        while let Some((command, _)) = cx.take_command::<DiagCommand>() {
            if is_view_command(command) {
                app.command(command);
            } else {
                refused = true;
            }
        }
        while cx.take_command::<Tool>().is_some() {}
        if refused {
            app.status = Some(tr("The assistant is editing the drawing: wait for it or press Stop").into());
        }
        let look = Look {
            tool: Tool::Pointer,
            grid: app.show_grid.then_some(app.ui_prefs.grid_step),
            rulers: app.show_rulers,
            auto_connect: false,
            marks: None,
        };
        ui.scope(|ui| {
            ui.disable();
            canvas::show(ui, &mut app.editor, &mut app.canvas, &mut app.schematic, look);
        });
        return;
    }
    let (can_undo, can_redo) = (app.editor.session.can_undo(), app.editor.session.can_redo());
    while let Some(step) = cx.take_step(can_undo, can_redo) {
        match step {
            HistoryStep::Undo => {
                app.editor.undo();
            }
            HistoryStep::Redo => {
                app.editor.redo();
            }
            _ => {}
        }
    }
    while let Some((command, _)) = cx.take_command::<EditCommands>() {
        app.edit_command(ui.ctx(), command);
    }
    while let Some((command, _)) = cx.take_command::<DiagCommand>() {
        app.command(command);
    }
    while let Some((tool, _)) = cx.take_command::<Tool>() {
        app.set_tool(tool);
    }
    let look = Look {
        tool: app.tool,
        grid: app.show_grid.then_some(app.ui_prefs.grid_step),
        rulers: app.show_rulers,
        auto_connect: app.auto_connect,
        marks: app.assistant.marks(),
    };
    if canvas::show(ui, &mut app.editor, &mut app.canvas, &mut app.schematic, look) {
        app.set_tool(Tool::Pointer);
    }
    app.take_source_request();
    if let Some((id, at)) = app.canvas.dropped.take() {
        app.place_symbol(&id, &serde_json::Map::new(), Some(at));
    }
    app.paint_format();
}
