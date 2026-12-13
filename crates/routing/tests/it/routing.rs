//! Ported from lDiagrams `tests/test_routing.cpp`.

use crate::common::{
    EPS, add_connector, add_rect, add_shape, avoids_obstacles, axis_aligned, count_crossings, dynamic_on, free_at,
    near, near_eps, near_pt, outline, p, perimeter_at, route_of,
};
use diagcraft_model::kurbo::{Point, Shape as _, Size, Vec2};
use diagcraft_model::{Endpoint, GlueMode, Page, ShapeId, ShapeKind, names};
use diagcraft_routing::{Jump, JumpPolicy, RouteCache, RouterOptions, jump_path};
use std::time::Instant;

#[test]
fn straight_when_unobstructed() {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (30.0, 20.0));
    let b = add_rect(&mut page, p(150.0, 50.0), (30.0, 20.0));
    let (ea, eb) = (perimeter_at(&page, a, p(65.0, 50.0)), perimeter_at(&page, b, p(135.0, 50.0)));
    let c = add_connector(&mut page, ea, eb);
    let mut cache = RouteCache::default();
    cache.update(&page);
    let r = route_of(&cache, c);
    assert_eq!(r.len(), 2);
    assert!(near_pt(r[0], p(65.0, 50.0)));
    assert!(near_pt(r[1], p(135.0, 50.0)));
}

#[test]
fn avoids_obstacle() {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (30.0, 20.0));
    let b = add_rect(&mut page, p(150.0, 60.0), (30.0, 20.0));
    add_rect(&mut page, p(100.0, 55.0), (10.0, 60.0)); // wall between the two
    let ea = perimeter_at(&page, a, p(65.0, 50.0));
    let eb = perimeter_at(&page, b, p(135.0, 60.0));
    let c = add_connector(&mut page, ea, eb);
    let mut cache = RouteCache::default();
    cache.update(&page);
    let r = route_of(&cache, c);
    assert!(r.len() >= 4);
    assert!(axis_aligned(&r));
    assert!(avoids_obstacles(&page, c, &r));
    // Ends exactly at the glued perimeter points.
    assert_eq!(r[0], outline(&page, a).point_at(ea.t));
    assert_eq!(*r.last().unwrap(), outline(&page, b).point_at(eb.t));
    // Leaves A to the right and enters B from the left, with at least the minimum stub.
    let margin = cache.options().margin;
    assert!(near_eps(r[0].y, r[1].y, EPS) && r[1].x >= r[0].x + margin - EPS);
    let n = r.len();
    assert!(near_eps(r[n - 1].y, r[n - 2].y, EPS) && r[n - 2].x <= r[n - 1].x - margin + EPS);
}

#[test]
fn perpendicular_exit_on_every_side() {
    // Connector from each side of a central shape to a far free point in an awkward direction.
    let sides = [p(100.0, 90.0), p(115.0, 100.0), p(100.0, 110.0), p(85.0, 100.0)];
    let dirs = [Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0)];
    let goals = [p(40.0, 160.0), p(40.0, 40.0), p(160.0, 40.0), p(160.0, 160.0)];
    for k in 0..4 {
        let mut page = Page::default();
        let s = add_rect(&mut page, p(100.0, 100.0), (30.0, 20.0));
        add_rect(&mut page, p(30.0, 100.0), (20.0, 20.0)); // some clutter
        add_rect(&mut page, p(170.0, 100.0), (20.0, 20.0));
        let es = perimeter_at(&page, s, sides[k]);
        let c = add_connector(&mut page, es, free_at(goals[k]));
        let mut cache = RouteCache::default();
        cache.update(&page);
        let r = route_of(&cache, c);
        assert!(r.len() >= 2);
        assert!(axis_aligned(&r));
        assert!(avoids_obstacles(&page, c, &r));
        assert!(near_pt(r[0], sides[k]));
        assert!(near_pt(*r.last().unwrap(), goals[k]));
        let d = r[1] - r[0];
        let along = d.dot(dirs[k]);
        assert!(along >= cache.options().margin - EPS, "side {k}");
        assert!(near_eps(along.abs(), d.hypot(), EPS)); // perpendicular to the side
    }
}

