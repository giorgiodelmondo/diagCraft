//! Editing operations of the Edit and Arrange menus as plain functions on a [`Page`], ported from
//! lDiagrams commands/Commands.cpp (`moveShapes`, `RemoveShapesCommand`) and
//! commands/EditCommands.cpp (`ld::edit::*`). Undo is the session's: it snapshots the document
//! around a command, so these functions just mutate.

use diagcraft_model::group::{
    fit_group_to_members, is_descendant_of, members, parent_group, selectable_ancestor, shape_bounds, shapes_bounds,
    transform_shape, transform_shapes, with_descendants,
};
use diagcraft_model::kurbo::{Affine, Point, Rect, Vec2};
use diagcraft_model::protection::{Lock, has_lock, is_format_cell, is_locked};
use diagcraft_model::{
    CellValue, Endpoint, GlueMode, Page, Shape, ShapeId, ShapeKind, connector_waypoints, format_waypoints, names,
    resolve_endpoint, text,
};
use std::collections::{HashMap, HashSet};

fn group_ref(id: ShapeId) -> String {
    id.to_string()
}

/// Moves shapes (groups with their members, free ends of selected connectors, the shapes held by
/// moved containers and the callouts of moved shapes) by `delta`.
///
/// Manual waypoints follow so wires rubber-band sensibly: a moved wire, or one with both ends glued
/// to moved shapes, keeps its shape; a wire with one moved end shifts its first or last waypoint
/// across the adjacent leg when that leg was straight. Decided on positions before the move; moving
/// back by `-delta` restores the waypoints.
pub fn move_shapes(page: &mut Page, ids: &[ShapeId], delta: Vec2) {
    let ids = with_descendants(page, &crate::containers::with_followers(page, ids));
    let moved: HashSet<ShapeId> = ids.iter().copied().collect();
    let mut waypoint_moves: Vec<(ShapeId, Vec<Point>)> = Vec::new();
    for c in page.shapes.iter().filter(|s| s.is_connector() && s.has_cell(names::WAYPOINTS)) {
        let mut wps = connector_waypoints(c);
        if wps.is_empty() {
            continue;
        }
        let self_moved = moved.contains(&c.id);
        let end_moved: [bool; 2] = std::array::from_fn(|w| {
            let ep = &c.ends[w];
            let target_moved = ep.target.is_some_and(|t| moved.contains(&t));
            if self_moved {
                ep.mode == GlueMode::Free || target_moved
            } else {
                ep.mode != GlueMode::Free && target_moved
            }
        });
        if self_moved || (end_moved[0] && end_moved[1]) {
            for p in &mut wps {
                *p += delta;
            }
        } else if end_moved[0] || end_moved[1] {
            let w = if end_moved[0] { 0 } else { 1 };
            let end = resolve_endpoint(page, c, w);
            let i = if w == 0 { 0 } else { wps.len() - 1 };
            let wp = &mut wps[i];
            const EPS: f64 = 1e-6;
            let same_y = (end.y - wp.y).abs() < EPS;
            let same_x = (end.x - wp.x).abs() < EPS;
            if same_y {
                wp.y += delta.y;
            }
            if same_x {
                wp.x += delta.x;
            }
            if !same_x && !same_y {
                continue;
            }
        } else {
            continue;
        }
        waypoint_moves.push((c.id, wps));
    }
    for (id, wps) in waypoint_moves {
        if let Some(c) = page.shape_mut(id) {
            c.set_value(names::WAYPOINTS, format_waypoints(&wps));
        }
    }
    for id in ids {
        let Some(s) = page.shape_mut(id) else { continue };
        if s.is_connector() {
            for e in s.ends.iter_mut().filter(|e| e.mode == GlueMode::Free) {
                e.point += delta;
            }
        } else {
            let pin = s.pin() + delta;
            s.set_pin(pin);
        }
    }
}

