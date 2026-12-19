//! Fill patterns: the `FillPattern` cell. 0 is no fill, 1 a solid fill, 2 to 24 lines, grids and
//! dots in the fill colour over [`names::FILL_BKGND`](crate::names::FILL_BKGND), 25 to 40 the
//! two-colour gradients of older drawings.

/// What a hatched fill draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HatchKind {
    /// Parallel lines.
    Lines,
    /// Two sets of lines at right angles.
    Cross,
    /// A square grid of dots.
    Dots,
}

/// One fill pattern: its `FillPattern` number, its name, what it draws, the angle of its lines
/// (degrees clockwise on screen from left-to-right) and their spacing (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillPattern {
    pub index: i32,
    pub name: &'static str,
    pub kind: HatchKind,
    pub angle_deg: f64,
    pub spacing: f64,
}

const fn p(index: i32, name: &'static str, kind: HatchKind, angle_deg: f64, spacing: f64) -> FillPattern {
    FillPattern { index, name, kind, angle_deg, spacing }
}

use HatchKind::{Cross, Dots, Lines};

/// The hatched fill patterns, 2 to 24.
pub const FILL_PATTERNS: [FillPattern; 23] = [
    p(2, "Fine Dots", Dots, 0.0, 1.0),
    p(3, "Horizontal Lines", Lines, 0.0, 1.5),
    p(4, "Vertical Lines", Lines, 90.0, 1.5),
    p(5, "Diagonal Lines", Lines, -45.0, 1.5),
    p(6, "Reverse Diagonal Lines", Lines, 45.0, 1.5),
    p(7, "Grid", Cross, 0.0, 1.5),
    p(8, "Diagonal Grid", Cross, 45.0, 1.5),
    p(9, "Wide Horizontal Lines", Lines, 0.0, 3.0),
    p(10, "Wide Vertical Lines", Lines, 90.0, 3.0),
    p(11, "Wide Diagonal Lines", Lines, -45.0, 3.0),
    p(12, "Wide Reverse Diagonal Lines", Lines, 45.0, 3.0),
    p(13, "Wide Grid", Cross, 0.0, 3.0),
    p(14, "Wide Diagonal Grid", Cross, 45.0, 3.0),
    p(15, "Dots", Dots, 0.0, 2.0),
    p(16, "Sparse Dots", Dots, 0.0, 3.0),
    p(17, "Dense Horizontal Lines", Lines, 0.0, 0.8),
    p(18, "Dense Vertical Lines", Lines, 90.0, 0.8),
    p(19, "Dense Diagonal Lines", Lines, -45.0, 0.8),
    p(20, "Dense Reverse Diagonal Lines", Lines, 45.0, 0.8),
    p(21, "Dense Grid", Cross, 0.0, 0.8),
    p(22, "Dense Diagonal Grid", Cross, 45.0, 0.8),
    p(23, "Sparse Horizontal Lines", Lines, 0.0, 6.0),
    p(24, "Sparse Vertical Lines", Lines, 90.0, 6.0),
];

/// The hatched pattern numbered `index`, if it is one.
pub fn fill_pattern(index: i32) -> Option<&'static FillPattern> {
    FILL_PATTERNS.iter().find(|p| p.index == index)
}

/// The gradient of an older drawing's pattern 25 to 40: its angle and whether it is radial.
pub fn legacy_gradient(index: i32) -> Option<(f64, bool)> {
    match index {
        25..=32 => Some(([0.0, 180.0, 90.0, 270.0, 45.0, 135.0, 225.0, 315.0][(index - 25) as usize], false)),
        33..=40 => Some((0.0, true)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Shape, ShapeKind, names};

    #[test]
    fn patterns_are_numbered_2_to_24() {
        let numbers: Vec<i32> = FILL_PATTERNS.iter().map(|p| p.index).collect();
        assert_eq!(numbers, (2..=24).collect::<Vec<_>>());
        assert!(fill_pattern(1).is_none() && fill_pattern(25).is_none());
    }

    #[test]
    fn a_shape_draws_its_pattern_gradient_or_solid_fill() {
        let mut s = Shape::new(ShapeKind::Rectangle);
        assert!(s.fill_hatch().is_none() && s.fill_gradient().is_none());
        s.set_value(names::FILL_PATTERN, 7);
        s.set_value(names::FILL_FOREGND, "#ff0000");
        s.set_value(names::FILL_BKGND, "#00ff00");
        let h = s.fill_hatch().unwrap();
        assert_eq!((h.pattern.name, h.color, h.background), ("Grid", Color::rgb(255, 0, 0), Color::rgb(0, 255, 0)));
        // a gradient turned on wins
        s.set_value(names::FILL_GRADIENT, 1);
        assert!(s.fill_hatch().is_none() && s.fill_gradient().is_some());
        // older drawings' gradient patterns
        s.set_value(names::FILL_GRADIENT, 0);
        s.set_value(names::FILL_PATTERN, 26);
        let g = s.fill_gradient().unwrap();
        assert_eq!((g.angle_deg, g.radial, g.to), (180.0, false, Color::rgb(0, 255, 0)));
        s.set_value(names::FILL_PATTERN, 36);
        assert!(s.fill_gradient().unwrap().radial && s.fill_hatch().is_none());
    }
}