#[test]
fn ellipse_and_rotated_shapes() {
    let mut page = Page::default();
    let e = add_shape(&mut page, p(50.0, 100.0), (30.0, 30.0), ShapeKind::Ellipse);
    let r = add_rect(&mut page, p(160.0, 60.0), (30.0, 20.0));
    page.shape_mut(r).unwrap().set_value(names::ANGLE, 30.0);
    add_rect(&mut page, p(105.0, 80.0), (12.0, 50.0));
    let ee = Endpoint { mode: GlueMode::Perimeter, target: Some(e), t: 0.0, ..Endpoint::default() }; // ellipse top
    let er = perimeter_at(&page, r, page.shape(r).unwrap().rotation() * p(145.0, 60.0));
    let c = add_connector(&mut page, ee, er);
    let mut cache = RouteCache::default();
    cache.update(&page);
    let route = route_of(&cache, c);
    assert!(axis_aligned(&route));
    assert!(avoids_obstacles(&page, c, &route));
    assert!(near_pt(route[0], outline(&page, e).point_at(0.0)));
    assert!(near_pt(*route.last().unwrap(), outline(&page, r).point_at(er.t)));
    assert!(near_eps(route[0].x, route[1].x, EPS) && route[1].y < route[0].y); // up from the top
}

#[test]
fn dynamic_glue_picks_best_side() {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 100.0), (30.0, 20.0));
    let b = add_rect(&mut page, p(150.0, 100.0), (30.0, 20.0));
    let c = add_connector(&mut page, dynamic_on(a), dynamic_on(b));
    let mut cache = RouteCache::default();
    cache.update(&page);
    let r = route_of(&cache, c);
    assert_eq!(r.len(), 2);
    assert!(near_pt(r[0], p(65.0, 100.0)));
    assert!(near_pt(r[1], p(135.0, 100.0)));

    // A wall hugging A's right side: leaving over the top (or bottom) avoids two extra bends, so
    // dynamic glue switches side.
    let mut page2 = Page::default();
    let a2 = add_rect(&mut page2, p(50.0, 100.0), (30.0, 20.0));
    let b2 = add_rect(&mut page2, p(150.0, 100.0), (30.0, 20.0));
    add_rect(&mut page2, p(70.0, 100.0), (4.0, 60.0));
    let c2 = add_connector(&mut page2, dynamic_on(a2), dynamic_on(b2));
    let mut cache2 = RouteCache::default();
    cache2.update(&page2);
    let r = route_of(&cache2, c2);
    assert!(axis_aligned(&r));
    assert!(avoids_obstacles(&page2, c2, &r));
    let top = near_pt(r[0], p(50.0, 90.0));
    let bottom = near_pt(r[0], p(50.0, 110.0));
    assert!(top || bottom, "dynamic end should leave A from the top or bottom side");
}

#[test]
fn straight_style_kept() {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (30.0, 20.0));
    let b = add_rect(&mut page, p(150.0, 120.0), (30.0, 20.0));
    add_rect(&mut page, p(100.0, 85.0), (20.0, 20.0));
    let (ea, eb) = (perimeter_at(&page, a, p(65.0, 50.0)), perimeter_at(&page, b, p(135.0, 120.0)));
    let c = add_connector(&mut page, ea, eb);
    page.shape_mut(c).unwrap().set_value(names::ROUTE_STYLE, "straight");
    let mut cache = RouteCache::default();
    cache.update(&page);
    let r = route_of(&cache, c);
    assert_eq!(r.len(), 2);
    assert!(near_pt(r[0], p(65.0, 50.0)));
    assert!(near_pt(r[1], p(135.0, 120.0)));
}

fn shift(page: &mut Page, id: ShapeId, d: Vec2) {
    let s = page.shape_mut(id).unwrap();
    let pin = s.pin() + d;
    s.set_pin(pin);
}

#[test]
fn far_away_move_does_not_reroute() {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (30.0, 20.0));
    let b = add_rect(&mut page, p(150.0, 80.0), (30.0, 20.0));
    add_rect(&mut page, p(100.0, 60.0), (10.0, 40.0));
    let far = add_rect(&mut page, p(300.0, 300.0), (30.0, 20.0));
    let c = add_connector(&mut page, dynamic_on(a), dynamic_on(b));
    let mut cache = RouteCache::default();
    cache.update(&page);
    let before = route_of(&cache, c);

    shift(&mut page, far, Vec2::new(-20.0, -15.0));
    cache.update(&page);
    assert_eq!(cache.last_stats().changed_shapes, 1);
    assert_eq!(cache.last_stats().rerouted, 0);
    assert_eq!(route_of(&cache, c), before);

    // Moving a glued shape does re-route.
    shift(&mut page, b, Vec2::new(0.0, 5.0));
    cache.update(&page);
    assert_eq!(cache.last_stats().rerouted, 1);
}

