//! The WaveJSON Source panel (ported from lDiagrams ui/WaveformSourcePanel): the WaveJSON of the
//! waveform being edited, or of the one waveform selected, kept in sync both ways.
//!
//! Typing re-parses after a short pause (or at Apply); a parse error shows with its line and
//! column, its line marked in the text, and the shape keeps its last valid payload; the edits of
//! one typing burst are one undo step. An edit of the shape (the in-place editor, undo) shows in
//! the text unless typing is pending. Format rewrites the text as canonical WaveJSON; Copy and
//! Paste go through the clipboard (Paste replaces the waveform, or places a new one); Import reads
//! a WaveJSON / WaveDrom file the same way; Export SVG writes the waveform as an SVG image.

use crate::i18n::{tr, trf};
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, LeastWidth, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::display::Text;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::primitives::{ColorRange, RangeInk};
use craft::ui::runtime::commands::ClipboardHandle;
use craft::ui::runtime::focus::FocusRequest;
use craft::ui::text::TextField;
use diagcraft_engine::Editor;
use diagcraft_engine::wave::{apply_source, merge_key, set_waveform};
use diagcraft_model::ShapeId;
use diagcraft_model::kurbo::Point;
use diagcraft_wave::{
    WaveDiagram, WaveParseError, is_waveform, make_waveform_shape, parse_wave_json, to_wave_json, wave_diagram_of,
    wave_json_of, wave_lane_paths, wave_style_of, wave_to_svg,
};
use egui::Ui;
use std::time::{Duration, Instant};

/// Typing applies after this pause.
const DEBOUNCE: Duration = Duration::from_millis(350);

/// What the panel asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum SourceAction {
    /// A message for the status bar.
    Status(String),
    /// Ask for a WaveJSON file to import.
    Import,
    /// Ask where to export the waveform as SVG.
    ExportSvg,
}

/// The panel's state.
#[derive(Debug, Default)]
pub struct WaveSource {
    /// The waveform shown: page and shape.
    target: Option<(usize, ShapeId)>,
    text: String,
    /// The payload the text last matched (shown or applied): a payload that differs came from
    /// elsewhere and replaces the text.
    synced: String,
    /// Typed and not applied yet: since when.
    pending: Option<Instant>,
    error: Option<WaveParseError>,
    status: Option<String>,
    /// The typing burst's merge key.
    key: String,
    /// Move the caret here (a byte offset) in the next pass: Go to Error.
    caret: Option<usize>,
}

impl WaveSource {
    /// The waveform the panel shows: the one edited in place, else the one waveform selected.
    fn find_target(editor: &Editor, editing: Option<ShapeId>) -> Option<(usize, ShapeId)> {
        let page = editor.page_index();
        let id = editing.or_else(|| match editor.selection().as_slice() {
            [id] => Some(*id),
            _ => None,
        })?;
        editor.page()?.shape(id).filter(|s| is_waveform(s)).map(|_| (page, id))
    }

    fn payload(editor: &Editor, target: (usize, ShapeId)) -> Option<String> {
        editor.session.document().pages.get(target.0)?.shape(target.1).filter(|s| is_waveform(s)).map(wave_json_of)
    }

    /// Follows the selection and the shape: a new target shows its payload, a payload changed
    /// elsewhere replaces the text unless typing is pending.
    fn sync(&mut self, editor: &mut Editor, editing: Option<ShapeId>) {
        let target = Self::find_target(editor, editing);
        if target != self.target {
            if self.pending.is_some() {
                self.apply(editor); // the typing goes to the waveform it was meant for
            }
            self.target = target;
            self.reload(editor);
            return;
        }
        let Some(target) = target else { return };
        if self.pending.is_none() && Self::payload(editor, target).is_some_and(|p| p != self.synced) {
            self.reload(editor);
        }
    }

    fn reload(&mut self, editor: &Editor) {
        let payload = self.target.and_then(|t| Self::payload(editor, t)).unwrap_or_default();
        self.text.clone_from(&payload);
        self.synced = payload;
        self.pending = None;
        self.error = None;
        self.status = None;
        self.key = merge_key(); // the next typing burst is a new step
    }

