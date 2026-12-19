//! Page > Page Setup…: the page's paper size, orientation, Auto Size, drawing scale and units, for
//! the shown page or for every page.

use crate::i18n::tr;
use craft::ui::patterns::form_dialogs::{DialogFields, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;
use diagcraft_engine::pages::PageSetup;
use diagcraft_model::kurbo::Size;
use diagcraft_model::{Page, Unit};
use egui::Ui;

/// The paper sizes offered, portrait, in millimetres: key, name, width, height.
pub const PAPERS: [(&str, &str, f64, f64); 9] = [
    ("a5", "A5", 148.0, 210.0),
    ("a4", "A4", 210.0, 297.0),
    ("a3", "A3", 297.0, 420.0),
    ("a2", "A2", 420.0, 594.0),
    ("a1", "A1", 594.0, 841.0),
    ("a0", "A0", 841.0, 1189.0),
    ("letter", "Letter", 215.9, 279.4),
    ("legal", "Legal", 215.9, 355.6),
    ("tabloid", "Tabloid", 279.4, 431.8),
];
/// The key of a size that is none of [`PAPERS`].
const CUSTOM: &str = "custom";
/// How close (mm) a page must be to a paper size to be that size.
const SAME_MM: f64 = 0.5;
/// The smallest and largest page side, mm.
const SIDE_MM: (f64, f64) = (10.0, 10_000.0);

/// The largest drawing scale offered (1 : n).
const SCALE_MAX: f64 = 100_000.0;

/// What the dialog chose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chosen {
    pub setup: PageSetup,
    /// Apply it to every page, not only the shown one.
    pub all_pages: bool,
}

/// The Page Setup dialog while it is open.
#[derive(Default)]
pub struct PageSetupDialog {
    /// The values it opened with (the shown page's), while it is open.
    open: Option<PageSetup>,
}

impl PageSetupDialog {
    /// Opens the dialog on `page`'s values.
    pub fn open(&mut self, page: &Page) {
        self.open = Some(PageSetup::of(page));
    }

    /// Shows the dialog while it is open; what was chosen once it is accepted.
    pub fn show(&mut self, ui: &mut Ui) -> Option<Chosen> {
        let current = self.open?;
        let (paper, landscape) = paper_of(current.size);
        let mut papers: Vec<(String, Label)> = PAPERS
            .iter()
            .map(|(key, name, w, h)| ((*key).to_owned(), Label::from(paper_label(name, *w, *h))))
            .collect();
        papers.push((CUSTOM.to_owned(), Label::from(tr("Custom (width and height below)"))));
        let orientations = vec![
            ("portrait".to_owned(), Label::from(tr("Portrait"))),
            ("landscape".to_owned(), Label::from(tr("Landscape"))),
        ];
        let units: Vec<(String, Label)> =
            Unit::ALL.iter().map(|u| (u.symbol().to_owned(), Label::from(unit_label(*u)))).collect();
        let side = |v: f64| ParamKind::number(Some(SIDE_MM.0), Some(SIDE_MM.1), v, 1.0, 1);
        let rows = vec![
            Param::new("paper", Label::from(tr("Size")), ParamKind::choice(papers, Some(paper.to_owned()))),
            Param::new(
                "orientation",
                Label::from(tr("Orientation")),
                ParamKind::radio(orientations, Some(if landscape { "landscape" } else { "portrait" }.to_owned())),
            ),
            Param::new("width", Label::from(tr("Custom width (mm)")), side(current.size.width)),
            Param::new("height", Label::from(tr("Custom height (mm)")), side(current.size.height)),
            Param::new(
                "auto_size",
                Label::from(tr("Grow the page with the drawing (Auto Size)")),
                ParamKind::bool(current.auto_size),
            ),
            Param::new(
                "scale",
                Label::from(tr("Drawing scale (1 : n)")),
                ParamKind::number(Some(1.0), Some(SCALE_MAX), current.scale, 1.0, 0),
            ),
            Param::new(
                "units",
                Label::from(tr("Drawing units")),
                ParamKind::choice(units, Some(current.units.symbol().to_owned())),
            ),
            Param::new("all_pages", Label::from(tr("Apply to all pages")), ParamKind::bool(false)),
        ];
        let out = ParamDialog::new("page setup", tr("Page Setup"), rows.as_slice()).show(ui);
        let chosen = out.result.as_ref().map(|r| chosen_of(&r.fields, current));
        if out.closed.is_some() || chosen.is_some() {
            self.open = None;
        }
        chosen
    }
}

/// A unit's name in the list.
fn unit_label(u: Unit) -> String {
    let name = match u {
        Unit::Millimetre => tr("Millimetres"),
        Unit::Centimetre => tr("Centimetres"),
        Unit::Metre => tr("Metres"),
        Unit::Inch => tr("Inches"),
        Unit::Foot => tr("Feet"),
    };
    format!("{name} ({})", u.symbol())
}

/// A paper's name in the list: its name and its size.
pub fn paper_label(name: &str, w: f64, h: f64) -> String {
    format!("{name} ({w} × {h} mm)")
}

/// The paper key of `size` ([`CUSTOM`] for none) and whether it lies landscape.
fn paper_of(size: Size) -> (&'static str, bool) {
    let landscape = size.width > size.height;
    let (short, long) = if landscape { (size.height, size.width) } else { (size.width, size.height) };
    let paper = PAPERS
        .iter()
        .find(|(_, _, w, h)| (w - short).abs() < SAME_MM && (h - long).abs() < SAME_MM)
        .map_or(CUSTOM, |(key, ..)| *key);
    (paper, landscape)
}

/// The setup the dialog's fields give, starting from `base`.
fn chosen_of(fields: &DialogFields, base: PageSetup) -> Chosen {
    let landscape = fields.text("orientation").map_or(base.size.width > base.size.height, |o| o == "landscape");
    let paper = fields.text("paper").unwrap_or(CUSTOM);
    let size = match PAPERS.iter().find(|(key, ..)| *key == paper) {
        Some((_, _, w, h)) => Size::new(*w, *h),
        None => Size::new(
            fields.number("width").unwrap_or(base.size.width),
            fields.number("height").unwrap_or(base.size.height),
        ),
    };
    let (short, long) = (size.width.min(size.height), size.width.max(size.height));
    let size = if landscape { Size::new(long, short) } else { Size::new(short, long) };
    Chosen {
        setup: PageSetup {
            size,
            auto_size: fields.bool("auto_size").unwrap_or(base.auto_size),
            scale: fields.number("scale").filter(|s| *s >= 1.0).unwrap_or(base.scale),
            units: fields.text("units").and_then(Unit::from_symbol).unwrap_or(base.units),
        },
        all_pages: fields.bool("all_pages").unwrap_or(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_landscape_reads_back() {
        assert_eq!(paper_of(Size::new(297.0, 210.0)), ("a4", true));
        assert_eq!(paper_of(Size::new(215.9, 279.4)), ("letter", false));
        assert_eq!(paper_of(Size::new(123.0, 45.0)), (CUSTOM, true));
    }
}
