//! The interface language: English (the source text) or Italian, from the app's own catalogs in
//! `apps/diagcraft/i18n/<locale>/diagcraft.tsv`.
//!
//! [`tr`] looks a source string up in the current language, [`trf`] fills `{name}` placeholders
//! after the lookup. The choice is app-wide, kept in `ui.json` in the settings folder (`"auto"`
//! follows the system language), and switches at once.

use std::path::Path;
use std::sync::{LazyLock, PoisonError, RwLock};

use craft::i18n::{I18n, Lang};
use serde::{Deserialize, Serialize};

include!(concat!(env!("OUT_DIR"), "/craft_i18n.rs"));

static I18N: LazyLock<I18n> = LazyLock::new(|| {
    let (i18n, problems) = I18n::new(CRAFT_I18N, CRAFT_I18N_OFFERED);
    for problem in problems {
        log::warn!("translation catalog: {problem}");
    }
    i18n
});

static CURRENT: RwLock<Lang> = RwLock::new(Lang::EN);

/// The settings file of the interface preferences.
const UI_FILE: &str = "ui.json";

/// The language setting: `"auto"` (the system's) or a language code.
pub const AUTO: &str = "auto";

/// The current language.
pub fn lang() -> Lang {
    *CURRENT.read().unwrap_or_else(PoisonError::into_inner)
}

/// `source` in the current language, or `source` itself.
pub fn tr(source: &'static str) -> &'static str {
    I18N.t(lang(), source)
}

/// `source` in the current language, owned: for text that is not `'static` (a command's label).
pub fn tr_str(source: &str) -> String {
    I18N.t(lang(), source).to_owned()
}

/// `template` in the current language with its `{name}` placeholders filled from `args`.
pub fn trf(template: &'static str, args: &[(&str, &str)]) -> String {
    craft::i18n::fmt(tr(template), args)
}

/// The languages offered: (code, name in itself), English first.
pub fn languages() -> Vec<(String, String)> {
    I18N.languages().into_iter().map(|l| (I18N.code(l).to_owned(), I18N.name(l).to_owned())).collect()
}

/// Shows the interface in the language `choice` names ([`AUTO`] or a code); an unknown code is
/// English.
pub fn apply(choice: &str) {
    let lang = if choice == AUTO { I18N.system_lang() } else { I18N.from_code(choice).unwrap_or(Lang::EN) };
    *CURRENT.write().unwrap_or_else(PoisonError::into_inner) = lang;
}

/// The interface preferences kept in `ui.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UiPrefs {
    /// [`AUTO`] or a language code.
    pub language: String,
    /// The side panels' widths by panel key, points; a panel without one has its default width.
    pub panel_widths: std::collections::BTreeMap<String, f32>,
    /// The ribbon tab last shown, by key ([`crate::ribbon::TabId::key`]); a contextual tab is never kept.
    pub ribbon_tab: String,
    /// The ribbon shows its tabs only.
    pub ribbon_minimised: bool,
    /// The toolbar and format bar in the ribbon's place.
    pub classic_toolbars: bool,
    /// The drawings last opened or saved, the latest first.
    pub recent: Vec<String>,
    /// The grid's spacing, mm.
    pub grid_step: f64,
    /// Moves line up with the other shapes.
    pub snap_shapes: bool,
}

impl Default for UiPrefs {
    fn default() -> Self {
        UiPrefs {
            language: AUTO.to_owned(),
            panel_widths: std::collections::BTreeMap::new(),
            ribbon_tab: String::new(),
            ribbon_minimised: false,
            classic_toolbars: false,
            recent: Vec::new(),
            grid_step: 5.0,
            snap_shapes: true,
        }
    }
}

/// The preferences in `dir`, the defaults when there are none or they don't read.
pub fn load(dir: &Path) -> UiPrefs {
    match std::fs::read(dir.join(UI_FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::warn!("{}: {e}", dir.join(UI_FILE).display());
            UiPrefs::default()
        }),
        Err(_) => UiPrefs::default(),
    }
}

/// Writes the preferences to `dir`.
pub fn save(dir: &Path, prefs: &UiPrefs) -> Result<(), String> {
    let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    craft::atomic::atomic_write(&dir.join(UI_FILE), text.as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The source strings of every `tr("…")` and `trf("…", …)` in `text`.
    fn sources(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for opener in ["tr(", "trf("] {
            for (at, _) in text.match_indices(opener) {
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                // rustfmt may move the literal to the next line.
                let rest = text[at + opener.len()..].trim_start();
                let Some(rest) = rest.strip_prefix('"') else { continue };
                let mut literal = String::new();
                let mut chars = rest.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => literal.push('\n'),
                            Some('t') => literal.push('\t'),
                            Some(other) => literal.push(other),
                            None => break,
                        },
                        c => literal.push(c),
                    }
                }
                out.push(literal);
            }
        }
        out
    }

    fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// Every string the interface looks up, and every command label, has an Italian row.
    #[test]
    fn italian_covers_the_interface() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut rows = std::collections::HashSet::new();
        for entry in std::fs::read_dir(root.join("i18n/it")).into_iter().flatten().flatten() {
            let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
            let (entries, problems) = craft::i18n::catalog::parse(&text, 2);
            assert_eq!(problems, Vec::<String>::new(), "{}", entry.path().display());
            rows.extend(entries.into_iter().filter(|e| e.context.is_empty()).map(|e| e.source));
        }
        let mut files = Vec::new();
        rust_files(&root.join("src"), &mut files);
        let mut missing = std::collections::BTreeSet::new();
        for file in files.into_iter().filter(|f| !f.ends_with("i18n.rs")) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            missing.extend(sources(&text).into_iter().filter(|s| !rows.contains(s)));
        }
        use craft::ui::canvas::ViewCommands;
        use craft::ui::runtime::commands::{CommandSet as _, EditCommands};
        let sets = [
            crate::commands::DiagCommand::defs(),
            crate::commands::Tool::defs(),
            EditCommands::defs(),
            ViewCommands::defs(),
        ];
        for def in sets.into_iter().flatten().flatten() {
            if !rows.contains(&def.label) {
                missing.insert(def.label);
            }
        }
        let names = diagcraft_ops::templates::TEMPLATES.iter().map(|t| t.name);
        for name in names.chain(diagcraft_model::patterns::FILL_PATTERNS.iter().map(|p| p.name)) {
            if !rows.contains(name) {
                missing.insert(name.to_owned());
            }
        }
        assert!(missing.is_empty(), "no Italian row for:\n{}", missing.into_iter().collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn the_catalogs_read_cleanly() {
        assert_eq!(I18N.check_all(), Vec::<String>::new());
        assert!(languages().iter().any(|(code, name)| code == "it" && name == "Italiano"));
    }
}
