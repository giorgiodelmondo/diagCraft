//! Rectangle and polyline helpers with the Qt (`QRectF`, `QTransform`) semantics the C++ relied on.

use diagcraft_model::Shape;
use diagcraft_model::geom::{bounds_of, map_rect};
use diagcraft_model::kurbo::{Affine, Point, Rect, Size};

/// Whether `r` has zero width or height (Qt: a null rectangle never intersects or contains).
fn is_null(r: Rect) -> bool {
    r.x0 == r.x1 || r.y0 == r.y1
}

/// `QRectF::intersects`: open overlap; rectangles that only touch, or null ones, do not intersect.
pub(crate) fn intersects(a: Rect, b: Rect) -> bool {
    let (a, b) = (a.abs(), b.abs());
    if is_null(a) || is_null(b) {
        return false;
    }
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// `QRectF::contains(QPointF)`: edges included, null rectangles contain nothing.
pub(crate) fn contains(r: Rect, p: Point) -> bool {
    let r = r.abs();
    !is_null(r) && p.x >= r.x0 && p.x <= r.x1 && p.y >= r.y0 && p.y <= r.y1
}

/// Area of the overlap of `a` and `b` (mm^2), 0 when they do not overlap.
pub(crate) fn overlap_area(a: Rect, b: Rect) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    let w = a.x1.min(b.x1) - a.x0.max(b.x0);
    let h = a.y1.min(b.y1) - a.y0.max(b.y0);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// `r` grown by `dx` left and right and `dy` up and down.
pub(crate) fn grown(r: Rect, dx: f64, dy: f64) -> Rect {
    Rect::new(r.x0 - dx, r.y0 - dy, r.x1 + dx, r.y1 + dy)
}

/// Length of segment p0-p1 inside the axis-aligned rectangle `r` (Liang-Barsky clipping).
fn clipped_length(r: Rect, p0: Point, p1: Point) -> f64 {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let (dx, dy) = (p1.x - p0.x, p1.y - p0.y);
    let p = [-dx, dx, -dy, dy];
    let q = [p0.x - r.x0, r.x1 - p0.x, p0.y - r.y0, r.y1 - p0.y];
    for (pi, qi) in p.into_iter().zip(q) {
        if pi.abs() < 1e-12 {
            if qi < 0.0 {
                return 0.0;
            }
            continue;
        }
        let t = qi / pi;
        if pi < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return 0.0;
        }
    }
    (t1 - t0) * dx.hypot(dy)
}

/// Length of the polyline `poly` inside `r`.
pub(crate) fn polyline_length_in(r: Rect, poly: &[Point]) -> f64 {
    if poly.len() < 2 {
        return 0.0;
    }
    let Some(bounds) = bounds_of(poly.iter().copied()) else { return 0.0 };
    if !intersects(grown(bounds, 0.01, 0.01), r) {
        return 0.0;
    }
    let r = r.abs();
    poly.windows(2).map(|w| clipped_length(r, w[0], w[1])).sum()
}

/// Scale of the current size over the geometry reference size (1 when either is degenerate).
pub(crate) fn ref_scale(s: &Shape) -> Size {
    let size = s.size();
    let reference = if s.ref_size.width <= 0.0 || s.ref_size.height <= 0.0 { size } else { s.ref_size };
    if reference.width <= 0.0 || reference.height <= 0.0 {
        return Size::new(1.0, 1.0);
    }
    Size::new(size.width / reference.width, size.height / reference.height)
}

/// Page bounding box of a `size` box centred at `c`, rotated by `angle_deg` about its centre.
pub(crate) fn rotated_box(c: Point, size: Size, angle_deg: f64) -> Rect {
    let local = Rect::from_center_size(Point::ZERO, size);
    let mut t = Affine::translate(c.to_vec2());
    if angle_deg != 0.0 {
        t *= Affine::rotate(angle_deg.to_radians());
    }
    map_rect(t, local)
}

/// The inverse of `a`; the identity when `a` is not invertible (as `QTransform::inverted`).
pub(crate) fn inverse(a: Affine) -> Affine {
    if a.determinant().abs() <= 1e-12 { Affine::IDENTITY } else { a.inverse() }
}

/// Rounds `v` to `decimals` decimal places.
pub(crate) fn round_to(v: f64, decimals: i32) -> f64 {
    let k = 10f64.powi(decimals);
    (v * k).round() / k
}
