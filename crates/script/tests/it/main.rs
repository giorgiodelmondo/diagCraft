//! Integration tests of diagcraft-script: the port of lDiagrams `tests/test_scripting.cpp` (all
//! but the RF cases) with the Lua snippets translated to Rhai, and runs of the example scripts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::new_without_default,
    reason = "test helpers fail loudly"
)]

mod actions;
mod events;
mod examples;
mod model;
mod sandbox;
mod undo;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use diagcraft_engine::Editor;
use diagcraft_library::{Catalog, LibraryKind};
use diagcraft_model::{Page, Shape};
use diagcraft_script::{OutputKind, Permissions, RunResult, Runtime};

/// The repository's built-in libraries (loaded once).
pub fn catalog() -> Arc<Catalog> {
    static CATALOG: OnceLock<Arc<Catalog>> = OnceLock::new();
    Arc::clone(CATALOG.get_or_init(|| {
        let mut cat = Catalog::new();
        let mut errors = Vec::new();
        cat.load_root(&repo().join("libs"), LibraryKind::Builtin, &mut errors);
        Arc::new(cat)
    }))
}

pub fn repo() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

pub fn scripts_dir() -> PathBuf {
    repo().join("scripts")
}

pub fn near(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

/// A document in a headless editor and a runtime with captured output.
pub struct Fixture {
    pub rt: Runtime,
    pub ed: Editor,
    pub printed: Arc<Mutex<Vec<String>>>,
    pub errors: Arc<Mutex<Vec<String>>>,
}

impl Fixture {
    pub fn new() -> Self {
        Fixture::with_permissions(Permissions::default())
    }

    pub fn with_permissions(permissions: Permissions) -> Self {
        let mut rt = Runtime::with_permissions(catalog(), permissions);
        rt.set_script_roots(vec![scripts_dir()]);
        let printed = Arc::new(Mutex::new(Vec::new()));
        let errors = Arc::new(Mutex::new(Vec::new()));
        let (p, e) = (Arc::clone(&printed), Arc::clone(&errors));
        rt.set_output(move |text, kind| {
            let list = if kind == OutputKind::Error { &e } else { &p };
            list.lock().unwrap().push(text.to_owned());
        });
        Fixture { rt, ed: Editor::default(), printed, errors }
    }

    /// Runs `code`; failures are printed (the test then checks `ok`).
    pub fn run(&mut self, code: &str) -> RunResult {
        let r = self.rt.run(&mut self.ed, code, "console");
        if !r.ok {
            println!("script error: {}", r.error);
        }
        r
    }

    /// Runs `code` and asserts it worked.
    pub fn ok(&mut self, code: &str) {
        let r = self.run(code);
        assert!(r.ok, "script failed: {}", r.error);
    }

    /// The value of `code` as text (`<error>` when it fails, `<none>` when it is `()`).
    pub fn eval(&mut self, code: &str) -> String {
        let r = self.run(code);
        if !r.ok {
            return "<error>".to_owned();
        }
        r.values.first().cloned().unwrap_or_else(|| "<none>".to_owned())
    }

    /// `eval` as a number.
    pub fn num(&mut self, code: &str) -> f64 {
        let v = self.eval(code);
        v.parse().unwrap_or_else(|_| panic!("{code} = {v} is not a number"))
    }

    pub fn page(&self) -> &Page {
        &self.ed.session.document().pages[0]
    }

    pub fn shape_count(&self) -> usize {
        self.page().shapes.len()
    }

    pub fn undo_count(&self) -> usize {
        self.ed.session.undo_count()
    }

    pub fn shape_with_text(&self, text: &str) -> Option<&Shape> {
        self.page().shapes.iter().find(|s| s.text == text)
    }

    pub fn printed(&self) -> Vec<String> {
        self.printed.lock().unwrap().clone()
    }

    pub fn errors(&self) -> Vec<String> {
        self.errors.lock().unwrap().clone()
    }
}

/// A fresh, empty directory for files a test writes.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("diagcraft-script-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
