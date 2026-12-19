//! The in-place waveform editor on the canvas (ported from lDiagrams ui/WaveformEditor). A double
//! click on a waveform with the Pointer enters it; Escape, Done or a click outside leaves it.
//!
//! The selection, the gestures and the operations are `diagcraft_engine::wave::WaveEdit`'s; this
//! module maps the canvas's pointer and keys onto it ([`WaveTool`]), paints its overlay (the
//! frame, the cell grid, the selection, the transition handles, the nodes, the gesture feedback),
//! shows the inline text field (labels, names, edge labels, the title), the context menu and the
//! waveform bar that takes the format bar's place while a waveform is edited.

use crate::connectors::pointer_at;
use crate::i18n::{tr, trf};
use craft::behavior::IconId;
use craft::behavior::kurbo::{Affine, BezPath, Point, Rect};
use craft::behavior::{CancelReason, CanvasView, Cursor, CursorIcon};
use craft::keymap::{Chord, Key, Mods as KeyMods};
use craft::menu::{RibbonGroup, RibbonRow};
use craft::ui::bars::{Bar, BarKind};
use craft::ui::buttons::{Arrangement, Button, ToggleButton};
use craft::ui::canvas::{CanvasTool, ToolAction, ToolClaims, ToolContext, ToolKey, ToolPath, ToolPointer};
use craft::ui::canvas_controls::path_runs;
use craft::ui::contract::overlay::Anchor;
use craft::ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Divider, Text};
use craft::ui::layout_components::Stack;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::pickers::Select;
use craft::ui::primitives::{Dashes, DataWidth, Draw, PaintShape, StrokeWidth};
use craft::ui::runtime::focus::FocusRequest;
use craft::ui::text::TextField;
use diagcraft_engine::Editor;
use diagcraft_engine::wave::{EDGE_ARROWS, InlineRequest, VALUE_KEYS, WaveCursor, WaveEdit, WaveOutcome, merge_key};
use diagcraft_model::ShapeId;
use diagcraft_wave::{
    WaveEditController, WaveHitKind, cell_rect, is_bus_char, parse_edge, wave_edge_geometry, wave_transitions,
};
use egui::{Pos2, Ui};

/// Ctrl+Plus and Ctrl+Minus insert and delete a cycle while a waveform is edited.
const CYCLE_KEYS: [Chord; 4] = [
    Chord::new(KeyMods::CMD, Key::Equals),
    Chord::new(KeyMods::CMD, Key::Plus),
    Chord::new(KeyMods::CMD, Key::Minus),
    Chord::new(KeyMods { cmd: true, ctrl: false, alt: false, shift: true }, Key::Equals),
];

/// Grid lines between cells show from this cell width on, screen points.
const GRID_MIN_PX: f64 = 5.0;
/// How far above its point a node's letter sits, points.
const NODE_LIFT: [f32; 2] = [0.0, -9.0];
/// The smallest in-place label editor, points.
const LABEL_EDITOR_MIN: [f32; 2] = [90.0, 26.0];

/// The status bar's hint while a waveform is edited, in the interface's language.
pub fn hint() -> &'static str {
    tr(
        "Drag paints · 0 1 x z p = . | set values · type on a bus to label · drag a transition to retime or link · Esc done",
    )
}

/// The shown name of waveform value `c` (`diagcraft_engine::wave::value_name`'s, in the interface's
/// language).
fn value_label(c: char) -> String {
    let name = match c {
        '0' => tr("Low (0)"),
        '1' => tr("High (1)"),
        'x' => tr("Undefined (x)"),
        'z' => tr("High impedance (z)"),
        'h' => tr("High, sharp edge (h)"),
        'l' => tr("Low, sharp edge (l)"),
        'u' => tr("Pull-up (u)"),
        'd' => tr("Pull-down (d)"),
        'p' => tr("Clock, positive (p)"),
        'n' => tr("Clock, negative (n)"),
        'P' => tr("Clock with arrows (P)"),
        'N' => tr("Negative clock with arrows (N)"),
        '=' => tr("Bus, plain (=)"),
        '|' => tr("Gap marker (|)"),
        '.' => tr("Extend previous value (.)"),
        c => return trf("Bus, colour {c}", &[("c", &c.to_string())]),
    };
    name.to_owned()
}

/// An inline text edit in progress.
#[derive(Debug)]
struct InlineField {
    request: InlineRequest,
    text: String,
    /// Escape puts it back.
    original: String,
    /// The edit's keystrokes merge into one step under this key.
    key: String,
    /// Not shown yet: it takes the focus in its first pass.
    fresh: bool,
}