/// Moves shapes as [`move_shapes`] does, except that a shape whose position is locked keeps it:
/// `LockMoveX` keeps its x, `LockMoveY` its y (the shape's own locks or those of a group it is in).
pub fn move_unlocked(page: &mut Page, ids: &[ShapeId], delta: Vec2) {
    // by which coordinates are locked: none, x, y, both (which stays)
    let mut classes: [Vec<ShapeId>; 4] = Default::default();
    for &id in ids {
        let x = usize::from(is_locked(page, id, Lock::MoveX));
        let y = usize::from(is_locked(page, id, Lock::MoveY));
        classes[x | (y << 1)].push(id);
    }
    for (k, class) in classes.iter().enumerate().take(3).filter(|(_, c)| !c.is_empty()) {
        let d = Vec2::new(if k & 1 == 0 { delta.x } else { 0.0 }, if k & 2 == 0 { delta.y } else { 0.0 });
        move_shapes(page, class, d);
    }
}

/// The shapes of `ids` that may be deleted: neither they nor a member of theirs has `LockDelete`.
pub fn deletable(page: &Page, ids: &[ShapeId]) -> Vec<ShapeId> {
    ids.iter()
        .copied()
        .filter(|id| {
            !with_descendants(page, &[*id]).iter().any(|m| page.shape(*m).is_some_and(|s| has_lock(s, Lock::Delete)))
        })
        .collect()
}

/// Whether going from `before` to `after` changes something the protection of the shapes `ids`
/// (2-D shapes; their own locks or those of a group they are in) forbids: the width, the height,
/// the ratio of the two, the angle or a flip, or the place of a shape whose size stays (a move).
pub fn breaks_protection(before: &Page, after: &Page, ids: &[ShapeId]) -> bool {
    const EPS: f64 = 1e-6;
    let differs = |a: f64, b: f64| (a - b).abs() > EPS;
    ids.iter().any(|&id| {
        let (Some(a), Some(b)) = (before.shape(id), after.shape(id)) else { return false };
        if a.is_connector() {
            return false;
        }
        let locked = |lock| is_locked(before, id, lock);
        let (sa, sb) = (a.size(), b.size());
        let resized = differs(sa.width, sb.width) || differs(sa.height, sb.height);
        let turn = (a.angle() - b.angle()).rem_euclid(360.0);
        let turned = (turn > EPS && 360.0 - turn > EPS) || a.flip_x() != b.flip_x() || a.flip_y() != b.flip_y();
        let ratio = |s: diagcraft_model::kurbo::Size| s.width / s.height.max(EPS);
        (differs(sa.width, sb.width) && locked(Lock::Width))
            || (differs(sa.height, sb.height) && locked(Lock::Height))
            || (resized && locked(Lock::Aspect) && (ratio(sa) - ratio(sb)).abs() > EPS * ratio(sa).max(1.0))
            || (turned && locked(Lock::Rotate))
            || (!resized && differs(a.pin().x, b.pin().x) && locked(Lock::MoveX))
            || (!resized && differs(a.pin().y, b.pin().y) && locked(Lock::MoveY))
    })
}

/// Runs `f` on `page` unless what it does breaks the protection of `ids`
/// ([`breaks_protection`]); then the page stays as it was. Whether `f` was kept.
pub fn unless_protected(page: &mut Page, ids: &[ShapeId], f: impl FnOnce(&mut Page)) -> bool {
    let before = page.clone();
    f(page);
    if breaks_protection(&before, page, ids) {
        *page = before;
        return false;
    }
    true
}

/// Whether shape `id` keeps its format (`LockFormat` on it or on a group it is in).
fn format_locked(page: &Page, id: ShapeId) -> bool {
    is_locked(page, id, Lock::Format)
}

/// Removes shapes. Surviving connectors glued to removed shapes are unglued, free at their current
/// position, as in VSDX editors.
pub fn remove_shapes(page: &mut Page, ids: &[ShapeId]) {
    let set: HashSet<ShapeId> = ids.iter().copied().collect();
    // Unglue first: resolving needs the targets.
    let mut unglue: Vec<(ShapeId, usize, Point)> = Vec::new();
    for s in page.shapes.iter().filter(|s| s.is_connector() && !set.contains(&s.id)) {
        for w in 0..2 {
            if s.ends[w].glued_to().is_some_and(|t| set.contains(&t)) {
                unglue.push((s.id, w, resolve_endpoint(page, s, w)));
            }
        }
    }
    for (id, w, p) in unglue {
        if let Some(c) = page.shape_mut(id) {
            c.ends[w] = Endpoint::free(p);
        }
    }
    page.shapes.retain(|s| !set.contains(&s.id));
}

