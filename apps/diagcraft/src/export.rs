//! File > Export…: the options (pages, selection, resolution, background), then the file, written
//! as SVG, PNG, JPEG, PDF or HTML by its extension through `diagcraft-export` with the editor's routes.

use crate::i18n::tr;
use craft::ui::patterns::form_dialogs::{DialogFields, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;
use diagcraft_engine::Editor;
use diagcraft_export::{Content, ExportOptions, export_file};
use diagcraft_model::{Page, ShapeId};
use egui::Ui;
use std::path::{Path, PathBuf};

/// What the options dialog chose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub all_pages: bool,
    pub selection_only: bool,
    pub dpi: f64,
    pub transparent: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { all_pages: false, selection_only: false, dpi: 200.0, transparent: false }
    }
}

/// The Export options dialog and the settings waiting for their file.
#[derive(Default)]
pub struct Export {
    /// The options dialog is shown.
    pub asking: bool,
    /// The settings of the last export (the dialog starts from them).
    pub settings: Settings,
}

impl Export {
    /// Shows the options dialog while it is asked for; the settings once it is accepted.
    pub fn show(&mut self, ui: &mut Ui, has_selection: bool) -> Option<Settings> {
        if !self.asking {
            return None;
        }
        let s = self.settings;
        let rows = vec![
            Param::new(
                "all_pages",
                Label::from(tr("All pages (PDF, web page: one file; SVG, PNG, JPEG: one file per page)")),
                ParamKind::bool(s.all_pages),
            ),
            Param::new(
                "selection_only",
                Label::from(tr("Selected shapes only")),
                ParamKind::bool(s.selection_only && has_selection),
            ),
            Param::new(
                "dpi",
                Label::from(tr("PNG and JPEG resolution (dpi)")),
                ParamKind::int(Some(36), Some(1200), s.dpi as i64),
            ),
            Param::new("transparent", Label::from(tr("Transparent background")), ParamKind::bool(s.transparent)),
        ];
        let out = ParamDialog::new("export", tr("Export"), rows.as_slice()).show(ui);
        let mut chosen = None;
        if let Some(result) = &out.result {
            self.settings = settings_of(&result.fields, s);
            chosen = Some(self.settings);
        }
        if out.closed.is_some() || chosen.is_some() {
            self.asking = false;
        }
        chosen
    }
}

fn settings_of(fields: &DialogFields, base: Settings) -> Settings {
    Settings {
        all_pages: fields.bool("all_pages").unwrap_or(base.all_pages),
        selection_only: fields.bool("selection_only").unwrap_or(base.selection_only),
        dpi: fields.int("dpi").map_or(base.dpi, |d| d as f64),
        transparent: fields.bool("transparent").unwrap_or(base.transparent),
    }
}

/// `ids` with the members of the groups among them (at any depth).
fn with_members(page: &Page, ids: &[ShapeId]) -> Vec<ShapeId> {
    let mut out: Vec<ShapeId> = ids.to_vec();
    let mut i = 0;
    while i < out.len() {
        let group = out[i];
        for s in &page.shapes {
            if s.parent_group_id() == Some(group) && !out.contains(&s.id) {
                out.push(s.id);
            }
        }
        i += 1;
    }
    out
}

/// Writes the export to `path`; the files written.
pub fn run(editor: &Editor, settings: Settings, path: &Path) -> Result<Vec<PathBuf>, String> {
    let doc = editor.session.document();
    let shown = editor.page_index();
    let pages: Vec<usize> = if settings.all_pages { doc.foreground_pages() } else { vec![shown] };
    let only = match (settings.selection_only, doc.pages.get(shown)) {
        (true, Some(page)) if !editor.selection().is_empty() => Some(with_members(page, &editor.selection())),
        _ => None,
    };
    let options = ExportOptions {
        dpi: settings.dpi,
        transparent: settings.transparent,
        title: path.file_stem().map(|s| s.to_string_lossy().into_owned()),
        content: Content { router: editor.router_options(), only: only.as_deref(), ..Content::default() },
        ..ExportOptions::default()
    };
    export_file(doc, &pages, path, &options).map_err(|e| e.to_string())
}
