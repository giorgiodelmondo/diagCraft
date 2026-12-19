//! Stencils from DiagCraft: the masters of a `.vssx` file made from the shapes of a page or from a
//! library of saved shapes (My Shapes, an opened stencil).

use diagcraft_library::{Catalog, Symbol, cells, instantiate_master, master_bounds};
use diagcraft_model::group::with_descendants;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Page, Shape, ShapeKind};
use std::path::Path;
use std::sync::Arc;

/// A master: its name and its page, the shapes placed from its top left corner.
pub type Master = (String, Page);

/// The masters of `page`: one for each top-level shape that is not a connector, with its group
/// members, named after its text, else its library symbol, else its kind.
pub fn page_masters(page: &Page) -> Vec<Master> {
    page.shapes
        .iter()
        .filter(|s| !s.is_connector() && s.parent_group_id().is_none())
        .map(|s| {
            let ids = with_descendants(page, &[s.id]);
            let shapes: Vec<Shape> = page.shapes.iter().filter(|m| ids.contains(&m.id)).cloned().collect();
            master(&name_of(s), &shapes)
        })
        .collect()
}

/// The masters of library `library` of `catalog`: its symbols made of shapes, by name.
pub fn library_masters(catalog: &Catalog, library: &str) -> Vec<Master> {
    let Some(lib) = catalog.library(library) else { return Vec::new() };
    lib.categories
        .iter()
        .flat_map(|c| c.symbol_ids.iter())
        .filter_map(|id| catalog.find(id))
        .filter_map(|s| s.master.as_ref().map(|m| master(&s.name, m)))
        .collect()
}

/// A master named `name` holding copies of `shapes` (new ids, glue and groups among them kept),
/// moved so their bounds start at the page's top left corner; the page is their size.
pub fn master(name: &str, shapes: &[Shape]) -> Master {
    let size = master_bounds(shapes).map_or(Size::new(10.0, 10.0), |b| b.size());
    let size = Size::new(size.width.max(1.0), size.height.max(1.0));
    let symbol = Symbol { master: Some(Arc::new(shapes.to_vec())), ..Symbol::default() };
    let mut page = Page::new(name);
    page.set_size(size);
    page.shapes = instantiate_master(&symbol, Point::new(size.width / 2.0, size.height / 2.0));
    (name.to_owned(), page)
}

/// Writes `masters` as a `.vssx` stencil at `path`, atomically.
pub fn save_stencil(masters: &[Master], path: &Path) -> Result<(), String> {
    if masters.is_empty() {
        return Err("there are no shapes to save as masters".into());
    }
    let refs: Vec<(&str, &Page)> = masters.iter().map(|(n, p)| (n.as_str(), p)).collect();
    let bytes = diagcraft_vsdx::write::write_stencil(&refs).map_err(|e| e.to_string())?;
    craft::atomic::atomic_write(path, &bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// What a master made of `s` is called.
fn name_of(s: &Shape) -> String {
    let text = s.text.lines().next().unwrap_or_default().trim();
    if !text.is_empty() {
        return text.to_owned();
    }
    let symbol = s.text_value(cells::SYMBOL);
    match symbol.rsplit(':').next().filter(|n| !n.is_empty()) {
        Some(local) => local.replace('_', " "),
        None if s.kind == ShapeKind::Path => "Shape".to_owned(),
        None => s.kind.name().to_owned(),
    }
}