// --- clipboard and duplicate -------------------------------------------------------------------

/// Detached copies (same ids) of `ids`, the members of selected groups and every connector with both
/// ends glued inside the set. Ends glued outside become free at their position. Z order is kept.
pub fn copy_shapes(page: &Page, ids: &[ShapeId]) -> Vec<Shape> {
    let mut set: HashSet<ShapeId> = with_descendants(page, ids).into_iter().collect();
    let tied: Vec<ShapeId> = page
        .shapes
        .iter()
        .filter(|c| c.is_connector() && !set.contains(&c.id))
        .filter(|c| c.ends.iter().all(|e| e.glued_to().is_some_and(|t| set.contains(&t))))
        .map(|c| c.id)
        .collect();
    set.extend(tied);
    let mut out = Vec::new();
    for s in page.shapes.iter().filter(|s| set.contains(&s.id)) {
        let mut copy = s.clone();
        if copy.is_connector() {
            for w in 0..2 {
                if s.ends[w].glued_to().is_some_and(|t| !set.contains(&t)) {
                    copy.ends[w] = Endpoint::free(resolve_endpoint(page, s, w));
                }
            }
        }
        if copy.parent_group_id().is_some_and(|p| !set.contains(&p)) {
            copy.remove_cell(names::GROUP_ID);
        }
        out.push(copy);
    }
    out
}

/// Gives every shape a new id and remaps glue targets and `GroupId` inside the set; glue outside the
/// set becomes free (resolved on `page` when given, else the stored point), `GroupId` to a missing
/// group is dropped, imported VSDX ids are dropped.
pub fn with_new_ids(shapes: Vec<Shape>, page: Option<&Page>) -> Vec<Shape> {
    let map: HashMap<ShapeId, ShapeId> = shapes.iter().map(|s| (s.id, ShapeId::new())).collect();
    shapes
        .into_iter()
        .map(|s| {
            let mut n = s.clone();
            n.id = map.get(&s.id).copied().unwrap_or_default();
            n.remove_cell("Visio.ID");
            if n.is_connector() {
                for w in 0..2 {
                    let Some(target) = n.ends[w].glued_to() else { continue };
                    match map.get(&target) {
                        Some(new) => n.ends[w].target = Some(*new),
                        None => {
                            let p = page.map_or(n.ends[w].point, |pg| resolve_endpoint(pg, &s, w));
                            n.ends[w] = Endpoint::free(p);
                        }
                    }
                }
            }
            if let Some(parent) = n.parent_group_id() {
                match map.get(&parent) {
                    Some(new) => n.set_value(names::GROUP_ID, group_ref(*new)),
                    None => {
                        n.remove_cell(names::GROUP_ID);
                    }
                }
            }
            n
        })
        .collect()
}

/// Moves detached shapes by `delta` (pins, free ends, waypoints).
pub fn offset_shapes(shapes: &mut [Shape], delta: Vec2) {
    let t = Affine::translate(delta);
    for s in shapes {
        if s.is_connector() {
            transform_shape(s, t);
        } else {
            let pin = s.pin() + delta;
            s.set_pin(pin);
        }
    }
}

/// The bounds of detached shapes (boxes, free connector ends, waypoints).
pub fn detached_bounds(shapes: &[Shape]) -> Option<Rect> {
    let mut points: Vec<Point> = Vec::new();
    for s in shapes {
        if s.is_connector() {
            points.extend(s.ends.iter().filter(|e| e.mode == GlueMode::Free).map(|e| e.point));
            points.extend(connector_waypoints(s));
        } else {
            let b = s.box_bounds();
            points.extend([b.origin(), Point::new(b.x1, b.y1)]);
        }
    }
    diagcraft_model::geom::bounds_of(points)
}

