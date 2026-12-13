//! Vertex editing of drawn shapes with the Pointer tool. Ported from lDiagrams ui/CanvasDraw.cpp.
//!
//! When the selection is one vertex-editable shape ([`drawing::is_vertex_editable`]):
//!  * dragging a vertex handle moves the vertex (to the grid unless Alt is held; Shift keeps the
//!    segment from the previous vertex at 45° steps);
//!  * dragging an arc's bow handle changes its curvature (free, not on the grid);
//!  * Ctrl+click on a segment adds a vertex there (on release, so Ctrl+drag still copies);
//!  * Delete with the pointer over a vertex removes it (the shape itself goes when it has too few).

use crate::editor::Gesture;
use crate::{Editor, PointerAt, edit};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Shape, drawing};

/// A handle of the vertex-edited shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VertexHandle {
    /// Vertex `i`.
    Vertex(usize),
    /// The bow handle of arc segment `i` (from vertex `i` to the next).
    Bow(usize),
}

impl Editor {
    /// The shape whose vertices are being edited: the only selected shape, when it is a drawn
    /// line, polyline, arc or polygon.
    pub fn vertex_shape(&self) -> Option<&Shape> {
        let [id] = self.selection()[..] else { return None };
        self.page()?.shape(id).filter(|s| drawing::is_vertex_editable(s))
    }

    /// Whether the selection's transform box is replaced by the vertex handles: an open drawn line
    /// (a closed polygon keeps its box to scale and turn it).
    pub fn hides_box(&self) -> bool {
        self.vertex_shape().is_some_and(|s| !drawing::is_closed_path(s))
    }

    /// The handle of the vertex-edited shape within `tolerance` of `p` (vertices first).
    pub fn vertex_handle_at(&self, p: Point, tolerance: f64) -> Option<VertexHandle> {
        let s = self.vertex_shape()?;
        let near = |q: &Point| (*q - p).hypot() <= tolerance;
        if let Some(i) = drawing::vertices(s).iter().position(near) {
            return Some(VertexHandle::Vertex(i));
        }
        let (points, segments) = drawing::bow_handles(s);
        points.iter().position(near).map(|i| VertexHandle::Bow(segments[i]))
    }

    /// The handle being dragged.
    pub fn vertex_drag(&self) -> Option<VertexHandle> {
        match self.gesture {
            Gesture::Vertex { handle, started: true, .. } => Some(handle),
            _ => None,
        }
    }

    /// The vertex under the pointer, as last reported by [`Editor::hover`].
    pub fn hovered_vertex(&self) -> Option<usize> {
        self.hover_vertex
    }

    /// The pointer moved with no button down: remembers the vertex under it.
    pub fn hover(&mut self, at: PointerAt) {
        self.hover_vertex = match self.vertex_handle_at(at.point, at.tolerance) {
            Some(VertexHandle::Vertex(i)) => Some(i),
            _ => None,
        };
    }

    /// Removes the vertex under the pointer as one undo step. `false` (nothing done) when no vertex
    /// is under it or the shape has no vertex to spare: Delete then deletes the shape.
    pub fn delete_hovered_vertex(&mut self) -> bool {
        let (Some(vertex), Some(id)) = (self.hover_vertex, self.vertex_shape().map(|s| s.id)) else { return false };
        self.hover_vertex = None;
        let removed = self.edit_page("Delete Vertex", |p| {
            let done = p.shape_mut(id).is_some_and(|s| drawing::remove_vertex(s, vertex));
            if done {
                edit::fit_parent_groups(p, &[id]);
            }
            done
        });
        removed == Some(true)
    }

    /// Starts a drag when `at` is on a handle of the vertex-edited shape.
    pub(crate) fn press_vertex(&mut self, at: PointerAt) -> bool {
        let (Some(handle), Some(id)) =
            (self.vertex_handle_at(at.point, at.tolerance), self.vertex_shape().map(|s| s.id))
        else {
            return false;
        };
        self.gesture = Gesture::Vertex { id, handle, press: at.point, started: false };
        true
    }

    /// The segment of the vertex-edited shape under `at` and the point on it.
    pub(crate) fn segment_under(&self, at: PointerAt) -> Option<(usize, Point)> {
        drawing::segment_at(self.vertex_shape()?, at.point, at.tolerance)
    }

    pub(crate) fn drag_vertex(&mut self, at: PointerAt) {
        let grid = self.grid.filter(|_| !at.mods.alt);
        let Gesture::Vertex { id, handle, press, started } = &mut self.gesture else { return };
        if !*started {
            if (at.point - *press).hypot() < at.drag_threshold {
                return;
            }
            *started = true;
        }
        let (id, handle) = (*id, *handle);
        let index = self.page_index();
        self.session.preview(|doc| {
            let Some(page) = doc.pages.get_mut(index) else { return };
            let Some(s) = page.shape_mut(id) else { return };
            match handle {
                VertexHandle::Bow(segment) => {
                    drawing::set_segment_bow(s, segment, at.point);
                }
                VertexHandle::Vertex(i) => {
                    let mut q = match grid {
                        Some(step) if step > 0.0 => {
                            Point::new((at.point.x / step).round() * step, (at.point.y / step).round() * step)
                        }
                        _ => at.point,
                    };
                    if at.mods.shift {
                        let vs = drawing::vertices(s);
                        let prev = match i {
                            0 if drawing::is_closed_path(s) => vs.len().checked_sub(1),
                            0 => Some(1),
                            _ => Some(i - 1),
                        };
                        if let Some(&from) = prev.and_then(|j| vs.get(j)) {
                            q = drawing::constrain_angle(from, q);
                        }
                    }
                    drawing::move_vertex(s, i, q);
                }
            }
            edit::fit_parent_groups(page, &[id]);
        });
    }

    pub(crate) fn release_vertex(&mut self, handle: VertexHandle, started: bool) {
        if !started {
            return;
        }
        let label = match handle {
            VertexHandle::Vertex(_) => "Move Vertex",
            VertexHandle::Bow(_) => "Change Arc",
        };
        self.session.commit_preview(label);
    }

    /// Adds a vertex to the vertex-edited shape at `point` on `segment`, as one undo step.
    pub(crate) fn add_vertex(&mut self, segment: usize, point: Point) {
        let Some(id) = self.vertex_shape().map(|s| s.id) else { return };
        self.edit_page("Add Vertex", |p| {
            if p.shape_mut(id).is_some_and(|s| drawing::insert_vertex(s, segment, point)) {
                edit::fit_parent_groups(p, &[id]);
            }
        });
    }
}
