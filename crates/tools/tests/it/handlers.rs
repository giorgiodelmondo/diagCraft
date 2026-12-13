//! The handlers (lDiagrams `placeConnectDescribe`, `mcpCallIsOneUndoStepAndFailuresLeaveNothing`,
//! `updateDeleteSelectionUndo`).

use crate::{count, fails, ok, tools};
use diagcraft_engine::Editor;
use diagcraft_model::{GlueMode, ShapeId, names};
use diagcraft_tools::ErrorCode;
use serde_json::json;

#[test]
fn place_connect_describe() {
    let set = tools();
    let mut ed = Editor::default();
    let hits = ok(&set, &mut ed, "search_symbols", json!({"query": "voltage regulator"}));
    let results = hits["results"].as_array().unwrap();
    assert!(results.iter().any(|h| h["id"] == "electronics:regulator"), "{hits}");
    let none = ok(&set, &mut ed, "search_symbols", json!({"query": "zzqxv"}));
    assert!(none["results"].as_array().unwrap().is_empty() && none["hint"].is_string());

    let reg = ok(
        &set,
        &mut ed,
        "place_symbol",
        json!({"symbol_id": "electronics:regulator", "x": 60, "y": 80, "data": {"Load": 20}}),
    );
    assert_eq!(reg["data"]["RefDes"], "U1");
    assert_eq!(reg["data"]["Load"], 20);
    connect_and_describe(set, ed, &reg);
}

