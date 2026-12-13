//! The Wire and Bus tools (schematic mode). Ported from lDiagrams ui/CanvasSchematic.cpp.
//!
//!  * Click a pin, a junction, a wire (a T-junction) or empty space to start.
//!  * Click empty space to place bends: manual waypoints the router passes through, on a 1 mm grid;
//!    a click within 8 points of the previous point's x or y lines up with it (Alt: no snapping).
//!  * Click a pin, a junction or a wire to finish there; a double-click, Enter or a right-click ends
//!    the wire at the last point (a free end); Backspace removes the last bend; Escape cancels.
//!
//! The wire is added as one undo step (`diagcraft_schematic::add_wire`), with the automatic name of
//! the net it extends kept on it as its net hint.

use crate::connectors::pointer_at;
use craft::behavior::kurbo::Point;
use craft::behavior::{CancelReason, Cursor, CursorIcon};
use craft::ui::canvas::{CanvasTool, ToolAction, ToolClaims, ToolContext, ToolKey, ToolPath, ToolPointer};
use craft::ui::primitives::{Dashes, DataWidth, Draw, PaintShape, StrokeWidth};
use diagcraft_engine::glue::{GlueHit, GlueQuery, endpoint_for, glue_hit};
use diagcraft_engine::{Editor, PointerAt};
use diagcraft_model::geom::distance_to_polyline;
use diagcraft_model::{Endpoint, GlueMode, ShapeId, format_waypoints, names};
use diagcraft_schematic::{NetModel, WireEnd, WireSpec, add_wire, cells, make_wire, nearest_on_route, net_hint_for};
use egui::Rect;

/// A wire is caught this close to the pointer, device points.
const WIRE_HIT_PX: f64 = 6.0;
/// A bend this close to the previous point's x or y lines up with it, device points.
const ALIGN_PX: f64 = 8.0;
/// The side of a drawn wire's vertex mark, points.
const VERTEX_MARK: [f32; 2] = [6.0, 6.0];

/// A wire under the pointer: its id, its route and the nearest point on it.
#[derive(Clone, Debug)]
struct WireHit {
    id: ShapeId,
    route: Vec<Point>,
    point: Point,
}

/// The wire being drawn, and what the pointer is over.
#[derive(Debug, Default)]
pub struct WireDraft {
    /// The first end; `None` while no wire is being drawn.
    start: Option<WireEnd>,
    /// The bends placed so far.
    points: Vec<Point>,
    cursor: Point,
    /// Where a click at the cursor would place a bend.
    snapped: Point,
    /// The pin (or junction) under the pointer.
    hover_pin: Option<GlueHit>,
    /// The wire under the pointer (a junction would be made there).
    hover_wire: Option<WireHit>,
}

impl WireDraft {
    pub fn is_active(&self) -> bool {
        self.start.is_some()
    }

    pub fn clear(&mut self) {
        *self = WireDraft::default();
    }

    /// The point the wire last reached: its last bend or its start.
    fn last(&self) -> Option<Point> {
        self.points.last().copied().or_else(|| self.start.as_ref().map(|s| s.endpoint.point))
    }
}

/// The Wire tool (or the Bus tool, `bus`) over the editor, the net model and the draft.
pub struct WireTool<'a> {
    pub editor: &'a mut Editor,
    pub nets: &'a NetModel,
    pub draft: &'a mut WireDraft,
    pub bus: bool,
    pub to_pointer: &'a mut bool,
}