/// Inserts shapes on top of the Z order; returns the top-level ones (no parent in the set), the new
/// selection.
pub fn insert_shapes(page: &mut Page, shapes: Vec<Shape>) -> Vec<ShapeId> {
    let ids: HashSet<ShapeId> = shapes.iter().map(|s| s.id).collect();
    let mut top = Vec::new();
    for s in shapes {
        if s.parent_group_id().is_none_or(|p| !ids.contains(&p)) {
            top.push(s.id);
        }
        page.insert(s, None);
    }
    top
}

/// Duplicate and Ctrl+drag copy: copies of `ids` moved by `delta`, on top of the page, connectors
/// between them coming along. Top-level copies join `into_group` when given and parent groups are
/// refitted. Returns the top-level copies.
pub fn duplicate_shapes(page: &mut Page, ids: &[ShapeId], delta: Vec2, into_group: Option<ShapeId>) -> Vec<ShapeId> {
    if ids.is_empty() {
        return Vec::new();
    }
    let mut shapes = with_new_ids(copy_shapes(page, ids), Some(page));
    if shapes.is_empty() {
        return Vec::new();
    }
    offset_shapes(&mut shapes, delta);
    let top = insert_shapes(page, shapes);
    if let Some(g) = into_group.filter(|g| page.shape(*g).is_some()) {
        for id in &top {
            if let Some(s) = page.shape_mut(*id) {
                s.set_value(names::GROUP_ID, group_ref(g));
            }
        }
    }
    fit_parent_groups(page, &top);
    top
}

// --- groups ------------------------------------------------------------------------------------

/// Groups the items (groups count as one) into a new group shape placed directly below the lowest
/// member; members become contiguous above it at the position of the frontmost member. The group
/// joins the parent group of the first member. Returns the group id.
pub fn group(page: &mut Page, ids: &[ShapeId]) -> Option<ShapeId> {
    let items: Vec<ShapeId> = page.order().into_iter().filter(|id| ids.contains(id)).collect();
    let first = *items.first()?;
    let parent = page.shape(first).and_then(Shape::parent_group_id);
    let bbox = shapes_bounds(page, &items)?;
    let mut g = Shape::new(ShapeKind::Group);
    g.set_pin(bbox.center());
    g.set_size(bbox.size());
    g.set_value(names::ANGLE, 0.0);
    g.set_value(names::FILL_PATTERN, 0);
    g.set_value(names::LINE_PATTERN, 0);
    if let Some(p) = parent {
        g.set_value(names::GROUP_ID, group_ref(p));
    }
    let gid = g.id;

    let member_list = with_descendants(page, &items);
    let member_set: HashSet<ShapeId> = member_list.iter().copied().collect();
    let order = page.order();
    let front = order.iter().rposition(|id| member_set.contains(id)).unwrap_or(0);
    let below = order[..front].iter().filter(|id| !member_set.contains(id)).count();
    let mut new_order: Vec<ShapeId> = order.iter().copied().filter(|id| !member_set.contains(id)).collect();
    let block = std::iter::once(gid).chain(member_list);
    for (k, id) in block.enumerate() {
        new_order.insert(below + k, id);
    }
    for id in &items {
        if let Some(s) = page.shape_mut(*id) {
            s.set_value(names::GROUP_ID, group_ref(gid));
        }
    }
    page.insert(g, None);
    page.reorder(&new_order);
    Some(gid)
}

/// Removes the listed group shapes; their direct members join the group's parent. Connectors glued
/// to a group shape become free. Returns the released members.
pub fn ungroup(page: &mut Page, groups: &[ShapeId]) -> Vec<ShapeId> {
    let mut released = Vec::new();
    for &gid in groups {
        let Some(g) = page.shape(gid).filter(|g| g.is_group()) else { continue };
        let parent = g.parent_group_id();
        for m in members(page, gid, false) {
            if let Some(s) = page.shape_mut(m) {
                match parent {
                    Some(p) => s.set_value(names::GROUP_ID, group_ref(p)),
                    None => {
                        s.remove_cell(names::GROUP_ID);
                    }
                }
            }
            released.push(m);
        }
        let mut unglue = Vec::new();
        for c in page.connectors_glued_to(gid) {
            for w in 0..2 {
                if c.ends[w].glued_to() == Some(gid) {
                    unglue.push((c.id, w, resolve_endpoint(page, c, w)));
                }
            }
        }
        for (id, w, p) in unglue {
            if let Some(c) = page.shape_mut(id) {
                c.ends[w] = Endpoint::free(p);
            }
        }
        page.take(gid);
    }
    released
}

