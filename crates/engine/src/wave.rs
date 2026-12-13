//! The in-place waveform editor's model: the selection, the gestures and the operations of
//! lDiagrams ui/WaveformEditor, with no UI. The canvas maps the pointer and the keys onto it and
//! paints what it reports; every gesture is one undo step (the step a drag keeps extending is
//! merged under one key, a drag back to its start leaves none).
//!
//!  * a click on a cell toggles 0/1 (clock: p/n), a drag paints that value; a press on a bus cell
//!    selects (drag: a range); Shift+click extends the selection, Shift+drag from inside it repeats
//!    its pattern (to another lane: copies it there);
//!  * value keys `0 1 x z h l u d p n P N = 2-9` set the selection (typing advances), `.` extends
//!    the previous value, `|` toggles a gap; typing on a bus cell edits its label;
//!  * a transition dragged sideways is retimed; dragged to another lane (or with the Edge tool) it
//!    draws an edge annotation, whose label is then typed;
//!  * a press on a name selects the signal (drag, Shift: several); Ctrl+drag reorders; a double
//!    click renames; a double click on the title edits it, on an edge label edits it;
//!  * the arrows move the selection, Delete removes the selected edge / signals or sets `x`, Enter
//!    or F2 edits what is selected.
//!
//! Points are taken in page mm ([`PointerAt`]) and mapped to the shape's local mm.

use crate::editor::{Editor, PointerAt};
use diagcraft_model::kurbo::{Affine, Point, Rect};
use diagcraft_model::{Document, Shape, ShapeId};
use diagcraft_wave::{
    WaveDiagram, WaveEditController, WaveHit, WaveHitKind, WaveLayout, WaveParseError, cell_rect, edge_label_rect,
    is_bus_char, is_waveform, name_rect, nearest_boundary, parse_edge, parse_wave_json, set_wave_diagram,
    wave_edge_geometry, wave_hit_test, wave_layout_of, wave_local_box, wave_local_to_page, wave_page_to_local,
    wave_style_of,
};
use std::sync::atomic::{AtomicU64, Ordering};

/// A transition is grabbed this close, screen points.
const GRAB_PX: f64 = 5.0;
/// The box takes presses this far outside it, screen points.
const TOLERANCE_PX: f64 = 3.0;
/// A press moved this far is a drag, screen points.
const DRAG_PX: f64 = 3.0;

/// The value keys, in menu order.
pub const VALUE_KEYS: &str = "01xzhludpnPN=23456789";
/// The edge arrow styles the editor offers.
pub const EDGE_ARROWS: [&str; 9] = ["<->", "->", "~>", "-~>", "<~>", "-|>", "|->", "-|-", "+"];

/// Merge keys are unique across editors: a step never merges into another editor's.
static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

/// A fresh merge key for one gesture or one inline edit.
pub fn merge_key() -> String {
    format!("wave-{}", NEXT_KEY.fetch_add(1, Ordering::Relaxed))
}

/// Sets the payload of waveform `id` on page `page` to `d` (canonical WaveJSON, connection points
/// synced) as one undo step labelled `label`, merged with the steps of the same `key`. Returns
/// whether the payload changed.
pub fn set_waveform(
    editor: &mut Editor,
    (page, id): (usize, ShapeId),
    d: &WaveDiagram,
    label: &str,
    key: Option<&str>,
) -> bool {
    let set = |doc: &mut Document| {
        doc.pages
            .get_mut(page)
            .and_then(|p| p.shape_mut(id))
            .filter(|s| is_waveform(s))
            .is_some_and(|s| set_wave_diagram(s, d))
    };
    match key {
        Some(key) => editor.session.edit_merged(label, key, set),
        None => editor.session.edit(label, set),
    }
}

/// The WaveJSON Source panel's apply: parses `text` and sets the waveform's payload to it (an edit
/// of the same typing burst, `key`, merges into one step). The parse error, with its line and
/// column, when the text is no WaveJSON: the shape keeps its payload. `Ok(true)` when the payload
/// changed.
pub fn apply_source(
    editor: &mut Editor,
    target: (usize, ShapeId),
    text: &str,
    key: &str,
) -> Result<bool, WaveParseError> {
    let d = parse_wave_json(text)?;
    Ok(set_waveform(editor, target, &d, "Edit WaveJSON", Some(key)))
}

/// The menu name of a value key.
pub fn value_name(c: char) -> String {
    match c {
        '0' => "Low (0)".into(),
        '1' => "High (1)".into(),
        'x' => "Undefined (x)".into(),
        'z' => "High impedance (z)".into(),
        'h' => "High, sharp edge (h)".into(),
        'l' => "Low, sharp edge (l)".into(),
        'u' => "Pull-up (u)".into(),
        'd' => "Pull-down (d)".into(),
        'p' => "Clock, positive (p)".into(),
        'n' => "Clock, negative (n)".into(),
        'P' => "Clock with arrows (P)".into(),
        'N' => "Negative clock with arrows (N)".into(),
        '=' => "Bus, plain (=)".into(),
        '|' => "Gap marker (|)".into(),
        '.' => "Extend previous value (.)".into(),
        c => format!("Bus, colour {c}"),
    }
}