impl WireTool<'_> {
    /// `p` on the 1 mm grid, lined up with the previous point when close to its x or y; `p` itself
    /// with Alt.
    fn snap(&self, at: &PointerAt) -> Point {
        let p = at.point;
        if at.mods.alt {
            return p;
        }
        let mut q = Point::new(p.x.round(), p.y.round());
        if let Some(prev) = self.draft.is_active().then(|| self.draft.last()).flatten() {
            let tolerance = ALIGN_PX * at.pixel;
            if (p.x - prev.x).abs() < tolerance {
                q.x = prev.x;
            }
            if (p.y - prev.y).abs() < tolerance {
                q.y = prev.y;
            }
        }
        q
    }

    /// The pin or junction under the pointer (connection points only).
    fn pin_at(&self, at: &PointerAt) -> Option<GlueHit> {
        let query = GlueQuery { pixel: at.pixel, snap: true, auto_anchors: false, exclude: None };
        glue_hit(self.editor.page()?, at.point, &query).filter(|h| h.pin.is_some())
    }

    /// The topmost wire (connector) under the pointer.
    fn wire_at(&self, at: &PointerAt) -> Option<WireHit> {
        let page = self.editor.page()?;
        let tolerance = WIRE_HIT_PX * at.pixel;
        page.shapes.iter().rev().filter(|s| s.is_connector()).find_map(|s| {
            let route = self.editor.route(page, s);
            (distance_to_polyline(&route, at.point) <= tolerance).then(|| {
                let point = nearest_on_route(&route, at.point).0;
                WireHit { id: s.id, route, point }
            })
        })
    }

    fn track(&mut self, at: &PointerAt) {
        self.draft.cursor = at.point;
        self.draft.snapped = self.snap(at);
        self.draft.hover_pin = self.pin_at(at);
        self.draft.hover_wire = if self.draft.hover_pin.is_some() { None } else { self.wire_at(at) };
    }

    fn on_wire(hit: WireHit) -> WireEnd {
        WireEnd {
            endpoint: Endpoint { point: hit.point, ..Endpoint::default() },
            on_wire: Some(hit.id),
            wire_route: hit.route,
        }
    }

    fn click(&mut self, at: &PointerAt) {
        self.track(at);
        let pin = self.draft.hover_pin;
        let wire = self.draft.hover_wire.clone();
        let Some(start) = &self.draft.start else {
            let end = match (pin, wire) {
                (Some(h), _) => WireEnd { endpoint: endpoint_for(Some(&h), at.point, false), ..WireEnd::default() },
                (None, Some(w)) => Self::on_wire(w),
                (None, None) => {
                    WireEnd { endpoint: Endpoint { point: self.snap(at), ..Endpoint::default() }, ..WireEnd::default() }
                }
            };
            self.draft.start = Some(end);
            self.draft.points.clear();
            return;
        };
        if let Some(h) = pin {
            let back_on_start = start.endpoint.mode == GlueMode::Pinned
                && start.endpoint.target == Some(h.target)
                && start.endpoint.pin == h.pin;
            if !back_on_start {
                self.commit(WireEnd { endpoint: endpoint_for(Some(&h), at.point, false), ..WireEnd::default() });
            }
            return;
        }
        if let Some(w) = wire {
            self.commit(Self::on_wire(w));
            return;
        }
        let q = self.snap(at);
        if self.draft.last().is_some_and(|l| (q - l).hypot() > 1e-6) {
            self.draft.points.push(q);
        }
    }

    /// Ends the wire at its last bend (a free end); with no bend, drops it.
    fn finish_free(&mut self) {
        match self.draft.points.pop() {
            Some(point) => {
                self.commit(WireEnd { endpoint: Endpoint { point, ..Endpoint::default() }, ..WireEnd::default() })
            }
            None => self.draft.clear(),
        }
    }

    fn commit(&mut self, end: WireEnd) {
        let Some(start) = self.draft.start.take() else { return };
        let waypoints = std::mem::take(&mut self.draft.points);
        self.draft.clear();
        let mut spec = WireSpec { ends: [start, end], waypoints, bus: self.bus, net_hint: String::new() };
        if spec.is_degenerate() {
            return;
        }
        let index = self.editor.page_index();
        if let Some(hint) = net_hint_for(self.nets, index, &spec) {
            spec.net_hint = hint;
        }
        let label = if self.bus { "Add Bus" } else { "Add Wire" };
        let mut nets = self.nets.clone();
        self.editor.cancel();
        self.editor.session.edit(label, |doc| {
            let Some(page) = doc.pages.get_mut(index) else { return };
            let id = add_wire(page, &spec);
            if spec.bus || !spec.net_hint.is_empty() {
                return;
            }
            // a wire that extends no automatic net keeps the automatic name of its own net
            nets.update(doc);
            let name = nets.net_of_wire(index, id).filter(|n| !n.named).map(|n| n.name.clone());
            if let (Some(name), Some(wire)) = (name, doc.pages.get_mut(index).and_then(|p| p.shape_mut(id))) {
                wire.set_value(cells::NET_HINT, name);
            }
        });
    }

    /// The route the wire would take to the pointer, page mm.
    fn preview(&self) -> Option<Vec<Point>> {
        let start = self.draft.start.as_ref()?;
        let page = self.editor.page()?;
        let mut wire = make_wire(self.bus);
        wire.ends[0] = start.endpoint;
        wire.ends[1] = match (&self.draft.hover_pin, &self.draft.hover_wire) {
            (Some(h), _) => endpoint_for(Some(h), self.draft.cursor, false),
            (None, Some(w)) => Endpoint { point: w.point, ..Endpoint::default() },
            (None, None) => Endpoint { point: self.draft.snapped, ..Endpoint::default() },
        };
        if !self.draft.points.is_empty() {
            wire.set_value(names::WAYPOINTS, format_waypoints(&self.draft.points));
        }
        Some(self.editor.route(page, &wire))
    }
}