/// The context menu: where it opened and whether it is open.
#[derive(Debug)]
struct MenuState {
    at: Pos2,
    kind: WaveHitKind,
    lane: Option<usize>,
    cell: Option<usize>,
    edge: Option<usize>,
    open: bool,
}

/// A waveform edited in place.
#[derive(Debug)]
pub struct WaveEditing {
    pub edit: WaveEdit,
    inline: Option<InlineField>,
    menu: Option<MenuState>,
    /// Ctrl is held over the canvas (the cursor over a name offers the reorder).
    ctrl: bool,
    /// The WaveJSON Source panel was asked for (the bar's or the menu's Source).
    pub source_requested: bool,
}

impl WaveEditing {
    /// Edits waveform `id` of the shown page; `None` when it is no waveform.
    pub fn open(editor: &mut Editor, id: ShapeId) -> Option<WaveEditing> {
        let edit = WaveEdit::open(editor, id)?;
        Some(WaveEditing { edit, inline: None, menu: None, ctrl: false, source_requested: false })
    }

    /// The edited waveform.
    pub fn id(&self) -> ShapeId {
        self.edit.id
    }

    /// Runs an outcome of the editor: opens an inline edit; `false` when the editing ends.
    fn apply(&mut self, editor: &mut Editor, outcome: WaveOutcome) -> bool {
        match outcome {
            WaveOutcome::None => true,
            WaveOutcome::Finish => {
                self.close_inline(editor, true);
                false
            }
            WaveOutcome::Inline(request) => {
                self.open_inline(editor, request);
                true
            }
        }
    }

    fn open_inline(&mut self, editor: &mut Editor, request: InlineRequest) {
        self.close_inline(editor, true);
        let key = merge_key();
        let original = if request.select_all {
            request.text.clone()
        } else {
            // a typed first character applies at once; Escape restores what was there
            let before = current_text(&self.edit, editor, &request);
            self.edit.apply_inline(editor, &request.target, &request.text, &key);
            before
        };
        self.inline = Some(InlineField { text: request.text.clone(), request, original, key, fresh: true });
    }

    /// Ends the inline edit keeping its text (`accept`) or putting the original back.
    fn close_inline(&mut self, editor: &mut Editor, accept: bool) {
        let Some(f) = self.inline.take() else { return };
        let text = if accept { &f.text } else { &f.original };
        self.edit.apply_inline(editor, &f.request.target, text, &f.key);
    }

    /// Leaves edit mode (an inline edit keeps its text).
    pub fn finish(&mut self, editor: &mut Editor) {
        self.close_inline(editor, true);
        self.edit.cancel(editor);
    }
}

/// The text an inline request edits, as it is now.
fn current_text(edit: &WaveEdit, editor: &Editor, request: &InlineRequest) -> String {
    use diagcraft_engine::wave::InlineTarget;
    let d = edit.diagram(editor);
    let ctl = WaveEditController::new(d.clone());
    match request.target {
        InlineTarget::Label { lane, start } => ctl.label_at(lane, start),
        InlineTarget::Name { lane } => ctl.signal(lane).map(|s| s.name.clone()).unwrap_or_default(),
        InlineTarget::EdgeLabel { edge } => d.edge.get(edge).map(|e| parse_edge(e).label).unwrap_or_default(),
        InlineTarget::Title => d.head.text,
    }
}

/// The character a kept chord types: letters (Shift: capitals), digits and the value marks.
fn chord_char(chord: &Chord) -> Option<char> {
    let shift = chord.mods.shift;
    let name = chord.key.name();
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    Some(match (c, shift) {
        (c, false) if c.is_ascii_alphabetic() => c.to_ascii_lowercase(),
        (c, true) if c.is_ascii_alphabetic() => c,
        (c, false) if c.is_ascii_digit() => c,
        ('=', true) | ('+', _) => '+',
        ('\\', true) | ('|', _) => '|',
        ('.', false) => '.',
        ('-', true) => '_',
        (c, false) => c,
        _ => return None,
    })
}

/// The editor's tool on the canvas: the Pointer's place while a waveform is edited.
pub struct WaveTool<'a> {
    pub editor: &'a mut Editor,
    pub wave: &'a mut Option<WaveEditing>,
}

