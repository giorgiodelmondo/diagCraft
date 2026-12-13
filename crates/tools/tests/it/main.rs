//! Integration tests of diagcraft-tools: the lDiagrams `tests/test_ai.cpp` cases on the tool
//! definitions, the schema check, the handlers, turns and the screenshot (without RF and Lua).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test helpers fail loudly")]

mod defs;
mod files;
mod handlers;
mod turns;

use diagcraft_engine::Editor;
use diagcraft_library::{Catalog, LibraryKind};
use diagcraft_tools::{FileAccess, ToolError, ToolOptions, ToolSet};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// The repository's built-in libraries (loaded once).
pub fn catalog() -> Arc<Catalog> {
    static CATALOG: OnceLock<Arc<Catalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            let mut cat = Catalog::new();
            let mut errors = Vec::new();
            let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libs"));
            cat.load_root(&root, LibraryKind::Builtin, &mut errors);
            Arc::new(cat)
        })
        .clone()
}

/// The tools with unrestricted file access (as the in-app assistant).
pub fn tools() -> ToolSet {
    ToolSet::with_options(catalog(), ToolOptions { files: FileAccess::Unrestricted, ..ToolOptions::default() })
}

/// Calls `name`, failing the test with the tool's error.
pub fn ok(set: &ToolSet, editor: &mut Editor, name: &str, args: Value) -> Value {
    match set.call(editor, name, &args) {
        Ok(r) => r.data,
        Err(e) => panic!("{name} failed: {e}"),
    }
}

/// Calls `name`, expecting an error.
pub fn fails(set: &ToolSet, editor: &mut Editor, name: &str, args: Value) -> ToolError {
    match set.call(editor, name, &args) {
        Ok(r) => panic!("{name} succeeded: {}", r.text()),
        Err(e) => e,
    }
}

/// The shapes on page `index` (connectors included).
pub fn count(editor: &Editor, index: usize) -> usize {
    editor.session.document().pages[index].shapes.len()
}

/// A fresh, empty directory for files a test writes.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("diagcraft-tools-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