/// Selected cells `from..=to` of a lane; `anchor` is the end Shift extends from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSelection {
    pub lane: usize,
    pub from: usize,
    pub to: usize,
    pub anchor: usize,
}

/// What an inline text edit changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineTarget {
    /// The label of the bus segment starting at `start`.
    Label { lane: usize, start: usize },
    /// A signal's name.
    Name { lane: usize },
    /// An edge annotation's label.
    EdgeLabel { edge: usize },
    /// The title (`head.text`).
    Title,
}

/// An inline text edit to open: its target, the text it starts with, where (shape-local mm).
/// With `select_all` false the text was typed (the first character): it applies at once and the
/// caret goes to its end.
#[derive(Clone, Debug, PartialEq)]
pub struct InlineRequest {
    pub target: InlineTarget,
    pub text: String,
    pub select_all: bool,
    pub rect: Rect,
}

/// What a pointer event or key asks of the canvas.
#[derive(Clone, Debug, PartialEq)]
pub enum WaveOutcome {
    None,
    /// Leave edit mode.
    Finish,
    /// Open an inline text edit.
    Inline(InlineRequest),
}

/// The cursor the editor asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveCursor {
    Default,
    Pointing,
    ResizeHorizontal,
    Crosshair,
    Grab,
    Grabbing,
}

/// A gesture in progress. Gestures that change the payload keep the diagram they started from and
/// their merge key.
#[derive(Clone, Debug, Default)]
enum Gesture {
    #[default]
    None,
    Paint {
        lane: usize,
        cell: usize,
        value: char,
        base: WaveDiagram,
        key: String,
        label: String,
    },
    Select {
        lane: usize,
        cell: usize,
    },
    NameSelect {
        lane: usize,
    },
    TransitionPress {
        lane: usize,
        cell: usize,
        press: Point,
        base: WaveDiagram,
    },
    Retime {
        lane: usize,
        cell: usize,
        base: WaveDiagram,
        key: String,
    },
    Edge {
        lane: usize,
        cell: usize,
        target: Option<(usize, usize)>,
        at: Point,
    },
    Reorder {
        lane: usize,
        drop: usize,
    },
    Copy {
        press: Point,
        base: WaveDiagram,
        key: String,
    },
}

/// The waveform being edited in place and the editor's state.
#[derive(Clone, Debug)]
pub struct WaveEdit {
    pub page: usize,
    pub id: ShapeId,
    pub selection: Option<CellSelection>,
    /// Signal rows selected by their names.
    pub lanes: Option<(usize, usize)>,
    pub edge: Option<usize>,
    pub hover: WaveHit,
    /// The Edge tool: a drag from a transition (or a cell boundary) to another draws an edge.
    pub edge_tool: bool,
    /// The arrow of the edges drawn.
    pub edge_arrow: String,
    gesture: Gesture,
}

impl WaveEdit {
    /// Edits waveform `id` of the shown page, selecting it; `None` when it is no waveform there.
    pub fn open(editor: &mut Editor, id: ShapeId) -> Option<WaveEdit> {
        let page = editor.page_index();
        editor.page()?.shape(id).filter(|s| is_waveform(s))?;
        editor.cancel();
        editor.set_selection(&[id]);
        Some(WaveEdit {
            page,
            id,
            selection: None,
            lanes: None,
            edge: None,
            hover: WaveHit::default(),
            edge_tool: false,
            edge_arrow: EDGE_ARROWS[0].to_owned(),
            gesture: Gesture::None,
        })
    }

