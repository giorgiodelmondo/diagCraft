//! `diagcraft-cli script <file.rhai> [--open <drawing>] [--save <path>] [--trusted]
//! [--timeout <ms>] [--] [args...]`: runs a script headless (lDiagrams `ldiagrams --script`).
//!
//! The script works on the drawing `--open` names (`.diagcraft`, `.ldgt`, VSDX), else on a new
//! one-page drawing; `ARGS` holds the arguments after the file. `print` goes to stdout, the
//! script's value too; errors go to stderr and end with exit code 1. `--save` writes the result by
//! extension (`.diagcraft`, `.vsdx`, `.svg`, `.png`, `.jpg`, `.pdf`, `.html`). Modules are imported from the
//! `lib/` folders of the default script folders and of the script's folder and its parent.

use diagcraft_engine::{Editor, Session};
use diagcraft_library::Catalog;
use diagcraft_model::Document;
use diagcraft_script::{Limits, OutputKind, Permissions, Runtime, default_script_roots};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

/// The parsed command line.
#[derive(Default)]
struct Options {
    file: Option<PathBuf>,
    open: Option<PathBuf>,
    save: Option<PathBuf>,
    trusted: bool,
    timeout_ms: u64,
    args: Vec<String>,
}

fn parse(args: &[&str]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.iter();
    let mut rest = false;
    while let Some(&a) = it.next() {
        match a {
            _ if rest || o.file.is_some() && !a.starts_with("--") => {
                if o.file.is_none() {
                    o.file = Some(PathBuf::from(a));
                } else {
                    o.args.push(a.to_owned());
                }
            }
            "--" => rest = true,
            "--open" => o.open = Some(it.next().ok_or("--open needs a drawing")?.into()),
            "--save" => o.save = Some(it.next().ok_or("--save needs a path")?.into()),
            "--trusted" => o.trusted = true,
            "--timeout" => {
                let ms = it.next().ok_or("--timeout needs milliseconds")?;
                o.timeout_ms = ms.parse().map_err(|_| format!("--timeout: '{ms}' is not a number of ms"))?;
            }
            _ if a.starts_with("--") => return Err(format!("unknown option {a}")),
            _ => o.file = Some(PathBuf::from(a)),
        }
    }
    if o.file.is_none() {
        return Err("no script file".to_owned());
    }
    Ok(o)
}

/// The script folders: the script's own folder and its parent (for `lib/` beside it), then the
/// defaults.
fn roots(file: &Path) -> Vec<PathBuf> {
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut roots = vec![dir.clone()];
    roots.extend(dir.parent().map(Path::to_path_buf));
    roots.extend(default_script_roots());
    roots
}

/// Runs the script with the arguments after `script`.
pub fn run(args: &[&str]) -> ExitCode {
    let o = match parse(args) {
        Ok(o) => o,
        Err(error) => {
            crate::err(&format!("script: {error}"));
            return ExitCode::from(2);
        }
    };
    let Some(file) = o.file.clone() else { return ExitCode::from(2) };
    let doc = match &o.open {
        Some(path) => match crate::read_drawing(path) {
            Some(doc) => doc,
            None => return ExitCode::FAILURE,
        },
        None => Document::default(),
    };
    let (catalog, problems) = Catalog::load_default();
    for p in problems.iter().take(crate::MAX_LISTED) {
        crate::err(&format!("warning: {p}"));
    }
    let permissions = if o.trusted { Permissions::trusted() } else { Permissions::default() };
    let mut rt = Runtime::with_permissions(Arc::new(catalog), permissions);
    rt.set_script_roots(roots(&file));
    rt.set_limits(Limits { timeout_ms: o.timeout_ms, ..Limits::default() });
    rt.set_document_path(
        o.open
            .clone()
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(diagcraft_io::diagcraft::EXTENSION))),
    );
    rt.set_output(|text, kind| match kind {
        OutputKind::Error => crate::err(text),
        OutputKind::Print | OutputKind::Info => crate::out(text),
    });
    let mut editor = Editor::new(Session::new(doc));
    let result = rt.run_file_with_args(&mut editor, &file, &o.args);
    if !result.ok {
        crate::err(&result.error);
        return ExitCode::FAILURE;
    }
    for v in &result.values {
        crate::out(v);
    }
    match &o.save {
        Some(path) => save(editor.session.document(), path),
        None => ExitCode::SUCCESS,
    }
}

fn save(doc: &Document, path: &Path) -> ExitCode {
    match diagcraft_ops::export_document(doc, path) {
        Ok(warnings) => {
            for w in warnings.iter().take(crate::MAX_LISTED) {
                crate::err(&format!("warning: {w}"));
            }
            crate::out(&format!("wrote {}", path.display()));
            ExitCode::SUCCESS
        }
        Err(error) => {
            crate::err(&format!("{}: {error}", path.display()));
            ExitCode::FAILURE
        }
    }
}
