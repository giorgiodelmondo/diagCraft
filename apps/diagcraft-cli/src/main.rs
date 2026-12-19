//! `diagcraft-cli`: the DiagCraft command line.
//!
//! `diagcraft-cli ldlib <command>` is the symbol library tool (lDiagrams' `ldlib`):
//! - `generate <src> <libs>`: runs `<src>/build.rhai` and writes the built-in libraries to `<libs>`;
//! - `validate <libs> [grid]`: loads every library under `<libs>` and checks every symbol (pins on
//!   the `grid`, in mm, default 1.27; 0 skips the grid check);
//! - `import-kicad <file.kicad_sym> <out>`: converts a KiCad symbol library into a library folder
//!   under `<out>` and validates it.
//!
//! `diagcraft-cli convert <in> <out>` reads a `.diagcraft`, `.ldgt` or VSDX drawing and writes it
//! as `.diagcraft` or `.vsdx`; `diagcraft-cli export <in> <out.svg|png|jpg|pdf|html> [all]` exports the first
//! page (or all pages).
//!
//! `diagcraft-cli mcp [--open <drawing>] [--automation-read-root <dir>...] [--automation-write-root
//! <dir>...] [--when-closed launch|headless|error] [--headless]` serves the AI tools over MCP on
//! stdin / stdout, in the open DiagCraft window when it lets AI agents in (see `mcp`).

mod mcp;
mod script;

use diagcraft_library::{Catalog, LibraryKind, validate_symbol};
use diagcraft_model::Document;
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage:
  diagcraft-cli ldlib generate <src dir> <libs dir>
  diagcraft-cli ldlib validate <libs dir> [grid mm]
  diagcraft-cli ldlib import-kicad <file.kicad_sym> <out dir>
  diagcraft-cli convert <in> <out.diagcraft|out.vsdx>
  diagcraft-cli export <in> <out.svg|png|jpg|pdf|html> [all]
  diagcraft-cli mcp [--open <drawing>] [--automation-read-root <dir>...] [--automation-write-root <dir>...]
                    [--when-closed launch|headless|error] [--headless]
  diagcraft-cli script <file.rhai> [--open <drawing>] [--save <path>] [--trusted] [--timeout <ms>] [args...]
  diagcraft-cli --version";

/// The pin grid `validate` checks by default, mm (50 mil).
const DEFAULT_GRID: f64 = 1.27;
/// The most problems listed.
const MAX_LISTED: usize = 50;

fn out(text: &str) {
    let _ = writeln!(std::io::stdout(), "{text}");
}

