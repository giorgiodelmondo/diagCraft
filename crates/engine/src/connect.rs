//! Connector gestures of the editor. Ported from lDiagrams ui/Canvas.cpp and
//! ui/CanvasAutoConnect.cpp.
//!
//!  * Connector tool: press on a shape (or anywhere), drag, release: a connector glued where it
//!    starts and ends ([`Editor::connect_press`]). Shift glues dynamically (the end faces the other
//!    one) instead of at the point.
//!  * The ends of a connector can be dragged to glue them elsewhere (the selected connector's
//!    first, then the topmost one under the pointer).
//!  * AutoConnect arrows ([`Editor::arrow_press`]): a click connects the shape to its neighbour in that
//!    direction or to a copy placed there ([`Editor::auto_connect_from`]); a drag draws a dynamic
//!    connector from the shape.
//!  * Moving an unconnected 2-D shape onto a connector splits it on the drop ([`Editor::split_target`]).

use crate::autoconnect::{self, Direction, is_auto_connectable};
use crate::editor::Gesture;
use crate::glue::{GlueHit, GlueQuery, endpoint_for, glue_hit};
use crate::{Editor, PointerAt, edit};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Endpoint, GlueMode, Shape, ShapeId, ShapeKind};
use std::collections::HashMap;

/// The grab radius of a connector end, device points.
const END_PX: f64 = 7.0;
/// A connect drag shorter than this (device points) is a click.
const CLICK_PX: f64 = 4.0;
/// How close (device points) a dropped shape's centre must come to a connector to split it.
const DROP_SPLIT_PX: f64 = 10.0;

impl Editor {
    fn glue_at(&self, at: &PointerAt, exclude: Option<ShapeId>) -> Option<GlueHit> {
        if !self.glue {
            return None;
        }
        let query = GlueQuery { pixel: at.pixel, snap: !at.mods.alt, auto_anchors: self.auto_anchors, exclude };
        glue_hit(self.page()?, at.point, &query)
    }

    /// Where a connector end would glue now: the Connector tool's hover, a connect or end drag.
    pub fn glue_hover(&self) -> Option<GlueHit> {
        self.glue_hover
    }

    /// The pointer moved with the Connector tool and no button down.
    pub fn connect_hover(&mut self, at: PointerAt) {
        self.glue_hover = self.glue_at(&at, None);
    }

    /// The Connector tool's press: starts a connector glued to what is under the pointer.
    pub fn connect_press(&mut self, at: PointerAt) {
        self.cancel();
        let hit = self.glue_at(&at, None);
        let start = endpoint_for(hit.as_ref(), at.point, at.mods.shift);
        self.glue_hover = hit;
        self.gesture = Gesture::Connect { start, press: at.point, current: at.point, arrow: None };
    }

    /// A press on the AutoConnect arrow `dir` of `source`: a click on release connects or
    /// duplicates, a drag draws a connector from the shape. `false` for a shape without arrows.
    pub fn arrow_press(&mut self, source: ShapeId, dir: Direction, at: PointerAt) -> bool {
        self.cancel();
        let Some(s) = self.page().and_then(|p| p.shape(source)).filter(|s| is_auto_connectable(s)) else {
            return false;
        };
        let start = Endpoint { mode: GlueMode::Dynamic, target: Some(source), t: 0.0, point: s.pin(), pin: None };
        self.gesture = Gesture::Connect { start, press: at.point, current: at.point, arrow: Some(dir) };
        true
    }

    /// The connector being drawn, not on the page: for the preview.
    pub fn connect_draft(&self) -> Option<Shape> {
        let Gesture::Connect { start, current, arrow, .. } = &self.gesture else { return None };
        let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
        c.ends = [*start, endpoint_for(self.glue_hover.as_ref(), *current, arrow.is_some())];
        Some(c)
    }

