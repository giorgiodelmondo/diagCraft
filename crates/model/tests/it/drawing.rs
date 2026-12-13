//! Drawing tools: line / polyline / arc / freeform geometry and vertex editing, ported from the
//! model-level cases of lDiagrams tests/test_drawing.cpp.

use crate::{near, near_pt};
use diagcraft_model::drawing::{
    arc_midpoint, bow_handles, bow_through, constrain_angle, insert_vertex, is_closed_path, is_vertex_editable,
    make_arc, make_freeform, make_line, make_polyline, move_vertex, remove_vertex, segment_at, segment_count,
    set_segment_bow, vertices,
};
use diagcraft_model::kurbo::{Point, Shape as _, Size, Vec2};
use diagcraft_model::{GeomRowType, ShapeKind, names};
use std::f64::consts::PI;

const EPS: f64 = 1e-3;

fn approx(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn same_poly(a: &[Point], b: &[Point]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&x, &y)| near_pt(x, y, EPS))
}

#[test]
fn line_geometry() {
    let s = make_line(p(10.0, 20.0), p(40.0, 60.0));
    assert_eq!(s.kind, ShapeKind::Path);
    assert!(near_pt(s.pin(), p(25.0, 40.0), EPS));
    assert!(approx(s.size().width, 30.0, EPS) && approx(s.size().height, 40.0, EPS));
    assert_eq!(s.geometry.len(), 1);
    assert!(!s.geometry[0].is_closed());
    assert!(same_poly(&vertices(&s), &[p(10.0, 20.0), p(40.0, 60.0)]));
    let paths = s.draw_paths();
    assert!(paths.fill.elements().is_empty());
    assert!(!paths.stroke.elements().is_empty());
    assert!(is_vertex_editable(&s));
    assert!(!is_closed_path(&s));
    // Horizontal line: a zero-height box still maps correctly.
    let h = make_line(p(0.0, 5.0), p(20.0, 5.0));
    assert!(approx(h.size().height, 0.0, EPS));
    assert!(same_poly(&vertices(&h), &[p(0.0, 5.0), p(20.0, 5.0)]));
}

#[test]
fn constrain_angle_snaps_to_45_degrees() {
    assert!(near_pt(constrain_angle(p(0.0, 0.0), p(10.0, 1.0)), p(10.0, 0.0), EPS));
    assert!(near_pt(constrain_angle(p(0.0, 0.0), p(1.0, -10.0)), p(0.0, -10.0), EPS));
    let d = constrain_angle(p(0.0, 0.0), p(10.0, 9.0));
    assert!(approx(d.x, d.y, EPS));
}

#[test]
fn polyline_open_and_closed() {
    let pts = [p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(5.0, 15.0)];
    let open = make_polyline(&pts, false).unwrap();
    assert!(same_poly(&vertices(&open), &pts));
    assert_eq!(segment_count(&open), 3);
    assert_eq!(open.number_or(names::FILL_PATTERN, 1.0), 0.0);

    let closed = make_polyline(&pts, true).unwrap();
    assert!(closed.geometry[0].is_closed());
    assert!(is_closed_path(&closed));
    assert_eq!(segment_count(&closed), 4);
    assert!(same_poly(&vertices(&closed), &pts));
    assert!(!closed.draw_paths().fill.elements().is_empty()); // a filled polygon
    assert!(closed.outline().contains(p(15.0, 7.0)));

    assert!(make_polyline(&[p(1.0, 1.0)], false).is_none()); // one point: nothing
}

#[test]
fn arc_geometry() {
    let s = make_arc(p(0.0, 0.0), p(20.0, 0.0), 5.0).unwrap();
    assert_eq!(s.geometry[0].rows.last().unwrap().kind, GeomRowType::ArcTo);
    // The box includes the bulge.
    assert!(approx(s.size().width, 20.0, 1e-2) && approx(s.size().height, 5.0, 1e-2));
    let (bows, segs) = bow_handles(&s);
    assert_eq!(bows.len(), 1);
    assert_eq!(segs[0], 0);
    assert!(near_pt(bows[0], p(10.0, 5.0), 1e-2));
    assert!(approx(bow_through(p(0.0, 0.0), p(20.0, 0.0), p(10.0, 5.0)), 5.0, EPS));
    assert!(approx(bow_through(p(0.0, 0.0), p(20.0, 0.0), p(10.0, -5.0)), -5.0, EPS));
    // A point on the semicircle gives the semicircle's bow (radius 10).
    let on = p(10.0 + 10.0 * 1.0_f64.cos(), 10.0 * 1.0_f64.sin());
    assert!(approx(bow_through(p(0.0, 0.0), p(20.0, 0.0), on), 10.0, EPS));
    assert!(near_pt(arc_midpoint(p(0.0, 0.0), p(20.0, 0.0), 5.0), p(10.0, 5.0), EPS));
}

#[test]
fn freeform_simplified() {
    // Jitter well below the tolerance.
    let straight: Vec<Point> = (0..=50).map(|i| p(f64::from(i), 0.02 * f64::from(i).sin())).collect();
    let s = make_freeform(&straight, 0.5).unwrap();
    assert_eq!(vertices(&s).len(), 2);

    let circle: Vec<Point> = (0..=72)
        .map(|i| {
            let a = f64::from(i) * PI / 36.0;
            p(50.0 + 20.0 * a.cos(), 50.0 + 20.0 * a.sin())
        })
        .collect();
    let c = make_freeform(&circle, 0.5).unwrap();
    assert!(is_closed_path(&c)); // ends at its start: closed polygon
    assert!(vertices(&c).len() >= 8);
    assert!(c.outline().contains(p(50.0, 50.0)));
}