fn err(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["ldlib", "generate", src, libs] => generate(Path::new(src), Path::new(libs)),
        ["ldlib", "validate", libs] => validate(Path::new(libs), DEFAULT_GRID),
        ["ldlib", "validate", libs, grid] => match grid.parse::<f64>() {
            Ok(grid) if grid >= 0.0 => validate(Path::new(libs), grid),
            _ => usage(),
        },
        ["ldlib", "import-kicad", file, out_dir] => import_kicad(Path::new(file), Path::new(out_dir)),
        ["convert", input, output] => convert(Path::new(input), Path::new(output)),
        ["export", input, output] => export(Path::new(input), Path::new(output), false),
        ["export", input, output, "all"] => export(Path::new(input), Path::new(output), true),
        ["mcp", rest @ ..] => mcp::run(rest),
        ["script", rest @ ..] => script::run(rest),
        ["--version" | "-V"] => {
            out(&format!("diagcraft-cli {}", env!("CARGO_PKG_VERSION")));
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

/// Reads a drawing by its extension, telling the import's warnings.
fn read_drawing(path: &Path) -> Option<Document> {
    let read = if diagcraft_vsdx::is_visio_file(path) {
        diagcraft_vsdx::read::read_file(path).map(|i| (i.document, i.warnings)).map_err(|e| e.to_string())
    } else {
        diagcraft_io::file::open(path).map(|d| (d, Vec::new())).map_err(|e| e.to_string())
    };
    match read {
        Ok((doc, warnings)) => {
            for w in warnings.iter().take(MAX_LISTED) {
                err(&format!("warning: {w}"));
            }
            Some(doc)
        }
        Err(error) => {
            err(&format!("{}: {error}", path.display()));
            None
        }
    }
}

fn convert(input: &Path, output: &Path) -> ExitCode {
    let Some(doc) = read_drawing(input) else { return ExitCode::FAILURE };
    let vsdx = output.extension().is_some_and(|e| e.eq_ignore_ascii_case("vsdx"));
    let written = if vsdx {
        diagcraft_vsdx::write::write_file(&doc, output).map_err(|e| e.to_string())
    } else {
        diagcraft_io::file::save(&doc, output).map(|()| Vec::new()).map_err(|e| e.to_string())
    };
    match written {
        Ok(warnings) => {
            for w in warnings.iter().take(MAX_LISTED) {
                err(&format!("warning: {w}"));
            }
            let shapes: usize = doc.pages.iter().map(|p| p.shapes.len()).sum();
            out(&format!("wrote {} ({} pages, {shapes} shapes)", output.display(), doc.pages.len()));
            ExitCode::SUCCESS
        }
        Err(error) => {
            err(&format!("{}: {error}", output.display()));
            ExitCode::FAILURE
        }
    }
}

fn export(input: &Path, output: &Path, all: bool) -> ExitCode {
    let Some(doc) = read_drawing(input) else { return ExitCode::FAILURE };
    let pages: Vec<usize> = if all { doc.foreground_pages() } else { vec![0] };
    let options = diagcraft_export::ExportOptions::default();
    match diagcraft_export::export_file(&doc, &pages, output, &options) {
        Ok(files) => {
            for f in files {
                out(&format!("wrote {}", f.display()));
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            err(&format!("{}: {error}", output.display()));
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    err(USAGE);
    ExitCode::from(2)
}

fn generate(src: &Path, libs: &Path) -> ExitCode {
    let generated = match diagcraft_symgen::generate_libraries(src) {
        Ok(generated) => generated,
        Err(error) => {
            err(&format!("generate: {error}"));
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = diagcraft_symgen::write_libraries(&generated, libs) {
        err(&format!("generate: {error}"));
        return ExitCode::FAILURE;
    }
    let symbols: usize = generated
        .iter()
        .flat_map(|lib| &lib.categories)
        .filter_map(|(_, category)| category.get("symbols").and_then(|s| s.as_array()).map(Vec::len))
        .sum();
    out(&format!("wrote {} libraries, {symbols} symbols to {}", generated.len(), libs.display()));
    ExitCode::SUCCESS
}

fn validate(libs: &Path, grid: f64) -> ExitCode {
    let mut catalog = Catalog::new();
    let mut errors = Vec::new();
    let loaded = catalog.load_root(libs, LibraryKind::Builtin, &mut errors);
    let mut problems = errors;
    problems.extend(catalog.validate_all(grid));
    for problem in problems.iter().take(MAX_LISTED) {
        err(&format!("problem: {problem}"));
    }
    out(&format!("{loaded} libraries, {} symbols, {} problems", catalog.count(), problems.len()));
    if problems.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn import_kicad(file: &Path, out_dir: &Path) -> ExitCode {
    let report = match diagcraft_kicad::import_kicad_library_file(file, out_dir) {
        Ok(report) => report,
        Err(error) => {
            err(&format!("import failed: {error}"));
            return ExitCode::FAILURE;
        }
    };
    for warning in &report.warnings {
        err(&format!("warning: {warning}"));
    }
    out(&format!("imported {} symbols into {}", report.count, report.dir.display()));
    let mut catalog = Catalog::new();
    let problems = match catalog.load_library(&report.dir, LibraryKind::User) {
        Ok(errors) => errors.into_iter().chain(catalog.validate_all(0.0)).collect::<Vec<_>>(),
        Err(error) => {
            err(&format!("reload failed: {error}"));
            return ExitCode::FAILURE;
        }
    };
    for problem in problems.iter().take(MAX_LISTED) {
        err(&format!("problem: {problem}"));
    }
    let off_grid = catalog.symbols().into_iter().filter(|s| !validate_symbol(s, DEFAULT_GRID).is_empty()).count();
    out(&format!(
        "reloaded {} symbols, {} problems, {off_grid} symbols with pins off the {DEFAULT_GRID} mm grid",
        catalog.count(),
        problems.len()
    ));
    ExitCode::SUCCESS
}
