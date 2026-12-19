//! Containers and callouts.
//!
//! - A **container** is a box with a heading that holds the shapes lying inside it: moving the
//!   container moves them too. Membership is by position, decided when the move starts, so a
//!   shape dragged out of a container leaves it and one dragged in joins it.
//! - A **callout** is a note joined to a shape by a leader line glued at both ends: it moves when
//!   its shape moves.

use diagcraft_model::group::shape_bounds;
use diagcraft_model::kurbo::{Point, Rect, Size};
use diagcraft_model::text::VERTICAL_ALIGN;
use diagcraft_model::{Page, Shape, ShapeId, ShapeKind, names};

use crate::autoconnect::make_connector;

/// Marks a container (1).
pub const CONTAINER: &str = "User.ldContainer";
/// On a callout: the id of the shape it remarks on.
pub const CALLOUT_OF: &str = "User.ldCalloutOf";

/// Space between a container's edge and what it holds, mm.
pub const MARGIN: f64 = 6.0;
/// Height of a container's heading, mm.
pub const HEADING: f64 = 9.0;

/// Whether `s` is a container.
pub fn is_container(s: &Shape) -> bool {
    s.number_or(CONTAINER, 0.0) != 0.0
}

/// The shapes a container holds: top-level shapes in front of it whose bounds lie inside it
/// (connectors follow their ends and are left out).
pub fn members(page: &Page, container: ShapeId) -> Vec<ShapeId> {
    let Some(at) = page.index_of(container) else { return Vec::new() };
    let Some(c) = page.shape(container) else { return Vec::new() };
    let area = shape_bounds(page, c).inflate(1e-6, 1e-6);
    page.shapes[at + 1..]
        .iter()
        .filter(|s| !s.is_connector() && s.parent_group_id().is_none())
        .filter(|s| {
            let b = shape_bounds(page, s);
            area.contains(Point::new(b.x0, b.y0)) && area.contains(Point::new(b.x1, b.y1))
        })
        .map(|s| s.id)
        .collect()
}

/// `ids` with everything that moves with them: the members of moved containers and the callouts
/// of moved shapes, again for what those bring along.
pub fn with_followers(page: &Page, ids: &[ShapeId]) -> Vec<ShapeId> {
    let mut all: Vec<ShapeId> = ids.to_vec();
    let mut i = 0;
    while i < all.len() {
        let id = all[i];
        i += 1;
        let mut more = Vec::new();
        if page.shape(id).is_some_and(is_container) {
            more.extend(members(page, id));
        }
        let key = id.to_string();
        more.extend(page.shapes.iter().filter(|s| s.text_value(CALLOUT_OF) == key).map(|s| s.id));
        for m in more {
            if !all.contains(&m) {
                all.push(m);
            }
        }
    }
    all
}

/// A container around `around` (with a margin and room for the heading), or `size` at `center`
/// when there is nothing to hold.
pub fn make_container(around: Option<Rect>, center: Point, size: Size) -> Shape {
    let r = match around {
        Some(b) => Rect::new(b.x0 - MARGIN, b.y0 - MARGIN - HEADING, b.x1 + MARGIN, b.y1 + MARGIN),
        None => Rect::from_center_size(center, size),
    };
    let mut s = Shape::create(ShapeKind::Rectangle, r.center(), r.size());
    s.text = "Container".to_owned();
    s.set_value(CONTAINER, 1.0);
    s.set_value(VERTICAL_ALIGN, 0.0);
    s.set_value(names::CHAR_STYLE, 1.0);
    s.set_value(names::FILL_FOREGND, "#f1f5f9");
    s.set_value(names::LINE_COLOR, "#64748b");
    s
}