impl WaveTool<'_> {
    /// Runs `f` on the editing and its outcome; the editing ends on `Finish`.
    fn run(&mut self, f: impl FnOnce(&mut WaveEditing, &mut Editor) -> WaveOutcome) {
        let Some(w) = self.wave.as_mut() else { return };
        let outcome = f(w, self.editor);
        if !w.apply(self.editor, outcome) {
            w.finish(self.editor);
            *self.wave = None;
        }
    }

    fn key_chord(&mut self, chord: &Chord) -> bool {
        if chord.mods.cmd {
            let insert = matches!(chord.key, Key::Equals | Key::Plus);
            self.run(|w, editor| {
                w.edit.insert_cycle(editor, insert);
                WaveOutcome::None
            });
            return true;
        }
        if chord.key == Key::F2 {
            self.run(|w, editor| w.edit.key_enter(editor));
            return true;
        }
        let Some(c) = chord_char(chord) else { return false };
        self.run(|w, editor| w.edit.key_char(editor, c));
        true
    }
}

impl CanvasTool for WaveTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        let Some(at) = pointer_at(pointer, cx) else { return ToolAction::Ignored };
        self.run(|w, editor| {
            w.close_inline(editor, true);
            w.edit.press(editor, &at, pointer.clicks)
        });
        cx.request_repaint();
        if self.wave.as_ref().is_some_and(|w| w.edit.is_busy()) { ToolAction::Claimed } else { ToolAction::Done }
    }

    fn drag(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let (Some(at), Some(w)) = (pointer_at(pointer, cx), self.wave.as_mut()) {
            w.edit.drag(self.editor, &at);
        }
    }

    fn release(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = pointer_at(pointer, cx) {
            self.run(|w, editor| w.edit.release(editor, &at));
        }
    }

    fn hover(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        let (Some(at), Some(w)) = (pointer_at(pointer, cx), self.wave.as_mut()) else { return };
        let before = (w.edit.hover, w.ctrl);
        w.edit.hover(self.editor, &at);
        w.ctrl = at.mods.ctrl;
        if before != (w.edit.hover, w.ctrl) {
            cx.request_repaint();
        }
    }

    fn cancel(&mut self, _: CancelReason, _: &mut ToolContext<'_>) {
        if let Some(w) = self.wave.as_mut() {
            w.edit.cancel(self.editor);
        }
    }

    fn claims(&self) -> ToolClaims {
        match self.wave.as_ref() {
            Some(w) if w.inline.is_none() => ToolClaims::NONE.keyboard().deletes().nudges().keys(&CYCLE_KEYS),
            _ => ToolClaims::NONE,
        }
    }

    fn key(&mut self, key: &ToolKey, _: &mut ToolContext<'_>) -> bool {
        if self.wave.as_ref().is_none_or(|w| w.inline.is_some()) {
            return false;
        }
        match key {
            ToolKey::Nudge { direction, mods, .. } => {
                let (dx, dy) = (direction.x.round() as i64, direction.y.round() as i64);
                if let Some(w) = self.wave.as_mut() {
                    w.edit.key_arrow(self.editor, dx, dy, mods.shift);
                }
                true
            }
            ToolKey::Delete { .. } => {
                self.run(|w, editor| {
                    w.edit.key_delete(editor);
                    WaveOutcome::None
                });
                true
            }
            ToolKey::Submit => {
                self.run(|w, editor| w.edit.key_enter(editor));
                true
            }
            ToolKey::Cancel => {
                self.run(|_, _| WaveOutcome::Finish);
                true
            }
            ToolKey::Kept(chord) => self.key_chord(chord),
            _ => false,
        }
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let (Some(space), Some(w)) = (cx.space(), self.wave.as_ref()) else { return };
        paint_overlay(draw, &space.view, self.editor, w);
    }

    fn cursor(&self, _: &ToolContext<'_>) -> Cursor {
        let Some(w) = self.wave.as_ref() else { return Cursor::System(CursorIcon::Default) };
        Cursor::System(match w.edit.cursor(w.ctrl) {
            WaveCursor::Default => CursorIcon::Default,
            WaveCursor::Pointing => CursorIcon::PointingHand,
            WaveCursor::ResizeHorizontal => CursorIcon::ResizeHorizontal,
            WaveCursor::Crosshair => CursorIcon::Crosshair,
            WaveCursor::Grab => CursorIcon::Grab,
            WaveCursor::Grabbing => CursorIcon::Grabbing,
        })
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command(tr("the waveform bar and the WaveJSON Source panel"))
    }
}

