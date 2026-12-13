//! The native `S` helpers against the original Lua helpers (tests/data/helpers.{lua,rhai,json}).

use diagcraft_symgen::ScriptHost;
use serde_json::Value;

use crate::compare::diff;
use crate::data;

#[test]
fn helpers_match_lua() {
    let want: Value = serde_json::from_str(&data("helpers.json")).unwrap();
    let mut host = ScriptHost::new();
    let got = host.run(&data("helpers.rhai"), "helpers.rhai").unwrap();
    let (got, want) = (got.as_array().unwrap(), want.as_array().unwrap());
    assert_eq!(got.len(), want.len());
    let mut failures = Vec::new();
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        for d in diff(g, w, 10) {
            failures.push(format!("case {}: {d}", i + 1));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
