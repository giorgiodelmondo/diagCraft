//! The Rhai generators (libs/<lib>/generators.rhai) against the original Lua generators
//! (tests/data/generators.json, made by tests/data/gen_refs.py).

use std::collections::BTreeMap;
use std::time::Instant;

use diagcraft_symgen::ScriptHost;
use serde_json::Value;

use crate::compare::diff;
use crate::{data, libs_dir};

fn host_for(lib: &str) -> ScriptHost {
    let path = libs_dir().join(lib).join("generators.rhai");
    let src = std::fs::read_to_string(&path).unwrap();
    let mut host = ScriptHost::new();
    host.run(&src, &format!("{lib}/generators.rhai")).unwrap();
    host
}

#[test]
fn generators_match_lua() {
    let cases: Vec<Value> = serde_json::from_str(&data("generators.json")).unwrap();
    let mut hosts: BTreeMap<String, ScriptHost> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut calls = 0u32;
    let start = Instant::now();
    for case in &cases {
        let lib = case["lib"].as_str().unwrap();
        let name = case["generator"].as_str().unwrap();
        let params = case["params"].as_object().unwrap();
        let host = hosts.entry(lib.to_string()).or_insert_with(|| host_for(lib));
        assert!(host.has_generator(name), "{lib}: generator {name} missing");
        let got = host.call(name, params);
        calls += 1;
        let label = format!("{lib}:{name}({})", Value::Object(params.clone()));
        match (got, case.get("result")) {
            (Ok(got), Some(want)) => {
                for d in diff(&got, want, 8) {
                    failures.push(format!("{label}: {d}"));
                }
            }
            (Err(e), Some(_)) => failures.push(format!("{label}: error {e}")),
            (Ok(_), None) => failures.push(format!("{label}: expected an error ({})", case["error"])),
            (Err(_), None) => {}
        }
    }
    let per_call = start.elapsed() / calls.max(1);
    println!("{calls} generator calls, {per_call:?} per call");
    // every generator of every library is covered
    for (lib, host) in &hosts {
        for name in host.generator_names() {
            assert!(
                cases.iter().any(|c| c["lib"] == lib.as_str() && c["generator"] == name.as_str()),
                "{lib}: generator {name} has no reference cases"
            );
        }
    }
    assert!(failures.is_empty(), "{} differences:\n{}", failures.len(), failures.join("\n"));
}
