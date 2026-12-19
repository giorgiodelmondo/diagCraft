//! Minimal JSON Schema support for tool inputs: the subset the tool definitions use (`type` as a
//! name or a list of names, `properties`, `required`, `additionalProperties` (bool or schema),
//! `enum`, `items`, `minimum` / `maximum`, `minItems` / `maxItems`, `maxLength`).
//!
//! Tool inputs from Claude (MCP or the Messages API) are validated with [`validate`] before a
//! handler runs; [`check_schema`] is a structural check of the definitions themselves (tests).
//! Ported from lDiagrams `src/ai/Schema.cpp`; the builders below are its schema helpers.

use serde_json::{Map, Value, json};

fn join(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") }
}

fn is_type(v: &Value, t: &str) -> bool {
    match t {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "number" => v.as_f64().is_some_and(f64::is_finite),
        "integer" => v.is_i64() || v.is_u64() || v.as_f64().is_some_and(|d| d.is_finite() && d.fract() == 0.0),
        _ => false,
    }
}

fn types(schema: &Value) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(t)) => vec![t.as_str()],
        Some(Value::Array(ts)) => ts.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn check_type(value: &Value, schema: &Value, at: &str) -> Result<(), String> {
    let ts = types(schema);
    if !ts.is_empty() && !ts.iter().any(|t| is_type(value, t)) {
        return Err(format!("{at}: expected {}, got {}", ts.join(" or "), type_name(value)));
    }
    if let Some(Value::Array(allowed)) = schema.get("enum")
        && !allowed.contains(value)
    {
        let list: Vec<String> = allowed.iter().map(plain).collect();
        return Err(format!("{at}: must be one of {}", list.join(", ")));
    }
    Ok(())
}

fn check_bounds(value: &Value, schema: &Value, at: &str) -> Result<(), String> {
    if let Some(d) = value.as_f64() {
        if let Some(min) = schema.get("minimum").and_then(Value::as_f64)
            && d < min
        {
            return Err(format!("{at}: must be >= {min}"));
        }
        if let Some(max) = schema.get("maximum").and_then(Value::as_f64)
            && d > max
        {
            return Err(format!("{at}: must be <= {max}"));
        }
    }
    if let (Some(s), Some(max)) = (value.as_str(), schema.get("maxLength").and_then(Value::as_u64))
        && s.chars().count() as u64 > max
    {
        return Err(format!("{at}: longer than {max} characters"));
    }
    Ok(())
}

fn check_array(items: &[Value], schema: &Value, at: &str) -> Result<(), String> {
    let len = items.len() as u64;
    if let Some(min) = schema.get("minItems").and_then(Value::as_u64)
        && len < min
    {
        return Err(format!("{at}: needs at least {min} item(s)"));
    }
    if let Some(max) = schema.get("maxItems").and_then(Value::as_u64)
        && len > max
    {
        return Err(format!("{at}: at most {max} item(s)"));
    }
    if let Some(item_schema) = schema.get("items").filter(|s| s.is_object()) {
        for (i, item) in items.iter().enumerate() {
            validate_at(item, item_schema, &format!("{at}[{i}]"), &format!("{at}[{i}]"))?;
        }
    }
    Ok(())
}

fn check_object(o: &Map<String, Value>, schema: &Value, path: &str, at: &str) -> Result<(), String> {
    let empty = Map::new();
    let props = schema.get("properties").and_then(Value::as_object).unwrap_or(&empty);
    for r in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if !o.contains_key(r) {
            return Err(format!("{at}: missing required property '{r}'"));
        }
    }
    let additional = schema.get("additionalProperties");
    for (key, v) in o {
        let sub = join(path, key);
        if let Some(p) = props.get(key) {
            validate_at(v, p, &sub, &sub)?;
        } else if additional == Some(&Value::Bool(false)) {
            let known: Vec<&str> = props.keys().map(String::as_str).collect();
            let key: String = key.chars().take(64).collect();
            return Err(format!("{at}: unknown property '{key}' (known: {})", known.join(", ")));
        } else if let Some(a) = additional.filter(|a| a.is_object()) {
            validate_at(v, a, &sub, &sub)?;
        }
    }
    Ok(())
}

fn validate_at(value: &Value, schema: &Value, path: &str, at: &str) -> Result<(), String> {
    let at = if at.is_empty() { "input" } else { at };
    check_type(value, schema, at)?;
    check_bounds(value, schema, at)?;
    match value {
        Value::Array(items) => check_array(items, schema, at),
        Value::Object(o) => check_object(o, schema, path, at),
        _ => Ok(()),
    }
}

/// Checks `value` against `schema`; the error names the offending path (`from.pin: expected
/// string or integer, got boolean`).
pub fn validate(value: &Value, schema: &Value) -> Result<(), String> {
    validate_at(value, schema, "", "")
}

const KEYWORDS: &[&str] = &[
    "type",
    "description",
    "properties",
    "required",
    "enum",
    "items",
    "minimum",
    "maximum",
    "additionalProperties",
    "minItems",
    "maxItems",
    "maxLength",
    "default",
];
const KNOWN_TYPES: &[&str] = &["object", "array", "string", "number", "integer", "boolean", "null"];

