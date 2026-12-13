//! Conversions between Rhai values and JSON.

use rhai::{Array, Dynamic, FnPtr, ImmutableString, Map as RhaiMap};
use serde_json::{Map, Number, Value};

const MAX_DEPTH: usize = 64;

/// A script value as JSON, in the shape of the library files:
/// - `()` is `null`; map entries holding `()` are dropped (a missing field, like a Lua `nil`);
/// - map entries holding a function pointer are dropped;
/// - integers stay integers; non-finite floats become `null`;
/// - nesting deeper than 64 levels becomes `null`.
pub fn to_json(v: &Dynamic) -> Value {
    to_json_at(v, 0)
}

fn to_json_at(v: &Dynamic, depth: usize) -> Value {
    if depth > MAX_DEPTH || v.is_unit() {
        return Value::Null;
    }
    if let Ok(b) = v.as_bool() {
        return Value::Bool(b);
    }
    if let Ok(i) = v.as_int() {
        return Value::Number(Number::from(i));
    }
    if let Ok(f) = v.as_float() {
        return Number::from_f64(f).map_or(Value::Null, Value::Number);
    }
    if let Ok(c) = v.as_char() {
        return Value::String(c.to_string());
    }
    if v.is_string() {
        return Value::String(v.clone().into_immutable_string().map(|s| s.to_string()).unwrap_or_default());
    }
    if v.is_array() {
        let arr = v.read_lock::<Array>();
        return Value::Array(arr.map(|a| a.iter().map(|x| to_json_at(x, depth + 1)).collect()).unwrap_or_default());
    }
    if v.is_map() {
        let mut out = Map::new();
        if let Some(m) = v.read_lock::<RhaiMap>() {
            for (k, x) in m.iter() {
                if x.is_unit() || x.is::<FnPtr>() {
                    continue;
                }
                out.insert(k.to_string(), to_json_at(x, depth + 1));
            }
        }
        return Value::Object(out);
    }
    if v.is::<FnPtr>() {
        return Value::Null;
    }
    Value::String(v.to_string())
}

/// A JSON value as a script value. Integral numbers become integers (like lDiagrams' Lua host),
/// `null` becomes `()`.
pub fn from_json(v: &Value) -> Dynamic {
    match v {
        Value::Null => Dynamic::UNIT,
        Value::Bool(b) => Dynamic::from_bool(*b),
        Value::Number(n) => number_to_dynamic(n),
        Value::String(s) => Dynamic::from(ImmutableString::from(s.as_str())),
        Value::Array(a) => Dynamic::from_array(a.iter().map(from_json).collect()),
        Value::Object(o) => Dynamic::from_map(map_from_json(o)),
    }
}

/// A JSON object as a Rhai map.
pub fn map_from_json(o: &Map<String, Value>) -> RhaiMap {
    o.iter().map(|(k, x)| (k.as_str().into(), from_json(x))).collect()
}

fn number_to_dynamic(n: &Number) -> Dynamic {
    if let Some(i) = n.as_i64() {
        return Dynamic::from_int(i);
    }
    let f = n.as_f64().unwrap_or(f64::NAN);
    if f.floor() == f && f.abs() < 1e15 {
        // integral and well inside the i64 range
        #[allow(clippy::cast_possible_truncation)]
        return Dynamic::from_int(f as i64);
    }
    Dynamic::from_float(f)
}
