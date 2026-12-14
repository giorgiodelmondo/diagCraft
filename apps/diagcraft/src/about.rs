//! Help › About DiagCraft: the version (with the commit and the day it was built, when the build
//! knew them), what DiagCraft is, and its licences.

use crate::i18n::tr;
use craft::ui::contract::Bind;
use craft::ui::patterns::form_dialogs::{AboutDialog, AboutInfo, AboutLayout, AboutLicense, Credits};
use egui::Ui;

/// The long version: the package version, then the commit and the build day when known.
pub fn version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    let build: Vec<&str> =
        [option_env!("DIAGCRAFT_COMMIT"), option_env!("DIAGCRAFT_BUILD_DATE")].into_iter().flatten().collect();
    if build.is_empty() { version.to_owned() } else { format!("{version} ({})", build.join(", ")) }
}

/// The About dialog while it is open.
pub struct About {
    info: AboutInfo,
    credits: Credits,
    licenses: Vec<AboutLicense>,
}

impl About {
    /// The dialog's contents, in the interface's language.
    pub fn new() -> Self {
        let blurb = tr("A desktop editor for diagrams: flowcharts, networks, schematics and timing diagrams.");
        let info = AboutInfo::new("DiagCraft", blurb.to_owned(), version())
            .built_with(tr("Built with Rust and the open-source Craft libraries"));
        let licenses = vec![
            AboutLicense::new("MIT", include_str!("../../../LICENSE-MIT")),
            AboutLicense::new("Apache-2.0", include_str!("../../../LICENSE-APACHE")),
        ];
        About { info, credits: Credits::default(), licenses }
    }

    /// Shows the dialog; `open` turns false when it closes.
    pub fn show(&self, ui: &mut Ui, open: &mut bool) {
        let _ = AboutDialog::new(&self.info, &self.credits)
            .layout(AboutLayout::Column)
            .licenses(&self.licenses)
            .opened(Bind::bound(open))
            .show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_starts_with_the_package_version() {
        assert!(version().starts_with(env!("CARGO_PKG_VERSION")));
    }
}
