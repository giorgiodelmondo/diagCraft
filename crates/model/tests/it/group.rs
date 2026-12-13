use crate::{near, near_pt};
use diagcraft_model::group::{
    fit_group_to_members, is_descendant_of, members, selectable_ancestor, set_group_box, transform_shape,
    with_descendants,
};
use diagcraft_model::kurbo::{Affine, Point, Size, Vec2};
use diagcraft_model::{Page, Shape, ShapeId, ShapeKind, names};

fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::create(ShapeKind::Rectangle, Point::new(x, y), Size::new(w, h))
}

fn grouped(page: &mut Page, group: ShapeId, mut s: Shape) -> ShapeId {
    s.set_value(names::GROUP_ID, format!("{{{group}}}"));
    page.insert(s, None)
}

#[test]
fn nested_groups_resolve_members_and_ancestors() {
    let mut page = Page::new("p");
    let outer = page.insert(Shape::create(ShapeKind::Group, Point::new(50.0, 50.0), Size::new(100.0, 100.0)), None);
    let mut inner_shape = Shape::create(ShapeKind::Group, Point::new(30.0, 30.0), Size::new(20.0, 20.0));
    inner_shape.set_value(names::GROUP_ID, outer.to_string());
    let inner = page.insert(inner_shape, None);
    let a = grouped(&mut page, inner, rect(30.0, 30.0, 10.0, 10.0));
    let b = grouped(&mut page, outer, rect(80.0, 80.0, 10.0, 10.0));
    let loose = page.insert(rect(200.0, 200.0, 10.0, 10.0), None);

    assert_eq!(members(&page, outer, false), vec![inner, b]);
    assert_eq!(members(&page, outer, true), vec![inner, a, b]);
    assert_eq!(with_descendants(&page, &[outer]), vec![outer, inner, a, b]);
    assert_eq!(selectable_ancestor(&page, a, None), outer);
    assert_eq!(selectable_ancestor(&page, a, Some(outer)), inner);
    assert_eq!(selectable_ancestor(&page, loose, None), loose);
    assert!(is_descendant_of(&page, a, outer));
    assert!(!is_descendant_of(&page, loose, outer));
}

#[test]
fn transform_rotates_and_mirrors_keeping_text_readable() {
    let mut s = rect(10.0, 0.0, 20.0, 10.0);
    transform_shape(&mut s, Affine::rotate(90f64.to_radians()));
    assert!(near_pt(s.pin(), Point::new(0.0, 10.0), 1e-9));
    assert!(near(s.angle(), 90.0));
    // a horizontal mirror toggles FlipX at angle 0
    let mut m = rect(10.0, 0.0, 20.0, 10.0);
    transform_shape(&mut m, Affine::scale_non_uniform(-1.0, 1.0));
    assert!(near_pt(m.pin(), Point::new(-10.0, 0.0), 1e-9));
    assert!(near(m.angle(), 0.0) && m.flip_x() && !m.flip_y());
    // scaling along the axes resizes
    let mut z = rect(10.0, 10.0, 20.0, 10.0);
    transform_shape(&mut z, Affine::scale_non_uniform(2.0, 3.0));
    assert!(near(z.size().width, 40.0) && near(z.size().height, 30.0));
}

#[test]
fn group_box_drives_members_and_refits() {
    let mut page = Page::new("p");
    let g = page.insert(Shape::create(ShapeKind::Group, Point::new(50.0, 50.0), Size::new(100.0, 100.0)), None);
    let a = grouped(&mut page, g, rect(25.0, 25.0, 50.0, 50.0));
    set_group_box(&mut page, g, Point::new(100.0, 50.0), Size::new(200.0, 100.0));
    let sa = page.shape(a).expect("member");
    assert!(near_pt(sa.pin(), Point::new(50.0, 25.0), 1e-9));
    assert!(near(sa.size().width, 100.0) && near(sa.size().height, 50.0));

    // after a member moves, the group refits to its members
    let moved = page.shape(a).map(|s| s.pin() + Vec2::new(10.0, 0.0)).expect("member");
    page.shape_mut(a).expect("member").set_pin(moved);
    assert!(fit_group_to_members(&mut page, g));
    let gs = page.shape(g).expect("group");
    assert!(near_pt(gs.pin(), Point::new(60.0, 25.0), 1e-9));
    assert!(near(gs.size().width, 100.0) && near(gs.size().height, 50.0));
    assert!(!fit_group_to_members(&mut page, g));
}
