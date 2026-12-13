//! The in-place waveform editor (lDiagrams test_waveform's editor cases: `undoMerge`, the
//! gestures of ui/WaveformEditor as one undo step each).

use diagcraft_engine::wave::{InlineTarget, WaveEdit, WaveOutcome, apply_source, merge_key};
use diagcraft_engine::{Editor, Mods, PointerAt};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Shape, ShapeId, ShapeKind};
use diagcraft_wave::{
    WaveSignal, make_default_waveform_shape, wave_connection_points, wave_diagram_of, wave_json_of, wave_layout_of,
    wave_local_to_page,
};

const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };
const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };

/// An editor over a page with the default waveform (clk `p.......`, data `x.3.4.x.` labelled D0
/// D1, enable `0.1...0.`), edited in place, nothing recorded yet.
fn editing() -> (Editor, WaveEdit) {
    let mut e = Editor::default();
    let id = e.edit_page("Add", |p| p.insert(make_default_waveform_shape(Point::new(80.0, 60.0)), None)).unwrap();
    e.session = diagcraft_engine::Session::new(e.session.document().clone());
    let w = WaveEdit::open(&mut e, id).unwrap();
    (e, w)
}

fn shape(e: &Editor, id: ShapeId) -> &Shape {
    e.page().unwrap().shape(id).unwrap()
}

fn signal(e: &Editor, id: ShapeId, lane: usize) -> WaveSignal {
    let d = wave_diagram_of(shape(e, id));
    d.signal[lane].as_signal().unwrap().clone()
}

/// The page point of local `(x, lane centre)`.
fn on_lane(e: &Editor, id: ShapeId, lane: usize, x: f64) -> PointerAt {
    let s = shape(e, id);
    let l = wave_layout_of(s);
    PointerAt::at(wave_local_to_page(s) * Point::new(x, l.lanes[lane].y_mid))
}

/// The middle of a cell.
fn cell(e: &Editor, id: ShapeId, lane: usize, c: i64) -> PointerAt {
    let l = wave_layout_of(shape(e, id));
    on_lane(e, id, lane, (l.cell_x0(lane, c) + l.cell_x1(lane, c)) / 2.0)
}

/// The transition at the start of a cell.
fn transition(e: &Editor, id: ShapeId, lane: usize, c: i64) -> PointerAt {
    let l = wave_layout_of(shape(e, id));
    on_lane(e, id, lane, l.cell_x0(lane, c) + l.slope_mm / 2.0)
}

/// The name column of a lane.
fn name(e: &Editor, id: ShapeId, lane: usize) -> PointerAt {
    let l = wave_layout_of(shape(e, id));
    on_lane(e, id, lane, (l.name_x + l.wave_x0) / 2.0)
}

fn with(mut p: PointerAt, mods: Mods) -> PointerAt {
    p.mods = mods;
    p
}

#[test]
fn opens_on_waveforms_only() {
    let mut e = Editor::default();
    let id = e.edit_page("Add", |p| crate::add_rect(p, (20.0, 20.0), (10.0, 10.0))).unwrap();
    assert!(WaveEdit::open(&mut e, id).is_none());
    let (e, w) = editing();
    assert_eq!(e.selection(), vec![w.id]);
    assert!(w.is_alive(&e));
    assert_eq!(shape(&e, w.id).kind, ShapeKind::Waveform);
}

/// lDiagrams `undoMerge`: the keystrokes of one label edit are one step, the next edit is
/// another; undo restores the payload (connection points synced), redo the label.
#[test]
fn undo_merge() {
    let (mut e, mut w) = editing();
    let id = w.id;
    let original = wave_json_of(shape(&e, id));
    let target = InlineTarget::Label { lane: 1, start: 2 };
    let key = merge_key();
    assert!(w.apply_inline(&mut e, &target, "X", &key));
    assert!(w.apply_inline(&mut e, &target, "XY", &key));
    assert_eq!(e.session.undo_count(), 1); // merged
    assert_eq!(signal(&e, id, 1).data[0], "XY");
    w.select(2, 0, 0);
    w.set_selection_value(&mut e, '1');
    assert_eq!(e.session.undo_count(), 2);
    e.undo();
    e.undo();
    assert_eq!(wave_json_of(shape(&e, id)), original);
    let s = shape(&e, id);
    assert_eq!(s.connections.len(), wave_connection_points(&wave_diagram_of(s), &wave_layout_of(s)).len());
    e.redo();
    assert_eq!(signal(&e, id, 1).data[0], "XY");
}

