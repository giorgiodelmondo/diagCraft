//! diagcraft-engine integration tests (ported from lDiagrams test_core and test_edit).

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

mod autoconnect;
mod commands;
mod connect;
mod controls;
mod datalink;
mod edit;
mod editor;
mod ops;
mod protection;
mod session;
mod transform;
mod vertex;
mod wave;

use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{GlueMode, Page, Shape, ShapeId, ShapeKind};

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3
}

pub fn near_pt(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

pub fn add_rect(page: &mut Page, pin: (f64, f64), size: (f64, f64)) -> ShapeId {
    page.insert(Shape::create(ShapeKind::Rectangle, Point::new(pin.0, pin.1), Size::new(size.0, size.1)), None)
}

pub fn add_connector(page: &mut Page, a: ShapeId, b: ShapeId) -> ShapeId {
    let mut c = Shape::create(ShapeKind::Connector, Point::ZERO, Size::ZERO);
    for (end, target) in c.ends.iter_mut().zip([a, b]) {
        end.mode = GlueMode::Dynamic;
        end.target = Some(target);
    }
    page.insert(c, None)
}