fn check_object_schema(schema: &Value, at: &str) -> Result<(), String> {
    let empty = Map::new();
    let props = schema.get("properties").and_then(Value::as_object).unwrap_or(&empty);
    for r in schema.get("required").and_then(Value::as_array).into_iter().flatten() {
        let r = plain(r);
        if !props.contains_key(&r) {
            return Err(format!("{at}: required property '{r}' is not defined"));
        }
    }
    for (key, p) in props {
        if !p.is_object() {
            return Err(format!("{at}.{key}: not a schema"));
        }
        check_schema_at(p, &join(at, key))?;
    }
    match schema.get("additionalProperties") {
        Some(a) if a.is_object() => check_schema_at(a, &join(at, "*")),
        _ => Ok(()),
    }
}

fn check_schema_at(schema: &Value, at: &str) -> Result<(), String> {
    let Some(o) = schema.as_object() else { return Err(format!("{at}: not an object")) };
    if let Some(k) = o.keys().find(|k| !KEYWORDS.contains(&k.as_str())) {
        return Err(format!("{at}: unknown keyword '{k}'"));
    }
    let ts = types(schema);
    if ts.is_empty() && !o.contains_key("enum") {
        return Err(format!("{at}: no type"));
    }
    if let Some(t) = ts.iter().find(|t| !KNOWN_TYPES.contains(t)) {
        return Err(format!("{at}: unknown type '{t}'"));
    }
    if ts.contains(&"object") {
        check_object_schema(schema, at)?;
    }
    match o.get("items") {
        Some(items) if ts.contains(&"array") => check_schema_at(items, &format!("{at}[]")),
        _ => Ok(()),
    }
}

/// Structural sanity check of a schema: known keywords and types, required properties defined,
/// property schemas are objects.
pub fn check_schema(schema: &Value) -> Result<(), String> {
    check_schema_at(schema, "schema")
}

// --- builders ---------------------------------------------------------------------------------

/// `{type, description}`.
pub(crate) fn prop(kind: &str, description: &str) -> Value {
    json!({ "type": kind, "description": description })
}

/// A property of several types: `{type: [..], description}`.
pub(crate) fn prop_types(kinds: &[&str], description: &str) -> Value {
    json!({ "type": kinds, "description": description })
}

/// A string from `values`.
pub(crate) fn prop_enum(values: &[&str], description: &str) -> Value {
    json!({ "type": "string", "enum": values, "description": description })
}

/// An integer within `min..=max`.
pub(crate) fn prop_int(min: i64, max: i64, description: &str) -> Value {
    json!({ "type": "integer", "minimum": min, "maximum": max, "description": description })
}

/// A closed object schema (`additionalProperties: false`).
pub(crate) fn object(props: Value, required: &[&str]) -> Value {
    let mut o = json!({ "type": "object", "properties": props, "additionalProperties": false });
    if !required.is_empty() {
        o["required"] = json!(required);
    }
    o
}

/// An object of free keys with scalar values (shape data, parameters).
pub(crate) fn free_object(description: &str) -> Value {
    json!({
        "type": "object",
        "description": description,
        "properties": {},
        "additionalProperties": { "type": ["string", "number", "boolean", "null"] },
    })
}

/// A list of shape ids.
pub(crate) fn id_list(description: &str) -> Value {
    json!({ "type": "array", "description": description, "items": { "type": "string" }, "maxItems": 2000 })
}

/// The `page` argument.
pub(crate) fn page_prop() -> Value {
    prop_types(&["integer", "string"], "Page by 1-based index or name. Default: the current page.")
}

/// Adds the style keys shared by add_shape, update_shape and connect.
pub(crate) fn add_style_props(p: &mut Value) {
    let style = [
        ("fill", prop("string", "Fill colour, #rrggbb or CSS name.")),
        ("line", prop("string", "Line colour.")),
        ("text_color", prop("string", "Text colour.")),
        ("line_weight", prop("number", "Line weight in mm (typical 0.25-0.5).")),
        ("text_size", prop("number", "Text size in points (typical 7-12).")),
        ("line_pattern", prop("integer", "0 none, 1 solid, 2 dash, 3 dot, 4 dash-dot.")),
        (
            "fill_pattern",
            prop(
                "integer",
                "0 no fill, 1 solid fill, 2 to 24 lines, grids and dots in the fill colour over FillBkgnd.",
            ),
        ),
    ];
    if let Some(o) = p.as_object_mut() {
        for (k, v) in style {
            o.insert(k.to_owned(), v);
        }
    }
}

/// One end of `connect`.
pub(crate) fn endpoint_schema(which: &str) -> Value {
    let mut o = object(
        json!({
            "shape": prop("string", "Id of the shape to glue to."),
            "pin": prop_types(&["string", "integer"], "Pin name (e.g. \"IN\", \"OUT\") or number of a library symbol or \
                connection point. Symbols only accept pins; when omitted the nearest free pin is used."),
            "glue": prop_enum(&["dynamic", "perimeter"], "For plain shapes without pin: dynamic (router picks the side, \
                default) or perimeter (fixed point at t)."),
            "t": prop("number", "Perimeter parameter 0..1 along the outline, clockwise from top-centre (glue=perimeter)."),
            "x": prop("number", "Free end x in mm (when no shape)."),
            "y": prop("number", "Free end y in mm (when no shape)."),
        }),
        &[],
    );
    o["description"] = json!(format!("The {which} end: {{shape, pin?}} or a free point {{x, y}}."));
    o
}