#[test]
fn inline_edit_typed_back_leaves_no_step() {
    let (mut e, w) = editing();
    let key = merge_key();
    let target = InlineTarget::Name { lane: 0 };
    assert!(w.apply_inline(&mut e, &target, "clock", &key));
    assert!(w.apply_inline(&mut e, &target, "clk", &key)); // Escape puts the original back
    assert_eq!(e.session.undo_count(), 0);
    assert!(!e.session.is_modified());
}

#[test]
fn click_toggles_and_a_drag_paints_as_one_step() {
    let (mut e, mut w) = editing();
    let id = w.id;
    let at = cell(&e, id, 2, 0);
    assert_eq!(w.press(&mut e, &at, 1), WaveOutcome::None);
    assert_eq!(signal(&e, id, 2).wave, "101...0.");
    let at = cell(&e, id, 2, 4);
    w.drag(&mut e, &at);
    let at = cell(&e, id, 2, 4);
    w.release(&mut e, &at);
    assert_eq!(signal(&e, id, 2).wave, "1.....0.");
    assert_eq!(e.session.undo_count(), 1);
    let sel = w.selection.unwrap();
    assert_eq!((sel.lane, sel.from, sel.to), (2, 0, 4));
    e.undo();
    assert_eq!(signal(&e, id, 2).wave, "0.1...0.");
}

#[test]
fn cancelled_paint_leaves_no_step() {
    let (mut e, mut w) = editing();
    let id = w.id;
    let at = cell(&e, id, 2, 0);
    w.press(&mut e, &at, 1);
    let at = cell(&e, id, 2, 3);
    w.drag(&mut e, &at);
    w.cancel(&mut e);
    assert_eq!(signal(&e, id, 2).wave, "0.1...0.");
    assert_eq!(e.session.undo_count(), 0);
}

#[test]
fn a_press_on_a_bus_selects_and_a_double_click_edits_its_label() {
    let (mut e, mut w) = editing();
    let id = w.id;
    let at = cell(&e, id, 1, 3);
    w.press(&mut e, &at, 1);
    let at = cell(&e, id, 1, 5);
    w.drag(&mut e, &at);
    let at = cell(&e, id, 1, 5);
    w.release(&mut e, &at);
    assert_eq!(e.session.undo_count(), 0);
    let sel = w.selection.unwrap();
    assert_eq!((sel.lane, sel.from, sel.to), (1, 3, 5));
    let at = cell(&e, id, 1, 3);
    let WaveOutcome::Inline(r) = w.press(&mut e, &at, 2) else { panic!("no inline edit") };
    assert_eq!(r.target, InlineTarget::Label { lane: 1, start: 2 });
    assert_eq!(r.text, "D0");
    assert!(r.select_all);
}

#[test]
fn typing_sets_values_and_advances() {
    let (mut e, mut w) = editing();
    let id = w.id;
    w.select(2, 0, 0);
    for c in ['1', '1', 'x'] {
        assert_eq!(w.key_char(&mut e, c), WaveOutcome::None);
    }
    assert!(signal(&e, id, 2).wave.starts_with("1.x"));
    assert_eq!(w.selection.unwrap().from, 3);
    assert_eq!(e.session.undo_count(), 3);
    // `|` toggles a gap, `.` extends the previous value
    w.select(0, 3, 3);
    w.key_char(&mut e, '|');
    assert_eq!(signal(&e, id, 0).wave, "p..|....");
    // typing on a bus cell starts its label with the character typed
    w.select(1, 4, 4);
    let WaveOutcome::Inline(r) = w.key_char(&mut e, 'A') else { panic!("no inline edit") };
    assert_eq!((r.target, r.text.as_str(), r.select_all), (InlineTarget::Label { lane: 1, start: 4 }, "A", false));
    // typing on a selected name renames it
    w.select_lanes(2, 2);
    let WaveOutcome::Inline(r) = w.key_char(&mut e, 'q') else { panic!("no inline edit") };
    assert_eq!(r.target, InlineTarget::Name { lane: 2 });
}

