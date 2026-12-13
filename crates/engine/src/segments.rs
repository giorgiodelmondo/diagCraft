//! Moving the segments of a right-angle connector ("move a connector segment" of VSDX editors). Ported from
//! lDiagrams ui/CanvasConnectors.cpp.
//!
//! A selected right-angle connector shows a handle at the middle of each segment long enough to
//! grab; dragging it moves the segment across itself (on the grid) while its neighbours stretch, and
//! an end segment gets a jog next to its end. The route is kept as manual waypoints (its interior
//! vertices), which the router keeps while it adapts only the end legs to the glued shapes.
//! Reset Route drops them.

use crate::editor::Gesture;
use crate::{Editor, PointerAt};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{GlueMode, ShapeId, format_waypoints, names};
use diagcraft_routing::{SegmentDragOptions, move_route_segment, route_interior_points, simplify_orthogonal};

/// The grab radius of a segment handle, device points.
const HANDLE_PX: f64 = 6.0;
/// Segments shorter than this on screen (points) get no handle.
const MIN_SEGMENT_PX: f64 = 16.0;

/// A segment handle of the selected connector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SegmentHandle {
    /// Segment `i` runs from vertex `i` to vertex `i + 1` of the simplified route.
    pub segment: usize,
    /// The middle of the segment, page mm.
    pub at: Point,
    pub horizontal: bool,
}

impl Editor {
    /// The selected right-angle connector and its simplified route.
    fn segment_connector(&self) -> Option<(ShapeId, Vec<Point>)> {
        let [id] = self.selection()[..] else { return None };
        let page = self.page()?;
        let c = page.shape(id).filter(|s| s.is_connector() && s.text_value(names::ROUTE_STYLE) != "straight")?;
        Some((id, simplify_orthogonal(&self.route(page, c))))
    }

    /// The segment handles of the selected right-angle connector at a zoom where one device point
    /// is `pixel` mm.
    pub fn segment_handles(&self, pixel: f64) -> Vec<SegmentHandle> {
        let Some((_, route)) = self.segment_connector() else { return Vec::new() };
        route
            .windows(2)
            .enumerate()
            .filter_map(|(i, w)| {
                let (a, b) = (w[0], w[1]);
                let horizontal = (a.y - b.y).abs() < 1e-9;
                let vertical = (a.x - b.x).abs() < 1e-9;
                let long = (b - a).hypot() >= MIN_SEGMENT_PX * pixel;
                (horizontal != vertical && long).then(|| SegmentHandle { segment: i, at: a.midpoint(b), horizontal })
            })
            .collect()
    }

    /// The segment being dragged.
    pub fn segment_drag(&self) -> Option<(usize, bool)> {
        match self.gesture {
            Gesture::Segment { segment, horizontal, .. } => Some((segment, horizontal)),
            _ => None,
        }
    }

    /// The segment handle under `at`.
    pub fn segment_handle_at(&self, at: &PointerAt) -> Option<SegmentHandle> {
        let reach = HANDLE_PX * at.pixel;
        self.segment_handles(at.pixel).into_iter().find(|h| (h.at - at.point).hypot() <= reach)
    }

    /// Starts a segment drag when `at` is on a handle of the selected connector.
    pub(crate) fn press_segment(&mut self, at: PointerAt) -> bool {
        let (Some(h), Some((id, base))) = (self.segment_handle_at(&at), self.segment_connector()) else {
            return false;
        };
        self.gesture = Gesture::Segment { id, segment: h.segment, horizontal: h.horizontal, base };
        true
    }

    pub(crate) fn drag_segment(&mut self, at: PointerAt) {
        let Gesture::Segment { id, segment, horizontal, base } = &self.gesture else { return };
        let (id, segment) = (*id, *segment);
        let mut coord = if *horizontal { at.point.y } else { at.point.x };
        if let Some(step) = self.grid.filter(|s| *s > 0.0 && !at.mods.alt) {
            coord = (coord / step).round() * step;
        }
        let Some(c) = self.page().and_then(|p| p.shape(id)) else { return };
        let margin = self.router_options().margin;
        let options = SegmentDragOptions {
            jog: 2.0 * margin,
            min_end: margin,
            glued: [c.ends[0].mode != GlueMode::Free, c.ends[1].mode != GlueMode::Free],
        };
        let route = move_route_segment(base, segment, coord, &options);
        let text = format_waypoints(&route_interior_points(&route));
        let index = self.page_index();
        self.session.preview(|doc| {
            if let Some(c) = doc.pages.get_mut(index).and_then(|p| p.shape_mut(id)) {
                if text.is_empty() {
                    c.remove_cell(names::WAYPOINTS);
                } else {
                    c.set_value(names::WAYPOINTS, text);
                }
            }
        });
    }
}
