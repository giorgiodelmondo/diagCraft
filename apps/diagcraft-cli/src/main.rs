//! `diagcraft-cli`: the DiagCraft command line.
//!
//! `diagcraft-cli ldlib <command>` is the symbol library tool (lDiagrams' `ldlib`):
//! - `generate <src> <libs>`: runs `<src>/build.rhai` and writes the built-in libraries to `<libs>`;
//! - `validate <libs> [grid]`: loads every library under `<libs>` and checks every symbol (pins on
//!   the `grid`, in mm, default 1.27; 0 skips the grid check);
//! - `import-kicad <file.kicad_sym> <out>`: converts a KiCad symbol library into a library folder
//!   under `<out>` and validates it.

use diagcraft_library::{Catalog, LibraryKind, validate_symbol};
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage:
  diagcraft-cli ldlib generate <src dir> <libs dir>
  diagcraft-cli ldlib validate <libs dir> [grid mm]
  diagcraft-cli ldlib import-kicad <file.kicad_sym> <out dir>";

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
        _ => usage(),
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
