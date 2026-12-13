//! Tool definitions and the schema check (lDiagrams `schemasAreValid`, `schemaValidation`).

use crate::tools;
use diagcraft_tools::schema::{check_schema, validate};
use serde_json::json;
use std::collections::HashSet;

#[test]
fn schemas_are_valid_sorted_and_complete() {
    let set = tools();
    let list = set.list();
    let names: Vec<&str> = list.iter().map(|t| t.name).collect();
    for t in &list {
        check_schema(&t.input_schema).unwrap_or_else(|e| panic!("{}: {e}", t.name));
        assert_eq!(t.input_schema["type"], "object", "{}", t.name);
        assert!(!t.description.is_empty() && !t.title.is_empty(), "{}", t.name);
        assert!(!t.description.contains("RF"), "{}: no RF wording", t.name);
    }
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "deterministic order (prompt caching)");
    assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
    for n in [
        "list_pages",
        "describe_page",
        "get_shape",
        "search_symbols",
        "place_symbol",
        "add_shape",
        "update_shape",
        "delete_shapes",
        "connect",
        "add_page",
        "set_selection",
        "get_selection",
        "export",
        "screenshot_page",
        "undo",
        "redo",
    ] {
        assert!(set.find(n).is_some(), "{n}");
    }
    assert_eq!(set.find("Describe_Page").map(|t| t.name), Some("describe_page"), "case-insensitive lookup");

    let anthropic = set.anthropic_tools(true);
    assert_eq!(anthropic.len(), names.len());
    assert_eq!(anthropic[0]["eager_input_streaming"], true);
    assert!(anthropic[0]["input_schema"].is_object());
    assert!(set.anthropic_tools(false)[0].get("eager_input_streaming").is_none());
    let mcp = set.mcp_tools();
    assert!(mcp.iter().all(|t| t["inputSchema"].is_object() && t["annotations"]["readOnlyHint"].is_boolean()));
    let hint = |name: &str, key: &str| mcp.iter().find(|t| t["name"] == name).unwrap()["annotations"][key].clone();
    assert_eq!(hint("describe_page", "readOnlyHint"), true);
    assert_eq!(hint("add_shape", "readOnlyHint"), false);
    assert_eq!(hint("delete_shapes", "destructiveHint"), true);
    assert_eq!(hint("export", "destructiveHint"), true);
}

#[test]
fn validation_names_the_offending_argument() {
    let set = tools();
    let s = &set.find("place_symbol").unwrap().input_schema;
    assert!(validate(&json!({"symbol_id": "electronics:resistor", "x": 1, "y": 2}), s).is_ok());
    assert!(
        validate(&json!({"symbol_id": "electronics:resistor", "x": 1}), s).unwrap_err().contains("missing required")
    );
    assert!(validate(&json!({"symbol_id": 5, "x": 1, "y": 2}), s).unwrap_err().contains("symbol_id"));
    assert!(
        validate(&json!({"symbol_id": "a", "x": 1, "y": 2, "bogus": 1}), s).unwrap_err().contains("unknown property")
    );
    assert!(
        validate(&json!({"symbol_id": "a", "x": 1, "y": 2, "data": {"k": [1]}}), s).unwrap_err().contains("data.k")
    );

    let c = &set.find("connect").unwrap().input_schema;
    assert!(validate(&json!({"from": {"shape": "x", "pin": 2}, "to": {"x": 1, "y": 2}}), c).is_ok());
    assert!(validate(&json!({"from": {"pin": true}, "to": {}}), c).unwrap_err().contains("from.pin"));
    assert!(validate(&json!({"from": {}, "to": {}, "route": "zigzag"}), c).unwrap_err().contains("route"));

    let shot = &set.find("screenshot_page").unwrap().input_schema;
    assert!(validate(&json!({"max_pixels": 100}), shot).unwrap_err().contains(">="));
    assert!(validate(&json!({"max_pixels": 600.0}), shot).is_ok(), "integral numbers are integers");
    assert!(validate(&json!({"max_pixels": 600.5}), shot).is_err());
    let del = &set.find("delete_shapes").unwrap().input_schema;
    assert!(validate(&json!({"ids": ["a", 2]}), del).unwrap_err().contains("ids[1]"));
}

#[test]
fn schema_check_catches_broken_definitions() {
    assert!(check_schema(&json!({"type": "object", "properties": {}, "required": ["x"]})).is_err());
    assert!(check_schema(&json!({"type": "object", "propertys": {}})).is_err());
    assert!(check_schema(&json!({"type": "thing"})).is_err());
    assert!(check_schema(&json!({"type": "array", "items": {"type": "string", "bogus": 1}})).is_err());
}