#[test]
fn tiny_move_does_not_flip_sides() {
    // A wall slightly below the connector line: going over the top is 2 mm shorter.
    let build = |page: &mut Page, wall_y: f64| {
        let a = add_rect(page, p(50.0, 100.0), (30.0, 20.0));
        let b = add_rect(page, p(200.0, 100.0), (30.0, 20.0));
        let wall = add_rect(page, p(125.0, wall_y), (10.0, 80.0));
        let (ea, eb) = (perimeter_at(page, a, p(65.0, 100.0)), perimeter_at(page, b, p(185.0, 100.0)));
        let c = add_connector(page, ea, eb);
        (wall, c)
    };
    let goes_over = |r: &[Point]| r.iter().map(|q| q.y).fold(1e9, f64::min) < 100.0 - 1.0;

    let mut page = Page::default();
    let (wall, c) = build(&mut page, 101.0);
    let mut cache = RouteCache::default();
    cache.update(&page);
    assert!(goes_over(&route_of(&cache, c)));

    // Move the wall up 2 mm: now the bottom is 2 mm shorter, but the route keeps its side.
    shift(&mut page, wall, Vec2::new(0.0, -2.0));
    cache.update(&page);
    assert_eq!(cache.last_stats().rerouted, 1);
    assert!(goes_over(&route_of(&cache, c)));
    assert!(avoids_obstacles(&page, c, &route_of(&cache, c)));

    // Sanity: routed from scratch, the same scene does go underneath.
    let mut fresh = Page::default();
    let (_, c2) = build(&mut fresh, 99.0);
    let mut fresh_cache = RouteCache::default();
    fresh_cache.update(&fresh);
    assert!(!goes_over(&route_of(&fresh_cache, c2)));
}

#[test]
fn nudging_separates_parallel_connectors() {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (30.0, 40.0));
    let b = add_rect(&mut page, p(150.0, 100.0), (30.0, 40.0));
    let (e1a, e1b) = (perimeter_at(&page, a, p(65.0, 45.0)), perimeter_at(&page, b, p(135.0, 95.0)));
    let (e2a, e2b) = (perimeter_at(&page, a, p(65.0, 55.0)), perimeter_at(&page, b, p(135.0, 105.0)));
    let c1 = add_connector(&mut page, e1a, e1b);
    let c2 = add_connector(&mut page, e2a, e2b);
    let mut cache = RouteCache::default();
    cache.update(&page);
    let (r1, r2) = (route_of(&cache, c1), route_of(&cache, c2));
    assert_eq!(r1.len(), 4);
    assert_eq!(r2.len(), 4);
    let (x1, x2) = (r1[1].x, r2[1].x);
    assert!((x1 - x2).abs() >= cache.options().nudge_pitch - EPS, "shared channel not separated");
    assert!(axis_aligned(&r1) && axis_aligned(&r2));
    assert_eq!(count_crossings(&[&r1, &r2]), 0); // ordered so they don't cross

    // Without nudging they would overlap.
    let mut plain = RouteCache::new(RouterOptions { nudging: false, ..RouterOptions::default() });
    plain.update(&page);
    assert!(near_eps(route_of(&plain, c1)[1].x, route_of(&plain, c2)[1].x, EPS));
}

#[test]
fn dynamic_ends_fan_out() {
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (30.0, 20.0));
    let b1 = add_rect(&mut page, p(200.0, 44.0), (30.0, 20.0));
    let b2 = add_rect(&mut page, p(200.0, 56.0), (30.0, 20.0));
    page.shape_mut(b1).unwrap().set_size(Size::new(30.0, 10.0));
    page.shape_mut(b2).unwrap().set_size(Size::new(30.0, 10.0));
    let e1 = perimeter_at(&page, b1, p(185.0, 44.0));
    let e2 = perimeter_at(&page, b2, p(185.0, 56.0));
    let c1 = add_connector(&mut page, dynamic_on(a), e1);
    let c2 = add_connector(&mut page, dynamic_on(a), e2);
    let mut cache = RouteCache::default();
    cache.update(&page);
    let (r1, r2) = (route_of(&cache, c1), route_of(&cache, c2));
    assert!(near_eps(r1[0].x, 65.0, EPS) && near_eps(r2[0].x, 65.0, EPS)); // both on the right side
    assert!(
        r2[0].y - r1[0].y >= cache.options().nudge_pitch - EPS,
        "ends on the same side should fan out, upper route on top"
    );
    assert!(r1[0].y > 40.0 && r2[0].y < 60.0);
    assert_eq!(count_crossings(&[&r1, &r2]), 0);
}

