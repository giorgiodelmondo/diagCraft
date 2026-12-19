//! Page commands, ported from lDiagrams commands/PageCommands.cpp. Undo is the session's snapshot.

use crate::edit::with_new_ids;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Document, Page, Unit};
use std::collections::HashSet;

/// The Page Setup dialog's values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSetup {
    /// The page size in mm; with Auto Size the base tile.
    pub size: Size,
    pub auto_size: bool,
    /// Drawing scale: drawing length per paper length (100 = 1:100).
    pub scale: f64,
    /// The units drawing lengths are shown in.
    pub units: Unit,
}

impl PageSetup {
    /// The setup of `page`.
    pub fn of(page: &Page) -> Self {
        PageSetup { size: page.tile_size(), auto_size: page.auto_size, scale: page.scale, units: page.units }
    }
}

impl Default for PageSetup {
    fn default() -> Self {
        PageSetup { size: diagcraft_model::A4_LANDSCAPE, auto_size: true, scale: 1.0, units: Unit::Millimetre }
    }
}

/// Removes page `index` unless it is the last one; returns whether it was removed.
pub fn remove_page(doc: &mut Document, index: usize) -> bool {
    doc.pages.len() > 1 && doc.take_page(index).is_some()
}

/// Renames page `index`; false when out of range.
pub fn rename_page(doc: &mut Document, index: usize, name: &str) -> bool {
    doc.pages.get_mut(index).is_some_and(|p| {
        p.name = name.to_owned();
        true
    })
}

/// Applies Page Setup to page `index`. Auto Size grows the page to the content again when the
/// session re-applies it after the edit.
pub fn page_setup(doc: &mut Document, index: usize, setup: PageSetup) -> bool {
    let Some(page) = doc.pages.get_mut(index) else { return false };
    page.auto_size = setup.auto_size;
    page.set_size(setup.size);
    page.origin = Point::ZERO;
    if setup.scale.is_finite() && setup.scale > 0.0 {
        page.scale = setup.scale;
    }
    page.units = setup.units;
    true
}

/// A copy of page `index` with new shape ids (glue and groups remapped), named `name` or
/// "`<name>` (k)" with the first unused k ≥ 2.
pub fn duplicate_page(doc: &Document, index: usize, name: Option<&str>) -> Option<Page> {
    let src = doc.pages.get(index)?;
    let name = match name.filter(|n| !n.is_empty()) {
        Some(n) => n.to_owned(),
        None => {
            let used: HashSet<&str> = doc.pages.iter().map(|p| p.name.as_str()).collect();
            (2..).map(|k| format!("{} ({k})", src.name)).find(|n| !used.contains(n.as_str()))?
        }
    };
    let mut page = Page::new(name);
    page.size = src.size;
    page.tile = src.tile;
    page.origin = src.origin;
    page.auto_size = src.auto_size;
    page.pass_through = src.pass_through.clone();
    page.shapes = with_new_ids(src.shapes.clone(), Some(src));
    Some(page)
}
