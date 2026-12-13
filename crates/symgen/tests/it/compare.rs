//! Structural JSON comparison: same keys, same array lengths, strings / booleans equal, numbers
//! within 1e-9.

use serde_json::Value;

pub const EPS: f64 = 1e-9;

/// Differences between `got` and `want`, as `path: message` lines (at most `limit`).
pub fn diff(got: &Value, want: &Value, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    walk("$", got, want, &mut out, limit);
    out
}

fn walk(path: &str, got: &Value, want: &Value, out: &mut Vec<String>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if (a - b).abs() > EPS {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: array length {} != {}", a.len(), b.len()));
            }
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                walk(&format!("{path}[{i}]"), x, y, out, limit);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for k in a.keys() {
                if !b.contains_key(k) {
                    out.push(format!("{path}.{k}: unexpected key (= {})", short(&a[k])));
                }
            }
            for (k, y) in b {
                match a.get(k) {
                    Some(x) => walk(&format!("{path}.{k}"), x, y, out, limit),
                    None => out.push(format!("{path}.{k}: missing (want {})", short(y))),
                }
            }
        }
        _ => {
            if got != want {
                out.push(format!("{path}: {} != {}", short(got), short(want)));
            }
        }
    }
}

fn short(v: &Value) -> String {
    let s = v.to_string();
    if s.len() > 120 { format!("{}...", &s[..s.floor_char_boundary(120)]) } else { s }
}