#[test]
fn move_vertex_keeps_others() {
    let mut s = make_polyline(&[p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0)], false).unwrap();
    assert!(move_vertex(&mut s, 2, p(30.0, 25.0)));
    assert!(same_poly(&vertices(&s), &[p(0.0, 0.0), p(20.0, 0.0), p(30.0, 25.0)]));
    assert!(approx(s.size().width, 30.0, EPS) && approx(s.size().height, 25.0, EPS)); // box refitted
    assert!(near_pt(s.pin(), p(15.0, 12.5), EPS));
    assert!(!move_vertex(&mut s, 2, p(30.0, 25.0))); // no change
    assert!(!move_vertex(&mut s, 7, p(1.0, 1.0))); // no such vertex
}

#[test]
fn move_vertex_rotated() {
    let mut s = make_polyline(&[p(0.0, 0.0), p(40.0, 0.0), p(40.0, 20.0)], false).unwrap();
    s.set_value(names::ANGLE, 30.0);
    s.set_value(names::FLIP_X, 1);
    s.set_size(Size::new(60.0, 30.0)); // resized after drawing: geometry scales
    let before = vertices(&s);
    let delta = Vec2::new(7.0, -3.0);
    assert!(move_vertex(&mut s, 1, before[1] + delta));
    let after = vertices(&s);
    assert!(near_pt(after[0], before[0], EPS));
    assert!(near_pt(after[2], before[2], EPS));
    assert!(near_pt(after[1], before[1] + delta, EPS));
    assert!(near(s.angle(), 30.0));
}

#[test]
fn insert_and_remove_vertex() {
    let mut s = make_polyline(&[p(0.0, 0.0), p(20.0, 0.0), p(20.0, 20.0)], false).unwrap();
    let (seg, foot) = segment_at(&s, p(10.0, 0.4), 1.0).unwrap();
    assert_eq!(seg, 0);
    assert!(near_pt(foot, p(10.0, 0.0), EPS));
    assert!(segment_at(&s, p(10.0, 8.0), 1.0).is_none());
    assert!(insert_vertex(&mut s, 0, foot));
    assert!(same_poly(&vertices(&s), &[p(0.0, 0.0), p(10.0, 0.0), p(20.0, 0.0), p(20.0, 20.0)]));
    assert!(remove_vertex(&mut s, 2));
    assert!(same_poly(&vertices(&s), &[p(0.0, 0.0), p(10.0, 0.0), p(20.0, 20.0)]));
    assert!(remove_vertex(&mut s, 0)); // an end vertex
    assert_eq!(vertices(&s).len(), 2);
    assert!(!remove_vertex(&mut s, 0)); // a line keeps its two ends

    let mut poly = make_polyline(&[p(0.0, 0.0), p(20.0, 0.0), p(20.0, 20.0), p(0.0, 20.0)], true).unwrap();
    assert_eq!(segment_at(&poly, p(0.0, 10.0), 0.5).map(|(i, _)| i), Some(3)); // the closing segment
    assert!(insert_vertex(&mut poly, 3, p(0.0, 10.0)));
    assert_eq!(vertices(&poly).len(), 5);
    assert!(is_closed_path(&poly));
    assert!(remove_vertex(&mut poly, 0));
    assert!(remove_vertex(&mut poly, 0));
    assert_eq!(vertices(&poly).len(), 3);
    assert!(!remove_vertex(&mut poly, 0)); // a polygon keeps three vertices
    assert!(is_closed_path(&poly));
}

#[test]
fn split_arc() {
    let mut s = make_arc(p(0.0, 0.0), p(20.0, 0.0), 10.0).unwrap(); // semicircle, centre (10,0), radius 10
    let on_arc = p(10.0 + 10.0 * (PI / 4.0).cos(), 10.0 * (PI / 4.0).sin());
    assert!(insert_vertex(&mut s, 0, on_arc + Vec2::new(0.2, 0.2))); // snapped onto the circle
    let vs = vertices(&s);
    assert_eq!(vs.len(), 3);
    assert!(near_pt(vs[1], on_arc, 1e-2));
    let (bows, _) = bow_handles(&s);
    assert_eq!(bows.len(), 2); // two arcs of the same circle
    for b in bows {
        assert!(approx((b - p(10.0, 0.0)).hypot(), 10.0, 1e-2));
    }
}

#[test]
fn bow_handle_drag() {
    let mut s = make_line(p(0.0, 0.0), p(20.0, 0.0));
    assert!(bow_handles(&s).0.is_empty());
    assert!(set_segment_bow(&mut s, 0, p(10.0, 6.0))); // a straight segment becomes an arc
    assert_eq!(bow_handles(&s).0.len(), 1);
    assert!(near_pt(bow_handles(&s).0[0], p(10.0, 6.0), 1e-2));
    assert!(same_poly(&vertices(&s), &[p(0.0, 0.0), p(20.0, 0.0)]));
    assert!(set_segment_bow(&mut s, 0, p(10.0, 0.05))); // nearly straight: a line again
    assert!(bow_handles(&s).0.is_empty());
}
