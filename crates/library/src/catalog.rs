//! The catalog of loaded symbol libraries.
//!
//! A library is a directory:
//! - `library.json`: `{"id", "name", "order", "categories": ["passives", ...]}` (optional);
//! - `<category>.json`: `{"id", "name", "symbols": [...]}`;
//! - `generators.rhai`: optional generator functions of the parametric symbols.

use crate::Error;
use crate::search::{expand_synonyms, normalize, score_variants};
use crate::symbol::{Category, Library, LibraryKind, Symbol, symbol_from_json, validate_symbol};
use diagcraft_model::kurbo::Size;
use diagcraft_symgen::ScriptHost;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The generator file of a library directory.
pub const GENERATORS_FILE: &str = "generators.rhai";

/// One search result.
#[derive(Clone, Copy, Debug)]
pub struct SearchHit<'a> {
    pub symbol: &'a Symbol,
    pub score: f64,
}

/// Every loaded library and its symbols.
/// A stencil master to add with [`Catalog::add_stencil`].
#[derive(Clone, Debug, Default)]
pub struct StencilMaster {
    /// Universal name (the symbol id comes from it).
    pub name_u: String,
    pub name: String,
    /// The master's prompt (the symbol description).
    pub prompt: String,
    /// The master's shapes, page coordinates (mm, y down).
    pub shapes: Vec<diagcraft_model::Shape>,
}

#[derive(Default)]
pub struct Catalog {
    libraries: Vec<Library>,
    symbols: Vec<Symbol>,
    by_id: HashMap<String, usize>,
    /// The generator host of each library with generators, or why its script failed.
    generators: HashMap<String, Result<ScriptHost, String>>,
    revision: u64,
}

pub(crate) fn read_json(path: &Path) -> Result<Map<String, Value>, Error> {
    let bytes = std::fs::read(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(o)) => Ok(o),
        Ok(_) => Err(Error::Json(format!("{}: not a JSON object", path.display()))),
        Err(e) => Err(Error::Json(format!("{}: {e}", path.display()))),
    }
}

/// `s` with every run of characters outside `[A-Za-z0-9_.-]` replaced by `_`; `x` when empty.
pub fn sanitize_id(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_bad = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
            in_bad = false;
        } else if !in_bad {
            out.push('_');
            in_bad = true;
        }
    }
    if out.is_empty() { "x".into() } else { out }
}

fn file_stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The `*.json` files of `dir` (not `library.json`), sorted by name.
fn json_files(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = std::fs::read_dir(dir).map_err(|e| Error::Io(format!("{}: {e}", dir.display())))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    Ok(files)
}

impl Catalog {
    /// An empty catalog.
    pub fn new() -> Self {
        Catalog::default()
    }

    /// The built-in libraries (the first of [`Catalog::builtin_roots`]) and the user libraries.
    /// Problems are returned; libraries that load keep their good symbols.
    pub fn load_default() -> (Catalog, Vec<String>) {
        let mut cat = Catalog::new();
        let mut errors = Vec::new();
        if let Some(root) = Catalog::builtin_roots().first() {
            cat.load_root(root, LibraryKind::Builtin, &mut errors);
        }
        if let Some(root) = Catalog::user_library_root() {
            cat.load_root(&root, LibraryKind::User, &mut errors);
        }
        (cat, errors)
    }

