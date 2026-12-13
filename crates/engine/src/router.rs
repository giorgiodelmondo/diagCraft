//! The editor's connector routes: a [`RouteCache`] over the shown page, brought up to date lazily
//! when the document changed, so painting, hit testing and the gestures all see the same routes.

use crate::Editor;
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Page, Shape, ShapeId};
use diagcraft_routing::{Jump, RouteCache, RouterOptions, route_connector};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// The route cache and the document state it was last updated for.
#[derive(Debug, Default)]
pub(crate) struct Router {
    cache: RefCell<RouteCache>,
    /// The session generation and page index the cache holds.
    at: Cell<Option<(u64, usize)>>,
}

impl Editor {
    /// The cache, updated for the shown page when the document changed since.
    fn fresh_cache(&self) -> Option<std::cell::Ref<'_, RouteCache>> {
        let page = self.page()?;
        let now = (self.session.generation(), self.page_index());
        if self.router.at.get() != Some(now) {
            let mut cache = self.router.cache.borrow_mut();
            if self.router.at.get().is_some_and(|(_, index)| index != now.1) {
                cache.clear(); // another page
            }
            cache.update(page);
            self.router.at.set(Some(now));
        }
        Some(self.router.cache.borrow())
    }

    /// A connector's route: from the router on the shown page (connectors not on it, such as one
    /// being drawn, are routed on their own), the router's fallback on other pages.
    pub fn route(&self, page: &Page, connector: &Shape) -> Vec<Point> {
        if self.page().is_some_and(|shown| std::ptr::eq(shown, page))
            && let Some(cache) = self.fresh_cache()
        {
            return cache.points(page, connector);
        }
        route_connector(page, connector)
    }

    /// The route provider of the scene, hit testing and the canvas.
    pub fn routes(&self) -> impl Fn(&Page, &Shape) -> Vec<Point> + '_ {
        |page, connector| self.route(page, connector)
    }

    /// The line jumps of a connector on the shown page.
    pub fn route_jumps(&self, connector: ShapeId) -> Vec<Jump> {
        self.fresh_cache().and_then(|c| c.route(connector).map(|r| r.jumps.clone())).unwrap_or_default()
    }

    /// The router's options.
    pub fn router_options(&self) -> RouterOptions {
        *self.router.cache.borrow().options()
    }

    /// Sets the router's options (line jumps, ...): every route is computed again.
    pub fn set_router_options(&mut self, options: RouterOptions) {
        self.router.cache.borrow_mut().set_options(options);
        self.router.at.set(None);
    }

    /// The routes the connectors of `page` (not the shown one: a state the document had) would take.
    pub(crate) fn routes_of(&self, page: &Page) -> HashMap<ShapeId, Vec<Point>> {
        let mut cache = RouteCache::new(self.router_options());
        cache.update(page);
        page.shapes.iter().filter(|s| s.is_connector()).map(|s| (s.id, cache.points(page, s))).collect()
    }
}