fn ancestors(page: &Page, id: ShapeId) -> Vec<ShapeId> {
    let mut out = Vec::new();
    let mut cur = page.shape(id).and_then(|s| parent_group(page, s));
    while let Some(g) = cur {
        if out.len() >= 64 || out.contains(&g.id) {
            break;
        }
        out.push(g.id);
        cur = parent_group(page, g);
    }
    out
}

/// Refits the boxes of the groups containing any of `ids`, innermost first.
pub fn fit_parent_groups(page: &mut Page, ids: &[ShapeId]) {
    let mut groups: Vec<ShapeId> = Vec::new();
    for id in ids {
        for g in ancestors(page, *id) {
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
    }
    groups.sort_by_key(|g| std::cmp::Reverse(ancestors(page, *g).len()));
    for g in groups {
        fit_group_to_members(page, g);
    }
}

// --- arrange -----------------------------------------------------------------------------------

/// How to align.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

/// An axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

fn existing_2d(page: &Page, ids: &[ShapeId]) -> Vec<ShapeId> {
    page.shapes.iter().filter(|s| ids.contains(&s.id) && !s.is_connector()).map(|s| s.id).collect()
}

fn bounds_of_id(page: &Page, id: ShapeId) -> Rect {
    page.shape(id).map(|s| shape_bounds(page, s)).unwrap_or(Rect::ZERO)
}

/// Aligns the items to their joint bounds, or to `anchor` when it is one of them.
pub fn align(page: &mut Page, ids: &[ShapeId], how: Align, anchor: Option<ShapeId>) {
    let items = existing_2d(page, ids);
    if items.len() < 2 {
        return;
    }
    let reference = match anchor.filter(|a| items.contains(a)) {
        Some(a) => bounds_of_id(page, a),
        None => shapes_bounds(page, &items).unwrap_or(Rect::ZERO),
    };
    for &id in &items {
        let b = bounds_of_id(page, id);
        let d = match how {
            Align::Left => Vec2::new(reference.x0 - b.x0, 0.0),
            Align::Center => Vec2::new(reference.center().x - b.center().x, 0.0),
            Align::Right => Vec2::new(reference.x1 - b.x1, 0.0),
            Align::Top => Vec2::new(0.0, reference.y0 - b.y0),
            Align::Middle => Vec2::new(0.0, reference.center().y - b.center().y),
            Align::Bottom => Vec2::new(0.0, reference.y1 - b.y1),
        };
        if d.x.abs() > 1e-9 || d.y.abs() > 1e-9 {
            move_unlocked(page, &[id], d);
        }
    }
    fit_parent_groups(page, &items);
}

/// Equal gaps between three or more items along `axis`; the outer items stay.
pub fn distribute(page: &mut Page, ids: &[ShapeId], axis: Axis) {
    let items = existing_2d(page, ids);
    if items.len() < 3 {
        return;
    }
    let h = axis == Axis::Horizontal;
    let lo = |r: &Rect| if h { r.x0 } else { r.y0 };
    let len = |r: &Rect| if h { r.width() } else { r.height() };
    let mut boxes: Vec<(ShapeId, Rect)> = items.iter().map(|&id| (id, bounds_of_id(page, id))).collect();
    boxes.sort_by(|a, b| (lo(&a.1) + len(&a.1) / 2.0).total_cmp(&(lo(&b.1) + len(&b.1) / 2.0)));
    let (Some(first), Some(last)) = (boxes.first(), boxes.last()) else { return };
    let start = lo(&first.1);
    let end = lo(&last.1) + len(&last.1);
    let sum: f64 = boxes.iter().map(|b| len(&b.1)).sum();
    let gap = (end - start - sum) / (boxes.len() - 1) as f64;
    let mut pos = start;
    for (id, r) in boxes {
        let d = pos - lo(&r);
        if d.abs() > 1e-9 {
            move_unlocked(page, &[id], if h { Vec2::new(d, 0.0) } else { Vec2::new(0.0, d) });
        }
        pos += len(&r) + gap;
    }
    fit_parent_groups(page, &items);
}

/// Z-order operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZOrder {
    BringToFront,
    SendToBack,
    BringForward,
    SendBackward,
}

