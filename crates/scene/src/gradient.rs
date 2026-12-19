//! Gradient fills: a linear or radial ramp between two colours over a shape's box.

use diagcraft_model::kurbo::{Point, Vec2};
use diagcraft_model::{Color, Shape};

/// Where a gradient runs, in page millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientKind {
    /// From `start` (colour `from`) to `end` (colour `to`); constant across.
    Linear { start: Point, end: Point },
    /// From `center` (colour `from`) to the circle of `radius` (colour `to`).
    Radial { center: Point, radius: f64 },
}

/// A two-colour gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    pub from: Color,
    pub to: Color,
}

impl Gradient {
    /// The gradient of a shape's fill over its box, turning with the shape; `None` without one.
    pub fn of(s: &Shape) -> Option<Gradient> {
        let g = s.fill_gradient()?;
        let r = s.local_rect();
        let turn = s.rotation();
        let c = r.center();
        let kind = if g.radial {
            GradientKind::Radial { center: turn * c, radius: (r.width().max(r.height()) / 2.0).max(1e-6) }
        } else {
            let a = g.angle_deg.to_radians();
            let d = Vec2::new(a.cos(), a.sin());
            let half = (r.width() / 2.0 * a.cos()).abs() + (r.height() / 2.0 * a.sin()).abs();
            GradientKind::Linear { start: turn * (c - d * half), end: turn * (c + d * half) }
        };
        Some(Gradient { kind, from: g.from, to: g.to })
    }

    /// How far along the gradient `p` lies, 0 to 1.
    pub fn t(&self, p: Point) -> f64 {
        let t = match self.kind {
            GradientKind::Linear { start, end } => {
                let d = end - start;
                let l2 = d.hypot2();
                if l2 < 1e-12 { 0.0 } else { (p - start).dot(d) / l2 }
            }
            GradientKind::Radial { center, radius } => (p - center).hypot() / radius,
        };
        t.clamp(0.0, 1.0)
    }

    /// The colour at `t` (0 to 1).
    pub fn color_at(&self, t: f64) -> Color {
        let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round().clamp(0.0, 255.0) as u8;
        Color {
            r: mix(self.from.r, self.to.r),
            g: mix(self.from.g, self.to.g),
            b: mix(self.from.b, self.to.b),
            a: mix(self.from.a, self.to.a),
        }
    }

    /// The colour at `p`.
    pub fn at(&self, p: Point) -> Color {
        self.color_at(self.t(p))
    }

    /// A colour standing for the whole gradient (its middle), where a ramp cannot be drawn.
    pub fn middle(&self) -> Color {
        self.color_at(0.5)
    }
}

#[cfg(test)]
mod tests {
    use diagcraft_model::kurbo::Size;
    use diagcraft_model::{ShapeKind, names};

    use super::*;

    #[test]
    fn a_linear_gradient_spans_the_box() {
        let mut s = Shape::create(ShapeKind::Rectangle, Point::new(50.0, 50.0), Size::new(40.0, 20.0));
        s.set_value(names::FILL_FOREGND, "#000000");
        s.set_value(names::FILL_BKGND, "#ffffff");
        s.set_value(names::FILL_GRADIENT, 1);
        s.set_value(names::FILL_GRADIENT_ANGLE, 0.0);
        let g = Gradient::of(&s).unwrap();
        assert_eq!(g.at(Point::new(30.0, 50.0)), Color::rgb(0, 0, 0));
        assert_eq!(g.at(Point::new(70.0, 50.0)), Color::rgb(255, 255, 255));
        assert_eq!(g.at(Point::new(50.0, 41.0)).r, 128);
        // top to bottom by default
        s.remove_cell(names::FILL_GRADIENT_ANGLE);
        let g = Gradient::of(&s).unwrap();
        assert_eq!(g.at(Point::new(50.0, 40.0)), Color::rgb(0, 0, 0));
        assert_eq!(g.at(Point::new(50.0, 60.0)), Color::rgb(255, 255, 255));
    }

    #[test]
    fn a_radial_gradient_starts_at_the_centre() {
        let mut s = Shape::create(ShapeKind::Ellipse, Point::new(10.0, 10.0), Size::new(20.0, 20.0));
        s.set_value(names::FILL_GRADIENT, 1);
        s.set_value(names::FILL_GRADIENT_DIR, 1);
        s.set_value(names::FILL_FOREGND, "#ff0000");
        let g = Gradient::of(&s).unwrap();
        assert_eq!(g.at(Point::new(10.0, 10.0)), Color::rgb(255, 0, 0));
        assert!(Gradient::of(&Shape::create(ShapeKind::Ellipse, Point::ZERO, Size::new(1.0, 1.0))).is_none());
    }
}