    /// Applies the text: the payload follows it, or the error shows.
    fn apply(&mut self, editor: &mut Editor) {
        self.pending = None;
        let Some(target) = self.target else { return };
        match apply_source(editor, target, &self.text, &self.key) {
            Ok(_) => {
                self.error = None;
                let d = parse_wave_json(&self.text).unwrap_or_default();
                self.status = Some(summary(&d));
                self.synced = Self::payload(editor, target).unwrap_or_default();
            }
            Err(error) => {
                self.status = None;
                self.error = Some(error);
            }
        }
    }

    /// Rewrites the text as canonical WaveJSON (and applies it).
    fn format(&mut self, editor: &mut Editor) {
        match parse_wave_json(&self.text) {
            Ok(d) => {
                self.text = to_wave_json(&d);
                self.apply(editor);
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Replaces the shown waveform's payload with `d` (one step), or places a new waveform with it
    /// at `center` and selects it.
    pub fn replace_or_place(&mut self, editor: &mut Editor, d: &WaveDiagram, label: &str, center: Point) {
        match self.target {
            Some(target) => {
                set_waveform(editor, target, d, label, None);
            }
            None => {
                editor.add_shapes(label, vec![make_waveform_shape(center, d)]);
            }
        }
        self.reload(editor);
    }

    /// The SVG image of the shown waveform.
    pub fn svg(&self, editor: &Editor) -> Option<String> {
        let (page, id) = self.target?;
        let s = editor.session.document().pages.get(page)?.shape(id)?;
        Some(wave_to_svg(&wave_diagram_of(s), s.size(), &wave_style_of(s)))
    }

    /// The panel. `center` is where a pasted waveform goes when none is shown.
    pub fn panel(
        &mut self,
        ui: &mut Ui,
        editor: &mut Editor,
        editing: Option<ShapeId>,
        center: Point,
    ) -> Option<SourceAction> {
        self.sync(editor, editing);
        if self.pending.is_some_and(|since| since.elapsed() >= DEBOUNCE) {
            self.apply(editor);
        }
        let has = self.target.is_some();
        let mut clicked = None;
        let before = self.text.clone();
        let _ = Stack::new()
            .sizing(Sizing::RoleWidth(LeastWidth::DockColumn))
            .header(|ui, _| {
                Text::new(if has { tr("WaveJSON Source") } else { tr("WaveJSON Source: select a waveform") }).show(ui);
            })
            .show(ui, |ui, _| {
                self.text_field(ui, has);
                if let Some(error) = &self.error {
                    Text::new(error.to_string()).tone(Tone::Bad).show(ui);
                } else if let Some(status) = &self.status {
                    Text::new(status.clone()).show(ui);
                }
                clicked = buttons(ui, has, self.error.is_some());
            });
        if self.text != before && has {
            self.pending = Some(Instant::now());
            self.status = None;
        }
        if let Some(since) = self.pending {
            ui.ctx().request_repaint_after(DEBOUNCE.saturating_sub(since.elapsed()));
        }
        self.run(ui, editor, clicked?, center)
    }

    fn text_field(&mut self, ui: &mut Ui, has: bool) {
        let error_line = self.error.as_ref().map(|e| e.line).filter(|l| *l > 0);
        let mut field = TextField::new("WaveJSON", Bind::bound(&mut self.text))
            .mono()
            .lines(18)
            .max_lines(40)
            .tab_inserts(true)
            .enabled(has)
            .placeholder(tr("Select a waveform to see its WaveJSON here, or paste / import WaveJSON (WaveDrom syntax, e.g. { signal: [ { name: 'clk', wave: 'p....' } ] })."))
            .color_ranges(move |text| error_line.and_then(|line| line_range(text, line)).into_iter().collect());
        let mut caret = self.caret.take();
        if let Some(at) = caret.as_mut() {
            field = field.request_focus(FocusRequest::Take).caret(Bind::bound(at));
        }
        let _ = field.show(ui);
    }

    fn run(&mut self, ui: &Ui, editor: &mut Editor, clicked: Clicked, center: Point) -> Option<SourceAction> {
        match clicked {
            Clicked::Apply => self.apply(editor),
            Clicked::Format => self.format(editor),
            Clicked::GoToError => {
                self.caret = self.error.as_ref().and_then(|e| byte_offset(&self.text, e));
            }
            Clicked::Copy => {
                ui.ctx().copy_text(self.text.clone());
                return Some(SourceAction::Status(tr("WaveJSON copied to the clipboard").to_owned()));
            }
            Clicked::Paste => {
                let text = ClipboardHandle::of(ui.ctx()).read_text().ok().flatten().unwrap_or_default();
                return Some(match parse_wave_json(&text) {
                    Ok(d) if !text.trim().is_empty() => {
                        self.replace_or_place(editor, &d, "Paste WaveJSON", center);
                        SourceAction::Status(tr("WaveJSON pasted").to_owned())
                    }
                    Ok(_) => SourceAction::Status(tr("Paste WaveJSON: the clipboard holds no text").to_owned()),
                    Err(error) => SourceAction::Status(trf(
                        "Paste WaveJSON: the clipboard holds no valid WaveJSON: {error}",
                        &[("error", &error.to_string())],
                    )),
                });
            }
            Clicked::Import => return Some(SourceAction::Import),
            Clicked::ExportSvg => return Some(SourceAction::ExportSvg),
        }
        None
    }
}

/// The buttons under the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clicked {
    Apply,
    Format,
    GoToError,
    Copy,
    Paste,
    Import,
    ExportSvg,
}

fn buttons(ui: &mut Ui, has: bool, error: bool) -> Option<Clicked> {
    let mut clicked = None;
    let mut button = |ui: &mut Ui, label: &str, on: bool, what: Clicked| {
        if Button::new(label.to_owned()).enabled(on).show(ui).clicked() {
            clicked = Some(what);
        }
    };
    let _ = Row::new().show(ui, |ui, _| {
        button(ui, tr("Apply"), has, Clicked::Apply);
        button(ui, tr("Format"), has, Clicked::Format);
        button(ui, tr("Go to Error"), has && error, Clicked::GoToError);
    });
    let _ = Row::new().show(ui, |ui, _| {
        button(ui, tr("Copy"), has, Clicked::Copy);
        button(ui, tr("Paste"), true, Clicked::Paste);
        button(ui, tr("Import…"), true, Clicked::Import);
        button(ui, tr("Export SVG…"), has, Clicked::ExportSvg);
    });
    clicked
}

/// `✓ n signal(s), m edge(s)`.
fn summary(d: &WaveDiagram) -> String {
    let lanes = wave_lane_paths(d).len();
    let edges = d.edge.len();
    let count = |n: usize, one, many| craft::i18n::fmt(if n == 1 { one } else { many }, &[("n", &n.to_string())]);
    let lanes = count(lanes, tr("{n} signal"), tr("{n} signals"));
    let edges = count(edges, tr("{n} edge"), tr("{n} edges"));
    format!("{lanes}, {edges}")
}

/// The bytes of line `line` (1-based) of `text`, marked as bad.
fn line_range(text: &str, line: usize) -> Option<ColorRange> {
    let start = if line <= 1 { 0 } else { text.match_indices('\n').nth(line - 2).map(|(i, _)| i + 1)? };
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    (end > start).then(|| ColorRange::new(start..end, RangeInk::Bad))
}

/// The byte offset of an error's position in `text` (its character offset, else its line and
/// column).
fn byte_offset(text: &str, e: &WaveParseError) -> Option<usize> {
    let chars = match e.offset {
        Some(offset) => offset,
        None if e.line > 0 => {
            let before: usize = text.split('\n').take(e.line - 1).map(|l| l.chars().count() + 1).sum();
            before + e.column.saturating_sub(1)
        }
        None => return None,
    };
    Some(text.char_indices().nth(chars).map_or(text.len(), |(i, _)| i))
}