// --- painting ------------------------------------------------------------------------------------

/// The four corners of local rect `r` on screen.
fn quad(view: &CanvasView, t: Affine, r: Rect) -> Vec<Pos2> {
    [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)]
        .into_iter()
        .map(|(x, y)| view.to_screen(t * Point::new(x, y)))
        .collect()
}

/// The editor's overlay over the waveform the scene draws.
fn paint_overlay(draw: &Draw<'_>, view: &CanvasView, editor: &Editor, w: &WaveEditing) {
    let edit = &w.edit;
    let (Some(t), Some(l)) = (edit.local_to_page(editor), edit.layout(editor)) else { return };
    let accent = draw.role(|c| c.accent.solid);
    let screen = |p: Point| view.to_screen(t * p);
    // the frame
    let mut frame = quad(view, t, l.rect);
    frame.extend(frame.first().copied());
    draw.dashed(&frame, Dashes::new(5.0, 3.0), DataWidth::points(1.5), accent);
    // lane bands (selected or hovered names) and the cell grid
    let zoom = view.zoom;
    for (li, g) in l.lanes.iter().enumerate() {
        let selected = edit.lanes.is_some_and(|(a, b)| (a..=b).contains(&li));
        let hovered = edit.hover.kind == WaveHitKind::Name && edit.hover.lane == Some(li);
        if selected || hovered {
            let band = quad(view, t, Rect::new(l.rect.x0, g.top, l.rect.x1, g.bottom));
            draw.faded(if selected { 0.18 } else { 0.09 }, |d| d.fill(&PaintShape::Polygon(band), accent));
        }
        let period = g.signal.period_or_1();
        if period * l.cycle_w * zoom < GRID_MIN_PX {
            continue;
        }
        let n = g.signal.wave.chars().count().max(((l.cycles + g.signal.phase_or_0()) / period).ceil() as usize);
        draw.faded(0.16, |d| {
            for c in 0..=n as i64 {
                let x = l.cell_x0(li, c);
                if x < l.wave_x0 - 1e-6 || x > l.wave_x1 + 1e-6 {
                    continue;
                }
                let inset = l.lane_h * 0.08;
                let line = vec![screen(Point::new(x, g.top + inset)), screen(Point::new(x, g.bottom - inset))];
                d.stroke(&PaintShape::Path(line), StrokeWidth::Thin, accent);
            }
        });
    }
    // the hovered cell and the selection
    if edit.hover.kind == WaveHitKind::Cell
        && !edit.is_busy()
        && let (Some(lane), Some(cell)) = (edit.hover.lane, edit.hover.cell)
        && let Some(r) = cell_rect(&l, lane, cell, cell)
    {
        draw.faded(0.11, |d| d.fill(&PaintShape::Polygon(quad(view, t, r)), accent));
    }
    if let Some(sel) = edit.selection
        && let Some(r) = cell_rect(&l, sel.lane, sel.from, sel.to)
    {
        let q = quad(view, t, r);
        draw.faded(0.2, |d| d.fill(&PaintShape::Polygon(q.clone()), accent));
        draw.stroke(&PaintShape::Polygon(q), StrokeWidth::Medium, accent);
    }
    paint_marks(draw, view, editor, w, t, &l);
}

