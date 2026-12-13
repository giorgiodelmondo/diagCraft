//! Help › User Manual: the HTML manual the packages carry, opened in the browser.

use std::path::{Path, PathBuf};

/// The manual's file name in `docs/manual` (written by `docs/manual/build_manual.py`).
const MANUAL: &str = "DiagCraft-User-Manual.html";

/// Where the manual may be, best first: `docs/manual` next to the executable (Windows), in
/// `../share/diagcraft` (Linux packages), then the source tree (developer builds).
fn candidates(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = exe_dir {
        out.push(dir.join("docs/manual").join(MANUAL));
        out.push(dir.join("../share/diagcraft/docs/manual").join(MANUAL));
    }
    out.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual").join(MANUAL));
    out
}

/// Opens the manual with the system's browser; the message to show when it can't.
pub fn open() -> Result<(), String> {
    let exe = std::env::current_exe().ok();
    let found = candidates(exe.as_deref().and_then(Path::parent)).into_iter().find(|p| p.is_file());
    let Some(path) = found else {
        return Err(crate::i18n::tr("The user manual is not installed").to_owned());
    };
    craft::platform::open::open_file(&path)
        .map_err(|error| crate::i18n::trf("Could not open the user manual: {error}", &[("error", &error)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manual_is_looked_for_beside_the_program_first() {
        let found = candidates(Some(Path::new("/opt/diagcraft/bin")));
        assert_eq!(found[0], Path::new("/opt/diagcraft/bin/docs/manual").join(MANUAL));
        assert_eq!(found[1], Path::new("/opt/diagcraft/bin/../share/diagcraft/docs/manual").join(MANUAL));
        assert!(found[2].ends_with(Path::new("docs/manual").join(MANUAL)));
    }
}