/// Moves the items among their siblings (same parent group); groups move with their members.
pub fn zorder(page: &mut Page, ids: &[ShapeId], op: ZOrder) {
    let items: Vec<ShapeId> = ids.iter().copied().filter(|id| page.shape(*id).is_some()).collect();
    let Some(&first) = items.first() else { return };
    let parent = page.shape(first).and_then(Shape::parent_group_id);
    let order = page.order();
    // Positions of the parent's subtree (or the whole page) and its units in Z order.
    let mut positions = Vec::new();
    let mut units: Vec<ShapeId> = Vec::new();
    let mut unit_shapes: HashMap<ShapeId, Vec<ShapeId>> = HashMap::new();
    for (i, &id) in order.iter().enumerate() {
        if Some(id) == parent {
            continue;
        }
        if let Some(p) = parent
            && !is_descendant_of(page, id, p)
        {
            continue;
        }
        let u = selectable_ancestor(page, id, parent);
        positions.push(i);
        if !unit_shapes.contains_key(&u) {
            units.push(u);
        }
        unit_shapes.entry(u).or_default().push(id);
    }
    let selected: HashSet<ShapeId> = items.iter().copied().collect();
    let is_sel = |u: &ShapeId| selected.contains(u);
    let mut moved = units.clone();
    match op {
        ZOrder::BringToFront => {
            moved = units.iter().copied().filter(|u| !is_sel(u)).chain(units.iter().copied().filter(is_sel)).collect();
        }
        ZOrder::SendToBack => {
            moved = units.iter().copied().filter(is_sel).chain(units.iter().copied().filter(|u| !is_sel(u))).collect();
        }
        ZOrder::BringForward => {
            for i in (0..moved.len().saturating_sub(1)).rev() {
                if is_sel(&moved[i]) && !is_sel(&moved[i + 1]) {
                    moved.swap(i, i + 1);
                }
            }
        }
        ZOrder::SendBackward => {
            for i in 1..moved.len() {
                if is_sel(&moved[i]) && !is_sel(&moved[i - 1]) {
                    moved.swap(i, i - 1);
                }
            }
        }
    }
    let flat: Vec<ShapeId> = moved.iter().flat_map(|u| unit_shapes.get(u).cloned().unwrap_or_default()).collect();
    let mut new_order = order;
    for (k, &pos) in positions.iter().enumerate() {
        if let Some(&id) = flat.get(k) {
            new_order[pos] = id;
        }
    }
    page.reorder(&new_order);
}

fn existing(page: &Page, ids: &[ShapeId]) -> Vec<ShapeId> {
    ids.iter().copied().filter(|id| page.shape(*id).is_some()).collect()
}

/// Applies the page transform `t` to the shapes (groups with their members) and refits their
/// parent groups.
pub fn transform(page: &mut Page, ids: &[ShapeId], t: Affine) {
    let items = existing(page, ids);
    transform_items(page, &items, t);
}

fn transform_items(page: &mut Page, items: &[ShapeId], t: Affine) {
    let all = with_descendants(page, items);
    transform_shapes(page, &all, t);
    fit_parent_groups(page, items);
}

/// Rotates the items by `degrees` (clockwise on screen) about `center` (default: their bounds' centre).
pub fn rotate(page: &mut Page, ids: &[ShapeId], degrees: f64, center: Option<Point>) {
    let items = existing(page, ids);
    let Some(bounds) = shapes_bounds(page, &items) else { return };
    let c = center.unwrap_or_else(|| bounds.center()).to_vec2();
    transform_items(page, &items, Affine::translate(c) * Affine::rotate(degrees.to_radians()) * Affine::translate(-c));
}

/// Mirrors the items about the vertical (`Horizontal`) or horizontal axis through their centre.
pub fn flip(page: &mut Page, ids: &[ShapeId], axis: Axis) {
    let items = existing(page, ids);
    let Some(bounds) = shapes_bounds(page, &items) else { return };
    let c = bounds.center().to_vec2();
    let s = if axis == Axis::Horizontal {
        Affine::scale_non_uniform(-1.0, 1.0)
    } else {
        Affine::scale_non_uniform(1.0, -1.0)
    };
    transform_items(page, &items, Affine::translate(c) * s * Affine::translate(-c));
}