/// The transition handles, the nodes, the selected edge and the gesture feedback.
fn paint_marks(
    draw: &Draw<'_>,
    view: &CanvasView,
    editor: &Editor,
    w: &WaveEditing,
    t: Affine,
    l: &diagcraft_wave::WaveLayout,
) {
    let edit = &w.edit;
    let accent = draw.role(|c| c.accent.solid);
    let glue = draw.role(|c| c.status.good.solid);
    let page = draw.role(|c| c.surface.page);
    let screen = |p: Point| view.to_screen(t * p);
    let d = edit.diagram(editor);
    let all = edit.edge_tool || edit.drawing_edge();
    for tr in wave_transitions(&d, l).iter().filter(|tr| !tr.half && (all || edit.hover.lane == Some(tr.lane))) {
        let hot = edit.hover.kind == WaveHitKind::Transition
            && edit.hover.lane == Some(tr.lane)
            && edit.hover.cell == Some(tr.cell);
        let circle = PaintShape::Circle(screen(tr.pos), if hot { 4.5 } else { 3.2 });
        draw.fill(&circle, if hot { accent } else { page });
        draw.stroke(&circle, StrokeWidth::Thin, accent);
    }
    for p in l.nodes.values() {
        let c = screen(*p) + egui::Vec2::from(NODE_LIFT);
        draw.faded(0.8, |d| d.fill(&PaintShape::Circle(c, 4.0), glue));
    }
    if let Some(geometry) = edit.edge.and_then(|i| d.edge.get(i)).and_then(|e| wave_edge_geometry(l, &parse_edge(e))) {
        let path: BezPath = t * geometry.path;
        draw.faded(0.55, |dr| {
            for (points, _) in path_runs(view, &path) {
                dr.stroke_path(points, DataWidth::points(5.0), accent);
            }
        });
    }
    if let Some((from, to, on_target)) = edit.edge_feedback(editor) {
        let (a, b) = (screen(from), screen(to));
        if on_target {
            draw.stroke(&PaintShape::Circle(b, 6.0), StrokeWidth::Medium, glue);
        }
        draw.dashed(&[a, b], Dashes::new(5.0, 3.0), DataWidth::points(1.5), glue);
    }
    if let Some(y) = edit.drop_feedback(editor) {
        let line = vec![screen(Point::new(l.rect.x0, y)), screen(Point::new(l.rect.x1, y))];
        draw.stroke_path(line, DataWidth::points(2.5), accent);
    }
}

// --- the inline field ----------------------------------------------------------------------------

/// The inline text field over the label, name, edge label or title being edited: Enter or a click
/// elsewhere keeps the text, Escape puts the original back. Every keystroke shows at once and the
/// edit is one undo step.
pub fn inline_field(ui: &mut Ui, view: &CanvasView, editor: &mut Editor, wave: &mut Option<WaveEditing>) {
    let Some(w) = wave.as_mut() else { return };
    let Some(t) = w.edit.local_to_page(editor) else { return };
    let Some(f) = w.inline.as_mut() else { return };
    let corners = quad(view, t, f.request.rect);
    let rect = egui::Rect::from_points(&corners);
    let rect = egui::Rect::from_center_size(rect.center(), rect.size().max(LABEL_EDITOR_MIN.into()));
    let before = f.text.clone();
    let mut field = TextField::new(tr("Waveform text"), Bind::bound(&mut f.text)).submits();
    let mut caret = before.len();
    if std::mem::take(&mut f.fresh) {
        field = field.request_focus(FocusRequest::Take).select_all(f.request.select_all);
        if !f.request.select_all {
            field = field.caret(Bind::bound(&mut caret));
        }
    }
    let out = field.show_at(ui, rect);
    if f.text != before {
        w.edit.apply_inline(editor, &f.request.target, &f.text, &f.key);
    }
    if out.escaped {
        w.close_inline(editor, false);
    } else if out.submitted || out.text_lost_focus {
        w.close_inline(editor, true);
    }
}

// --- the context menu ----------------------------------------------------------------------------

