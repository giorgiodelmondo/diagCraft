//! The open document's file: Open, Save and Save As through the native dialogs, and the question
//! about unsaved changes before New, Open and closing the window.
//!
//! The dialogs never block a frame: a request is queued, shown by [`Files::pump`] and answered on a
//! later frame through [`Files::take_answers`].

use crate::i18n::{tr, trf};
use craft::dialogs::{Answer, Dialogs, FileDialog, Message, MessageButtons, MessageLevel, MessageResult, Wake};
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The picture files Insert Picture offers (and that dropping on the window inserts).
pub const PICTURE_EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"];

/// What comes after the unsaved-changes question or a Save As.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Nothing,
    New,
    Open,
    /// Open the file the app holds for it (a recent file, a file dropped on the window).
    OpenHeld,
    /// A new drawing from the template the app holds for it.
    Template,
    Close,
}

/// What a dialog's answer continues.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Open,
    SaveAs(After),
    SaveTemplate,
    SaveStencil,
    Unsaved(After),
    ImportKicad,
    InsertPicture,
    OpenStencil,
    Export(crate::export::Settings),
    SavePdf,
    Netlist(crate::schematic::NetFormat),
    ImportWave,
    LinkData,
    ExportWaveSvg,
    RunScript,
    /// An error box: its answer means nothing.
    Notice,
}

/// What the app does with an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Open this file.
    Open(PathBuf),
    /// Save to this path, then continue.
    SaveTo(PathBuf, After),
    /// Save a copy of the drawing here as a template.
    SaveTemplate(PathBuf),
    /// Write a VSDX stencil here (of the page's shapes, or of the library asked for).
    SaveStencil(PathBuf),
    /// Save to the document's path (asks for one first when it has none), then continue.
    Save(After),
    /// Go on without saving.
    Continue(After),
    /// Import this KiCad symbol library.
    ImportKicad(PathBuf),
    /// Put this picture on the page.
    InsertPicture(PathBuf),
    /// Export to this file with these settings.
    ExportTo(PathBuf, crate::export::Settings),
    /// Write the held print PDF here.
    SavePdf(PathBuf),
    /// Open this VSDX stencil as a library.
    OpenStencil(PathBuf),
    /// Write the netlist or the BOM here.
    Netlist(PathBuf, crate::schematic::NetFormat),
    /// Read this WaveJSON file into the waveform shown in the source panel (or a new one).
    ImportWave(PathBuf),
    /// Link the rows of this table to the shapes they describe.
    LinkData(PathBuf),
    /// Write the waveform shown in the source panel here as SVG.
    ExportWaveSvg(PathBuf),
    /// Run this script.
    RunScript(PathBuf),
    /// A dialog could not be shown.
    Failed(String),
}

/// The parent of the dialogs: none (the dialog is owned by no window).
struct NoWindow;

impl HasWindowHandle for NoWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

impl HasDisplayHandle for NoWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

/// The document's file and the pending dialogs.
pub struct Files {
    /// Where the document lives; `None` for a new drawing. An imported `.ldgt` keeps its path for
    /// the name but saves through Save As.
    pub path: Option<PathBuf>,
    dialogs: Dialogs<Ask>,
    ctx: Arc<OnceLock<egui::Context>>,
}

impl Files {
    pub fn new(path: Option<PathBuf>) -> Self {
        let ctx: Arc<OnceLock<egui::Context>> = Arc::new(OnceLock::new());
        let woken = Arc::clone(&ctx);
        let wake = Wake::new(move || {
            if let Some(ctx) = woken.get() {
                ctx.request_repaint();
            }
        });
        Files { path, dialogs: Dialogs::new(wake), ctx }
    }

    /// The name the window title shows.
    pub fn display_name(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .map_or_else(|| tr("Untitled").to_owned(), |n| n.to_string_lossy().into_owned())
    }

    /// Whether Save writes to [`Files::path`] without asking.
    pub fn saves_in_place(&self) -> bool {
        self.path.as_deref().is_some_and(crate::docfile::writable)
    }

