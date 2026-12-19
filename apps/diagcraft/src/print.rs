//! File > Print… and Print Preview…: craft's print dialog in its document layout, with the pages
//! previewed one per sheet. Printing sends the drawing's PDF (`diagcraft-export`, each page at its
//! own size) to the system spooler; Save as PDF hands the bytes back to the app for a file.

use crate::i18n::{tr, trf};
use crate::pagesetup::{PAPERS, paper_label};
use craft::host::ThreadJobs;
use craft::print::spool::Spool;
use craft::print::ui::{
    Destination, Discover, Duplex, Feedback, PrintDialog, PrintFinish, PrintLayout, PrintSection, PrintSheet,
    SheetPage, State,
};
use craft::print::{Job, Scaling};
use craft::ui::contract::Bind;
use craft::ui::patterns::form_dialogs::{DialogFields, PagerStep, PanePager, Param, ParamKind};
use craft::ui::runtime::env::Label;
use diagcraft_engine::Editor;
use diagcraft_export::{Content, PdfOptions, PngOptions, page_rgba, pages_pdf, tiled_pdf, tiles};
use diagcraft_model::kurbo::Size;
use egui::{ColorImage, Pos2, TextureHandle, TextureOptions, Ui, Vec2, pos2};
use std::sync::Arc;

/// Points per millimetre.
const PT_PER_MM: f32 = 72.0 / 25.4;
/// The longest side of a preview picture, pixels.
const PREVIEW_SIDE: f64 = 1400.0;
/// The finest preview resolution, dots per inch.
const PREVIEW_DPI: f64 = 150.0;
/// Sheets that tile a large page share this much, mm, to trim and tape them together.
const TILE_OVERLAP_MM: (f64, f64, f64) = (0.0, 30.0, 10.0);

/// The sheet the preview shows when there is no page to print: A4 portrait, points.
const EMPTY_SHEET: [f32; 2] = [595.0, 842.0];

/// What the dialog asks of the app.
pub enum PrintAction {
    /// Write this PDF to a file the user picks.
    SavePdf(Vec<u8>),
    /// A line for the status bar.
    Status(String),
}

/// The pages a print takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Range {
    All,
    Current,
}

impl Range {
    const KEY: &'static str = "pages";

    fn of(fields: &DialogFields) -> Range {
        if fields.text(Range::KEY) == Some("current") { Range::Current } else { Range::All }
    }
}

/// A rendered preview page: the page, the document state it shows and its picture.
struct Preview {
    page: usize,
    generation: u64,
    texture: TextureHandle,
}

/// The print dialog and the spooler's state, kept across openings.
pub struct Printing {
    open: bool,
    title: &'static str,
    state: State,
    fields: DialogFields,
    sheet: usize,
    spool: Spool,
    discover: Discover,
    discovered: bool,
    preview: Option<Preview>,
    /// The last feedback told in the status bar.
    told: Option<Feedback>,
}

impl Default for Printing {
    fn default() -> Self {
        let spool = Spool::new(Arc::new(ThreadJobs));
        let discover = spool.discoverer();
        let mut fields = DialogFields::new();
        fields.set(Range::KEY, "all".to_owned());
        fields.set("fit", true);
        fields.set("tile", false);
        fields.set("sheet", "a4".to_owned());
        fields.set("landscape", false);
        fields.set("overlap", TILE_OVERLAP_MM.2);
        Printing {
            open: false,
            title: tr("Print"),
            state: State::default(),
            fields,
            sheet: 0,
            spool,
            discover,
            discovered: false,
            preview: None,
            told: None,
        }
    }
}

fn sections() -> Vec<PrintSection> {
    let sheets: Vec<(String, Label)> =
        PAPERS.iter().map(|(key, name, w, h)| ((*key).to_owned(), Label::from(paper_label(name, *w, *h)))).collect();
    let range =
        vec![("all".to_owned(), Label::from(tr("All pages"))), ("current".to_owned(), Label::from(tr("Current page")))];
    vec![
        PrintSection::new(
            tr("Pages"),
            vec![
                Param::new(Range::KEY, Label::from(tr("Print")), ParamKind::choice(range, Some("all".to_owned()))),
                Param::new("fit", Label::from(tr("Shrink pages larger than the paper")), ParamKind::bool(true)),
            ],
        )
        .untitled(),
        PrintSection::new(
            tr("Tiling"),
            vec![
                Param::new("tile", Label::from(tr("Print at full size on several sheets")), ParamKind::bool(false)),
                Param::new("sheet", Label::from(tr("Sheet")), ParamKind::choice(sheets, Some("a4".to_owned()))),
                Param::new("landscape", Label::from(tr("Landscape sheets")), ParamKind::bool(false)),
                Param::new(
                    "overlap",
                    Label::from(tr("Overlap (mm)")),
                    ParamKind::number(Some(TILE_OVERLAP_MM.0), Some(TILE_OVERLAP_MM.1), TILE_OVERLAP_MM.2, 1.0, 0),
                ),
            ],
        )
        .untitled(),
    ]
}