    /// A connector end of the selected connector within reach of `at`.
    /// The end of the selected connector under `at`; else, without modifiers, the end of the
    /// topmost connector under it, so an end can be dragged without selecting its connector first.
    fn end_under(&self, at: &PointerAt) -> Option<(ShapeId, usize)> {
        let page = self.page()?;
        let reach = END_PX * at.pixel;
        let end_of = |c: &Shape| {
            let route = self.route(page, c);
            let ends = [route.first().copied()?, route.last().copied()?];
            ends.iter().position(|e| (*e - at.point).hypot() <= reach)
        };
        if let [id] = self.selection()[..]
            && let Some(c) = page.shape(id).filter(|s| s.is_connector())
        {
            return end_of(c).map(|which| (id, which));
        }
        if at.mods.shift || at.mods.ctrl || at.mods.alt {
            return None;
        }
        page.shapes
            .iter()
            .rev()
            .filter(|s| s.is_connector() && diagcraft_model::group::selectable_ancestor(page, s.id, None) == s.id)
            .find_map(|c| end_of(c).map(|which| (c.id, which)))
    }

    /// Starts dragging an end of a connector when `at` is on one (the selected connector's first),
    /// selecting that connector.
    pub(crate) fn press_end(&mut self, at: PointerAt) -> bool {
        let Some((id, which)) = self.end_under(&at) else { return false };
        if self.selection() != [id] {
            self.set_selection(&[id]);
        }
        self.gesture = Gesture::EndDrag { id, which };
        true
    }

    pub(crate) fn drag_connect(&mut self, at: PointerAt) {
        match &mut self.gesture {
            Gesture::Connect { start, current, .. } => {
                *current = at.point;
                let exclude = start.target;
                self.glue_hover = self.glue_at(&at, exclude);
            }
            Gesture::EndDrag { id, which } => {
                let (id, which) = (*id, *which);
                let hit = self.glue_at(&at, None);
                let end = endpoint_for(hit.as_ref(), at.point, at.mods.shift);
                self.glue_hover = hit;
                let index = self.page_index();
                self.session.preview(|doc| {
                    if let Some(c) = doc.pages.get_mut(index).and_then(|p| p.shape_mut(id)) {
                        c.ends[which] = end;
                    }
                });
            }
            _ => {}
        }
    }

    pub(crate) fn release_connect(&mut self, gesture: Gesture, at: PointerAt) {
        let hover = self.glue_hover.take();
        match gesture {
            Gesture::EndDrag { .. } => {
                self.session.commit_preview("Move Connector End");
            }
            Gesture::Connect { start, press, arrow, .. } => {
                let click = (at.point - press).hypot() < CLICK_PX * at.pixel;
                match (click, arrow, start.target) {
                    (true, Some(dir), Some(source)) => {
                        self.auto_connect_from(source, dir);
                    }
                    (true, _, _) => {}
                    (false, _, _) => {
                        // from an arrow, ends glue dynamically unless they land on a pin or an anchor
                        let dynamic =
                            at.mods.shift || (arrow.is_some() && hover.is_none_or(|h| h.pin.is_none() && !h.anchor));
                        let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
                        c.ends = [start, endpoint_for(hover.as_ref(), at.point, dynamic)];
                        self.add_shapes("Add Connector", vec![c]);
                    }
                }
            }
            _ => {}
        }
    }