    /// The edited shape, while it exists on its page.
    pub fn shape<'a>(&self, editor: &'a Editor) -> Option<&'a Shape> {
        editor.session.document().pages.get(self.page)?.shape(self.id).filter(|s| is_waveform(s))
    }

    /// Whether the edit goes on: the shape exists on the page shown.
    pub fn is_alive(&self, editor: &Editor) -> bool {
        editor.page_index() == self.page && self.shape(editor).is_some()
    }

    /// The payload now.
    pub fn diagram(&self, editor: &Editor) -> WaveDiagram {
        self.shape(editor).map(diagcraft_wave::wave_diagram_of).unwrap_or_default()
    }

    fn controller(&self, editor: &Editor) -> WaveEditController {
        WaveEditController::new(self.diagram(editor))
    }

    /// The payload laid out in the shape's box.
    pub fn layout(&self, editor: &Editor) -> Option<WaveLayout> {
        self.shape(editor).map(wave_layout_of)
    }

    /// Shape-local mm to page mm.
    pub fn local_to_page(&self, editor: &Editor) -> Option<Affine> {
        self.shape(editor).map(wave_local_to_page)
    }

    /// The shape's box, local mm.
    pub fn local_box(&self, editor: &Editor) -> Option<Rect> {
        self.shape(editor).map(wave_local_box)
    }

    fn to_local(&self, editor: &Editor, at: &PointerAt) -> Option<Point> {
        self.shape(editor).map(|s| wave_page_to_local(s) * at.point)
    }

    /// What is under the pointer.
    pub fn hit(&self, editor: &Editor, at: &PointerAt) -> WaveHit {
        let Some(s) = self.shape(editor) else { return WaveHit::default() };
        let p = wave_page_to_local(s) * at.point;
        let l = wave_layout_of(s);
        let d = diagcraft_wave::wave_diagram_of(s);
        wave_hit_test(&d, &l, &wave_style_of(s), p, (TOLERANCE_PX * at.pixel, GRAB_PX * at.pixel))
    }

    /// Whether a gesture runs.
    pub fn is_busy(&self) -> bool {
        !matches!(self.gesture, Gesture::None)
    }

    /// Records the payload `d` as one undo step labelled `label`, merged with the steps of the same
    /// `key`. Returns whether the payload changed.
    pub fn commit(&self, editor: &mut Editor, d: &WaveDiagram, label: &str, key: Option<&str>) -> bool {
        set_waveform(editor, (self.page, self.id), d, label, key)
    }

    /// Keeps the selections inside the diagram (after an undo, a source edit).
    pub fn validate(&mut self, editor: &Editor) {
        let ctl = self.controller(editor);
        let lanes = ctl.lane_count();
        if self.selection.is_some_and(|s| s.lane >= lanes) {
            self.selection = None;
        }
        if self.lanes.is_some_and(|(_, to)| to >= lanes) {
            self.lanes = None;
        }
        if self.edge.is_some_and(|e| e >= ctl.diagram().edge.len()) {
            self.edge = None;
        }
    }

    // --- selection ------------------------------------------------------------------------------

    /// Selects cells `from..=to` of `lane`, anchored at `from`.
    pub fn select(&mut self, lane: usize, from: usize, to: usize) {
        self.selection = Some(CellSelection { lane, from: from.min(to), to: from.max(to), anchor: from });
        self.lanes = None;
        self.edge = None;
    }

    /// Selects the signal rows `from..=to`.
    pub fn select_lanes(&mut self, from: usize, to: usize) {
        self.lanes = Some((from.min(to), from.max(to)));
        self.selection = None;
        self.edge = None;
    }

    /// Selects edge `edge`.
    pub fn select_edge(&mut self, edge: usize) {
        self.edge = Some(edge);
        self.selection = None;
        self.lanes = None;
    }

    /// Moves the cell selection (the arrows); `extend` (Shift) moves its free end.
    pub fn move_selection(&mut self, editor: &Editor, d_lane: i64, d_cell: i64, extend: bool) {
        let lanes = self.controller(editor).lane_count();
        if lanes == 0 {
            return;
        }
        let Some(sel) = self.selection else {
            self.select(0, 0, 0);
            return;
        };
        let step = |v: usize, d: i64| usize::try_from(v as i64 + d).unwrap_or(0);
        if extend && d_lane == 0 {
            let end = if sel.anchor == sel.from { sel.to } else { sel.from };
            self.select(sel.lane, sel.anchor, step(end, d_cell));
            return;
        }
        let lane = step(sel.lane, d_lane).min(lanes - 1);
        if d_cell == 0 {
            self.select(lane, sel.from, sel.to);
        } else {
            let cell = step(if d_cell < 0 { sel.from } else { sel.to }, d_cell);
            self.select(lane, cell, cell);
        }
    }

    /// Up / Down with signal rows selected: the row above / below.
    fn move_lane_selection(&mut self, editor: &Editor, down: bool) -> bool {
        let Some((from, to)) = self.lanes else { return false };
        let last = self.controller(editor).lane_count().saturating_sub(1);
        let lane = if down { (to + 1).min(last) } else { from.saturating_sub(1) };
        self.select_lanes(lane, lane);
        true
    }

    // --- operations -------------------------------------------------------------------------------

    /// Sets the selected cells to value `v` (`.`: extend the previous value; `|`: toggle gaps). A
    /// single selected cell advances, so typing goes on.
    pub fn set_selection_value(&mut self, editor: &mut Editor, v: char) {
        let Some(sel) = self.selection else { return };
        let mut ctl = self.controller(editor);
        let mut v = v;
        if v == '.' {
            if sel.from == 0 {
                return;
            }
            let Some(prev) = ctl.value_at(sel.lane, sel.from - 1) else { return };
            if is_bus_char(prev) {
                // the previous bus segment goes on over the selection, its label kept
                let start = ctl.segment_start(sel.lane, sel.from - 1).unwrap_or(sel.from - 1);
                let label = ctl.label_at(sel.lane, sel.from - 1);
                ctl.set_value(sel.lane, start, sel.to, prev);
                ctl.set_label(sel.lane, start, &label);
                self.commit(editor, ctl.diagram(), "Extend Value", None);
                return;
            }
            v = prev;
        }
        if v == '|' {
            let mut any = false;
            for c in sel.from..=sel.to {
                any |= ctl.toggle_gap(sel.lane, c);
            }
            if any {
                self.commit(editor, ctl.diagram(), "Toggle Gap", None);
            }
            return;
        }
        ctl.set_value(sel.lane, sel.from, sel.to, v);
        self.commit(editor, ctl.diagram(), &format!("Set {}", value_name(v)), None);
        if sel.from == sel.to {
            self.select(sel.lane, sel.to + 1, sel.to + 1);
        }
    }

    /// Inserts (`insert`) or deletes a cycle at the selection, else at the hovered cell, else at the
    /// end.
    pub fn insert_cycle(&mut self, editor: &mut Editor, insert: bool) {
        let Some(l) = self.layout(editor) else { return };
        let t = match (self.selection, self.hover.lane, self.hover.cell) {
            (Some(sel), _, _) => l.cell_t0(sel.lane, sel.from as i64),
            (None, Some(lane), Some(cell)) => l.cell_t0(lane, cell as i64),
            _ => l.cycles,
        };
        let t = (t + 1e-9).floor();
        let mut ctl = self.controller(editor);
        if insert {
            ctl.insert_cycles(t, 1);
            self.commit(editor, ctl.diagram(), "Insert Cycle", None);
        } else {
            ctl.delete_cycles(t, 1);
            self.commit(editor, ctl.diagram(), "Delete Cycle", None);
        }
    }

    /// Adds a signal below the selected one (at the end with none) and opens its name for typing.
    pub fn add_signal(&mut self, editor: &mut Editor) -> WaveOutcome {
        let mut ctl = self.controller(editor);
        let after = self.lanes.map(|(_, to)| to).or(self.selection.map(|s| s.lane));
        let name = format!("sig{}", ctl.lane_count() + 1);
        let lane = ctl.add_signal(after, &name, "");
        self.commit(editor, ctl.diagram(), "Add Signal", None);
        self.select_lanes(lane, lane);
        self.rename_lane(editor, lane, None)
    }

    /// Removes the selected signals (the lane of the cell selection when no row is selected).
    pub fn remove_signal(&mut self, editor: &mut Editor) {
        let Some((from, to)) = self.lanes.or(self.selection.map(|s| (s.lane, s.lane))) else { return };
        let mut ctl = self.controller(editor);
        for lane in (from..=to).rev() {
            ctl.remove_signal(lane);
        }
        self.commit(editor, ctl.diagram(), "Remove Signal", None);
        self.selection = None;
        self.lanes = None;
    }

    /// Groups the selected signals under `label`.
    pub fn group(&mut self, editor: &mut Editor, label: &str) {
        let Some((from, to)) = self.lanes.or(self.selection.map(|s| (s.lane, s.lane))) else { return };
        let mut ctl = self.controller(editor);
        if ctl.group(from, to, label) {
            self.commit(editor, ctl.diagram(), "Group Signals", None);
        }
    }

    /// Dissolves the group of the selected signal.
    pub fn ungroup(&mut self, editor: &mut Editor) {
        let Some(lane) = self.lanes.map(|(from, _)| from).or(self.selection.map(|s| s.lane)) else { return };
        let mut ctl = self.controller(editor);
        if ctl.ungroup(lane) {
            self.commit(editor, ctl.diagram(), "Ungroup Signals", None);
        }
    }

    /// Whether the selected signal sits in a group (Ungroup applies).
    pub fn can_ungroup(&self, editor: &Editor) -> bool {
        let lane = self.lanes.map(|(from, _)| from).or(self.selection.map(|s| s.lane));
        lane.is_some_and(|lane| self.controller(editor).group_depth(lane) > 0)
    }

    /// Whether signals (or a cell's lane) are selected.
    pub fn has_lane(&self) -> bool {
        self.lanes.is_some() || self.selection.is_some()
    }

    pub fn delete_edge(&mut self, editor: &mut Editor, edge: usize) {
        let mut ctl = self.controller(editor);
        if ctl.remove_edge(edge) {
            self.edge = None;
            self.commit(editor, ctl.diagram(), "Delete Edge", None);
        }
    }

    pub fn set_edge_arrow(&mut self, editor: &mut Editor, edge: usize, arrow: &str) {
        let mut ctl = self.controller(editor);
        if ctl.set_edge_arrow(edge, arrow) {
            self.commit(editor, ctl.diagram(), "Edge Style", None);
        }
    }

    /// Picks the arrow of new edges: the selected edge takes it, and the Edge tool turns on.
    pub fn choose_arrow(&mut self, editor: &mut Editor, arrow: &str) {
        arrow.clone_into(&mut self.edge_arrow);
        if let Some(edge) = self.edge {
            self.set_edge_arrow(editor, edge, arrow);
        }
        self.edge_tool = true;
    }

    // --- inline edits -----------------------------------------------------------------------------

    /// Edits the label of the bus segment at `cell` of `lane`; `typed` starts it with a typed text.
    pub fn edit_label(&self, editor: &Editor, lane: usize, cell: usize, typed: Option<&str>) -> WaveOutcome {
        let ctl = self.controller(editor);
        let Some(start) = ctl.segment_start(lane, cell).filter(|&s| ctl.value_at(lane, s).is_some_and(is_bus_char))
        else {
            return WaveOutcome::None;
        };
        let end = ctl.segment_end(lane, cell).unwrap_or(start);
        let Some(rect) = self.layout(editor).and_then(|l| cell_rect(&l, lane, start, end)) else {
            return WaveOutcome::None;
        };
        let target = InlineTarget::Label { lane, start };
        WaveOutcome::Inline(match typed {
            Some(t) => InlineRequest { target, text: t.to_owned(), select_all: false, rect },
            None => InlineRequest { target, text: ctl.label_at(lane, start), select_all: true, rect },
        })
    }

    /// Renames signal `lane`; `typed` starts it with a typed text.
    pub fn rename_lane(&self, editor: &Editor, lane: usize, typed: Option<&str>) -> WaveOutcome {
        let ctl = self.controller(editor);
        let Some(name) = ctl.signal(lane).map(|s| s.name.clone()) else { return WaveOutcome::None };
        let Some(rect) = self.layout(editor).and_then(|l| name_rect(&l, lane)) else { return WaveOutcome::None };
        let target = InlineTarget::Name { lane };
        WaveOutcome::Inline(match typed.filter(|t| *t != name) {
            Some(t) => InlineRequest { target, text: t.to_owned(), select_all: false, rect },
            None => InlineRequest { target, text: name, select_all: true, rect },
        })
    }

    /// Edits the label of edge `edge`.
    pub fn edit_edge_label(&self, editor: &Editor, edge: usize) -> WaveOutcome {
        let (Some(s), d) = (self.shape(editor), self.diagram(editor)) else { return WaveOutcome::None };
        let l = wave_layout_of(s);
        let Some(text) = d.edge.get(edge) else { return WaveOutcome::None };
        let e = parse_edge(text);
        let Some(g) = wave_edge_geometry(&l, &e) else { return WaveOutcome::None };
        let rect = edge_label_rect(&d, &l, edge, &wave_style_of(s))
            .unwrap_or_else(|| Rect::from_center_size(g.mid, (l.font_mm * 6.0, l.font_mm * 1.4)));
        WaveOutcome::Inline(InlineRequest {
            target: InlineTarget::EdgeLabel { edge },
            text: e.label,
            select_all: true,
            rect,
        })
    }

    /// Edits the title.
    pub fn edit_title(&self, editor: &Editor) -> WaveOutcome {
        let Some(l) = self.layout(editor) else { return WaveOutcome::None };
        let d = self.diagram(editor);
        let y = l.rect.y0 + l.font_mm;
        let rect = Rect::new(l.rect.x0, y - l.font_mm * 0.8, l.rect.x1, y + l.font_mm * 0.8);
        WaveOutcome::Inline(InlineRequest { target: InlineTarget::Title, text: d.head.text, select_all: true, rect })
    }

    /// Applies an inline edit's text, merged with the other changes of the same edit (`key`).
    pub fn apply_inline(&self, editor: &mut Editor, target: &InlineTarget, text: &str, key: &str) -> bool {
        let mut ctl = self.controller(editor);
        let (changed, label) = match *target {
            InlineTarget::Label { lane, start } => (ctl.set_label(lane, start, text), "Edit Label"),
            InlineTarget::Name { lane } => (ctl.rename_signal(lane, text), "Rename Signal"),
            InlineTarget::EdgeLabel { edge } => (ctl.set_edge_label(edge, text), "Edit Edge Label"),
            InlineTarget::Title => {
                let d = ctl.diagram_mut();
                let changed = d.head.text != text || d.head.raw_text.is_some();
                text.clone_into(&mut d.head.text);
                d.head.raw_text = None;
                (changed, "Edit Title")
            }
        };
        changed && self.commit(editor, ctl.diagram(), label, Some(key))
    }

    // --- pointer ----------------------------------------------------------------------------------

    /// The pointer moved with no gesture running.
    pub fn hover(&mut self, editor: &Editor, at: &PointerAt) {
        self.hover = self.hit(editor, at);
    }

    /// The cursor for the hovered part or the running gesture; `ctrl` is held.
    pub fn cursor(&self, ctrl: bool) -> WaveCursor {
        match &self.gesture {
            Gesture::Reorder { .. } => return WaveCursor::Grabbing,
            Gesture::Retime { .. } | Gesture::TransitionPress { .. } => return WaveCursor::ResizeHorizontal,
            Gesture::Edge { .. } => return WaveCursor::Crosshair,
            _ => {}
        }
        if self.edge_tool {
            return WaveCursor::Crosshair;
        }
        match self.hover.kind {
            WaveHitKind::Transition => WaveCursor::ResizeHorizontal,
            WaveHitKind::Name if ctrl => WaveCursor::Grab,
            WaveHitKind::Cell | WaveHitKind::EdgeLabel => WaveCursor::Pointing,
            _ => WaveCursor::Default,
        }
    }

    /// A press of the primary button; `clicks` 2 for a double click.
    pub fn press(&mut self, editor: &mut Editor, at: &PointerAt, clicks: u32) -> WaveOutcome {
        let h = self.hit(editor, at);
        self.hover = h;
        self.gesture = Gesture::None;
        if clicks >= 2
            && let Some(outcome) = self.double_click(editor, &h)
        {
            return outcome;
        }
        let Some(local) = self.to_local(editor, at) else { return WaveOutcome::Finish };
        match h.kind {
            WaveHitKind::Outside => WaveOutcome::Finish,
            WaveHitKind::None | WaveHitKind::Header => WaveOutcome::None,
            WaveHitKind::EdgeLabel => {
                if let Some(edge) = h.edge {
                    self.select_edge(edge);
                }
                WaveOutcome::None
            }
            WaveHitKind::Name => {
                self.press_name(&h, at.mods.ctrl, at.mods.shift);
                WaveOutcome::None
            }
            WaveHitKind::Transition => {
                let (Some(lane), Some(cell)) = (h.lane, h.cell) else { return WaveOutcome::None };
                self.gesture = if self.edge_tool {
                    Gesture::Edge { lane, cell, target: None, at: local }
                } else {
                    Gesture::TransitionPress { lane, cell, press: local, base: self.diagram(editor) }
                };
                WaveOutcome::None
            }
            WaveHitKind::Cell => {
                let (Some(lane), Some(cell)) = (h.lane, h.cell) else { return WaveOutcome::None };
                self.press_cell(editor, lane, cell, local, at.mods.shift);
                WaveOutcome::None
            }
        }
    }

    /// A double click: renames, edits a label or the title; `None` to handle it as a press (a
    /// second toggle).
    fn double_click(&mut self, editor: &Editor, h: &WaveHit) -> Option<WaveOutcome> {
        match (h.kind, h.lane, h.cell, h.edge) {
            (WaveHitKind::Name, Some(lane), ..) => Some(self.rename_lane(editor, lane, None)),
            (WaveHitKind::EdgeLabel, _, _, Some(edge)) => Some(self.edit_edge_label(editor, edge)),
            (WaveHitKind::Header, ..) => Some(self.edit_title(editor)),
            (WaveHitKind::Cell, Some(lane), Some(cell), _)
                if self.controller(editor).value_at(lane, cell).is_some_and(is_bus_char) =>
            {
                Some(self.edit_label(editor, lane, cell, None))
            }
            _ => None,
        }
    }

    fn press_name(&mut self, h: &WaveHit, ctrl: bool, shift: bool) {
        let Some(lane) = h.lane else { return };
        if ctrl {
            self.gesture = Gesture::Reorder { lane, drop: lane };
        } else if let (true, Some((from, _))) = (shift, self.lanes) {
            self.select_lanes(from, lane);
        } else {
            self.select_lanes(lane, lane);
            self.gesture = Gesture::NameSelect { lane };
        }
    }

    fn press_cell(&mut self, editor: &mut Editor, lane: usize, cell: usize, local: Point, shift: bool) {
        if self.edge_tool {
            self.gesture = Gesture::Edge { lane, cell, target: None, at: local };
            return;
        }
        if shift {
            match self.selection.filter(|s| s.lane == lane) {
                Some(s) if (s.from..=s.to).contains(&cell) => {
                    self.gesture = Gesture::Copy { press: local, base: self.diagram(editor), key: merge_key() };
                }
                Some(s) => self.select(lane, s.anchor, cell),
                None => self.select(lane, cell, cell),
            }
            return;
        }
        self.select(lane, cell, cell);
        let mut ctl = self.controller(editor);
        let value = ctl.value_at(lane, cell);
        if value.is_some_and(is_bus_char) || ctl.signal(lane).is_none_or(|s| s.is_spacer()) {
            self.gesture = Gesture::Select { lane, cell };
            return;
        }
        let base = ctl.diagram().clone();
        let Some(value) = ctl.toggle(lane, cell) else { return };
        let (key, label) = (merge_key(), format!("Toggle {}", value_name(value)));
        self.commit(editor, ctl.diagram(), &label, Some(&key));
        self.gesture = Gesture::Paint { lane, cell, value, base, key, label };
    }

    /// The pointer moved during a gesture.
    pub fn drag(&mut self, editor: &mut Editor, at: &PointerAt) {
        let (Some(local), Some(l)) = (self.to_local(editor, at), self.layout(editor)) else { return };
        let cell_of = |lane: usize| l.cell_at(lane, local.x).map_or(0, |c| c.max(0) as usize);
        match &mut self.gesture {
            Gesture::None => {}
            Gesture::Paint { lane, cell, value, base, key, label } => {
                let (lane, cell, value) = (*lane, *cell, *value);
                let (key, label) = (key.clone(), label.clone());
                let mut ctl = WaveEditController::new(base.clone());
                let c = cell_of(lane);
                if c == cell {
                    ctl.toggle(lane, cell);
                } else {
                    ctl.set_value(lane, c.min(cell), c.max(cell), value);
                }
                self.commit(editor, ctl.diagram(), &label, Some(&key));
                self.select(lane, cell, c);
            }
            Gesture::Select { lane, cell } => {
                let (lane, cell) = (*lane, *cell);
                let c = cell_of(lane);
                self.select(lane, cell, c);
            }
            Gesture::NameSelect { lane } => {
                let lane = *lane;
                if let Some(to) = l.lane_at(local.y) {
                    self.select_lanes(lane, to);
                }
            }
            Gesture::TransitionPress { .. } => self.leave_transition_press(editor, at, local, &l),
            Gesture::Retime { lane, cell, base, key } => {
                let b = nearest_boundary(&l, *lane, local.x).map_or(1, |b| b.max(1) as usize);
                let mut ctl = WaveEditController::new(base.clone());
                ctl.retime(*lane, *cell, b);
                let key = key.clone();
                // back at the start the merged step goes
                self.commit(editor, ctl.diagram(), "Retime Transition", Some(&key));
            }
            Gesture::Edge { lane, cell, target, at: point } => {
                *point = local;
                *target = l
                    .lane_at(local.y)
                    .filter(|_| local.x >= l.wave_x0 - 2.0)
                    .and_then(|to| nearest_boundary(&l, to, local.x).map(|b| (to, b.max(0) as usize)))
                    .filter(|t| *t != (*lane, *cell));
            }
            Gesture::Reorder { drop, .. } => {
                if let Some(to) = l.lane_at(local.y) {
                    *drop = to;
                }
            }
            Gesture::Copy { base, key, .. } => {
                let (base, key) = (base.clone(), key.clone());
                self.copy_to(editor, &l, local, base, &key);
            }
        }
    }

    /// A pressed transition moved: across lanes it draws an edge, sideways it retimes.
    fn leave_transition_press(&mut self, editor: &mut Editor, at: &PointerAt, local: Point, l: &WaveLayout) {
        let Gesture::TransitionPress { lane, cell, press, base } = std::mem::take(&mut self.gesture) else { return };
        let d = local - press;
        let px = at.pixel.max(1e-9);
        self.gesture = if d.y.abs() > l.lane_h * 0.5 {
            Gesture::Edge { lane, cell, target: None, at: local }
        } else if d.x.abs() > DRAG_PX * px {
            Gesture::Retime { lane, cell, base, key: merge_key() }
        } else {
            Gesture::TransitionPress { lane, cell, press, base }
        };
        if !matches!(self.gesture, Gesture::TransitionPress { .. }) {
            self.drag(editor, at);
        }
    }

    /// Shift+drag from inside the selection: repeats its pattern up to the pointer (on its own lane
    /// after it, on another lane from the pointer on).
    fn copy_to(&self, editor: &mut Editor, l: &WaveLayout, local: Point, base: WaveDiagram, key: &str) {
        let (Some(sel), Some(lane)) = (self.selection, l.lane_at(local.y)) else { return };
        let c = l.cell_at(lane, local.x).map_or(0, |c| c.max(0) as usize);
        let mut ctl = WaveEditController::new(base);
        if lane == sel.lane {
            if c > sel.to {
                ctl.copy_pattern(sel.lane, (sel.from, sel.to), lane, (sel.to + 1, c));
            }
        } else {
            ctl.copy_pattern(sel.lane, (sel.from, sel.to), lane, (c, c + (sel.to - sel.from)));
        }
        self.commit(editor, ctl.diagram(), "Copy Pattern", Some(key));
    }

    /// The button came up: ends the gesture (an edge is added and its label opens).
    pub fn release(&mut self, editor: &mut Editor, at: &PointerAt) -> WaveOutcome {
        match std::mem::take(&mut self.gesture) {
            Gesture::Edge { lane, cell, target: Some(to), .. } => {
                let mut ctl = self.controller(editor);
                if let Some(edge) = ctl.add_edge((lane, cell), to, &self.edge_arrow, "") {
                    self.commit(editor, ctl.diagram(), "Add Edge", None);
                    self.select_edge(edge);
                    return self.edit_edge_label(editor, edge);
                }
            }
            Gesture::Reorder { lane, drop } if drop != lane => {
                let mut ctl = self.controller(editor);
                if ctl.move_lane(lane, drop) {
                    self.commit(editor, ctl.diagram(), "Move Signal", None);
                    self.select_lanes(drop, drop);
                }
            }
            Gesture::TransitionPress { lane, cell, .. } => self.select(lane, cell, cell),
            Gesture::Copy { press, .. } => {
                // a click inside the selection: the selection shrinks to the cell
                let moved = self.to_local(editor, at).is_some_and(|p| (p - press).hypot() >= DRAG_PX * at.pixel);
                let h = self.hit(editor, at);
                if let (false, WaveHitKind::Cell, Some(lane), Some(cell)) = (moved, h.kind, h.lane, h.cell) {
                    self.select(lane, cell, cell);
                }
            }
            _ => {}
        }
        WaveOutcome::None
    }

    /// The gesture ends without a commit (Escape during a drag): the payload goes back to where it
    /// started.
    pub fn cancel(&mut self, editor: &mut Editor) {
        match std::mem::take(&mut self.gesture) {
            Gesture::Paint { base, key, label, .. } => {
                self.commit(editor, &base, &label, Some(&key));
            }
            Gesture::Retime { base, key, .. } => {
                self.commit(editor, &base, "Retime Transition", Some(&key));
            }
            Gesture::Copy { base, key, .. } => {
                self.commit(editor, &base, "Copy Pattern", Some(&key));
            }
            _ => {}
        }
    }

    // --- keys -------------------------------------------------------------------------------------

    /// A typed character: on a lone selected signal it renames, on a bus cell it edits the label,
    /// a value key sets the selection.
    pub fn key_char(&mut self, editor: &mut Editor, c: char) -> WaveOutcome {
        let typed = c.to_string();
        if let Some((lane, _)) = self.lanes.filter(|(from, to)| from == to) {
            return self.rename_lane(editor, lane, Some(&typed));
        }
        let Some(sel) = self.selection else { return WaveOutcome::None };
        if self.controller(editor).value_at(sel.lane, sel.from).is_some_and(is_bus_char) {
            return self.edit_label(editor, sel.lane, sel.from, Some(&typed));
        }
        if VALUE_KEYS.contains(c) || c == '.' || c == '|' {
            self.set_selection_value(editor, c);
        }
        WaveOutcome::None
    }

    /// An arrow key: a cell step sideways (Shift extends), a lane step up and down.
    pub fn key_arrow(&mut self, editor: &Editor, dx: i64, dy: i64, shift: bool) {
        if dy != 0 && self.move_lane_selection(editor, dy > 0) {
            return;
        }
        self.move_selection(editor, dy, dx, shift);
    }

    /// Delete or Backspace: the selected edge, the selected signals, else the cells become `x`.
    pub fn key_delete(&mut self, editor: &mut Editor) {
        if let Some(edge) = self.edge {
            self.delete_edge(editor, edge);
        } else if self.lanes.is_some() {
            self.remove_signal(editor);
        } else {
            self.set_selection_value(editor, 'x');
        }
    }

    /// Enter or F2: edits the selected edge's label, signal's name or bus segment's label.
    pub fn key_enter(&mut self, editor: &Editor) -> WaveOutcome {
        if let Some(edge) = self.edge {
            self.edit_edge_label(editor, edge)
        } else if let Some((from, _)) = self.lanes {
            self.rename_lane(editor, from, None)
        } else if let Some(sel) = self.selection {
            self.edit_label(editor, sel.lane, sel.from, None)
        } else {
            WaveOutcome::None
        }
    }

    // --- feedback ---------------------------------------------------------------------------------

    /// The edge being drawn: from the transition, to the target boundary (`true`) or the pointer,
    /// local mm.
    pub fn edge_feedback(&self, editor: &Editor) -> Option<(Point, Point, bool)> {
        let Gesture::Edge { lane, cell, target, at } = &self.gesture else { return None };
        let l = self.layout(editor)?;
        let point = |lane: usize, cell: usize| {
            l.lanes.get(lane).map(|g| Point::new(l.cell_x0(lane, cell as i64) + l.slope_mm / 2.0, g.y_mid))
        };
        let from = point(*lane, *cell)?;
        match target.and_then(|(lane, cell)| point(lane, cell)) {
            Some(to) => Some((from, to, true)),
            None => Some((from, *at, false)),
        }
    }

    /// Where a dragged signal would go: the y of the drop line, local mm.
    pub fn drop_feedback(&self, editor: &Editor) -> Option<f64> {
        let Gesture::Reorder { lane, drop } = self.gesture else { return None };
        let l = self.layout(editor)?;
        let g = l.lanes.get(drop)?;
        (drop != lane).then_some(if drop > lane { g.bottom } else { g.top })
    }

    /// Whether the Edge gesture runs (every transition shows its handle).
    pub fn drawing_edge(&self) -> bool {
        matches!(self.gesture, Gesture::Edge { .. })
    }
}