impl CanvasTool for WireTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        let Some(at) = pointer_at(pointer, cx) else { return ToolAction::Ignored };
        if pointer.button == craft::behavior::PointerButton::Secondary {
            self.finish_free();
        } else if pointer.clicks >= 2 && self.draft.is_active() {
            // the double-click's first click placed a bend there: the wire ends on it
            self.finish_free();
        } else {
            self.click(&at);
        }
        cx.request_repaint();
        ToolAction::Done
    }

    fn drag(&mut self, _: &ToolPointer, _: &mut ToolContext<'_>) {}

    fn release(&mut self, _: &ToolPointer, _: &mut ToolContext<'_>) {}

    fn hover(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = pointer_at(pointer, cx) {
            self.track(&at);
            cx.request_repaint();
        }
    }

    fn cancel(&mut self, _: CancelReason, _: &mut ToolContext<'_>) {
        self.draft.clear();
    }

    fn takes(&self, button: craft::behavior::PointerButton, _: craft::keymap::Mods) -> bool {
        button == craft::behavior::PointerButton::Primary
            || (button == craft::behavior::PointerButton::Secondary && self.draft.is_active())
    }

    fn claims(&self) -> ToolClaims {
        if self.draft.is_active() { ToolClaims::NONE.deletes() } else { ToolClaims::NONE }
    }

    fn key(&mut self, key: &ToolKey, _: &mut ToolContext<'_>) -> bool {
        match key {
            ToolKey::Cancel if self.draft.is_active() => {
                self.draft.clear();
                true
            }
            ToolKey::Cancel => {
                *self.to_pointer = true;
                true
            }
            ToolKey::Submit if self.draft.is_active() => {
                self.finish_free();
                true
            }
            ToolKey::Delete { .. } if self.draft.is_active() => {
                if self.draft.points.pop().is_none() {
                    self.draft.clear();
                }
                true
            }
            _ => false,
        }
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let Some(space) = cx.space() else { return };
        let view = &space.view;
        let accent = draw.role(|c| c.accent.solid);
        let glue = draw.role(|c| c.status.good.solid);
        if let Some(w) = &self.draft.hover_wire {
            draw.stroke(&PaintShape::Circle(view.to_screen(w.point), 6.0), StrokeWidth::Medium, glue);
        }
        if let Some(h) = &self.draft.hover_pin {
            draw.fill(&PaintShape::Circle(view.to_screen(h.point), 4.0), glue);
        }
        let Some(route) = self.preview() else { return };
        let points: Vec<_> = route.iter().map(|p| view.to_screen(*p)).collect();
        let width = DataWidth::points(if self.bus { 3.0 } else { 1.6 });
        draw.dashed(&points, Dashes::new(5.0, 3.0), width, accent);
        let page = draw.role(|c| c.surface.page);
        for b in &self.draft.points {
            let r = PaintShape::Rect(Rect::from_center_size(view.to_screen(*b), VERTEX_MARK.into()), 0.0.into());
            draw.fill(&r, page);
            draw.stroke(&r, StrokeWidth::Thin, accent);
        }
        if let Some(start) = &self.draft.start {
            draw.fill(&PaintShape::Circle(view.to_screen(start.endpoint.point), 3.0), accent);
        }
    }

    fn cursor(&self, _: &ToolContext<'_>) -> Cursor {
        Cursor::System(CursorIcon::Crosshair)
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command(crate::i18n::tr("Schematic > Place Junction and the connector tools"))
    }
}
