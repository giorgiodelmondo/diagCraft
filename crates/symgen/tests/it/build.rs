//! The library sources (libs/_src/*.rhai) against the committed library files (libs/<lib>/*.json,
//! produced by lDiagrams' Lua sources), and the library file writer.

use std::path::Path;
use std::time::Instant;

use diagcraft_symgen::{GeneratedLibrary, generate_libraries, host_for_dir, split_libraries, to_json_string};
use serde_json::{Value, json};

use crate::compare::diff;
use crate::libs_dir;

const LIBS: [&str; 12] = [
    "electronics",
    "electrical",
    "rf",
    "network",
    "instruments",
    "uml",
    "statemachine",
    "bpmn",
    "orgchart",
    "floorplan",
    "timeline",
    "general",
];

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Differences between a generated library and the committed files.
fn compare_library(lib: &GeneratedLibrary, failures: &mut Vec<String>) {
    let dir = libs_dir().join(&lib.id);
    let want = read_json(&dir.join("library.json"));
    for d in diff(&lib.library, &want, 20) {
        failures.push(format!("{}/library.json: {d}", lib.id));
    }
    for (cid, value) in &lib.categories {
        let path = dir.join(format!("{cid}.json"));
        if !path.exists() {
            failures.push(format!("{}/{cid}.json: not committed", lib.id));
            continue;
        }
        let want = read_json(&path);
        // symbol ids first: a missing / extra / reordered symbol explains everything after it
        let ids = |v: &Value| -> Vec<String> {
            v["symbols"].as_array().map_or(vec![], |a| a.iter().map(|s| s["id"].to_string()).collect())
        };
        if ids(value) != ids(&want) {
            failures.push(format!(
                "{}/{cid}.json: symbol ids differ:\n  got  {:?}\n  want {:?}",
                lib.id,
                ids(value),
                ids(&want)
            ));
        }
        let syms = value["symbols"].as_array().cloned().unwrap_or_default();
        let wsyms = want["symbols"].as_array().cloned().unwrap_or_default();
        for (g, w) in syms.iter().zip(&wsyms) {
            for d in diff(g, w, 10) {
                failures.push(format!("{}/{cid}.json {}: {d}", lib.id, w["id"]));
            }
        }
        let strip = |v: &Value| json!({ "id": v["id"], "name": v["name"] });
        for d in diff(&strip(value), &strip(&want), 5) {
            failures.push(format!("{}/{cid}.json: {d}", lib.id));
        }
    }
}

fn src_dir() -> std::path::PathBuf {
    libs_dir().join("_src")
}

/// Every library source on its own (easier to read failures than the whole build).
#[test]
fn library_sources_match_committed() {
    let mut failures = Vec::new();
    for id in LIBS {
        let mut host = host_for_dir(&src_dir());
        host.set_operation_limit(diagcraft_symgen::BUILD_OPERATION_LIMIT);
        let result = match host.run(&format!("#{{ libraries: [include(\"{id}\")] }}"), id) {
            Ok(v) => v,
            Err(e) => {
                failures.push(format!("{id}: {e}"));
                continue;
            }
        };
        for lib in split_libraries(&result).unwrap() {
            assert_eq!(lib.id, id);
            compare_library(&lib, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{} differences:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn build_matches_committed() {
    let start = Instant::now();
    let libs = generate_libraries(&src_dir()).unwrap();
    println!("build.rhai: {:?}", start.elapsed());
    let ids: Vec<&str> = libs.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, LIBS);
    // every committed category file is produced
    for lib in &libs {
        for entry in std::fs::read_dir(libs_dir().join(&lib.id)).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().to_string();
            if let Some(cid) = name.strip_suffix(".json") {
                assert!(
                    cid == "library" || lib.categories.iter().any(|(c, _)| c == cid),
                    "{}/{name} not generated",
                    lib.id
                );
            }
        }
    }
    let mut failures = Vec::new();
    for lib in &libs {
        compare_library(lib, &mut failures);
    }
    assert!(failures.is_empty(), "{} differences:\n{}", failures.len(), failures.join("\n"));
}

/// The writer reproduces the committed files byte for byte (formatting of lDiagrams' Qt writer).
#[test]
fn writer_matches_committed_format() {
    for id in LIBS {
        for entry in std::fs::read_dir(libs_dir().join(id)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "json") {
                let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
                let v: Value = serde_json::from_str(&text).unwrap();
                assert!(to_json_string(&v) == text, "{} is not reproduced by to_json_string", path.display());
            }
        }
    }
}

/// The generated files are byte-identical to the committed ones (written to a temporary directory).
#[test]
fn generated_files_are_identical() {
    let libs = generate_libraries(&src_dir()).unwrap();
    let out = std::env::temp_dir().join(format!("diagcraft-symgen-test-{}", std::process::id()));
    diagcraft_symgen::write_libraries(&libs, &out).unwrap();
    let mut differing = Vec::new();
    for lib in &libs {
        for entry in std::fs::read_dir(out.join(&lib.id)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_owned();
            let committed =
                std::fs::read_to_string(libs_dir().join(&lib.id).join(&name)).unwrap().replace("\r\n", "\n");
            if std::fs::read_to_string(&path).unwrap() != committed {
                differing.push(format!("{}/{}", lib.id, name.to_string_lossy()));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    assert!(differing.is_empty(), "differ: {differing:?}");
}
