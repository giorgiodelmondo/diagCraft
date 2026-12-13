//! Conversions between script values, cell values and JSON, and the option-map readers of the
//! API functions (Lua tables became Rhai object maps).

use diagcraft_model::kurbo::Point;
use diagcraft_model::{Cell, CellValue};
use rhai::{Array, Dynamic, ImmutableString, Map};
use serde_json::{Number, Value};

use crate::handles::ShapeRef;

/// The number in `v` (integer or float).
pub(crate) fn as_num(v: &Dynamic) -> Option<f64> {
    if let Ok(f) = v.as_float() {
        return Some(f);
    }
    // i64 -> f64 like Lua's integer -> float conversion
    #[allow(clippy::cast_precision_loss)]
    v.as_int().ok().map(|i| i as f64)
}

/// `v` as a finite number; the error names `what`.
pub(crate) fn num(v: &Dynamic, what: &str) -> Result<f64, String> {
    match as_num(v) {
        Some(n) if n.is_finite() => Ok(n),
        Some(_) => Err(format!("{what} must be a finite number")),
        None => Err(format!("{what} must be a number (got {})", v.type_name())),
    }
}

/// `v` as a string (strings and characters).
pub(crate) fn as_str(v: &Dynamic) -> Option<String> {
    if v.is_string() {
        return v.clone().into_immutable_string().ok().map(|s| s.to_string());
    }
    v.as_char().ok().map(String::from)
}

/// Lua truthiness: everything except `()` and `false`.
pub(crate) fn truthy(v: &Dynamic) -> bool {
    !(v.is_unit() || v.as_bool().is_ok_and(|b| !b))
}

/// A cell value for a script: numbers are floats, empty is `()`.
pub(crate) fn cell_to_dynamic(v: Option<&CellValue>) -> Dynamic {
    match v {
        None | Some(CellValue::Empty) => Dynamic::UNIT,
        Some(CellValue::Number(n)) => Dynamic::from_float(*n),
        Some(CellValue::Bool(b)) => Dynamic::from_bool(*b),
        Some(CellValue::Text(s)) => Dynamic::from(ImmutableString::from(s.as_str())),
    }
}

/// A cell value from a script value: numbers, strings and booleans (`()` = empty).
pub(crate) fn cell_from_dynamic(v: &Dynamic) -> Result<CellValue, String> {
    if v.is_unit() {
        return Ok(CellValue::Empty);
    }
    if let Ok(b) = v.as_bool() {
        return Ok(CellValue::Bool(b));
    }
    if let Some(n) = as_num(v) {
        return Ok(CellValue::Number(n));
    }
    if let Some(s) = as_str(v) {
        return Ok(CellValue::Text(s));
    }
    Err(format!("unsupported value type {} (expected number, string or boolean)", v.type_name()))
}

/// A cell from `{value}` or `[value, formula]` (lDiagrams' `cells = { Name = {3, "Width*2"} }`).
pub(crate) fn cell_spec(v: &Dynamic) -> Result<Cell, String> {
    if let Some(arr) = v.read_lock::<Array>() {
        let value = cell_from_dynamic(arr.first().unwrap_or(&Dynamic::UNIT))?;
        let formula = arr.get(1).and_then(as_str).unwrap_or_default();
        return Ok(Cell { value, formula });
    }
    Ok(Cell::new(cell_from_dynamic(v)?))
}

/// JSON as a script value: integral numbers become integers (as lDiagrams' Lua tables), `null`
/// becomes `()`.
pub(crate) fn json_to_dynamic(v: &Value) -> Dynamic {
    match v {
        Value::Null => Dynamic::UNIT,
        Value::Bool(b) => Dynamic::from_bool(*b),
        Value::Number(n) => number_to_dynamic(n),
        Value::String(s) => Dynamic::from(ImmutableString::from(s.as_str())),
        Value::Array(a) => Dynamic::from_array(a.iter().map(json_to_dynamic).collect()),
        Value::Object(o) => Dynamic::from_map(o.iter().map(|(k, x)| (k.as_str().into(), json_to_dynamic(x))).collect()),
    }
}

fn number_to_dynamic(n: &Number) -> Dynamic {
    if let Some(i) = n.as_i64() {
        return Dynamic::from_int(i);
    }
    Dynamic::from_float(n.as_f64().unwrap_or(f64::NAN))
}