/// The sheet a tiled print uses, mm: `None` when the print is not tiled.
fn tile_sheet(fields: &DialogFields) -> Option<Size> {
    if !fields.bool("tile").unwrap_or(false) {
        return None;
    }
    let key = fields.text("sheet").unwrap_or("a4");
    let (_, _, w, h) = PAPERS.iter().find(|(k, ..)| *k == key).unwrap_or(&PAPERS[1]);
    Some(if fields.bool("landscape").unwrap_or(false) { Size::new(*h, *w) } else { Size::new(*w, *h) })
}

fn overlap(fields: &DialogFields) -> f64 {
    fields.number("overlap").unwrap_or(TILE_OVERLAP_MM.2).clamp(TILE_OVERLAP_MM.0, TILE_OVERLAP_MM.1)
}

impl Printing {
    /// Opens the dialog (`preview` names it Print Preview) on the shown page.
    pub fn open(&mut self, editor: &Editor, preview: bool) {
        self.open = true;
        self.title = if preview { tr("Print Preview") } else { tr("Print") };
        self.sheet = match Range::of(&self.fields) {
            Range::All => editor.page_index(),
            Range::Current => 0,
        };
    }

    /// The pages the print takes.
    fn pages(&self, editor: &Editor) -> Vec<usize> {
        match Range::of(&self.fields) {
            Range::All => (0..editor.session.document().pages.len()).collect(),
            Range::Current => vec![editor.page_index()],
        }
    }

    /// Reads finished workers and tells a job's outcome once; call each frame, open or not.
    pub fn poll(&mut self, ctx: &egui::Context) -> Option<PrintAction> {
        self.state.poll(ctx);
        let message = self.state.message.clone();
        if message == self.told {
            return None;
        }
        self.told = message.clone();
        let text = match message? {
            Feedback::Submitted(receipt) if receipt.is_empty() => tr("Sent to the printer").to_owned(),
            Feedback::Submitted(receipt) => trf("Sent to the printer ({receipt})", &[("receipt", &receipt)]),
            Feedback::Failed(error) => trf("Printing failed: {error}", &[("error", &error)]),
            Feedback::WorkerStopped => tr("Printing stopped without an answer").to_owned(),
            _ => return None,
        };
        Some(PrintAction::Status(text))
    }

    /// Shows the dialog while it is open.
    pub fn show(&mut self, ui: &mut Ui, editor: &Editor) -> Option<PrintAction> {
        if !self.open {
            return None;
        }
        if !self.discovered {
            self.discovered = self.state.refresh(&self.discover);
        }
        let pages = self.pages(editor);
        self.sheet = self.sheet.min(pages.len().saturating_sub(1));
        let sheet = pages.get(self.sheet).map_or_else(
            || PrintSheet::message(EMPTY_SHEET.into(), tr("The drawing has no pages.").into(), Label::from("")),
            |&page| self.sheet_of(ui, editor, page, pages.len()),
        );
        let sections = sections();
        let pager = PanePager {
            shown: self.sheet + 1,
            count: pages.len(),
            back: self.sheet > 0,
            next: self.sheet + 1 < pages.len(),
            ..PanePager::default()
        };
        let (busy, discovering, ready) = (self.state.busy(), self.state.discovering(), self.state.ready());
        let out = PrintDialog::new(
            Bind::bound(&mut self.state.settings),
            &self.state.printers,
            Bind::bound(&mut self.fields),
        )
        .layout(PrintLayout::Document)
        .title(self.title)
        .sections(&sections)
        .sheet(&sheet)
        .sheet_index(Bind::bound(&mut self.sheet))
        .preview_pager(pager)
        .busy(busy)
        .discovering(discovering)
        .ready(ready && !pages.is_empty())
        .show(ui);
        match out.preview_step {
            Some(PagerStep::Back) => self.sheet = self.sheet.saturating_sub(1),
            Some(PagerStep::Next) => self.sheet = (self.sheet + 1).min(pages.len().saturating_sub(1)),
            None => {}
        }
        if out.refresh {
            self.state.refresh(&self.discover);
        }
        let action = match out.finish {
            Some(PrintFinish::Print) => self.print(editor, &pages),
            _ => None,
        };
        if out.closed.is_some() || out.finish.is_some() {
            self.open = false;
            self.preview = None;
        }
        action
    }

