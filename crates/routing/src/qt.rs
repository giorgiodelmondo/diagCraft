//! `QRectF` semantics the C++ router relies on, kept so that search windows, corridors and
//! crossing filters behave identically: a rectangle with zero width and height is "null" and
//! vanishes in unions, and `intersects` needs an overlap of positive area.

use diagcraft_model::kurbo::{Point, Rect};

/// `QRectF::isNull`: zero width and zero height.
pub(crate) fn is_null(r: Rect) -> bool {
    r.width() == 0.0 && r.height() == 0.0
}

/// `QRectF::united`: a null operand yields the other one.
pub(crate) fn united(a: Rect, b: Rect) -> Rect {
    if is_null(a) {
        return b;
    }
    if is_null(b) {
        return a;
    }
    Rect::new(a.x0.min(b.x0), a.y0.min(b.y0), a.x1.max(b.x1), a.y1.max(b.y1))
}

/// `QRectF::intersects`: false when either rectangle has zero width or height, else a strict
/// overlap test.
pub(crate) fn intersects(a: Rect, b: Rect) -> bool {
    let (a, b) = (a.abs(), b.abs());
    if a.x0 == a.x1 || b.x0 == b.x1 || a.y0 == a.y1 || b.y0 == b.y1 {
        return false;
    }
    !(a.x0 >= b.x1 || b.x0 >= a.x1 || a.y0 >= b.y1 || b.y0 >= a.y1)
}

/// `QRectF(p, QSizeF(0, 0))`.
pub(crate) fn point_rect(p: Point) -> Rect {
    Rect::from_points(p, p)
}

/// `QPolygonF::boundingRect`: the null rectangle for no points.
pub(crate) fn bounding_rect(points: &[Point]) -> Rect {
    diagcraft_model::geom::bounds_of(points.iter().copied()).unwrap_or(Rect::ZERO)
}

/// `QRectF::adjusted(-d, -d, d, d)`.
pub(crate) fn inflate(r: Rect, d: f64) -> Rect {
    Rect::new(r.x0 - d, r.y0 - d, r.x1 + d, r.y1 + d)
}