/// A script value as JSON (`()` and function pointers in maps are dropped).
pub(crate) fn dynamic_to_json(v: &Dynamic) -> Value {
    if v.is_unit() {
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
    if let Some(s) = as_str(v) {
        return Value::String(s);
    }
    if let Some(a) = v.read_lock::<Array>() {
        return Value::Array(a.iter().map(dynamic_to_json).collect());
    }
    if let Some(m) = v.read_lock::<Map>() {
        return Value::Object(
            m.iter()
                .filter(|(_, x)| !x.is_unit() && !x.is::<rhai::FnPtr>())
                .map(|(k, x)| (k.to_string(), dynamic_to_json(x)))
                .collect(),
        );
    }
    Value::String(v.to_string())
}

/// The shapes in `v`: one shape, an array of shapes, or `()` (none).
pub(crate) fn shape_list(v: &Dynamic) -> Result<Vec<ShapeRef>, String> {
    if v.is_unit() {
        return Ok(Vec::new());
    }
    if let Some(r) = v.clone().try_cast::<ShapeRef>() {
        return Ok(vec![r]);
    }
    if let Some(arr) = v.read_lock::<Array>() {
        return arr
            .iter()
            .map(|x| x.clone().try_cast::<ShapeRef>().ok_or_else(|| "expected a list of shapes".to_owned()))
            .collect();
    }
    Err("expected a shape or a list of shapes".to_owned())
}

/// A point from `#{x, y}` or `[x, y]`.
pub(crate) fn point(v: &Dynamic) -> Result<Point, String> {
    if let Some(m) = v.read_lock::<Map>() {
        let x = m.get("x").map(|x| num(x, "x")).transpose()?;
        let y = m.get("y").map(|y| num(y, "y")).transpose()?;
        return match (x, y) {
            (Some(x), Some(y)) => Ok(Point::new(x, y)),
            _ => Err("a point needs x and y".to_owned()),
        };
    }
    if let Some(a) = v.read_lock::<Array>()
        && a.len() >= 2
    {
        return Ok(Point::new(num(&a[0], "x")?, num(&a[1], "y")?));
    }
    Err("a point is #{x: .., y: ..} or [x, y]".to_owned())
}

/// Reads the entries of an options map (`opts.x`, `opts.text` ...). A missing entry and `()` are
/// both "not given".
#[derive(Clone, Copy)]
pub(crate) struct Opts<'a>(pub Option<&'a Map>);

impl<'a> Opts<'a> {
    pub fn new(m: &'a Map) -> Self {
        Opts(Some(m))
    }

    pub fn get(&self, key: &str) -> Option<&'a Dynamic> {
        self.0.and_then(|m| m.get(key)).filter(|v| !v.is_unit())
    }

    pub fn num(&self, key: &str) -> Result<Option<f64>, String> {
        self.get(key).map(|v| num(v, key)).transpose()
    }

    pub fn int(&self, key: &str) -> Result<Option<i32>, String> {
        match self.num(key)? {
            // cell values are small integers (patterns, arrow styles)
            #[allow(clippy::cast_possible_truncation)]
            Some(v) if v.fract() == 0.0 && v.abs() < 1e9 => Ok(Some(v as i32)),
            Some(_) => Err(format!("{key} must be an integer")),
            None => Ok(None),
        }
    }

    pub fn str(&self, key: &str) -> Result<Option<String>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => as_str(v).map(Some).ok_or_else(|| format!("{key} must be a string")),
        }
    }

    /// A string, or a number written as text (pins by number).
    pub fn text(&self, key: &str) -> Result<Option<String>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(v) if v.as_int().is_ok() => Ok(Some(v.to_string())),
            Some(v) => as_str(v).map(Some).ok_or_else(|| format!("{key} must be a string or a number")),
        }
    }

    pub fn bool(&self, key: &str) -> bool {
        self.get(key).is_some_and(truthy)
    }

    pub fn map(&self, key: &str) -> Result<Option<Map>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => v.read_lock::<Map>().map(|m| Some(m.clone())).ok_or_else(|| format!("{key} must be a map")),
        }
    }
}
