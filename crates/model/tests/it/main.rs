//! Model tests, ported from lDiagrams tests/test_core.cpp (the parts that need no undo stack).

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

mod core;
mod data;
mod drawing;
mod group;
mod protection;

use diagcraft_model::kurbo::{Point, Vec2};

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

pub fn near_pt(a: Point, b: Point, eps: f64) -> bool {
    (a - b).hypot() < eps
}

pub fn near_vec(a: Vec2, b: Vec2) -> bool {
    (a - b).hypot() < 1e-3
}

pub fn t_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 1.0;
    d.min(1.0 - d)
}