#[test]
fn jumps_at_crossing() {
    let mut page = Page::default();
    let v = add_connector(&mut page, free_at(p(50.0, 0.0)), free_at(p(50.0, 100.0)));
    let h = add_connector(&mut page, free_at(p(0.0, 50.0)), free_at(p(100.0, 50.0)));
    let mut cache = RouteCache::default();
    cache.update(&page);
    assert!(cache.route(v).unwrap().jumps.is_empty());
    let js = &cache.route(h).unwrap().jumps;
    assert_eq!(js.len(), 1);
    assert_eq!(js[0].segment, 0);
    assert!(near(js[0].at, 50.0));

    // Horizontal connector behind the vertical one: the default (AllHorizontal, EE convention)
    // still jumps on the horizontal segment...
    let mut page2 = Page::default();
    let h2 = add_connector(&mut page2, free_at(p(0.0, 50.0)), free_at(p(100.0, 50.0)));
    let v2 = add_connector(&mut page2, free_at(p(50.0, 0.0)), free_at(p(50.0, 100.0)));
    let mut cache2 = RouteCache::default();
    cache2.update(&page2);
    assert_eq!(cache2.route(h2).unwrap().jumps.len(), 1);
    assert!(cache2.route(v2).unwrap().jumps.is_empty());
    // ...while the VSDX editors' policy only lets the later connector jump.
    let mut cache3 =
        RouteCache::new(RouterOptions { jump_policy: JumpPolicy::LaterOnHorizontal, ..RouterOptions::default() });
    cache3.update(&page2);
    assert!(cache3.route(h2).unwrap().jumps.is_empty());
    assert!(cache3.route(v2).unwrap().jumps.is_empty());
}

#[test]
fn jump_path_has_arcs() {
    let route = [p(0.0, 50.0), p(100.0, 50.0)];
    let plain = jump_path(&route, &[], 1.5);
    let jumped = jump_path(&route, &[Jump { segment: 0, at: 40.0 }, Jump { segment: 0, at: 70.0 }], 1.5);
    assert!(jumped.elements().len() > plain.elements().len());
    let bb = jumped.bounding_box();
    assert!(bb.y0 < 50.0 - 1.4); // bulges upwards
    assert!(near(bb.y1, 50.0)); // never below the line
    assert!(near_pt(jumped.elements().last().unwrap().end_point().unwrap(), p(100.0, 50.0)));
}

/// Deterministic generator for the benchmark (the C++ used `QRandomGenerator(42)`).
struct Rng(u64);
impl Rng {
    fn bounded(&mut self, n: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as i32
    }
}