#[test]
fn arrows_move_and_extend_the_selection() {
    let (e, mut w) = editing();
    w.key_arrow(&e, 1, 0, false); // nothing selected: the first cell
    assert_eq!(w.selection.map(|s| (s.lane, s.from, s.to)), Some((0, 0, 0)));
    w.key_arrow(&e, 1, 0, false);
    w.key_arrow(&e, 1, 0, true);
    w.key_arrow(&e, 1, 0, true);
    assert_eq!(w.selection.map(|s| (s.lane, s.from, s.to)), Some((0, 1, 3)));
    w.key_arrow(&e, 0, 1, false);
    assert_eq!(w.selection.map(|s| (s.lane, s.from, s.to)), Some((1, 1, 3)));
    w.select_lanes(1, 1);
    w.key_arrow(&e, 0, 1, false);
    assert_eq!(w.lanes, Some((2, 2)));
}

#[test]
fn retimed_back_to_the_start_leaves_no_step() {
    let (mut e, mut w) = editing();
    let id = w.id;
    let original = wave_json_of(shape(&e, id));
    let at = transition(&e, id, 2, 2);
    w.press(&mut e, &at, 1);
    let at = transition(&e, id, 2, 4);
    w.drag(&mut e, &at);
    assert_eq!(signal(&e, id, 2).wave, "0...1.0.");
    let at = transition(&e, id, 2, 2);
    w.drag(&mut e, &at);
    let at = transition(&e, id, 2, 2);
    w.release(&mut e, &at);
    assert_eq!(wave_json_of(shape(&e, id)), original);
    assert_eq!(e.session.undo_count(), 0);
    // retimed and released: one step
    let at = transition(&e, id, 2, 2);
    w.press(&mut e, &at, 1);
    let at = transition(&e, id, 2, 3);
    w.drag(&mut e, &at);
    let at = transition(&e, id, 2, 4);
    w.drag(&mut e, &at);
    let at = transition(&e, id, 2, 4);
    w.release(&mut e, &at);
    assert_eq!(e.session.undo_count(), 1);
    assert_eq!(e.session.undo_text(), Some("Retime Transition"));
}

#[test]
fn a_transition_dragged_to_another_lane_draws_an_edge() {
    let (mut e, mut w) = editing();
    let id = w.id;
    let at = transition(&e, id, 2, 2);
    w.press(&mut e, &at, 1);
    let at = transition(&e, id, 1, 4);
    w.drag(&mut e, &at);
    assert!(w.edge_feedback(&e).is_some_and(|(_, _, on_target)| on_target));
    let at = transition(&e, id, 1, 4);
    let WaveOutcome::Inline(r) = w.release(&mut e, &at) else { panic!("no label edit") };
    assert_eq!(r.target, InlineTarget::EdgeLabel { edge: 0 });
    assert_eq!(w.edge, Some(0));
    let d = wave_diagram_of(shape(&e, id));
    assert_eq!(d.edge, vec!["a<->b"]);
    assert!(w.apply_inline(&mut e, &r.target, "tSU", &merge_key()));
    assert_eq!(wave_diagram_of(shape(&e, id)).edge, vec!["a<->b tSU"]);
    assert_eq!(e.session.undo_count(), 2);
    // Delete removes the selected edge
    w.key_delete(&mut e);
    assert!(wave_diagram_of(shape(&e, id)).edge.is_empty());
}