/// The second half of [`place_connect_describe`]: `reg` is a placed regulator.
fn connect_and_describe(set: diagcraft_tools::ToolSet, mut ed: Editor, reg: &serde_json::Value) {
    let res = ok(
        &set,
        &mut ed,
        "place_symbol",
        json!({"symbol_id": "electronics:resistor", "x": 100, "y": 80, "refdes": "R7", "value": "4k7"}),
    );
    assert_eq!(res["text"], "R7\n4k7");

    let wire = ok(
        &set,
        &mut ed,
        "connect",
        json!({"from": {"shape": reg["id"], "pin": "out"}, "to": {"shape": res["id"], "pin": 1}, "end_arrow": false}),
    );
    assert_eq!(wire["from"]["glue"], "pinned");
    assert_eq!(wire["from"]["pin"], "OUT");
    let page = &ed.session.document().pages[0];
    let c = page.shape(ShapeId::parse(wire["id"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(c.ends[0].mode, GlueMode::Pinned);
    assert_eq!(c.ends[0].pin, Some(2), "regulator OUT is its third pin");
    assert_eq!(c.ends[1].pin, Some(0));
    assert_eq!(c.number(names::END_ARROW), 0.0);

    // Pins-only symbols without an explicit pin: the nearest free pin.
    let wire2 = ok(&set, &mut ed, "connect", json!({"from": {"x": 20, "y": 80}, "to": {"shape": reg["id"]}}));
    assert_eq!(wire2["to"]["pin"], "IN");

    // A bad pin: a structured error, nothing added, no undo step.
    let (before, steps) = (count(&ed, 0), ed.session.undo_count());
    let bad =
        fails(&set, &mut ed, "connect", json!({"from": {"shape": reg["id"], "pin": "VDD"}, "to": {"x": 0, "y": 0}}));
    assert_eq!(bad.code, ErrorCode::InvalidInput);
    assert!(bad.message.contains("no pin"), "{}", bad.message);
    assert!(bad.text().contains("\"ok\":false"));
    assert_eq!((count(&ed, 0), ed.session.undo_count()), (before, steps));

    let desc = ok(&set, &mut ed, "describe_page", json!({}));
    assert_eq!(desc["shapes"].as_array().unwrap().len(), 2);
    assert_eq!(desc["connectors"].as_array().unwrap().len(), 2);
    assert_eq!(desc["width"], 297);
    let got = ok(&set, &mut ed, "get_shape", json!({"id": reg["id"]}));
    assert!(got["cells"].is_object() && got["bounds"]["w"].as_f64().unwrap() > 0.0);
    assert_eq!(got["pins"].as_array().unwrap().len(), 3);
    assert!(got["pins"][0]["at"].is_object());
}

#[test]
fn unknown_tools_ids_and_symbols_are_errors() {
    let set = tools();
    let mut ed = Editor::default();
    let missing = fails(&set, &mut ed, "get_shape", json!({"id": "00000000-0000-0000-0000-000000000001"}));
    assert_eq!(missing.code, ErrorCode::NotFound);
    assert_eq!(fails(&set, &mut ed, "frobnicate", json!({})).code, ErrorCode::UnknownTool);
    assert_eq!(fails(&set, &mut ed, "place_symbol", json!({"x": 1})).code, ErrorCode::InvalidInput);
    let unknown = fails(&set, &mut ed, "place_symbol", json!({"symbol_id": "nope:nope", "x": 1, "y": 1}));
    assert_eq!(unknown.code, ErrorCode::NotFound);
}

#[test]
fn every_call_is_one_undo_step_and_failures_leave_nothing() {
    let set = tools();
    let mut ed = Editor::default();
    let first = set.call(&mut ed, "add_shape", &json!({"x": 10, "y": 10})).unwrap();
    assert!(first.changed);
    ok(&set, &mut ed, "add_shape", json!({"x": 50, "y": 10, "text": "B"}));
    assert_eq!(ed.session.undo_count(), 2);
    let looked = set.call(&mut ed, "describe_page", &json!({})).unwrap();
    assert!(!looked.changed);
    assert_eq!(fails(&set, &mut ed, "add_shape", json!({"fill": "not-a-colour"})).code, ErrorCode::InvalidInput);
    assert_eq!(ed.session.undo_count(), 2);
    assert_eq!(count(&ed, 0), 2);
    let undone = ok(&set, &mut ed, "undo", json!({}));
    assert!(undone["undone"].as_str().unwrap().contains("Add shape"));
    assert_eq!(count(&ed, 0), 1);
    ok(&set, &mut ed, "redo", json!({}));
    assert_eq!(count(&ed, 0), 2);
    assert_eq!(fails(&set, &mut ed, "redo", json!({})).code, ErrorCode::Failed);
}

#[test]
fn update_delete_selection_and_pages() {
    let set = tools();
    let mut ed = Editor::default();
    let r = ok(&set, &mut ed, "place_symbol", json!({"symbol_id": "electronics:regulator", "x": 60, "y": 80}));
    let id = r["id"].as_str().unwrap().to_owned();
    let wire = ok(&set, &mut ed, "connect", json!({"from": {"x": 20, "y": 80}, "to": {"shape": id, "pin": "IN"}}));
    let u = ok(
        &set,
        &mut ed,
        "update_shape",
        json!({"id": id, "x": 70, "refdes": "U9", "data": {"Load": 0.9, "Missing": null}, "fill": "steelblue"}),
    );
    assert_eq!(u["x"], 70);
    assert_eq!(u["text"], "U9\n7805");
    assert_eq!(u["data"]["Load"], 0.9);
    assert!(u["data"].get("Missing").is_none());
    let u = ok(&set, &mut ed, "update_shape", json!({"id": id, "data": {"Load": null}}));
    assert!(u["data"].get("Load").is_none());
    // the glued wire follows the moved symbol
    let w = ok(&set, &mut ed, "get_shape", json!({"id": wire["id"]}));
    assert!(w["to"]["at"]["x"].as_f64().unwrap() > wire["to"]["at"]["x"].as_f64().unwrap());
    assert_eq!(fails(&set, &mut ed, "update_shape", json!({"id": id, "w": -1})).code, ErrorCode::InvalidInput);
    let on_wire = fails(&set, &mut ed, "update_shape", json!({"id": wire["id"], "x": 5}));
    assert!(on_wire.message.contains("connector"));

    ok(&set, &mut ed, "set_selection", json!({"ids": [id]}));
    assert_eq!(ed.selection().len(), 1);
    assert_eq!(ok(&set, &mut ed, "get_selection", json!({}))["shapes"].as_array().unwrap().len(), 1);
    assert_eq!(ok(&set, &mut ed, "describe_page", json!({}))["selection"][0], id.as_str());

    let del = ok(&set, &mut ed, "delete_shapes", json!({"ids": [id, "00000000-0000-0000-0000-00000000000a"]}));
    assert_eq!(del["deleted"], 1);
    assert_eq!(del["not_found"].as_array().unwrap().len(), 1);
    assert_eq!(count(&ed, 0), 1, "the wire stays, unglued");
    let w = ok(&set, &mut ed, "get_shape", json!({"id": wire["id"]}));
    assert_eq!(w["to"]["glue"], "free");

    let page = ok(&set, &mut ed, "add_page", json!({"name": "Chain", "width": 420, "height": 297}));
    assert_eq!(page["index"], 2);
    assert_eq!(ed.page_index(), 1);
    assert_eq!(ok(&set, &mut ed, "list_pages", json!({}))["pages"].as_array().unwrap().len(), 2);
    assert_eq!(ok(&set, &mut ed, "describe_page", json!({"page": "chain"}))["width"], 420);
    assert_eq!(fails(&set, &mut ed, "describe_page", json!({"page": 9})).code, ErrorCode::NotFound);
    assert_eq!(fails(&set, &mut ed, "add_page", json!({"width": 0})).code, ErrorCode::InvalidInput);
    // selecting a shape of page 1 shows page 1
    ok(&set, &mut ed, "set_selection", json!({"ids": [wire["id"]]}));
    assert_eq!(ed.page_index(), 0);
}

#[test]
fn waveforms_and_text_shapes() {
    let set = tools();
    let mut ed = Editor::default();
    let w = ok(
        &set,
        &mut ed,
        "add_shape",
        json!({"kind": "waveform", "x": 100, "y": 60, "wavejson": r#"{"signal":[{"name":"clk","wave":"p......"}]}"#}),
    );
    assert_eq!(w["kind"], "waveform");
    let bad = fails(&set, &mut ed, "add_shape", json!({"kind": "waveform", "wavejson": "{not json"}));
    assert_eq!(bad.code, ErrorCode::InvalidInput);
    let t = ok(&set, &mut ed, "add_shape", json!({"kind": "text", "text": "Note"}));
    assert!(t["w"].as_f64().unwrap() > t["h"].as_f64().unwrap());
    assert_eq!(fails(&set, &mut ed, "add_shape", json!({"kind": "hexagon"})).code, ErrorCode::InvalidInput);
}
