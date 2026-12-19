//! Edit > Find… and Edit > Replace…: the text to look for in the shapes' text and shape data, on
//! the shown page or on every page.

use crate::i18n::tr;
use craft::ui::patterns::form_dialogs::{DialogFields, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;
use diagcraft_engine::find::FindOptions;
use egui::Ui;

/// What a dialog asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// Select the shapes holding the text.
    Find { text: String, options: FindOptions },
    /// Replace the text everywhere it is.
    Replace { text: String, with: String, options: FindOptions },
}

/// The Find and Replace dialogs, and their last values.
#[derive(Default)]
pub struct FindReplace {
    /// The dialog shown: Replace when true, Find when false.
    open: Option<bool>,
    text: String,
    with: String,
    options: FindOptions,
}

impl FindReplace {
    pub fn open_find(&mut self) {
        self.open = Some(false);
    }

    pub fn open_replace(&mut self) {
        self.open = Some(true);
    }

    /// Shows the open dialog; what it asked for once it is accepted.
    pub fn show(&mut self, ui: &mut Ui) -> Option<Asked> {
        let replace = self.open?;
        let mut rows = vec![Param::new("text", Label::from(tr("Find what")), ParamKind::text(self.text.clone()))];
        if replace {
            rows.push(Param::new("with", Label::from(tr("Replace with")), ParamKind::text(self.with.clone())));
        }
        rows.extend([
            Param::new("match_case", Label::from(tr("Match case")), ParamKind::bool(self.options.match_case)),
            Param::new(
                "shape_data",
                Label::from(tr("Search shape data too")),
                ParamKind::bool(self.options.shape_data),
            ),
            Param::new("all_pages", Label::from(tr("All pages")), ParamKind::bool(self.options.all_pages)),
        ]);
        let (key, title) = if replace { ("replace", tr("Replace")) } else { ("find", tr("Find")) };
        let out = ParamDialog::new(key, title, rows.as_slice()).show(ui);
        let asked = out.result.as_ref().map(|r| self.take(&r.fields, replace));
        if out.closed.is_some() || asked.is_some() {
            self.open = None;
        }
        asked.filter(|a| !matches!(a, Asked::Find { text, .. } | Asked::Replace { text, .. } if text.is_empty()))
    }

    /// Keeps the dialog's values for the next time and says what they ask for.
    fn take(&mut self, fields: &DialogFields, replace: bool) -> Asked {
        self.text = fields.text("text").unwrap_or_default().to_owned();
        if replace {
            self.with = fields.text("with").unwrap_or_default().to_owned();
        }
        let o = &mut self.options;
        o.match_case = fields.bool("match_case").unwrap_or(o.match_case);
        o.shape_data = fields.bool("shape_data").unwrap_or(o.shape_data);
        o.all_pages = fields.bool("all_pages").unwrap_or(o.all_pages);
        let (text, options) = (self.text.clone(), self.options);
        if replace { Asked::Replace { text, with: self.with.clone(), options } } else { Asked::Find { text, options } }
    }
}