    /// The sheet of `page`: the paper at the page's size holding its picture.
    fn sheet_of(&mut self, ui: &Ui, editor: &Editor, page: usize, count: usize) -> PrintSheet {
        let doc = editor.session.document();
        let Some(p) = doc.pages.get(page) else {
            return PrintSheet::message(EMPTY_SHEET.into(), tr("No page.").into(), Label::from(""));
        };
        let paper = Vec2::new(p.size.width as f32 * PT_PER_MM, p.size.height as f32 * PT_PER_MM);
        let corners: [Pos2; 4] = [pos2(0.0, 0.0), pos2(paper.x, 0.0), pos2(paper.x, paper.y), pos2(0.0, paper.y)];
        let mut sheet_page = SheetPage::new(corners, format!("{}", page + 1));
        if let Some(texture) = self.picture(ui, editor, page) {
            sheet_page = sheet_page.picture(texture, egui::Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)));
        }
        let mut readout = format!(
            "{} — {} × {} mm",
            if p.name.is_empty() {
                trf("Page {number}", &[("number", &(page + 1).to_string())])
            } else {
                p.name.clone()
            },
            p.size.width.round(),
            p.size.height.round()
        );
        if let Some(sheet) = tile_sheet(&self.fields) {
            let sheets = tiles(p.size, sheet, overlap(&self.fields)).len();
            readout.push_str(" — ");
            readout.push_str(&trf("{count} sheets", &[("count", &sheets.to_string())]));
        }
        PrintSheet::pages(paper, vec![sheet_page], readout.into()).count(count)
    }

    /// The preview picture of `page`, drawn again when the drawing changed.
    fn picture(&mut self, ui: &Ui, editor: &Editor, page: usize) -> Option<egui::TextureId> {
        let generation = editor.session.generation();
        if let Some(p) = &self.preview
            && p.page == page
            && p.generation == generation
        {
            return Some(p.texture.id());
        }
        let doc = editor.session.document();
        let size = doc.pages.get(page)?.size;
        let longest_in = size.width.max(size.height) / 25.4;
        let dpi = PREVIEW_DPI.min(PREVIEW_SIDE / longest_in.max(1e-3));
        let options = PngOptions {
            dpi,
            content: Content { router: editor.router_options(), ..Content::default() },
            ..PngOptions::default()
        };
        let (w, h, rgba) = page_rgba(doc, page, &options).ok()?;
        let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let texture = ui.ctx().load_texture("diagcraft-print-preview", image, TextureOptions::LINEAR);
        let id = texture.id();
        self.preview = Some(Preview { page, generation, texture });
        Some(id)
    }

    /// Prints `pages` (or hands their PDF back for Save as PDF).
    fn print(&mut self, editor: &Editor, pages: &[usize]) -> Option<PrintAction> {
        let doc = editor.session.document();
        let options = PdfOptions {
            content: Content { router: editor.router_options(), ..Content::default() },
            ..PdfOptions::default()
        };
        let tiled = tile_sheet(&self.fields);
        let made = match tiled {
            Some(sheet) => tiled_pdf(doc, pages, sheet, overlap(&self.fields), &options),
            None => pages_pdf(doc, pages, &options),
        };
        let pdf = match made {
            Ok(pdf) => pdf,
            Err(error) => {
                return Some(PrintAction::Status(trf("Printing failed: {error}", &[("error", &error.to_string())])));
            }
        };
        let settings = self.state.settings.clone();
        let printer = match settings.destination {
            Destination::Printer(name) => name,
            _ => return Some(PrintAction::SavePdf(pdf)),
        };
        let job = Job {
            printer: (!printer.is_empty()).then_some(printer),
            copies: settings.copies,
            collate: settings.collate,
            duplex: settings.duplex.map(|d| match d {
                Duplex::LongEdge => craft::print::Duplex::LongEdge,
                Duplex::ShortEdge => craft::print::Duplex::ShortEdge,
                _ => craft::print::Duplex::Off,
            }),
            scaling: if tiled.is_none() && self.fields.bool("fit").unwrap_or(true) {
                Scaling::ShrinkToFit
            } else {
                Scaling::Exact
            },
            grayscale: settings.grayscale,
            title: tr("DiagCraft drawing").to_owned(),
            ..Job::default()
        };
        let receiver = self.spool.submit(pdf, job);
        match self.state.begin(receiver) {
            Ok(()) => Some(PrintAction::Status(tr("Printing…").to_owned())),
            Err(_) => Some(PrintAction::Status(tr("A print job is still running").to_owned())),
        }
    }
}
