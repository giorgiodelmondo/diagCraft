//! The editor: a [`Session`] with the page being shown, the selection, the entered group and the
//! Pointer tool's gestures. Ported from lDiagrams ui/Canvas.cpp and ui/CanvasEdit.cpp (press,
//! drag, release of the Pointer tool; Ctrl+drag copy; marquee; group enter and leave; nudge).
//!
//! The canvas converts device input into page millimetres and calls [`Editor::press`],
//! [`Editor::drag`] and [`Editor::release`]; everything else lives here, without UI, so scripts and
//! tests drive the same behaviour.

use crate::Session;
use crate::autoconnect::Direction;
use crate::edit;
use crate::glue::GlueHit;
use diagcraft_model::group::{is_descendant_of, selectable_ancestor, shapes_bounds};
use diagcraft_model::kurbo::{Line, Point, Rect, Vec2};
use diagcraft_model::layer::{layer_locked, layer_visible};
use diagcraft_model::protection::{Lock, has_lock};
use diagcraft_model::{Endpoint, Page, Shape, ShapeId};
use diagcraft_scene::{hit_test, shapes_inside};
use std::collections::HashMap;

/// Modifier keys of a pointer event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    /// Ctrl (Command on macOS).
    pub ctrl: bool,
    pub alt: bool,
}

/// A pointer event in page coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerAt {
    /// Page millimetres.
    pub point: Point,
    pub mods: Mods,
    /// Hit tolerance in mm (a few device pixels at the current zoom).
    pub tolerance: f64,
    /// How far the pointer must travel, in mm, before a press becomes a drag.
    pub drag_threshold: f64,
    /// The length of one device point in mm (the zoom): glue and handle reaches are in points.
    pub pixel: f64,
}

impl PointerAt {
    /// An event at `point` with no modifiers, a 0.5 mm tolerance and a 1 mm drag threshold.
    pub fn at(point: Point) -> Self {
        PointerAt { point, mods: Mods::default(), tolerance: 0.5, drag_threshold: 1.0, pixel: 0.1 }
    }

