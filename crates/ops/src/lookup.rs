//! Pages by index or name, shapes by id, and walking along glued connectors.

use diagcraft_model::{Document, GlueMode, Page, ShapeId};
use std::collections::{HashSet, VecDeque};

/// A page as callers name it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageSpec<'a> {
    /// 1-based index.
    Index(i64),
    /// Page name: exact match first, then case-insensitive.
    Name(&'a str),
}

/// The 0-based index of the page `spec` names in `doc`.
pub fn find_page(doc: &Document, spec: PageSpec<'_>) -> Result<usize, String> {
    match spec {
        PageSpec::Index(i) => usize::try_from(i)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .filter(|&i| i < doc.pages.len())
            .ok_or_else(|| format!("no page {i} (the drawing has {} page(s))", doc.pages.len())),
        PageSpec::Name(name) => doc
            .pages
            .iter()
            .position(|p| p.name == name)
            .or_else(|| {
                let lower = name.to_lowercase();
                doc.pages.iter().position(|p| p.name.to_lowercase() == lower)
            })
            .ok_or_else(|| format!("no page named '{name}'")),
    }
}

/// The page index and id of the shape whose id is `id_text` (with or without braces), searching
/// every page.
pub fn find_shape(doc: &Document, id_text: &str) -> Result<(usize, ShapeId), String> {
    ShapeId::parse(id_text)
        .and_then(|id| doc.pages.iter().position(|p| p.shape(id).is_some()).map(|i| (i, id)))
        .ok_or_else(|| format!("no shape with id '{id_text}' (ids come from describe_page)"))
}

/// Which neighbours [`neighbours`] lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Traversal {
    /// Shapes the shape's outgoing connectors (begin glued to it) end on.
    Outgoing,
    /// Shapes whose outgoing connectors end on the shape.
    Incoming,
    /// Both.
    Both,
}

/// The shapes connected to `id` on `page` by connectors glued at both ends, in page order, each
/// once.
pub fn neighbours(page: &Page, id: ShapeId, which: Traversal) -> Vec<ShapeId> {
    let outgoing = matches!(which, Traversal::Outgoing | Traversal::Both);
    let incoming = matches!(which, Traversal::Incoming | Traversal::Both);
    let mut out = Vec::new();
    for c in page.shapes.iter().filter(|s| s.is_connector()) {
        let [b, e] = &c.ends;
        if b.mode == GlueMode::Free || e.mode == GlueMode::Free {
            continue;
        }
        let (Some(bt), Some(et)) = (b.target, e.target) else { continue };
        let mut add = |n: ShapeId| {
            if page.shape(n).is_some() && !out.contains(&n) {
                out.push(n);
            }
        };
        if outgoing && bt == id {
            add(et);
        }
        if incoming && et == id {
            add(bt);
        }
    }
    out
}

/// The shapes reachable from `start` along connector directions (downstream: begin -> end;
/// upstream: end -> begin), breadth first, without `start`.
pub fn traverse(page: &Page, start: ShapeId, downstream: bool) -> Vec<ShapeId> {
    let which = if downstream { Traversal::Outgoing } else { Traversal::Incoming };
    let mut order = Vec::new();
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(cur) = queue.pop_front() {
        for n in neighbours(page, cur, which) {
            if seen.insert(n) {
                order.push(n);
                queue.push_back(n);
            }
        }
    }
    order
}