/// Routing benchmark: 25 × 20 = 500 shapes, 700 connectors (every shape to its right neighbour
/// (480) plus 220 random connections up to three cells away, mixed perimeter / dynamic glue), then
/// a simulated drag of a well-connected shape. The frame budget applies to optimised builds; debug
/// builds get a loose bound.
#[test]
#[allow(clippy::print_stderr, reason = "the benchmark reports its timings")]
fn benchmark_grid() {
    let mut page = Page::default();
    page.set_size(Size::new(1600.0, 1000.0));
    const COLS: i32 = 25;
    const ROWS: i32 = 20;
    let mut grid = Vec::new();
    for j in 0..ROWS {
        for i in 0..COLS {
            grid.push(add_rect(&mut page, p(40.0 + f64::from(i) * 60.0, 40.0 + f64::from(j) * 45.0), (30.0, 16.0)));
        }
    }
    let at = |i: i32, j: i32| grid[(j * COLS + i) as usize];
    let mut rng = Rng(42);
    let mut conns = Vec::new();
    for j in 0..ROWS {
        for i in 0..COLS - 1 {
            let (s, t) = (at(i, j), at(i + 1, j));
            let c = if (i + j) % 2 == 1 {
                add_connector(&mut page, dynamic_on(s), dynamic_on(t))
            } else {
                let ps = page.shape(s).unwrap().pin() + Vec2::new(15.0, 0.0);
                let pt = page.shape(t).unwrap().pin() + Vec2::new(-15.0, 0.0);
                let (es, et) = (perimeter_at(&page, s, ps), perimeter_at(&page, t, pt));
                add_connector(&mut page, es, et)
            };
            conns.push(c);
        }
    }
    while conns.len() < 700 {
        let (i, j) = (rng.bounded(COLS), rng.bounded(ROWS));
        let i2 = (i + rng.bounded(7) - 3).clamp(0, COLS - 1);
        let j2 = (j + rng.bounded(7) - 3).clamp(0, ROWS - 1);
        if i == i2 && j == j2 {
            continue;
        }
        conns.push(add_connector(&mut page, dynamic_on(at(i, j)), dynamic_on(at(i2, j2))));
    }

    let mut cache = RouteCache::default();
    let t = Instant::now();
    cache.update(&page);
    let full_ms = t.elapsed().as_secs_f64() * 1e3;
    let full = *cache.last_stats();
    assert_eq!(full.rerouted, 700);

    let mut bad = 0;
    for &c in &conns {
        let r = route_of(&cache, c);
        if r.len() < 2 || !axis_aligned(&r) || !avoids_obstacles(&page, c, &r) {
            if bad < 5 {
                eprintln!("bad route {} {} {}: {r:?}", r.len(), axis_aligned(&r), avoids_obstacles(&page, c, &r));
            }
            bad += 1;
        }
    }
    assert_eq!(bad, 0);

    // Simulated drag of a well-connected shape in the middle: 20 steps of 1 mm.
    let moving = at(12, 10);
    let (mut worst, mut sum, mut rerouted) = (0.0f64, 0.0, 0);
    for step in 0..20 {
        let s = page.shape_mut(moving).unwrap();
        let pin = s.pin() + Vec2::new(1.0, if step % 2 == 1 { 0.5 } else { -0.5 });
        s.set_pin(pin);
        let t = Instant::now();
        cache.update(&page);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        worst = worst.max(ms);
        sum += ms;
        rerouted = rerouted.max(cache.last_stats().rerouted);
    }
    let t = Instant::now();
    cache.update(&page); // nothing changed
    let idle_ms = t.elapsed().as_secs_f64() * 1e3;

    eprintln!("routing benchmark: 500 shapes / 700 connectors");
    eprintln!("  full route: {full_ms:.1} ms (search {:.1} ms, nudge+jumps {:.1} ms)", full.route_ms, full.finish_ms);
    eprintln!("  drag step: avg {:.2} ms, worst {worst:.2} ms, up to {rerouted} connectors re-routed", sum / 20.0);
    eprintln!("  idle update (no change): {idle_ms:.2} ms");

    assert!(rerouted < 40);
    if cfg!(debug_assertions) {
        assert!(worst < 500.0, "incremental re-route far too slow even for a debug build");
    } else {
        assert!(worst < 16.0, "incremental re-route exceeds one frame");
    }
}

#[test]
fn scene_provider_falls_back_to_transient() {
    // Not in the C++ suite: `points` serves cached routes and routes unknown connectors on the fly.
    let mut page = Page::default();
    let a = add_rect(&mut page, p(50.0, 50.0), (30.0, 20.0));
    let b = add_rect(&mut page, p(150.0, 50.0), (30.0, 20.0));
    let (ea, eb) = (perimeter_at(&page, a, p(65.0, 50.0)), perimeter_at(&page, b, p(135.0, 50.0)));
    let c = add_connector(&mut page, ea, eb);
    let mut cache = RouteCache::default();
    cache.update(&page);
    let routes: &dyn Fn(&Page, &diagcraft_model::Shape) -> Vec<Point> = &|pg, s| cache.points(pg, s);
    assert_eq!(routes(&page, page.shape(c).unwrap()), route_of(&cache, c));
    let mut preview = page.shape(c).unwrap().clone();
    preview.id = ShapeId::new();
    preview.ends[1] = free_at(p(100.0, 120.0));
    let r = routes(&page, &preview);
    assert!(r.len() >= 2 && axis_aligned(&r));
    assert!(near_pt(r[0], p(65.0, 50.0)) && near_pt(*r.last().unwrap(), p(100.0, 120.0)));
}

#[test]
fn route_cache_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<RouteCache>();
}