// --- format ------------------------------------------------------------------------------------

/// Arrow cells, which only shapes that take arrowheads (connectors, open paths) carry.
fn arrow_cell(name: &str) -> bool {
    name == names::BEGIN_ARROW || name == names::END_ARROW
}

fn shape_only(name: &str) -> bool {
    name == names::FILL_FOREGND || name == names::FILL_PATTERN
}

/// Sets a cell on the shapes and the members of groups; `None` removes it. Picking a fill or line
/// colour makes a hidden fill or line visible, as VSDX editors do. A format cell leaves the shapes
/// whose format is locked as they are.
pub fn set_cell(page: &mut Page, ids: &[ShapeId], name: &str, value: Option<CellValue>) {
    let format = is_format_cell(name);
    for id in with_descendants(page, ids) {
        if format && format_locked(page, id) {
            continue;
        }
        let Some(s) = page.shape_mut(id).filter(|s| !s.is_group()) else { continue };
        if (arrow_cell(name) && !s.takes_arrows()) || (shape_only(name) && s.is_connector()) {
            continue;
        }
        let Some(value) = value.clone() else {
            s.remove_cell(name);
            continue;
        };
        s.set_value(name, value);
        if name == names::FILL_FOREGND && s.number_or(names::FILL_PATTERN, 1.0) == 0.0 {
            s.set_value(names::FILL_PATTERN, 1);
        }
        if (name == names::LINE_COLOR || name == names::LINE_WEIGHT) && s.number_or(names::LINE_PATTERN, 1.0) == 0.0 {
            s.set_value(names::LINE_PATTERN, 1);
        }
    }
}

/// Sets (`on`) or clears the `CharStyle` bit `bit` (1 bold, 2 italic, 4 underline) on the shapes and
/// the members of groups, keeping each shape's other bits. Shapes whose format is locked stay.
pub fn set_char_style(page: &mut Page, ids: &[ShapeId], bit: i64, on: bool) {
    for id in with_descendants(page, ids) {
        if format_locked(page, id) {
            continue;
        }
        let Some(s) = page.shape_mut(id).filter(|s| !s.is_group()) else { continue };
        let style = s.number(names::CHAR_STYLE) as i64;
        let style = if on { style | bit } else { style & !bit };
        s.set_value(names::CHAR_STYLE, style as f64);
        diagcraft_model::runs::set_style_everywhere(s, bit as u8, on);
    }
}

/// The cells the Format Painter copies.
pub fn format_cells() -> impl Iterator<Item = &'static str> {
    [
        names::LINE_COLOR,
        names::LINE_WEIGHT,
        names::LINE_PATTERN,
        names::FILL_FOREGND,
        names::FILL_PATTERN,
        names::CHAR_SIZE,
        names::CHAR_COLOR,
        names::CHAR_STYLE,
        names::BEGIN_ARROW,
        names::END_ARROW,
    ]
    .into_iter()
    .chain(text::FORMAT_CELLS)
}

/// Copies the format cells of `source` onto the shapes (arrows only between shapes that take
/// them, fill cells only between 2-D shapes). Shapes whose format is locked stay.
pub fn apply_format(page: &mut Page, source: &Shape, ids: &[ShapeId]) {
    let src = source.clone(); // the source may be among the targets
    for id in with_descendants(page, ids) {
        if format_locked(page, id) {
            continue;
        }
        let Some(s) = page.shape_mut(id).filter(|s| !s.is_group() && s.id != src.id) else { continue };
        for name in format_cells() {
            if arrow_cell(name) && (!s.takes_arrows() || !src.takes_arrows()) {
                continue;
            }
            if shape_only(name) && (s.is_connector() || src.is_connector()) {
                continue;
            }
            match src.value(name) {
                Some(v) => s.set_value(name, v.clone()),
                None => {
                    s.remove_cell(name);
                }
            }
        }
    }
}
