//! Net highlight: which net or bus a shape (or the shape under a point) belongs to, and what to
//! draw for it on a page. Ported from lDiagrams `Canvas::updateNetHighlight` and
//! `Canvas::drawSchematicOverlay`.

use crate::net_model::NetModel;
use crate::roles::{Role, net_role};
use diagcraft_model::geom::distance_to_polyline;
use diagcraft_model::kurbo::{Point, Rect};
use diagcraft_model::{Page, Shape, ShapeId};

/// What to highlight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Highlight {
    #[default]
    None,
    /// Index into [`NetModel::nets`].
    Net(usize),
    /// Index into [`NetModel::buses`].
    Bus(usize),
}

/// The items of a highlighted net or bus on one page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HighlightItems {
    /// Wires to draw over (their routes).
    pub wires: Vec<ShapeId>,
    /// Component pins: shape, connection point, page position.
    pub pins: Vec<(ShapeId, usize, Point)>,
    /// Labels, power ports, flags, no-connect markers (draw their boxes).
    pub ports: Vec<ShapeId>,
}

impl NetModel {
    fn wire_highlight(&self, page_index: usize, id: ShapeId) -> Highlight {
        if let Some(b) = self.bus_of_wire(page_index, id) {
            return Highlight::Bus(b.index);
        }
        // a connector that touches nothing electrical (a flowchart or UML line) is no net
        self.net_of_wire(page_index, id)
            .filter(|n| n.is_electrical())
            .map_or(Highlight::None, |n| Highlight::Net(n.index))
    }

    /// The highlight for shape `s` under the pointer at `point`: a wire's net or bus; a pin within
    /// `pin_tolerance` (mm) of `point`; else the net of a label / port / junction / flag.
    pub fn highlight_of_shape(&self, page_index: usize, s: &Shape, point: Point, pin_tolerance: f64) -> Highlight {
        if s.is_connector() {
            return self.wire_highlight(page_index, s.id);
        }
        for k in 0..s.connections.len() {
            if (s.connection_point_on_page(k) - point).hypot() <= pin_tolerance
                && let Some(n) = self.net_of_pin(page_index, s.id, k)
            {
                return Highlight::Net(n.index);
            }
        }
        let role = net_role(s);
        if role != Role::None
            && role != Role::BusEntry
            && let Some(n) = self.net_of_shape(page_index, s.id)
        {
            return Highlight::Net(n.index);
        }
        Highlight::None
    }

    /// The highlight of a single selected shape: a wire's net or bus, or the net of a role shape
    /// (label, port, junction, ...). Components give none (their pins belong to several nets).
    pub fn highlight_of_selection(&self, page_index: usize, s: &Shape) -> Highlight {
        if s.is_connector() {
            return self.wire_highlight(page_index, s.id);
        }
        if net_role(s) != Role::None
            && let Some(n) = self.net_of_shape(page_index, s.id)
        {
            return Highlight::Net(n.index);
        }
        Highlight::None
    }

    /// The highlight under `point`: the topmost wire whose route (`route_of`, e.g. the route cache)
    /// passes within `tolerance` mm, or the topmost shape whose box (grown by `tolerance`) holds the
    /// point, as [`highlight_of_shape`](Self::highlight_of_shape) with `tolerance` for pins.
    pub fn highlight_at(
        &self,
        page_index: usize,
        page: &Page,
        point: Point,
        tolerance: f64,
        route_of: &dyn Fn(&Shape) -> Vec<Point>,
    ) -> Highlight {
        let hit = page.shapes.iter().rev().find(|s| {
            if s.is_connector() {
                distance_to_polyline(&route_of(s), point) <= tolerance
            } else {
                let local = s.rotation().inverse() * point;
                let r: Rect = s.local_rect().inflate(tolerance, tolerance);
                r.contains(local)
            }
        });
        hit.map_or(Highlight::None, |s| self.highlight_of_shape(page_index, s, point, tolerance))
    }

    /// The wires, pins and ports of a highlight on page `page_index` (`page` is that page).
    pub fn highlight_items(&self, page_index: usize, page: &Page, h: Highlight) -> HighlightItems {
        let mut out = HighlightItems::default();
        match h {
            Highlight::Net(i) => {
                let Some(n) = self.nets().get(i) else { return out };
                out.wires = n.wires.iter().filter(|w| w.page == page_index).map(|w| w.id).collect();
                out.pins = n
                    .pins
                    .iter()
                    .filter(|p| p.page == page_index)
                    .filter_map(|p| page.shape(p.shape).map(|s| (p.shape, p.pin, s.connection_point_on_page(p.pin))))
                    .collect();
                out.ports = n
                    .ports
                    .iter()
                    .filter(|p| p.page == page_index && page.shape(p.id).is_some())
                    .map(|p| p.id)
                    .collect();
            }
            Highlight::Bus(i) => {
                if let Some(b) = self.buses().get(i) {
                    out.wires = b.wires.iter().filter(|w| w.page == page_index).map(|w| w.id).collect();
                }
            }
            Highlight::None => {}
        }
        out
    }
}