    /// AutoConnect from `source` towards `dir`: connects it to the nearest aligned shape there, or
    /// places a copy of it (without its text) there and connects the two, as one undo step. Selects
    /// and returns the shape connected to; `None` when nothing was done.
    pub fn auto_connect_from(&mut self, source: ShapeId, dir: Direction) -> Option<ShapeId> {
        let page = self.page()?;
        let src = page.shape(source).filter(|s| is_auto_connectable(s))?;
        if let Some(nb) = autoconnect::find_neighbor(page, source, dir, autoconnect::NEIGHBOR_RANGE) {
            let c = autoconnect::make_connector(src, page.shape(nb)?);
            self.edit_page("AutoConnect", |p| p.insert(c, None));
            self.selection = vec![nb];
            return Some(nb);
        }
        let mut copies = edit::with_new_ids(edit::copy_shapes(page, &[source]), Some(page));
        for s in copies.iter_mut().filter(|s| s.parent_group_id().is_none() && !s.is_connector()) {
            s.text.clear();
        }
        let bounds = edit::detached_bounds(&copies)?;
        let center = autoconnect::placement_center(page, source, bounds.size(), dir, autoconnect::DEFAULT_SPACING)?;
        edit::offset_shapes(&mut copies, center - bounds.center());
        let target = self.edit_page("AutoConnect", |p| {
            let top = edit::insert_shapes(p, copies);
            let target = top.into_iter().find(|id| p.shape(*id).is_some_and(|s| !s.is_connector()))?;
            let c = autoconnect::make_connector(p.shape(source)?, p.shape(target)?);
            p.insert(c, None);
            Some(target)
        })??;
        self.selection = vec![target];
        Some(target)
    }

    /// The connector a shape being moved would split when dropped now.
    pub fn split_target(&self) -> Option<ShapeId> {
        match &self.gesture {
            Gesture::Move { split, .. } => *split,
            _ => None,
        }
    }

    /// The connectors' routes on the shown page.
    pub fn route_map(&self) -> HashMap<ShapeId, Vec<Point>> {
        let Some(page) = self.page() else { return HashMap::new() };
        let routes = self.routes();
        page.shapes.iter().filter(|s| s.is_connector()).map(|s| (s.id, routes(page, s))).collect()
    }

    /// Updates the split target of a move: one unconnected 2-D shape over a connector's route
    /// (as it was before the move).
    pub(crate) fn update_split(&mut self, at: PointerAt) {
        let candidate = match &self.gesture {
            Gesture::Move { originals, copy: false, .. } if originals.len() == 1 => Some(originals[0]),
            _ => None,
        };
        let shape = candidate.and_then(|id| self.page()?.shape(id)).filter(|s| {
            !s.is_group()
                && is_auto_connectable(s)
                && self.page().is_some_and(|p| p.connectors_glued_to(s.id).next().is_none())
                && self.page().is_some_and(|p| {
                    use diagcraft_model::protection::{Lock, is_locked};
                    !is_locked(p, s.id, Lock::MoveX) && !is_locked(p, s.id, Lock::MoveY)
                })
        });
        let Some((id, pin, size)) = shape.map(|s| (s.id, s.pin(), s.size())) else {
            if let Gesture::Move { split, .. } = &mut self.gesture {
                *split = None;
            }
            return;
        };
        if matches!(&self.gesture, Gesture::Move { split_routes: None, .. }) {
            let base = self.routes_before_move();
            if let Gesture::Move { split_routes, .. } = &mut self.gesture {
                *split_routes = Some(base);
            }
        }
        let tolerance = (DROP_SPLIT_PX * at.pixel).max(0.3 * size.width.min(size.height));
        let target = match (&self.gesture, self.page()) {
            (Gesture::Move { split_routes: Some(routes), .. }, Some(page)) => {
                autoconnect::connector_at(page, routes, pin, tolerance, Some(id))
            }
            _ => None,
        };
        if let Gesture::Move { split, .. } = &mut self.gesture {
            *split = target;
        }
    }

    /// The routes of the page as it was when the gesture started.
    fn routes_before_move(&self) -> HashMap<ShapeId, Vec<Point>> {
        match self.session.preview_base().and_then(|d| d.pages.get(self.page_index())) {
            Some(page) => self.routes_of(page),
            None => self.route_map(),
        }
    }

    /// Splits `connector` at the moved shape inside the move's preview (one step with the move).
    pub(crate) fn split_on_drop(&mut self, connector: ShapeId) -> Option<ShapeId> {
        let [shape] = self.selection()[..] else { return None };
        let index = self.page_index();
        let mut current = self.session.document().clone();
        let page = current.pages.get_mut(index)?;
        let second = autoconnect::split_connector(page, connector, shape)?;
        self.session.preview_replace(current);
        Some(second)
    }
}