/// A callout remarking on `target`, above and to the right of it, and its leader line.
pub fn make_callout(page: &Page, target: &Shape) -> (Shape, Shape) {
    let b = shape_bounds(page, target);
    let size = Size::new(40.0, 14.0);
    let center = Point::new(b.x1 + 12.0 + size.width / 2.0, b.y0 - 10.0 - size.height / 2.0);
    let mut note = Shape::create(ShapeKind::Rectangle, center, size);
    note.text = "Callout".to_owned();
    note.set_value(CALLOUT_OF, target.id.to_string());
    note.set_value(names::FILL_FOREGND, "#fef9c3");
    note.set_value(names::LINE_COLOR, "#ca8a04");
    let mut leader = make_connector(&note, target);
    leader.set_value(names::ROUTE_STYLE, "straight");
    leader.set_value(names::LINE_COLOR, "#ca8a04");
    leader.set_value(names::END_ARROW, 0);
    (note, leader)
}

/// Puts a container behind `ids` (around their bounds), or of `size` at `center` when `ids` is
/// empty. Returns its id.
pub fn insert_container(page: &mut Page, ids: &[ShapeId], center: Point, size: Size) -> ShapeId {
    let tops: Vec<ShapeId> =
        ids.iter().copied().filter(|id| page.shape(*id).is_some_and(|s| s.parent_group_id().is_none())).collect();
    let around = diagcraft_model::group::shapes_bounds(page, &tops);
    let behind = tops.iter().filter_map(|id| page.index_of(*id)).min();
    page.insert(make_container(around, center, size), behind)
}

/// Adds a callout on `target`; returns the callout's id.
pub fn insert_callout(page: &mut Page, target: ShapeId) -> Option<ShapeId> {
    let t = page.shape(target).filter(|s| !s.is_connector())?;
    let (note, leader) = make_callout(page, t);
    let id = page.insert(note, None);
    page.insert(leader, None);
    Some(id)
}

#[cfg(test)]
mod tests {
    use diagcraft_model::kurbo::Vec2;

    use super::*;
    use crate::edit;

    fn boxed(page: &mut Page, x: f64, y: f64) -> ShapeId {
        page.insert(Shape::create(ShapeKind::Rectangle, Point::new(x, y), Size::new(20.0, 10.0)), None)
    }

    #[test]
    fn a_container_takes_what_lies_inside_along() {
        let mut page = Page::new("p");
        let a = boxed(&mut page, 50.0, 50.0);
        let b = boxed(&mut page, 90.0, 60.0);
        let outside = boxed(&mut page, 200.0, 200.0);
        let c = insert_container(&mut page, &[a, b], Point::ZERO, Size::ZERO);
        assert_eq!(page.index_of(c), Some(0), "behind what it holds");
        let r = page.shape(c).unwrap().box_bounds();
        assert!((r.x0 - (40.0 - MARGIN)).abs() < 1e-9 && (r.y0 - (45.0 - MARGIN - HEADING)).abs() < 1e-9);
        assert_eq!(members(&page, c), vec![a, b]);
        edit::move_shapes(&mut page, &[c], Vec2::new(10.0, 0.0));
        assert_eq!(page.shape(a).unwrap().pin(), Point::new(60.0, 50.0));
        assert_eq!(page.shape(outside).unwrap().pin(), Point::new(200.0, 200.0));
        // a member moves on its own
        edit::move_shapes(&mut page, &[a], Vec2::new(0.0, 5.0));
        assert_eq!(page.shape(c).unwrap().box_bounds(), r + Vec2::new(10.0, 0.0));
    }

    #[test]
    fn a_callout_follows_its_shape() {
        let mut page = Page::new("p");
        let a = boxed(&mut page, 50.0, 50.0);
        let note = insert_callout(&mut page, a).unwrap();
        let leader = page.shapes.iter().find(|s| s.is_connector()).unwrap();
        assert_eq!(leader.ends[1].glued_to(), Some(a));
        let before = page.shape(note).unwrap().pin();
        edit::move_shapes(&mut page, &[a], Vec2::new(5.0, 5.0));
        assert_eq!(page.shape(note).unwrap().pin(), before + Vec2::new(5.0, 5.0));
        // the callout moves alone
        edit::move_shapes(&mut page, &[note], Vec2::new(1.0, 0.0));
        assert_eq!(page.shape(a).unwrap().pin(), Point::new(55.0, 55.0));
    }
}