#[test]
fn names_select_and_ctrl_drag_reorders() {
    let (mut e, mut w) = editing();
    let id = w.id;
    let at = name(&e, id, 0);
    w.press(&mut e, &at, 1);
    let at = name(&e, id, 0);
    w.release(&mut e, &at);
    assert_eq!(w.lanes, Some((0, 0)));
    let at = with(name(&e, id, 1), SHIFT);
    w.press(&mut e, &at, 1);
    assert_eq!(w.lanes, Some((0, 1)));
    let at = with(name(&e, id, 0), CTRL);
    w.press(&mut e, &at, 1);
    let at = name(&e, id, 2);
    w.drag(&mut e, &at);
    assert!(w.drop_feedback(&e).is_some());
    let at = name(&e, id, 2);
    w.release(&mut e, &at);
    assert_eq!(signal(&e, id, 2).name, "clk");
    assert_eq!(w.lanes, Some((2, 2)));
    assert_eq!(e.session.undo_text(), Some("Move Signal"));
    // a double click on a name renames it
    let at = name(&e, id, 0);
    let WaveOutcome::Inline(r) = w.press(&mut e, &at, 2) else { panic!("no rename") };
    assert_eq!((r.target, r.text.as_str()), (InlineTarget::Name { lane: 0 }, "data"));
}

#[test]
fn signals_cycles_and_groups() {
    let (mut e, mut w) = editing();
    let id = w.id;
    w.select_lanes(0, 0);
    let WaveOutcome::Inline(r) = w.add_signal(&mut e) else { panic!("no rename") };
    assert_eq!((r.target, r.text.as_str()), (InlineTarget::Name { lane: 1 }, "sig4"));
    assert_eq!(signal(&e, id, 1).wave, "0.......");
    w.remove_signal(&mut e);
    assert_eq!(signal(&e, id, 1).name, "data");
    w.select(0, 2, 2);
    w.insert_cycle(&mut e, true);
    assert_eq!(signal(&e, id, 2).wave, "0..1...0.");
    w.insert_cycle(&mut e, false);
    assert_eq!(signal(&e, id, 2).wave, "0.1...0.");
    w.select_lanes(1, 2);
    w.group(&mut e, "bus");
    let d = wave_diagram_of(shape(&e, id));
    assert_eq!(d.signal[1].label(), "bus");
    w.select_lanes(1, 1);
    assert!(w.can_ungroup(&e));
    w.ungroup(&mut e);
    assert_eq!(wave_diagram_of(shape(&e, id)).signal.len(), 3);
    assert_eq!(e.session.undo_count(), 6);
}

#[test]
fn a_click_outside_finishes_and_undo_keeps_the_selection_valid() {
    let (mut e, mut w) = editing();
    let id = w.id;
    let far = PointerAt::at(Point::new(-100.0, -100.0));
    assert_eq!(w.press(&mut e, &far, 1), WaveOutcome::Finish);
    w.select_lanes(0, 0);
    w.add_signal(&mut e);
    w.select_lanes(3, 3);
    e.undo();
    w.validate(&e);
    assert_eq!(w.lanes, None);
    assert!(w.is_alive(&e));
    e.edit_page("Delete", |p| p.take(id));
    assert!(!w.is_alive(&e));
}

#[test]
fn source_edits_apply_as_one_step_and_report_errors() {
    let (mut e, w) = editing();
    let target = (w.page, w.id);
    let key = merge_key();
    let err = apply_source(&mut e, target, "{signal: [\n  {name: 'a', wave: '01'},\n  {name: }\n]}", &key).unwrap_err();
    assert_eq!(err.line, 3);
    assert!(err.column > 0);
    assert_eq!(e.session.undo_count(), 0); // the shape keeps its payload
    assert_eq!(apply_source(&mut e, target, "{signal: [{name: 'a', wave: '01'}]}", &key), Ok(true));
    assert_eq!(apply_source(&mut e, target, "{signal: [{name: 'ab', wave: '01'}]}", &key), Ok(true));
    assert_eq!(e.session.undo_count(), 1); // one typing burst
    assert_eq!(wave_json_of(shape(&e, w.id)), diagcraft_wave::to_wave_json(&wave_diagram_of(shape(&e, w.id))));
    assert_eq!(signal(&e, w.id, 0).name, "ab");
    let s = shape(&e, w.id);
    assert_eq!(s.connections.len(), wave_connection_points(&wave_diagram_of(s), &wave_layout_of(s)).len());
    // the same text again changes nothing
    assert_eq!(apply_source(&mut e, target, "{signal:[{name:'ab',wave:'01'}]}", &merge_key()), Ok(false));
    e.undo();
    assert_eq!(signal(&e, w.id, 0).name, "clk");
}
