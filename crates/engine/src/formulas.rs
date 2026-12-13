//! Keeps formula cells up to date as the document is edited: the session announces each change to
//! the formula engine (lDiagrams' commands called `cellsChanged`; here the session compares the
//! document before and after the edit, so no edit has to report what it touched).

use diagcraft_formula::Engine;
use diagcraft_model::{Document, Page, ShapeId};

/// The cells of `after` that differ from `before`, as the formula engine wants them: an empty
/// name for a shape that is new or whose geometry, connection points or kind changed.
fn changed_cells(before: &Page, after: &Page) -> Vec<(ShapeId, String)> {
    let mut out = Vec::new();
    for s in &after.shapes {
        let Some(b) = before.shape(s.id) else {
            out.push((s.id, String::new()));
            continue;
        };
        if b == s {
            continue;
        }
        if b.geometry != s.geometry || b.connections != s.connections || b.kind != s.kind {
            out.push((s.id, String::new()));
            continue;
        }
        let names = s.cells.keys().chain(b.cells.keys().filter(|n| !s.cells.contains_key(*n)));
        out.extend(names.filter(|n| s.cells.get(*n) != b.cells.get(*n)).map(|n| (s.id, n.clone())));
    }
    out
}

/// Recalculates what depends on the change from `before` to `after` (pages matched by id; a new
/// page is recalculated whole).
pub(crate) fn update(engine: &mut Engine, before: &Document, after: &mut Document) {
    for page in &mut after.pages {
        match before.pages.iter().find(|p| p.id == page.id) {
            None => {
                engine.recalc_page(page);
            }
            Some(b) if b != page => {
                let changed = changed_cells(b, page);
                if !changed.is_empty() {
                    let cells: Vec<(ShapeId, &str)> = changed.iter().map(|(id, c)| (*id, c.as_str())).collect();
                    engine.cells_changed(page, &cells);
                }
            }
            Some(_) => {}
        }
    }
}
