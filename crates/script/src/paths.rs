//! Where scripts live (lDiagrams `ScriptPaths`). A script root holds `lib/` (modules for
//! `import`), `autoload/` and `examples/`.

use std::path::{Component, Path, PathBuf};

/// The per-user scripts folder (`scripts` in the platform data folder): its `*.rhai` files are
/// autoloaded, its `lib/` is a module folder.
pub fn user_scripts_dir() -> Option<PathBuf> {
    craft::settings::paths::data_dir("diagcraft").map(|d| d.join("scripts"))
}

/// The bundled script folders that exist: `scripts` next to the executable, then the source
/// tree's `scripts` (developer builds).
fn bundled_roots() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join("scripts"));
        // Linux packages (AppImage, .deb): `<prefix>/share/diagcraft/scripts`.
        candidates.push(dir.join("../share/diagcraft/scripts"));
    }
    candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts")));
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

/// The user folder, then the bundled ones.
pub fn default_script_roots() -> Vec<PathBuf> {
    user_scripts_dir().into_iter().chain(bundled_roots()).collect()
}

/// The folders autoloaded at startup: the user folder itself and `<root>/autoload` of the bundled
/// roots.
pub fn default_autoload_dirs() -> Vec<PathBuf> {
    user_scripts_dir().into_iter().chain(bundled_roots().into_iter().map(|r| r.join("autoload"))).collect()
}

/// A relative path that stays below its base: no root, drive, `..` or `:`.
pub(crate) fn safe_relative(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.contains(':')
        && Path::new(rel).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// The file `rel` names below one of `roots` (first match); an existing absolute path only when
/// `absolute_ok`.
pub(crate) fn find_script(roots: &[PathBuf], rel: &str, absolute_ok: bool) -> Option<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return (absolute_ok && p.is_file()).then(|| p.to_path_buf());
    }
    if !safe_relative(rel) {
        return None;
    }
    roots.iter().map(|r| r.join(rel)).find(|p| p.is_file())
}

/// The module `name` of `import "name" as m;`: `<root>/lib/<name>.rhai`, dots naming folders
/// (`rf.util` = `lib/rf/util.rhai`), else the name as written.
pub(crate) fn find_module(roots: &[PathBuf], name: &str) -> Option<PathBuf> {
    let name = name.strip_suffix(".rhai").unwrap_or(name);
    let dotted = format!("lib/{}.rhai", name.replace('.', "/"));
    let plain = format!("lib/{name}.rhai");
    if !safe_relative(&dotted) || !safe_relative(&plain) {
        return None;
    }
    roots.iter().flat_map(|r| [r.join(&dotted), r.join(&plain)]).find(|p| p.is_file())
}

/// The `*.rhai` files of `dir`, sorted by name.
pub(crate) fn scripts_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "rhai"))
        .collect();
    files.sort();
    files
}
