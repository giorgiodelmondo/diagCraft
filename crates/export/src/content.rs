//! What an export draws: the scene of a page with the router's connector routes and line jumps
//! (the same ones the canvas shows), optionally limited to some shapes and a region.

use diagcraft_model::kurbo::Rect;
use diagcraft_model::{Color, Document, Page, Shape, ShapeId};
use diagcraft_routing::{Jump, RouteCache, RouterOptions};
use diagcraft_scene::{Options, Scene, background_items, build};

/// What to draw of a page.
#[derive(Clone, Copy, Debug, Default)]
pub struct Content<'a> {
    /// The router options for pages routed by the export (the editor's, so routes and jumps match
    /// the canvas).
    pub router: RouterOptions,
    /// A route cache already up to date for the page with this index (the editor's, which also
    /// remembers the channels connectors took before). Other pages are routed afresh.
    pub route_cache: Option<(usize, &'a RouteCache)>,
    /// The part of the page to export, page mm; `None` = the whole page.
    pub region: Option<Rect>,
    /// Only these shapes (for example the selection with its group members); `None` = all.
    pub only: Option<&'a [ShapeId]>,
}

/// A page ready to write.
pub(crate) struct Prepared {
    /// The exported rectangle, page mm.
    pub area: Rect,
    pub scene: Scene,
    /// The hyperlinks of the shapes drawn that have one, safe to write as links.
    pub links: std::collections::HashMap<ShapeId, String>,
}

/// Whether `address` may be written as a link: no script or data addresses.
pub(crate) fn safe_link(address: &str) -> bool {
    let scheme: String = address.chars().take_while(|c| *c != ':').collect::<String>().to_ascii_lowercase();
    let has_scheme = address.contains(':') && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    !has_scheme || !matches!(scheme.trim(), "javascript" | "vbscript" | "data")
}

/// The scene of page `index` of `doc` as `content` asks, behind it the shapes of its background
/// pages (not when only some shapes are asked for), with `background` for open arrow heads and
/// label knockouts.
pub(crate) fn prepare(doc: &Document, index: usize, content: &Content<'_>, background: Color) -> Prepared {
    let page = &doc.pages[index];
    let fresh;
    let cache: &RouteCache = match content.route_cache {
        Some((at, cache)) if at == index => cache,
        _ => {
            let mut cache = RouteCache::new(content.router);
            cache.update(page);
            fresh = cache;
            &fresh
        }
    };
    let routes = |page: &Page, connector: &Shape| cache.points(page, connector);
    let jumps = |id: ShapeId| -> Vec<Jump> { cache.route(id).map(|r| r.jumps.clone()).unwrap_or_default() };
    let options = Options {
        background,
        routes: &routes,
        jumps: &jumps,
        jump_radius: cache.options().jump_radius,
        hide_text_of: None,
        printing: true,
    };
    let mut scene = build(page, &options);
    if let Some(only) = content.only {
        scene.items.retain(|item| only.contains(&item.shape));
    } else {
        let behind = background_items(doc, index, content.router, background, true);
        scene.items.splice(0..0, behind);
    }
    let area = content.region.filter(|r| r.width() > 0.0 && r.height() > 0.0).unwrap_or(scene.page);
    if content.region.is_some() {
        scene.items.retain(|item| item.bounds.overlaps(area) || area.contains_rect(item.bounds));
    }
    let shapes = std::iter::once(index).chain(doc.background_chain(index)).filter_map(|i| doc.pages.get(i));
    let mut links = std::collections::HashMap::new();
    for page in shapes {
        for s in &page.shapes {
            if let Some(address) = s.hyperlink_address().filter(|a| safe_link(a)) {
                links.entry(s.id).or_insert(address);
            }
        }
    }
    links.retain(|id, _| scene.items.iter().any(|item| item.shape == *id));
    Prepared { area, scene, links }
}
