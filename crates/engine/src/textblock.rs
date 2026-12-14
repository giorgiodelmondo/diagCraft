//! Moving a shape's text by its text block handle (the yellow handle of VSDX editors). Ported
//! from lDiagrams ui/CanvasText.cpp.
//!
//! The one selected shape with text shows a handle at its text's centre: a connector's label, a
//! symbol's label, or the text block of a 2-D shape. Dragging it moves the text (Shift keeps the
//! move along one axis) and writes the cells that hold its position
//! ([`diagcraft_labels::text_block_move_cells`]): a connector's offset from its path, a symbol
//! label's place, a 2-D shape's `TxtPinX` / `TxtPinY`. Reset Text Position puts it back.

use crate::editor::Gesture;
use crate::{Editor, PointerAt};
use diagcraft_labels::{
    ConnectorLabel, TextBlockKind, connector_label_anchor, layout_connector_labels, shape_text_block,
    symbol_label_rect, text_block_kind, text_block_move_cells,
};
use diagcraft_model::kurbo::{Point, Rect, Vec2};
use diagcraft_model::{Shape, ShapeId};

/// The grab radius of the text handle, device points.
const HANDLE_PX: f64 = 6.5;
/// The box the text of a connector without text is typed in, mm.
const NEW_LABEL_MM: (f64, f64) = (30.0, 8.0);

impl Editor {
    /// The laid-out label of connector `id` on the shown page, as the scene draws it.
    pub fn connector_label(&self, id: ShapeId) -> Option<ConnectorLabel> {
        let page = self.page()?;
        let routes = self.routes();
        layout_connector_labels(page, &|c| routes(page, c)).remove(&id)
    }

    /// Where the text of `s` stands, page mm: the centre of a connector's label, else of its text
    /// block.
    fn text_anchor(&self, s: &Shape) -> Option<Point> {
        match text_block_kind(s) {
            TextBlockKind::None => None,
            TextBlockKind::ConnectorLabel => self.connector_label(s.id).map(|l| l.center),
            TextBlockKind::SymbolLabel => symbol_label_rect(s).map(|r| r.center()),
            TextBlockKind::ShapeText => {
                Some(shape_text_block(s).filter(|b| b.is_valid()).map_or_else(|| s.pin(), |b| b.center))
            }
        }
    }

    /// The text handle: the one selected shape with text, and its text's centre (page mm). None
    /// while another gesture than the handle's runs.
    pub fn text_handle(&self) -> Option<(ShapeId, Point)> {
        if self.is_dragging() && !matches!(self.gesture, Gesture::TextBlock { .. }) {
            return None;
        }
        if let Gesture::TextBlock { id, start, current, .. } = self.gesture {
            return Some((id, start + current));
        }
        let [id] = self.selection()[..] else { return None };
        let s = self.page()?.shape(id)?;
        Some((id, self.text_anchor(s)?))
    }

    /// The box of the text being moved by its handle, page mm (a connector's label, a symbol's
    /// label, or a 2-D shape's text block, unrotated), for the outline the canvas draws.
    pub fn text_drag_box(&self) -> Option<(Rect, f64)> {
        let Gesture::TextBlock { id, .. } = self.gesture else { return None };
        let s = self.page()?.shape(id)?;
        match text_block_kind(s) {
            TextBlockKind::ConnectorLabel => self.connector_label(id).map(|l| (l.rect, 0.0)),
            TextBlockKind::SymbolLabel => symbol_label_rect(s).map(|r| (r, 0.0)),
            TextBlockKind::ShapeText => shape_text_block(s)
                .filter(|b| b.is_valid())
                .map(|b| (Rect::from_center_size(b.center, b.size), b.angle)),
            TextBlockKind::None => None,
        }
    }

    /// Where the text of shape `id` is edited in place, page mm: a connector's label, or where a
    /// new one goes (the middle of its longest segment); a symbol's label; a 2-D shape's text block
    /// (unrotated), else its box.
    pub fn text_edit_box(&self, id: ShapeId) -> Option<Rect> {
        let page = self.page()?;
        let s = page.shape(id)?;
        if !s.is_connector() {
            if let Some(r) = symbol_label_rect(s) {
                return Some(r);
            }
            let block = shape_text_block(s).filter(|b| b.is_valid());
            return Some(block.map_or_else(|| s.box_bounds(), |b| Rect::from_center_size(b.center, b.size)));
        }
        if let Some(label) = self.connector_label(id) {
            return Some(label.rect);
        }
        let anchor = connector_label_anchor(&self.route(page, s))?;
        Some(Rect::from_center_size(anchor, NEW_LABEL_MM))
    }

    /// Whether `at` is on the text handle.
    pub fn text_handle_at(&self, at: &PointerAt) -> bool {
        self.text_handle().is_some_and(|(_, p)| (p - at.point).hypot() <= HANDLE_PX * at.pixel)
    }

    /// Whether the text handle is being dragged.
    pub fn is_moving_text(&self) -> bool {
        matches!(self.gesture, Gesture::TextBlock { .. })
    }

    /// The connector whose label is under `point` (page mm), topmost first.
    pub fn connector_label_at(&self, point: Point) -> Option<ShapeId> {
        let page = self.page()?;
        let routes = self.routes();
        let labels = layout_connector_labels(page, &|c| routes(page, c));
        page.shapes
            .iter()
            .rev()
            .filter(|s| s.is_connector())
            .find(|s| labels.get(&s.id).is_some_and(|l| l.rect.contains(point)))
            .map(|s| s.id)
    }

    /// Whether `at` is on the text of the one selected shape where it stands apart from the shape
    /// (a symbol's label, moved shape text, a connector's label): that text moves when dragged.
    pub fn on_selected_text(&self, at: &PointerAt) -> bool {
        let Some((id, _)) = self.text_handle() else { return false };
        let Some(s) = self.page().and_then(|p| p.shape(id)) else { return false };
        if s.is_connector() {
            return self.connector_label(id).is_some_and(|l| l.rect.contains(at.point));
        }
        diagcraft_scene::text_block_hit(s, at.point)
    }

    /// Starts a text move when `at` is on the text handle, or on the selected shape's text where it
    /// stands apart from the shape.
    pub(crate) fn press_text_block(&mut self, at: PointerAt) -> bool {
        if !self.text_handle_at(&at) && !self.on_selected_text(&at) {
            return false;
        }
        let Some((id, start)) = self.text_handle() else { return false };
        self.gesture = Gesture::TextBlock { id, start, press: at.point, current: Vec2::ZERO };
        true
    }

    pub(crate) fn drag_text_block(&mut self, at: PointerAt) {
        let Gesture::TextBlock { id, start, press, current } = &mut self.gesture else { return };
        let (id, start) = (*id, *start);
        let mut d = at.point - *press;
        if at.mods.shift {
            if d.x.abs() >= d.y.abs() {
                d.y = 0.0;
            } else {
                d.x = 0.0;
            }
        }
        *current = d;
        let index = self.page_index();
        // a connector's offset is from its path as routed when the drag started
        let route = match self.page().and_then(|p| p.shape(id)) {
            Some(s) if s.is_connector() => self.page().map(|p| self.route(p, s)).unwrap_or_default(),
            _ => Vec::new(),
        };
        self.session.preview(|doc| {
            if let Some(s) = doc.pages.get_mut(index).and_then(|p| p.shape_mut(id)) {
                for (name, cell) in text_block_move_cells(s, start + d, &route) {
                    s.set_cell(name, cell);
                }
            }
        });
    }

    pub(crate) fn release_text_block(&mut self) {
        self.session.commit_preview("Move Text");
    }
}
