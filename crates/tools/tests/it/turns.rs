//! Turns: several calls, one undo step (lDiagrams `turnIsOneUndoStep`).

use crate::{count, ok, tools};
use diagcraft_engine::Editor;
use diagcraft_tools::Turn;
use serde_json::json;

#[test]
fn a_turn_is_one_undo_step() {
    let set = tools();
    let mut ed = Editor::default();
    let mut turn = Turn::begin(&mut ed, "Claude: test");
    let mut call = |ed: &mut Editor, name: &str, args: serde_json::Value| {
        set.call_in_turn(&mut turn, ed, name, &args).unwrap_or_else(|e| panic!("{name}: {e}")).data
    };
    let a = call(&mut ed, "place_symbol", json!({"symbol_id": "electronics:regulator", "x": 60, "y": 80}));
    let b = call(&mut ed, "add_shape", json!({"x": 120, "y": 80, "text": "Load"}));
    call(&mut ed, "connect", json!({"from": {"shape": a["id"], "pin": "OUT"}, "to": {"shape": b["id"]}}));
    assert_eq!(ed.session.undo_count(), 0, "nothing recorded while the turn is open");
    assert_eq!(count(&ed, 0), 3, "the changes show at once");
    // undo inside a turn takes back the last call only
    call(&mut ed, "add_shape", json!({"kind": "text", "text": "temp"}));
    assert_eq!(count(&ed, 0), 4);
    call(&mut ed, "undo", json!({}));
    assert_eq!(count(&ed, 0), 3);
    // a page switch keeps the turn's changes
    call(&mut ed, "add_page", json!({"name": "Two"}));
    call(&mut ed, "set_selection", json!({"ids": [a["id"]]}));
    assert_eq!((ed.page_index(), count(&ed, 0)), (0, 3));
    assert!(set.call_in_turn(&mut turn, &mut ed, "redo", &json!({})).is_err(), "no redo after changes in a turn");

    let changes = turn.end(&mut ed);
    assert!(changes.committed);
    assert_eq!(changes.added.len(), 3);
    assert_eq!(changes.count(), 3);
    assert_eq!(ed.session.undo_count(), 1);
    assert_eq!(ed.session.undo_text(), Some("Claude: test"));
    ed.undo();
    assert_eq!((count(&ed, 0), ed.session.document().pages.len()), (0, 1));
    ed.redo();
    assert_eq!((count(&ed, 0), ed.session.document().pages.len()), (3, 2));
}

#[test]
fn a_rolled_back_turn_leaves_nothing() {
    let set = tools();
    let mut ed = Editor::default();
    ok(&set, &mut ed, "add_shape", json!({"x": 10, "y": 10}));
    let before = ed.session.document().clone();
    let mut turn = Turn::begin(&mut ed, "Claude: discarded");
    set.call_in_turn(&mut turn, &mut ed, "add_shape", &json!({"x": 50, "y": 50})).unwrap();
    let failed = set.call_in_turn(&mut turn, &mut ed, "add_shape", &json!({"line": "nope"}));
    assert!(failed.is_err());
    assert_eq!(turn.calls(), 1, "the failed call left no step in the turn");
    turn.rollback(&mut ed);
    assert_eq!(ed.session.document(), &before);
    assert_eq!(ed.session.undo_count(), 1);
}

#[test]
fn undo_in_an_empty_turn_undoes_the_drawing() {
    let set = tools();
    let mut ed = Editor::default();
    ok(&set, &mut ed, "add_shape", json!({"x": 10, "y": 10}));
    let mut turn = Turn::begin(&mut ed, "Claude: undo");
    set.call_in_turn(&mut turn, &mut ed, "undo", &json!({})).unwrap();
    assert_eq!(count(&ed, 0), 0);
    set.call_in_turn(&mut turn, &mut ed, "add_shape", &json!({"x": 20, "y": 20})).unwrap();
    let changes = turn.end(&mut ed);
    assert_eq!(changes.added.len(), 1);
    assert_eq!(count(&ed, 0), 1);
}