/// What the context menu or the waveform bar asked for.
#[derive(Clone, Debug, PartialEq)]
enum Action {
    SetValue(char),
    EditLabel(usize, usize),
    Cycle(bool),
    AddSignal,
    RenameSignal(usize),
    RemoveSignal,
    Group,
    Ungroup,
    EditEdgeLabel(usize),
    EdgeArrow(usize, &'static str),
    DeleteEdge(usize),
    ChooseArrow(&'static str),
    EditTitle,
    EdgeTool,
    Source,
    Done,
}

/// Runs a bar or menu action; `false` when the editing ends.
fn act(w: &mut WaveEditing, editor: &mut Editor, action: Action) -> bool {
    let e = &mut w.edit;
    let outcome = match action {
        Action::SetValue(v) => {
            e.set_selection_value(editor, v);
            WaveOutcome::None
        }
        Action::EditLabel(lane, cell) => e.edit_label(editor, lane, cell, None),
        Action::Cycle(insert) => {
            e.insert_cycle(editor, insert);
            WaveOutcome::None
        }
        Action::AddSignal => e.add_signal(editor),
        Action::RenameSignal(lane) => e.rename_lane(editor, lane, None),
        Action::RemoveSignal => {
            e.remove_signal(editor);
            WaveOutcome::None
        }
        Action::Group => {
            e.group(editor, "Group");
            WaveOutcome::None
        }
        Action::Ungroup => {
            e.ungroup(editor);
            WaveOutcome::None
        }
        Action::EditEdgeLabel(edge) => e.edit_edge_label(editor, edge),
        Action::EdgeArrow(edge, arrow) => {
            e.set_edge_arrow(editor, edge, arrow);
            WaveOutcome::None
        }
        Action::DeleteEdge(edge) => {
            e.delete_edge(editor, edge);
            WaveOutcome::None
        }
        Action::ChooseArrow(arrow) => {
            e.choose_arrow(editor, arrow);
            WaveOutcome::None
        }
        Action::EditTitle => e.edit_title(editor),
        Action::EdgeTool => {
            e.edge_tool = !e.edge_tool;
            WaveOutcome::None
        }
        Action::Source => {
            w.source_requested = true;
            WaveOutcome::None
        }
        Action::Done => WaveOutcome::Finish,
    };
    w.apply(editor, outcome)
}

/// Runs `action` on the editing, which ends when the action finishes it.
fn act_on(wave: &mut Option<WaveEditing>, editor: &mut Editor, action: Action) {
    let Some(w) = wave.as_mut() else { return };
    if !act(w, editor, action) {
        w.finish(editor);
        *wave = None;
    }
}

/// Opens the context menu at `at` (a secondary click on the canvas): what is under it gets
/// selected, as lDiagrams does.
pub fn open_menu(editor: &Editor, wave: &mut Option<WaveEditing>, at: Pos2, view: &CanvasView) {
    let Some(w) = wave.as_mut() else { return };
    let mut pointer = diagcraft_engine::PointerAt::at(view.to_doc(at));
    pointer.pixel = view.doc_len(1.0);
    let h = w.edit.hit(editor, &pointer);
    if h.kind == WaveHitKind::Outside {
        return;
    }
    let e = &mut w.edit;
    match (h.kind, h.lane, h.cell, h.edge) {
        (WaveHitKind::EdgeLabel, _, _, Some(edge)) => e.select_edge(edge),
        (WaveHitKind::Name, Some(lane), ..) if !e.lanes.is_some_and(|(a, b)| (a..=b).contains(&lane)) => {
            e.select_lanes(lane, lane);
        }
        (WaveHitKind::Cell | WaveHitKind::Transition, Some(lane), Some(cell), _)
            if !e.selection.is_some_and(|s| s.lane == lane && (s.from..=s.to).contains(&cell)) =>
        {
            e.select(lane, cell, cell);
        }
        _ => {}
    }
    w.menu = Some(MenuState { at, kind: h.kind, lane: h.lane, cell: h.cell, edge: h.edge, open: true });
}

/// The value rows of a menu.
fn value_rows(ui: &mut Ui, action: &mut Option<Action>) {
    for (i, c) in VALUE_KEYS.chars().enumerate() {
        if MenuItem::new(value_label(c)).shortcut(c.to_string()).show(ui).ran {
            *action = Some(Action::SetValue(c));
        }
        if i == 7 || i == 11 {
            Divider::horizontal().show(ui);
        }
    }
    Divider::horizontal().show(ui);
    for c in ['|', '.'] {
        if MenuItem::new(value_label(c)).shortcut(c.to_string()).show(ui).ran {
            *action = Some(Action::SetValue(c));
        }
    }
}

/// The context menu while it is open, hanging from `opener` (the canvas).
pub fn context_menu(ui: &mut Ui, opener: &egui::Response, editor: &mut Editor, wave: &mut Option<WaveEditing>) {
    let Some(w) = wave.as_mut() else { return };
    let Some((kind, lane, cell, edge, at, mut open)) =
        w.menu.as_ref().map(|m| (m.kind, m.lane, m.cell, m.edge, m.at, m.open))
    else {
        return;
    };
    let edge_tool = w.edit.edge_tool;
    let bus = match (lane, cell) {
        (Some(lane), Some(cell)) => {
            WaveEditController::new(w.edit.diagram(editor)).value_at(lane, cell).is_some_and(is_bus_char)
        }
        _ => false,
    };
    let can_ungroup = w.edit.can_ungroup(editor);
    let mut action = None;
    let shown = Menu::context(tr("Waveform"), opener).open(Bind::bound(&mut open)).anchor(Anchor::Point(at)).show(
        ui,
        |ui, _| {
            if let (WaveHitKind::EdgeLabel, Some(edge)) = (kind, edge) {
                edge_rows(ui, edge, &mut action);
                return;
            }
            if let Some(lane) = lane {
                lane_rows(ui, (kind, lane, cell), bus, can_ungroup, &mut action);
            }
            item(ui, tr("Edit Title…"), Action::EditTitle, &mut action);
            if MenuItem::new(tr("Edge Tool")).check(edge_tool).show(ui).ran {
                action = Some(Action::EdgeTool);
            }
            item(ui, tr("Show WaveJSON Source"), Action::Source, &mut action);
            item(ui, tr("Done"), Action::Done, &mut action);
        },
    );
    if shown.output.closed.is_some() || !open || action.is_some() {
        w.menu = None;
    } else if let Some(m) = w.menu.as_mut() {
        m.open = open;
    }
    if let Some(action) = action {
        act_on(wave, editor, action);
    }
}

/// The rows of a lane's menu: values, label and cycles on a cell, then the signal rows.
fn lane_rows(
    ui: &mut Ui,
    (kind, lane, cell): (WaveHitKind, usize, Option<usize>),
    bus: bool,
    can_ungroup: bool,
    action: &mut Option<Action>,
) {
    if matches!(kind, WaveHitKind::Cell | WaveHitKind::Transition) {
        Menu::submenu_row(ui, tr("Set Value"), |ui, _| value_rows(ui, action));
        if let (true, Some(cell)) = (bus, cell) {
            item(ui, tr("Edit Label…"), Action::EditLabel(lane, cell), action);
        }
        item(ui, tr("Insert Cycle"), Action::Cycle(true), action);
        item(ui, tr("Delete Cycle"), Action::Cycle(false), action);
        Divider::horizontal().show(ui);
    }
    item(ui, tr("Add Signal Below"), Action::AddSignal, action);
    item(ui, tr("Rename Signal…"), Action::RenameSignal(lane), action);
    item(ui, tr("Remove Signal"), Action::RemoveSignal, action);
    Divider::horizontal().show(ui);
    item(ui, tr("Group Signals"), Action::Group, action);
    if MenuItem::new(tr("Ungroup")).enabled(can_ungroup).show(ui).ran {
        *action = Some(Action::Ungroup);
    }
    Divider::horizontal().show(ui);
}

fn item(ui: &mut Ui, label: &str, run: Action, action: &mut Option<Action>) {
    if MenuItem::new(label.to_owned()).show(ui).ran {
        *action = Some(run);
    }
}

/// The rows of an edge label's menu.
fn edge_rows(ui: &mut Ui, edge: usize, action: &mut Option<Action>) {
    item(ui, tr("Edit Label…"), Action::EditEdgeLabel(edge), action);
    Menu::submenu_row(ui, tr("Arrow Style"), |ui, _| {
        for arrow in EDGE_ARROWS {
            item(ui, arrow, Action::EdgeArrow(edge, arrow), action);
        }
    });
    Divider::horizontal().show(ui);
    item(ui, tr("Delete Edge"), Action::DeleteEdge(edge), action);
}

// --- the waveform bar ----------------------------------------------------------------------------

/// The waveform bar, in the format bar's place while a waveform is edited: signals, values,
/// cycles, the Edge tool and its arrow, the source panel, Done.
pub fn toolbar(ui: &mut Ui, editor: &mut Editor, wave: &mut Option<WaveEditing>) {
    let Some(w) = wave.as_ref() else { return };
    let mut edge_tool = w.edit.edge_tool;
    let arrow = w.edit.edge_arrow.clone();
    let values: Vec<Entry<char>> =
        VALUE_KEYS.chars().chain(['|', '.']).map(|c| Entry::new(c, value_label(c))).collect();
    let arrows: Vec<Entry<String>> = EDGE_ARROWS.iter().map(|a| Entry::new((*a).to_owned(), *a)).collect();
    let mut action = None;
    let _ = Bar::new(tr("Waveform"), BarKind::Tool).show(ui, |ui, _| {
        Text::new(tr("Waveform")).show(ui);
        Divider::vertical().show(ui);
        button(ui, tr("+ Signal"), Action::AddSignal, &mut action);
        button(ui, tr("− Signal"), Action::RemoveSignal, &mut action);
        button(ui, tr("Group"), Action::Group, &mut action);
        button(ui, tr("Ungroup"), Action::Ungroup, &mut action);
        Divider::vertical().show(ui);
        for c in ['0', '1', 'x', 'z'] {
            button(ui, &c.to_string(), Action::SetValue(c), &mut action);
        }
        button(ui, tr("Clock"), Action::SetValue('p'), &mut action);
        if let Some(v) = Select::new(tr("Value"), Bind::given('='), &values).show(ui).events.committed().copied() {
            action = Some(Action::SetValue(v));
        }
        Divider::vertical().show(ui);
        button(ui, tr("+ Cycle"), Action::Cycle(true), &mut action);
        button(ui, tr("− Cycle"), Action::Cycle(false), &mut action);
        Divider::vertical().show(ui);
        let before = edge_tool;
        let _ = ToggleButton::new(tr("Edge"), Bind::bound(&mut edge_tool)).show(ui);
        if edge_tool != before {
            action = Some(Action::EdgeTool);
        }
        if let Some(a) = Select::new(tr("Arrow"), Bind::given(arrow.clone()), &arrows).show(ui).events.committed() {
            action = EDGE_ARROWS.iter().find(|x| **x == a.as_str()).map(|a| Action::ChooseArrow(a));
        }
        Divider::vertical().show(ui);
        button(ui, tr("Source"), Action::Source, &mut action);
        button(ui, tr("Done"), Action::Done, &mut action);
    });
    if let Some(action) = action {
        act_on(wave, editor, action);
    }
}

/// What the Waveform tab of the ribbon asked for.
pub struct WaveAction(Action);

/// The Waveform tab's groups: signals, values, cycles, edges, and the source panel and Done.
pub fn ribbon_groups(row: &mut RibbonRow<'_>, wave: Option<&WaveEditing>, out: &mut Option<WaveAction>) {
    let Some(w) = wave else { return };
    let mut edge_tool = w.edit.edge_tool;
    let arrow = w.edit.edge_arrow.clone();
    let values: Vec<Entry<char>> =
        VALUE_KEYS.chars().chain(['|', '.']).map(|c| Entry::new(c, value_label(c))).collect();
    let arrows: Vec<Entry<String>> = EDGE_ARROWS.iter().map(|a| Entry::new((*a).to_owned(), *a)).collect();
    let mut action = None;
    let group = |key: &'static str, title: &'static str, icon: &'static str| {
        RibbonGroup::new(("wave", key), tr(title), IconId::new(icon).into())
    };
    row.group(group("signals", "Signals", "list"), |ui| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            button(ui, tr("+ Signal"), Action::AddSignal, &mut action);
            button(ui, tr("− Signal"), Action::RemoveSignal, &mut action);
        });
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            button(ui, tr("Group"), Action::Group, &mut action);
            button(ui, tr("Ungroup"), Action::Ungroup, &mut action);
        });
    });
    row.group(group("values", "Values", "audio"), |ui| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            ui.horizontal(|ui| {
                for c in ['0', '1', 'x', 'z'] {
                    button(ui, &c.to_string(), Action::SetValue(c), &mut action);
                }
            });
            button(ui, tr("Clock"), Action::SetValue('p'), &mut action);
            if let Some(v) = Select::new(tr("Value"), Bind::given('='), &values).show(ui).events.committed().copied() {
                action = Some(Action::SetValue(v));
            }
        });
    });
    row.group(group("cycles", "Cycles", "plus"), |ui| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            button(ui, tr("+ Cycle"), Action::Cycle(true), &mut action);
            button(ui, tr("− Cycle"), Action::Cycle(false), &mut action);
        });
    });
    row.group(group("edges", "Edges", "spline"), |ui| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            let before = edge_tool;
            let _ = ToggleButton::new(tr("Edge"), Bind::bound(&mut edge_tool)).show(ui);
            if edge_tool != before {
                action = Some(Action::EdgeTool);
            }
            if let Some(a) = Select::new(tr("Arrow"), Bind::given(arrow.clone()), &arrows).show(ui).events.committed() {
                action = EDGE_ARROWS.iter().find(|x| **x == a.as_str()).map(|a| Action::ChooseArrow(a));
            }
        });
    });
    row.group(group("close", "Waveform", "check"), |ui| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            button(ui, tr("Source"), Action::Source, &mut action);
        });
        if Button::new(tr("Done")).icon(IconId::new("check")).arrangement(Arrangement::Stacked).show(ui).clicked() {
            action = Some(Action::Done);
        }
    });
    if let Some(action) = action {
        *out = Some(WaveAction(action));
    }
}

/// Runs what the Waveform tab asked for.
pub fn act_ribbon(wave: &mut Option<WaveEditing>, editor: &mut Editor, action: WaveAction) {
    act_on(wave, editor, action.0);
}

fn button(ui: &mut Ui, label: &str, run: Action, action: &mut Option<Action>) {
    if Button::new(label.to_owned()).show(ui).clicked() {
        *action = Some(run);
    }
}