    /// Shows the first queued dialog (once per frame, before the UI).
    pub fn pump(&mut self, ctx: &egui::Context) {
        let _ = self.ctx.set(ctx.clone());
        self.dialogs.show_pending(None::<&NoWindow>);
    }

    pub fn is_open(&self) -> bool {
        self.dialogs.is_open()
    }

    pub fn ask_open(&mut self) {
        let dialog = FileDialog::open()
            .title(tr("Open Drawing"))
            .filter(tr("Drawings"), &crate::docfile::OPEN_EXTENSIONS)
            .filter(tr("DiagCraft drawing"), &[diagcraft_io::diagcraft::EXTENSION])
            .filter(tr("Legacy drawing"), &[diagcraft_io::ldgt::EXTENSION])
            .filter(tr("VSDX drawing"), &crate::docfile::OPEN_EXTENSIONS[2..]);
        self.dialogs.ask(self.in_folder(dialog), Ask::Open);
    }

    pub fn ask_save_as(&mut self, then: After) {
        let stem = self
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| tr("Untitled").into(), |s| s.to_string_lossy());
        let dialog = FileDialog::save()
            .title(tr("Save Drawing As"))
            .filter(tr("DiagCraft drawing"), &[diagcraft_io::diagcraft::EXTENSION])
            .filter(tr("VSDX drawing"), &[crate::docfile::VSDX])
            .filter(tr("VSDX template"), &[crate::docfile::VSTX])
            .file_name(format!("{stem}.{}", diagcraft_io::diagcraft::EXTENSION));
        self.dialogs.ask(self.in_folder(dialog), Ask::SaveAs(then));
    }

    /// Asks where to write a VSDX stencil named after `name`.
    pub fn ask_save_stencil(&mut self, name: &str) {
        let dialog = FileDialog::save()
            .title(tr("Save as Stencil"))
            .filter(tr("VSDX stencil"), &["vssx"])
            .file_name(format!("{name}.vssx"));
        self.dialogs.ask(self.in_folder(dialog), Ask::SaveStencil);
    }

    pub fn ask_import_kicad(&mut self) {
        let dialog = FileDialog::open()
            .title(tr("Import KiCad Symbol Library"))
            .filter(tr("KiCad symbol library"), &["kicad_sym"]);
        self.dialogs.ask(dialog, Ask::ImportKicad);
    }

    pub fn ask_insert_picture(&mut self) {
        let dialog = FileDialog::open().title(tr("Insert Picture")).filter(tr("Pictures"), &PICTURE_EXTENSIONS);
        self.dialogs.ask(dialog, Ask::InsertPicture);
    }

    pub fn ask_export(&mut self, settings: crate::export::Settings) {
        let stem = self
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| tr("Untitled").into(), |s| s.to_string_lossy());
        let dialog = FileDialog::save()
            .title(tr("Export"))
            .filter(tr("PDF document"), &["pdf"])
            .filter(tr("SVG image"), &["svg"])
            .filter(tr("PNG image"), &["png"])
            .filter(tr("JPEG image"), &["jpg", "jpeg"])
            .filter(tr("Web page"), &["html", "htm"])
            .file_name(format!("{stem}.pdf"));
        self.dialogs.ask(self.in_folder(dialog), Ask::Export(settings));
    }

    pub fn ask_save_pdf(&mut self) {
        let stem = self
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| tr("Untitled").into(), |s| s.to_string_lossy());
        let dialog = FileDialog::save()
            .title(tr("Save as PDF"))
            .filter(tr("PDF document"), &["pdf"])
            .file_name(format!("{stem}.pdf"));
        self.dialogs.ask(self.in_folder(dialog), Ask::SavePdf);
    }

    /// Asks where to write a netlist or the BOM (`<drawing><suffix>` in the drawing's folder).
    pub fn ask_netlist(&mut self, format: crate::schematic::NetFormat) {
        let stem = self
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| tr("Untitled").into(), |s| s.to_string_lossy());
        let (title, kind, extension, suffix) = format.file();
        let dialog =
            FileDialog::save().title(title).filter(kind, &[extension]).file_name(format!("{stem}{suffix}.{extension}"));
        self.dialogs.ask(self.in_folder(dialog), Ask::Netlist(format));
    }

    pub fn ask_run_script(&mut self) {
        let mut dialog = FileDialog::open().title(tr("Run Script")).filter(tr("Rhai script"), &["rhai"]);
        if let Some(dir) = diagcraft_script::user_scripts_dir().filter(|d| d.is_dir()) {
            dialog = dialog.directory(dir);
        }
        self.dialogs.ask(dialog, Ask::RunScript);
    }

    /// Asks where to save the drawing as a template (in the templates folder).
    pub fn ask_save_template(&mut self) {
        let stem = self
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| tr("Template").into(), |s| s.to_string_lossy());
        let mut dialog = FileDialog::save()
            .title(tr("Save as Template"))
            .filter(tr("DiagCraft drawing"), &[diagcraft_io::diagcraft::EXTENSION])
            .file_name(format!("{stem}.{}", diagcraft_io::diagcraft::EXTENSION));
        if let Some(dir) = templates_dir().filter(|d| std::fs::create_dir_all(d).is_ok()) {
            dialog = dialog.directory(&dir);
        }
        self.dialogs.ask(dialog, Ask::SaveTemplate);
    }

    pub fn ask_open_stencil(&mut self) {
        let dialog = FileDialog::open().title(tr("Open Stencil")).filter(tr("VSDX stencil"), &["vssx", "vssm"]);
        self.dialogs.ask(self.in_folder(dialog), Ask::OpenStencil);
    }

    pub fn ask_link_data(&mut self) {
        let dialog = FileDialog::open()
            .title(tr("Link Data to Shapes"))
            .filter(tr("Tables"), &["xlsx", "xlsm", "xlsb", "csv", "tsv", "txt"]);
        self.dialogs.ask(self.in_folder(dialog), Ask::LinkData);
    }

    pub fn ask_import_wave(&mut self) {
        let dialog = FileDialog::open()
            .title(tr("Import WaveJSON"))
            .filter("WaveJSON / WaveDrom", &["json", "json5", "js", "txt"]);
        self.dialogs.ask(self.in_folder(dialog), Ask::ImportWave);
    }

    pub fn ask_export_wave_svg(&mut self) {
        let dialog = FileDialog::save()
            .title(tr("Export Waveform as SVG"))
            .filter(tr("SVG image"), &["svg"])
            .file_name("waveform.svg");
        self.dialogs.ask(self.in_folder(dialog), Ask::ExportWaveSvg);
    }

    pub fn ask_unsaved(&mut self, then: After) {
        let message = Message {
            level: MessageLevel::Warning,
            title: "DiagCraft".to_owned(),
            description: trf("Save the changes to “{name}” before closing it?", &[("name", &self.display_name())]),
            buttons: MessageButtons::YesNoCancelCustom(tr("Save").into(), tr("Don't Save").into(), tr("Cancel").into()),
        };
        self.dialogs.ask_message(message, Ask::Unsaved(then));
    }

    /// Tells an error.
    pub fn tell_error(&mut self, title: &str, text: String) {
        let message = Message {
            level: MessageLevel::Error,
            title: title.to_owned(),
            description: text,
            buttons: MessageButtons::Ok,
        };
        self.dialogs.ask_message(message, Ask::Notice);
    }

    fn in_folder(&self, dialog: FileDialog) -> FileDialog {
        match self.path.as_deref().and_then(Path::parent).filter(|p| !p.as_os_str().is_empty()) {
            Some(folder) => dialog.directory(folder),
            None => dialog,
        }
    }

    /// The answers of the dialogs that closed, as steps for the app.
    pub fn take_answers(&mut self) -> Vec<Step> {
        self.dialogs
            .take_answers()
            .into_iter()
            .filter_map(|(ask, answer)| match (ask, answer) {
                (_, Answer::Unavailable(why)) => Some(Step::Failed(why)),
                (Ask::Open, Answer::Paths(paths)) => paths.into_iter().next().map(Step::Open),
                (Ask::ImportKicad, Answer::Paths(paths)) => paths.into_iter().next().map(Step::ImportKicad),
                (Ask::InsertPicture, Answer::Paths(paths)) => paths.into_iter().next().map(Step::InsertPicture),
                (Ask::Export(settings), Answer::Saved { path, .. }) => Some(Step::ExportTo(path, settings)),
                (Ask::Export(settings), Answer::Paths(paths)) => {
                    paths.into_iter().next().map(|p| Step::ExportTo(p, settings))
                }
                (Ask::SavePdf, Answer::Saved { path, .. }) => Some(Step::SavePdf(path)),
                (Ask::SavePdf, Answer::Paths(paths)) => paths.into_iter().next().map(Step::SavePdf),
                (Ask::Netlist(format), Answer::Saved { path, .. }) => Some(Step::Netlist(path, format)),
                (Ask::Netlist(format), Answer::Paths(paths)) => {
                    paths.into_iter().next().map(|p| Step::Netlist(p, format))
                }
                (Ask::RunScript, Answer::Paths(paths)) => paths.into_iter().next().map(Step::RunScript),
                (Ask::OpenStencil, Answer::Paths(paths)) => paths.into_iter().next().map(Step::OpenStencil),
                (Ask::ImportWave, Answer::Paths(paths)) => paths.into_iter().next().map(Step::ImportWave),
                (Ask::LinkData, Answer::Paths(paths)) => paths.into_iter().next().map(Step::LinkData),
                (Ask::ExportWaveSvg, Answer::Saved { path, .. }) => Some(Step::ExportWaveSvg(path)),
                (Ask::ExportWaveSvg, Answer::Paths(paths)) => paths.into_iter().next().map(Step::ExportWaveSvg),
                (Ask::SaveTemplate, Answer::Saved { path, .. }) => Some(Step::SaveTemplate(with_extension(path))),
                (Ask::SaveTemplate, Answer::Paths(paths)) => {
                    paths.into_iter().next().map(|p| Step::SaveTemplate(with_extension(p)))
                }
                (Ask::SaveStencil, Answer::Saved { path, .. }) => Some(Step::SaveStencil(stencil_extension(path))),
                (Ask::SaveStencil, Answer::Paths(paths)) => {
                    paths.into_iter().next().map(|p| Step::SaveStencil(stencil_extension(p)))
                }
                (Ask::SaveAs(then), Answer::Saved { path, .. }) => Some(Step::SaveTo(with_extension(path), then)),
                (Ask::SaveAs(then), Answer::Paths(paths)) => {
                    paths.into_iter().next().map(|p| Step::SaveTo(with_extension(p), then))
                }
                (Ask::Unsaved(then), Answer::Message(result)) => match result {
                    MessageResult::Yes | MessageResult::Ok => Some(Step::Save(then)),
                    MessageResult::Custom(label) if label == tr("Save") => Some(Step::Save(then)),
                    MessageResult::No => Some(Step::Continue(then)),
                    MessageResult::Custom(label) if label == tr("Don't Save") => Some(Step::Continue(then)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}

/// The user's templates: `templates` in the platform data folder.
pub fn templates_dir() -> Option<PathBuf> {
    craft::settings::paths::data_dir("diagcraft").map(|d| d.join("templates"))
}

/// The drawings in the templates folder, by name: (name, path).
pub fn user_templates() -> Vec<(String, PathBuf)> {
    let Some(dir) = templates_dir() else { return Vec::new() };
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| crate::docfile::is_drawing(p))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
        .collect();
    out.sort_by_key(|(name, _)| name.to_lowercase());
    out
}

/// `path` with the `.diagcraft` extension when it has none.
fn stencil_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some() { path } else { path.with_extension("vssx") }
}

fn with_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some() { path } else { path.with_extension(diagcraft_io::diagcraft::EXTENSION) }
}