    /// Folders holding built-in libraries that exist, best first: `libs` next to the executable
    /// (or in `../share/diagcraft` on Linux), then the source tree's `libs`.
    pub fn builtin_roots() -> Vec<PathBuf> {
        let mut candidates = Vec::new();
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            candidates.push(dir.join("libs"));
            // Linux packages (AppImage, .deb): `<prefix>/bin/diagcraft` and `<prefix>/share/diagcraft/libs`.
            candidates.push(dir.join("../share/diagcraft/libs"));
        }
        candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libs")));
        let mut out: Vec<PathBuf> = Vec::new();
        for c in candidates {
            if let Ok(c) = c.canonicalize()
                && c.is_dir()
                && !out.contains(&c)
            {
                out.push(c);
            }
        }
        out
    }

    /// The user library folder (imported libraries): `libraries` in the platform data folder.
    pub fn user_library_root() -> Option<PathBuf> {
        craft::settings::paths::data_dir("diagcraft").map(|d| d.join("libraries"))
    }

    /// Removes every library.
    pub fn clear(&mut self) {
        self.libraries.clear();
        self.symbols.clear();
        self.by_id.clear();
        self.generators.clear();
        self.revision += 1;
    }

    /// Loads every library directory below `root` (sub-directories with `*.json` files, not
    /// starting with `_` or `.`), in name order. Returns how many loaded; problems are appended to
    /// `errors`.
    pub fn load_root(&mut self, root: &Path, kind: LibraryKind, errors: &mut Vec<String>) -> usize {
        let Ok(entries) = std::fs::read_dir(root) else { return 0 };
        let mut dirs: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        let mut n = 0;
        for dir in dirs {
            let name = dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with('_') || name.starts_with('.') || json_files(&dir).map_or(true, |f| f.is_empty()) {
                continue;
            }
            match self.load_library(&dir, kind) {
                Ok(problems) => {
                    n += 1;
                    errors.extend(problems);
                }
                Err(e) => errors.push(e.to_string()),
            }
        }
        n
    }

    /// Loads the library in `dir`, replacing a library with the same id. `Err` when the library
    /// cannot be read (nothing changes); otherwise the problems of symbols that were left out
    /// (parametric symbols whose generator failed).
    pub fn load_library(&mut self, dir: &Path, kind: LibraryKind) -> Result<Vec<String>, Error> {
        let dir_name = dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let mut lib = Library {
            id: sanitize_id(&dir_name),
            name: dir_name,
            dir: Some(dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())),
            kind,
            ..Library::default()
        };
        let mut order: Vec<String> = Vec::new();
        let meta_path = dir.join("library.json");
        if meta_path.is_file() {
            let meta = read_json(&meta_path)?;
            if let Some(id) = meta.get("id").and_then(Value::as_str) {
                lib.id = sanitize_id(id);
            }
            if let Some(name) = meta.get("name").and_then(Value::as_str) {
                lib.name = name.to_owned();
            }
            lib.order = meta.get("order").and_then(Value::as_i64).unwrap_or(100);
            if let Some(Value::Array(cats)) = meta.get("categories") {
                order = cats.iter().map(|c| c.as_str().unwrap_or_default().to_owned()).collect();
            }
        }
        let mut files = json_files(dir)?;
        files.retain(|f| f.file_name().is_none_or(|n| n != "library.json"));
        // Listed categories first, in the listed order; the others by name.
        let rank = |f: &PathBuf| order.iter().position(|c| *c == file_stem(f)).unwrap_or(usize::MAX);
        files.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
        lib.generators = std::fs::read_to_string(dir.join(GENERATORS_FILE)).ok();

        let mut symbols = Vec::new();
        for file in &files {
            let co = read_json(file)?;
            let stem = file_stem(file);
            let id = sanitize_id(co.get("id").and_then(Value::as_str).unwrap_or(&stem));
            let name = co.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned();
            let mut cat = Category { id, name, symbol_ids: Vec::new() };
            if let Some(Value::Array(list)) = co.get("symbols") {
                for sv in list {
                    let empty = Map::new();
                    let s = symbol_from_json(sv.as_object().unwrap_or(&empty), &lib.id, &cat.id)
                        .map_err(|e| Error::Symbol(format!("{}/{stem}.json: {e}", lib.id)))?;
                    cat.symbol_ids.push(s.id.clone());
                    symbols.push(s);
                }
            }
            lib.categories.push(cat);
        }
        Ok(self.insert_library(lib, symbols))
    }

    /// Adds an in-memory library (imports), replacing a library with the same id. The categories
    /// list the symbol ids (`<library>:<local id>`). Returns the problems of symbols left out.
    pub fn add_library(&mut self, lib: Library, symbols: Vec<Symbol>) -> Vec<String> {
        self.insert_library(lib, symbols)
    }

    fn insert_library(&mut self, lib: Library, symbols: Vec<Symbol>) -> Vec<String> {
        self.remove_library(&lib.id);
        if let Some(src) = &lib.generators {
            let mut host = ScriptHost::new();
            let chunk = format!("{}/{GENERATORS_FILE}", lib.id);
            let host = host.run(src, &chunk).map(|_| host).map_err(|e| {
                let e = e.to_string();
                if e.contains(&chunk) { e } else { format!("{chunk}: {e}") }
            });
            self.generators.insert(lib.id.clone(), host);
        }
        let lib_id = lib.id.clone();
        self.libraries.push(lib);
        let mut failures = Vec::new();
        let mut ready = Vec::with_capacity(symbols.len());
        for mut s in symbols {
            s.library = lib_id.clone();
            s.id = format!("{lib_id}:{}", s.local_id);
            if s.is_parametric() && s.size.is_zero_area() {
                match self.resolve(&s, &Map::new()) {
                    Ok(resolved) => s = resolved,
                    Err(e) => {
                        failures.push(format!("{}: {e}", s.id));
                        continue;
                    }
                }
            }
            ready.push(s);
        }
        for s in ready {
            self.by_id.insert(s.id.clone(), self.symbols.len());
            self.symbols.push(s);
        }
        self.libraries.sort_by_key(|l| l.order);
        self.revision += 1;
        failures
    }

    /// Adds a stencil (its masters) as library `stencil_<name>` with one category, replacing a
    /// stencil opened before under the same name; returns the library id.
    pub fn add_stencil(&mut self, name: &str, masters: Vec<StencilMaster>) -> String {
        let id = format!("stencil_{}", sanitize_id(name));
        let mut used = HashSet::new();
        let mut symbols = Vec::with_capacity(masters.len());
        for m in masters {
            let base = sanitize_id(if m.name_u.is_empty() { &m.name } else { &m.name_u });
            let mut local = base.clone();
            let mut k = 1;
            while !used.insert(local.clone()) {
                k += 1;
                local = format!("{base}_{k}");
            }
            let size = crate::factory::master_bounds(&m.shapes)
                .map(|b| b.size())
                .filter(|s| s.width > 0.0 && s.height > 0.0)
                .unwrap_or(Size::new(20.0, 20.0));
            let name = if m.name.is_empty() { m.name_u.clone() } else { m.name };
            symbols.push(Symbol {
                local_id: local,
                category: "masters".into(),
                keywords: vec![m.name_u],
                name,
                description: m.prompt,
                size,
                label: "none".into(),
                master: Some(Arc::new(m.shapes)),
                ..Symbol::default()
            });
        }
        let lib = Library {
            id: id.clone(),
            name: name.into(),
            kind: LibraryKind::Stencil,
            order: 500,
            categories: vec![Category {
                id: "masters".into(),
                name: "Masters".into(),
                symbol_ids: symbols.iter().map(|s| format!("{id}:{}", s.local_id)).collect(),
            }],
            ..Library::default()
        };
        self.insert_library(lib, symbols);
        id
    }

    /// Removes library `id` and its symbols; false when there is none.
    pub fn remove_library(&mut self, id: &str) -> bool {
        let Some(i) = self.libraries.iter().position(|l| l.id == id) else { return false };
        self.libraries.remove(i);
        self.generators.remove(id);
        self.symbols.retain(|s| s.library != id);
        self.by_id = self.symbols.iter().enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
        self.revision += 1;
        true
    }

    /// The libraries in panel order.
    pub fn libraries(&self) -> &[Library] {
        &self.libraries
    }

    pub fn library(&self, id: &str) -> Option<&Library> {
        self.libraries.iter().find(|l| l.id == id)
    }

    /// The symbol with the full id `<library>:<local id>`.
    pub fn find(&self, id: &str) -> Option<&Symbol> {
        self.by_id.get(id).map(|&i| &self.symbols[i])
    }

    /// Every symbol in library, category and file order.
    pub fn symbols(&self) -> Vec<&Symbol> {
        self.libraries
            .iter()
            .flat_map(|l| l.categories.iter())
            .flat_map(|c| c.symbol_ids.iter())
            .filter_map(|id| self.find(id))
            .collect()
    }

    /// The symbols of one category, in file order.
    pub fn symbols_in(&self, library: &str, category: &str) -> Vec<&Symbol> {
        let Some(lib) = self.library(library) else { return Vec::new() };
        lib.categories
            .iter()
            .filter(|c| c.id == category)
            .flat_map(|c| c.symbol_ids.iter())
            .filter_map(|id| self.find(id))
            .collect()
    }

    /// The number of symbols.
    pub fn count(&self) -> usize {
        self.symbols.len()
    }

    /// Increases with every change of the content.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// A parametric symbol built by its library's generator from `params` merged over the
    /// symbol's default parameters. Identity and catalog metadata come from `base` unless the
    /// generator sets them. Static symbols are returned as they are.
    pub fn resolve(&self, base: &Symbol, params: &Map<String, Value>) -> Result<Symbol, Error> {
        if !base.is_parametric() {
            return Ok(base.clone());
        }
        let host = match self.generators.get(&base.library) {
            Some(Ok(host)) => host,
            Some(Err(e)) => {
                return Err(Error::Generator(format!("library \"{}\" has no generators: {e}", base.library)));
            }
            None => return Err(Error::Generator(format!("library \"{}\" has no generators", base.library))),
        };
        let mut merged = base.params.clone();
        merged.extend(params.iter().map(|(k, v)| (k.clone(), v.clone())));
        let result = host.call(&base.generator, &merged).map_err(|e| Error::Generator(e.to_string()))?;
        let mut o = match result {
            Value::Object(o) => o,
            _ => Map::new(),
        };
        o.insert("id".into(), Value::String(base.local_id.clone()));
        o.entry("name").or_insert_with(|| Value::String(base.name.clone()));
        o.remove("generator");
        let mut s = symbol_from_json(&o, &base.library, &base.category)?;
        if s.keywords.is_empty() {
            s.keywords = base.keywords.clone();
        }
        let inherit = |own: &mut String, from: &String| {
            if own.is_empty() {
                own.clone_from(from);
            }
        };
        inherit(&mut s.prefix, &base.prefix);
        inherit(&mut s.description, &base.description);
        inherit(&mut s.value, &base.value);
        for (k, v) in &base.data {
            s.data.entry(k.clone()).or_insert_with(|| v.clone());
        }
        s.name.clone_from(&base.name);
        s.generator.clone_from(&base.generator);
        s.params = merged;
        Ok(s)
    }

    /// Ranked fuzzy search over names, ids, keywords, categories and synonyms; every query word
    /// must match. At most `limit` hits (0 = all), best first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit<'_>> {
        if normalize(query).is_empty() {
            return Vec::new();
        }
        let mut cat_names: HashMap<(&str, &str), String> = HashMap::new();
        for l in &self.libraries {
            for c in &l.categories {
                cat_names.insert((&l.id, &c.id), format!("{} {}", c.name, l.name));
            }
        }
        let variants = expand_synonyms(query);
        let mut hits: Vec<SearchHit<'_>> = self
            .symbols()
            .into_iter()
            .filter_map(|s| {
                let cat = cat_names.get(&(s.library.as_str(), s.category.as_str())).map_or("", String::as_str);
                let score = score_variants(s, &variants, cat);
                (score > 0.0).then_some(SearchHit { symbol: s, score })
            })
            .collect();
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        if limit > 0 {
            hits.truncate(limit);
        }
        hits
    }

    /// [`validate_symbol`] for every symbol, plus duplicate ids.
    pub fn validate_all(&self, grid: f64) -> Vec<String> {
        let mut problems = Vec::new();
        let mut ids = HashSet::new();
        for s in &self.symbols {
            if !ids.insert(s.id.as_str()) {
                problems.push(format!("{}: duplicate id", s.id));
            }
            problems.extend(validate_symbol(s, grid));
        }
        problems
    }
}