    pub fn with_mods(mut self, mods: Mods) -> Self {
        self.mods = mods;
        self
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Gesture {
    None,
    /// Moving (or copying) the selection.
    Move {
        press: Point,
        /// The selection when the press started (moved, or copied).
        originals: Vec<ShapeId>,
        selection_before: Vec<ShapeId>,
        /// Whether the drag threshold was passed.
        started: bool,
        copy: bool,
        /// Ctrl+click on a selected shape: deselected on release unless it became a drag.
        pending_toggle: Option<ShapeId>,
        /// Click on the selected group: the member to select on release without a drag.
        group_click: Option<(ShapeId, ShapeId)>,
        /// The point snapped to the grid: the pin of the pressed 2-D shape.
        anchor: Option<Point>,
        /// The bounds of what moves at the press, and the other shapes' lines they snap to.
        frame: Option<Box<(Rect, crate::guides::Targets)>>,
        applied: Vec2,
        /// Ctrl+click on a segment of the vertex-edited shape: the segment and the point on it, where
        /// a vertex is added on release unless it became a (copy) drag.
        add_vertex: Option<(usize, Point)>,
        /// The connector the moved shape would split when dropped (an unconnected 2-D shape).
        split: Option<ShapeId>,
        /// The connector routes before the move (during it they bend around the moved shape).
        split_routes: Option<HashMap<ShapeId, Vec<Point>>>,
    },
    /// Drawing a connector (the Connector tool, or a drag from an AutoConnect arrow).
    Connect {
        start: Endpoint,
        press: Point,
        current: Point,
        /// The AutoConnect arrow the drag started from: a click there connects or duplicates.
        arrow: Option<Direction>,
    },
    /// Dragging an end of the selected connector.
    EndDrag {
        id: ShapeId,
        which: usize,
    },
    /// Dragging a segment of the selected connector across itself.
    Segment {
        id: ShapeId,
        segment: usize,
        horizontal: bool,
        /// The simplified route at the press.
        base: Vec<Point>,
    },
    /// Dragging a vertex or an arc's bow handle of the vertex-edited shape.
    Vertex {
        id: ShapeId,
        handle: crate::VertexHandle,
        press: Point,
        started: bool,
    },
    Marquee {
        press: Point,
        current: Point,
        additive: bool,
    },
    /// Dragging a control handle of the selected shape.
    Control {
        id: ShapeId,
        /// The row's key in the shape's `Control.<row>.<cell>` cells.
        row: String,
        /// The handle at the press, page mm.
        start: Point,
        press: Point,
    },
    /// Dragging the text handle of the selected shape.
    TextBlock {
        id: ShapeId,
        /// The text's centre at the press.
        start: Point,
        press: Point,
        /// How far the text has moved.
        current: Vec2,
    },
}

/// Selection state, the current page and the Pointer tool's gesture over a [`Session`].
pub struct Editor {
    pub session: Session,
    pub(crate) page: usize,
    pub(crate) selection: Vec<ShapeId>,
    pub(crate) entered_group: Option<ShapeId>,
    pub(crate) gesture: Gesture,
    /// The vertex of the vertex-edited shape under the pointer (Delete removes it).
    pub(crate) hover_vertex: Option<usize>,
    /// Connector ends glue to shapes (off: they stay where they are dropped).
    pub glue: bool,
    /// Ends snap to the automatic anchors of shapes that have them.
    pub auto_anchors: bool,
    /// Where a connector end would glue now (Connector tool hover, connect and end drags).
    pub(crate) glue_hover: Option<GlueHit>,
    /// The grid step moves snap to, mm; `None` = free.
    pub grid: Option<f64>,
    /// Moves line up with the edges and centres of the other shapes (a dynamic grid).
    pub snap_shapes: bool,
    /// The lines a move is lined up on now, page millimetres.
    pub(crate) guides: Vec<Line>,
    pub(crate) router: crate::router::Router,
    /// Repeated pastes of the same clipboard step by 5 mm each.
    pub(crate) paste: (String, i32),
}

impl Default for Editor {
    fn default() -> Self {
        Editor::new(Session::default())
    }
}

impl Editor {
    pub fn new(session: Session) -> Self {
        Editor {
            session,
            page: 0,
            selection: Vec::new(),
            entered_group: None,
            gesture: Gesture::None,
            hover_vertex: None,
            glue: true,
            auto_anchors: false,
            glue_hover: None,
            grid: None,
            snap_shapes: true,
            guides: Vec::new(),
            router: crate::router::Router::default(),
            paste: (String::new(), 0),
        }
    }

    /// The index of the page shown.
    pub fn page_index(&self) -> usize {
        self.page.min(self.session.document().pages.len().saturating_sub(1))
    }

    pub fn page(&self) -> Option<&Page> {
        self.session.document().pages.get(self.page_index())
    }

    /// Shows page `index`; the selection and the entered group are cleared.
    pub fn set_page(&mut self, index: usize) {
        if index < self.session.document().pages.len() && index != self.page {
            self.cancel();
            self.page = index;
            self.selection.clear();
            self.entered_group = None;
        }
    }

    // --- selection ---------------------------------------------------------------------------

    /// The selection, existing shapes only, in selection order.
    pub fn selection(&self) -> Vec<ShapeId> {
        let Some(page) = self.page() else { return Vec::new() };
        self.selection.iter().copied().filter(|id| page.shape(*id).is_some()).collect()
    }

    pub fn is_selected(&self, id: ShapeId) -> bool {
        self.selection.contains(&id)
    }

    pub fn set_selection(&mut self, ids: &[ShapeId]) {
        self.selection.clear();
        for id in ids {
            if !self.selection.contains(id) {
                self.selection.push(*id);
            }
        }
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    /// The group whose members are being edited.
    pub fn entered_group(&self) -> Option<ShapeId> {
        self.entered_group
    }

    /// Enters `group` (its members become selectable one by one); `None` leaves.
    pub fn enter_group(&mut self, group: Option<ShapeId>) {
        self.entered_group = group.filter(|g| self.page().and_then(|p| p.shape(*g)).is_some_and(Shape::is_group));
    }

    /// Whether `s` can be selected by a click or a marquee now: a top-level item, or a direct item
    /// of the entered group, on no hidden or locked layer and without `LockSelect`.
    pub fn is_selectable(&self, page: &Page, id: ShapeId) -> bool {
        if selectable_ancestor(page, id, self.entered_group) != id {
            return false;
        }
        if page.shape(id).is_some_and(|s| !layer_visible(page, s) || layer_locked(page, s) || select_locked(s)) {
            return false;
        }
        match self.entered_group {
            None => true,
            Some(g) => id != g && is_descendant_of(page, id, g),
        }
    }

    /// Selects every selectable shape of the page (inside the entered group, its items).
    pub fn select_all(&mut self) {
        let Some(page) = self.page() else { return };
        let ids: Vec<ShapeId> = page.order().into_iter().filter(|id| self.is_selectable(page, *id)).collect();
        self.selection = ids;
    }

    /// The raw shape under `p` and what a click there selects (the group, or the item inside the
    /// entered group). Leaves the entered group when the click is outside it.
    fn pick(&mut self, p: Point, tolerance: f64) -> (Option<ShapeId>, Option<ShapeId>) {
        let (raw, leave) = {
            let Some(page) = self.page() else { return (None, None) };
            let Some(raw) = hit_test(page, p, tolerance, &self.routes()) else { return (None, None) };
            (raw, self.entered_group.is_some_and(|g| !is_descendant_of(page, raw, g)))
        };
        if leave {
            self.entered_group = None;
        }
        if self.entered_group == Some(raw) {
            return (Some(raw), None); // the empty area of the entered group
        }
        let hit = self.page().and_then(|page| {
            let hit = selectable_ancestor(page, raw, self.entered_group);
            (!page.shape(hit).is_some_and(select_locked)).then_some(hit)
        });
        (Some(raw), hit)
    }

    /// What a click at `p` would select, without side effects (hover feedback).
    pub fn pick_at(&self, p: Point, tolerance: f64) -> Option<ShapeId> {
        let page = self.page()?;
        let raw = hit_test(page, p, tolerance, &self.routes())?;
        let entered = self.entered_group.filter(|g| is_descendant_of(page, raw, *g));
        let hit = (entered != Some(raw)).then(|| selectable_ancestor(page, raw, entered))?;
        (!page.shape(hit).is_some_and(select_locked)).then_some(hit)
    }

    // --- pointer gestures --------------------------------------------------------------------

    /// The marquee being dragged.
    pub fn marquee(&self) -> Option<Rect> {
        match &self.gesture {
            Gesture::Marquee { press, current, .. } => Some(Rect::from_points(*press, *current)),
            _ => None,
        }
    }

    /// Whether a gesture is in progress.
    pub fn is_dragging(&self) -> bool {
        !matches!(self.gesture, Gesture::None)
    }

    /// Whether the current move is a copy (Ctrl held).
    pub fn is_copying(&self) -> bool {
        matches!(self.gesture, Gesture::Move { copy: true, .. })
    }

    /// Primary button pressed with the Pointer tool.
    pub fn press(&mut self, at: PointerAt) {
        self.cancel();
        if self.press_control(at)
            || self.press_text_block(at)
            || self.press_end(at)
            || self.press_segment(at)
            || self.press_vertex(at)
        {
            return;
        }
        let add_vertex = if at.mods.ctrl { self.segment_under(at) } else { None };
        let (raw, hit) = self.pick(at.point, at.tolerance);
        let additive = at.mods.shift || at.mods.ctrl;
        let Some(hit) = hit else {
            if !additive {
                self.selection.clear();
            }
            self.gesture = Gesture::Marquee { press: at.point, current: at.point, additive };
            return;
        };
        let Some(page) = self.page() else { return };
        // a click on the selected group without a drag selects the member under the pointer
        let group_click = match raw {
            Some(raw)
                if !additive
                    && self.selection == [hit]
                    && page.shape(hit).is_some_and(Shape::is_group)
                    && selectable_ancestor(page, raw, Some(hit)) != hit
                    && !page.shape(selectable_ancestor(page, raw, Some(hit))).is_some_and(select_locked) =>
            {
                Some((hit, selectable_ancestor(page, raw, Some(hit))))
            }
            _ => None,
        };
        let anchor = page.shape(hit).filter(|s| !s.is_connector()).map(Shape::pin);
        let mut pending_toggle = None;
        if additive && self.selection.contains(&hit) {
            if !at.mods.ctrl {
                self.selection.retain(|id| *id != hit); // Shift+click: off at once
                return;
            }
            // Ctrl: off on release unless the press becomes a copy drag; on a segment of the
            // vertex-edited shape it adds a vertex instead
            pending_toggle = add_vertex.is_none().then_some(hit);
        } else if additive {
            self.selection.push(hit);
        } else if !self.selection.contains(&hit) {
            self.selection = vec![hit];
        }
        let originals = self.selection();
        let frame = self.page().and_then(|page| {
            let bounds = shapes_bounds(page, &originals)?;
            Some(Box::new((bounds, crate::guides::Targets::of(page, &originals, self.entered_group))))
        });
        self.gesture = Gesture::Move {
            frame,
            press: at.point,
            selection_before: originals.clone(),
            originals,
            started: false,
            copy: false,
            pending_toggle,
            group_click,
            anchor,
            applied: Vec2::ZERO,
            add_vertex,
            split: None,
            split_routes: None,
        };
    }

    /// The pointer moved with the button down.
    pub fn drag(&mut self, at: PointerAt) {
        let grid = self.grid.filter(|_| !at.mods.alt);
        match &mut self.gesture {
            Gesture::None => {}
            Gesture::Marquee { current, .. } => *current = at.point,
            Gesture::Vertex { .. } => self.drag_vertex(at),
            Gesture::Connect { .. } | Gesture::EndDrag { .. } => self.drag_connect(at),
            Gesture::Segment { .. } => self.drag_segment(at),
            Gesture::TextBlock { .. } => self.drag_text_block(at),
            Gesture::Control { .. } => self.drag_control(at),
            Gesture::Move { press, started, pending_toggle, anchor, add_vertex, frame, .. } => {
                if !*started {
                    if (at.point - *press).hypot() < at.drag_threshold {
                        return;
                    }
                    *started = true;
                    *pending_toggle = None;
                    *add_vertex = None;
                }
                let mut delta = at.point - *press;
                if let (Some(step), Some(a)) = (grid, *anchor) {
                    let target = a + delta;
                    let snapped = Point::new((target.x / step).round() * step, (target.y / step).round() * step);
                    delta = snapped - a;
                }
                let mut guides = Vec::new();
                if let Some((bounds, targets)) = frame.as_deref().filter(|_| self.snap_shapes && !at.mods.alt) {
                    let (shift, lines) = targets.snap(*bounds + delta, crate::guides::SNAP_POINTS * at.pixel);
                    delta += shift;
                    guides = lines;
                }
                self.guides = guides;
                self.apply_move(delta, at.mods.ctrl);
                self.update_split(at);
            }
        }
    }

    /// Shows the move (or the copy) by `delta` from the gesture's start.
    fn apply_move(&mut self, delta: Vec2, copy: bool) {
        let page_index = self.page_index();
        let entered = self.entered_group;
        let Gesture::Move { originals, selection_before, copy: was_copy, applied, .. } = &mut self.gesture else {
            return;
        };
        let ids = originals.clone();
        let copies = self.session.preview(|doc| {
            let page = &mut doc.pages[page_index];
            if copy {
                edit::duplicate_shapes(page, &ids, delta, entered)
            } else {
                edit::move_unlocked(page, &ids, delta);
                edit::fit_parent_groups(page, &ids); // members moved inside an entered group
                Vec::new()
            }
        });
        *applied = delta;
        *was_copy = copy && !copies.is_empty();
        self.selection = if *was_copy { copies } else { selection_before.clone() };
    }

    /// The button was released.
    pub fn release(&mut self, at: PointerAt) {
        self.guides.clear();
        match std::mem::replace(&mut self.gesture, Gesture::None) {
            Gesture::None => {}
            Gesture::Marquee { press, additive, .. } => {
                self.finish_marquee(Rect::from_points(press, at.point), additive)
            }
            Gesture::Vertex { handle, started, .. } => self.release_vertex(handle, started),
            gesture @ (Gesture::Connect { .. } | Gesture::EndDrag { .. }) => self.release_connect(gesture, at),
            Gesture::Segment { .. } => {
                self.session.commit_preview("Move Segment");
            }
            Gesture::TextBlock { .. } => self.release_text_block(),
            Gesture::Control { .. } => self.release_control(),
            Gesture::Move {
                started,
                pending_toggle,
                group_click,
                applied,
                originals,
                selection_before,
                add_vertex,
                split,
                ..
            } => {
                if started && applied == Vec2::ZERO {
                    self.session.cancel_preview();
                    self.selection = selection_before;
                } else if started {
                    // the Ctrl state at the drop decides between copy and move
                    self.gesture = Gesture::Move {
                        press: Point::ZERO,
                        originals,
                        selection_before,
                        started,
                        copy: false,
                        pending_toggle: None,
                        group_click: None,
                        anchor: None,
                        frame: None,
                        applied,
                        add_vertex: None,
                        split: None,
                        split_routes: None,
                    };
                    self.apply_move(applied, at.mods.ctrl);
                    let copy = self.is_copying();
                    self.gesture = Gesture::None;
                    let split = split.filter(|_| !copy).and_then(|c| self.split_on_drop(c));
                    self.session.commit_preview(match (copy, split) {
                        (true, _) => "Copy",
                        (false, Some(_)) => "Split Connector",
                        (false, None) => "Move",
                    });
                } else if let Some((segment, point)) = add_vertex {
                    self.add_vertex(segment, point);
                } else if let Some(id) = pending_toggle {
                    self.selection.retain(|s| *s != id);
                } else if let Some((group, member)) = group_click {
                    self.entered_group = Some(group);
                    self.selection = vec![member];
                }
            }
        }
    }

    fn finish_marquee(&mut self, rect: Rect, additive: bool) {
        let Some(page) = self.page() else { return };
        let mut picked = if additive { self.selection() } else { Vec::new() };
        for id in shapes_inside(page, rect, &self.routes()) {
            if self.is_selectable(page, id) && !picked.contains(&id) {
                picked.push(id);
            }
        }
        self.selection = picked;
    }

    /// Abandons the gesture: a move or copy in progress is undone.
    pub fn cancel(&mut self) {
        self.glue_hover = None;
        self.guides.clear();
        if let Gesture::Move { selection_before, .. } = std::mem::replace(&mut self.gesture, Gesture::None) {
            self.selection = selection_before;
        }
        self.session.cancel_preview();
    }

    /// Double click: on a group, enters it selecting the member under the pointer.
    pub fn double_click(&mut self, at: PointerAt) -> bool {
        let (raw, hit) = self.pick(at.point, at.tolerance);
        let (Some(raw), Some(hit)) = (raw, hit) else { return false };
        let Some(page) = self.page() else { return false };
        if !page.shape(hit).is_some_and(Shape::is_group) {
            return false;
        }
        let member = selectable_ancestor(page, raw, Some(hit));
        if member == hit || page.shape(member).is_some_and(select_locked) {
            return false;
        }
        self.entered_group = Some(hit);
        self.selection = vec![member];
        true
    }

    /// Escape: cancels a gesture, else leaves the entered group selecting it, else clears the
    /// selection. Returns whether anything happened.
    pub fn escape(&mut self) -> bool {
        if self.is_dragging() {
            self.cancel();
            return true;
        }
        if let Some(g) = self.entered_group.take() {
            self.selection = vec![g];
            return true;
        }
        let had = !self.selection.is_empty();
        self.selection.clear();
        had
    }

    // --- keyboard edits ----------------------------------------------------------------------

    /// Moves the selection by `delta` mm (arrow keys), as one undo step per key press. Shapes
    /// whose position is locked stay (along the locked axis).
    pub fn nudge(&mut self, delta: Vec2) {
        let ids = self.selection();
        if ids.is_empty() {
            return;
        }
        let page = self.page_index();
        self.session.edit_page("Nudge", page, |p| {
            edit::move_unlocked(p, &ids, delta);
            edit::fit_parent_groups(p, &ids);
        });
    }

    /// Deletes the selection (groups with their members); connectors glued to deleted shapes
    /// become free. Shapes with `LockDelete` (or a member with it) stay, and stay selected.
    pub fn delete_selection(&mut self) {
        self.delete_selection_then(|_| {});
    }

    /// Deletes the selection as [`delete_selection`](Self::delete_selection) does, then runs `then`
    /// on the page in the same undo step (e.g. removing the junctions no wire uses any more).
    pub fn delete_selection_then(&mut self, then: impl FnOnce(&mut Page)) {
        let selected = self.selection();
        let Some(ids) = self.page().map(|p| edit::deletable(p, &selected)) else { return };
        if ids.is_empty() {
            return;
        }
        let page = self.page_index();
        self.session.edit_page("Delete", page, |p| {
            let all = diagcraft_model::group::with_descendants(p, &ids);
            let parents: Vec<ShapeId> =
                ids.iter().filter_map(|id| p.shape(*id).and_then(Shape::parent_group_id)).collect();
            edit::remove_shapes(p, &all);
            for g in parents {
                diagcraft_model::group::fit_group_to_members(p, g);
            }
            then(p);
        });
        self.selection.retain(|id| !ids.contains(id));
    }

    /// The lines the move under way is lined up on (snap to shapes), page millimetres.
    pub fn snap_guides(&self) -> &[Line] {
        &self.guides
    }

    /// The bounds of the selection (shapes and connector routes).
    pub fn selection_bounds(&self) -> Option<Rect> {
        shapes_bounds(self.page()?, &self.selection())
    }

    /// Runs an edit on the shown page as one undo step.
    pub fn edit_page<R>(&mut self, label: &str, f: impl FnOnce(&mut Page) -> R) -> Option<R> {
        self.cancel();
        let page = self.page_index();
        self.session.edit_page(label, page, f)
    }

    pub fn undo(&mut self) -> bool {
        self.cancel();
        self.session.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.cancel();
        self.session.redo()
    }
}

/// Whether `s` has `LockSelect`: clicks, marquees and Select All pass it by.
fn select_locked(s: &Shape) -> bool {
    has_lock(s, Lock::Select)
}
