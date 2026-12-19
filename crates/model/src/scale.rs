//! Drawing scale and units: a page drawn at 1:100 shows lengths a hundred times larger than on
//! paper, in the units the page chooses. Shapes are always stored in paper millimetres; the scale
//! only changes what the rulers and fields show, and how VSDX files store coordinates.

use kurbo::{Affine, Size};

use crate::Page;
use crate::group::transform_shape;

/// A length unit for showing drawing lengths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Unit {
    #[default]
    Millimetre,
    Centimetre,
    Metre,
    Inch,
    Foot,
}

impl Unit {
    /// Every unit, in the order offered.
    pub const ALL: [Unit; 5] = [Unit::Millimetre, Unit::Centimetre, Unit::Metre, Unit::Inch, Unit::Foot];

    /// Millimetres per unit.
    pub fn mm(self) -> f64 {
        match self {
            Unit::Millimetre => 1.0,
            Unit::Centimetre => 10.0,
            Unit::Metre => 1000.0,
            Unit::Inch => 25.4,
            Unit::Foot => 304.8,
        }
    }

    /// The symbol shown after numbers.
    pub fn symbol(self) -> &'static str {
        match self {
            Unit::Millimetre => "mm",
            Unit::Centimetre => "cm",
            Unit::Metre => "m",
            Unit::Inch => "in",
            Unit::Foot => "ft",
        }
    }

    /// The unit with symbol `s` (case ignored).
    pub fn from_symbol(s: &str) -> Option<Unit> {
        Unit::ALL.into_iter().find(|u| u.symbol().eq_ignore_ascii_case(s))
    }

    /// The VSDX unit code (the `U` attribute of a length cell).
    pub fn vsdx(self) -> &'static str {
        match self {
            Unit::Millimetre => "MM",
            Unit::Centimetre => "CM",
            Unit::Metre => "M",
            Unit::Inch => "IN",
            Unit::Foot => "FT",
        }
    }

    /// The unit of a VSDX unit code; inch and foot variants (`IN_F`, `FT_I`…) included.
    pub fn from_vsdx(code: &str) -> Option<Unit> {
        let code = code.to_ascii_uppercase();
        match code.as_str() {
            "MM" => Some(Unit::Millimetre),
            "CM" => Some(Unit::Centimetre),
            "M" => Some(Unit::Metre),
            c if c.starts_with("IN") => Some(Unit::Inch),
            c if c.starts_with("FT") || c == "F_I" => Some(Unit::Foot),
            _ => None,
        }
    }
}

impl Page {
    /// A paper length (mm) as a drawing length in the page's units.
    pub fn to_drawing(&self, mm: f64) -> f64 {
        mm * self.scale / self.units.mm()
    }

    /// A drawing length in the page's units as a paper length (mm).
    pub fn from_drawing(&self, v: f64) -> f64 {
        if self.scale > 0.0 { v * self.units.mm() / self.scale } else { v * self.units.mm() }
    }

    /// Whether the page shows anything but plain millimetres at 1:1.
    pub fn is_scaled(&self) -> bool {
        (self.scale - 1.0).abs() > 1e-12 || self.units != Unit::Millimetre
    }
}

/// Multiplies every position and size on the page by `factor` about the page origin (0, 0): the
/// page, its shapes, connector ends and waypoints. Line weights, text sizes and other paper lengths
/// stay. VSDX files store a scaled page this way, in drawing units.
pub fn scale_page(page: &mut Page, factor: f64) {
    if !(factor.is_finite() && factor > 0.0) || (factor - 1.0).abs() < 1e-12 {
        return;
    }
    let t = Affine::scale(factor);
    for s in &mut page.shapes {
        transform_shape(s, t);
    }
    page.size = Size::new(page.size.width * factor, page.size.height * factor);
    page.tile = Size::new(page.tile.width * factor, page.tile.height * factor);
    page.origin = t * page.origin;
}

#[cfg(test)]
mod tests {
    use kurbo::Point;

    use super::*;
    use crate::{Shape, ShapeKind};

    #[test]
    fn lengths_convert_both_ways() {
        let mut page = Page::new("p");
        page.scale = 100.0;
        page.units = Unit::Metre;
        assert!((page.to_drawing(10.0) - 1.0).abs() < 1e-12);
        assert!((page.from_drawing(1.0) - 10.0).abs() < 1e-12);
        assert!(page.is_scaled());
    }

    #[test]
    fn scaling_a_page_scales_shapes_not_line_weights() {
        let mut page = Page::new("p");
        let s = Shape::create(ShapeKind::Rectangle, Point::new(10.0, 20.0), Size::new(4.0, 6.0));
        let weight = s.line_weight();
        page.insert(s, None);
        scale_page(&mut page, 100.0);
        let s = &page.shapes[0];
        assert_eq!(s.pin(), Point::new(1000.0, 2000.0));
        assert_eq!(s.size(), Size::new(400.0, 600.0));
        assert_eq!(s.line_weight(), weight);
        assert_eq!(page.size, Size::new(29700.0, 21000.0));
    }

    #[test]
    fn unit_codes_read_back() {
        for u in Unit::ALL {
            assert_eq!(Unit::from_vsdx(u.vsdx()), Some(u));
            assert_eq!(Unit::from_symbol(u.symbol()), Some(u));
        }
        assert_eq!(Unit::from_vsdx("IN_F"), Some(Unit::Inch));
    }
}
