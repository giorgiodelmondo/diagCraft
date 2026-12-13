//! Line patterns and arrow heads, ported from lDiagrams core/LineStyle. Shared by the canvas and
//! the exporters so screen, image, PDF and print look the same.

use crate::{Cap, Join, Prim, Stroke};
use diagcraft_model::Color;
use diagcraft_model::kurbo::{BezPath, Circle, Point, Shape as _};

/// The dash pattern of a `LinePattern` value, in multiples of the line width (as Qt dashes):
/// 0 none, 1 solid, 2 dash, 3 dot, 4 dash-dot, 5 dash-dot-dot, 6 long dash; others solid.
pub fn dash_pattern(pattern: i32) -> &'static [f64] {
    match pattern {
        2 => &[4.0, 3.0],
        3 => &[1.0, 2.0],
        4 => &[4.0, 2.0, 1.0, 2.0],
        5 => &[4.0, 2.0, 1.0, 2.0, 1.0, 2.0],
        6 => &[8.0, 3.0],
        _ => &[],
    }
}

/// A line pattern offered in the UI: `LinePattern`'s value and its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinePattern {
    pub index: i32,
    pub name: &'static str,
}

/// The line patterns offered in the UI, in menu order: none, solid, then the dashes of
/// [`dash_pattern`].
pub const LINE_PATTERNS: [LinePattern; 7] = [
    LinePattern { index: 0, name: "None" },
    LinePattern { index: 1, name: "Solid" },
    LinePattern { index: 2, name: "Dashed" },
    LinePattern { index: 3, name: "Dotted" },
    LinePattern { index: 4, name: "Dash dot" },
    LinePattern { index: 5, name: "Dash dot dot" },
    LinePattern { index: 6, name: "Long dash" },
];

/// An arrow head offered in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrowStyle {
    pub index: i32,
    pub name: &'static str,
}

/// The arrow heads offered in the UI, in menu order.
pub const ARROW_STYLES: [ArrowStyle; 9] = [
    ArrowStyle { index: 0, name: "None" },
    ArrowStyle { index: 1, name: "Filled triangle" },
    ArrowStyle { index: 5, name: "Wide filled triangle" },
    ArrowStyle { index: 2, name: "Open arrow" },
    ArrowStyle { index: 3, name: "Open triangle" },
    ArrowStyle { index: 20, name: "Filled circle" },
    ArrowStyle { index: 10, name: "Open circle" },
    ArrowStyle { index: 22, name: "Filled diamond" },
    ArrowStyle { index: 23, name: "Open diamond" },
];

/// The length of an arrow head for a line of `weight` mm.
pub fn arrow_size(weight: f64) -> f64 {
    (weight * 8.0).max(2.5)
}

fn polygon(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    for (i, pt) in points.iter().enumerate() {
        if i == 0 {
            p.move_to(*pt);
        } else {
            p.line_to(*pt);
        }
    }
    p.close_path();
    p
}

/// The primitives of arrow head `style` at `to`, pointing from `from` to `to`. Open heads are filled
/// with `background` so the line does not show through. Style 0 or a zero-length direction: none.
pub fn arrow_head(style: i32, from: Point, to: Point, color: Color, weight: f64, background: Color) -> Vec<Prim> {
    let d = to - from;
    let len = d.hypot();
    if style == 0 || len < 1e-9 {
        return Vec::new();
    }
    let dir = d / len;
    let n = dir.turn_90();
    let size = arrow_size(weight);
    let base = to - dir * size;
    let outline = |path: BezPath, cap: Cap| Prim::Stroke {
        path,
        stroke: Stroke { color, width: weight.max(0.15), dash: &[], join: Join::Miter, cap },
    };
    let fill = |path: BezPath, color: Color| Prim::Fill { path, color };
    match style {
        2 => {
            let mut v = BezPath::new();
            v.move_to(base + n * size * 0.4);
            v.line_to(to);
            v.line_to(base - n * size * 0.4);
            vec![outline(v, Cap::Round)]
        }
        3 => {
            let tri = polygon(&[to, base + n * size * 0.35, base - n * size * 0.35]);
            vec![fill(tri.clone(), background), outline(tri, Cap::Flat)]
        }
        10 | 20 => {
            let r = size * 0.32;
            let circle = Circle::new(to - dir * r, r).to_path(1e-3);
            if style == 10 {
                vec![fill(circle.clone(), background), outline(circle, Cap::Flat)]
            } else {
                vec![fill(circle, color)]
            }
        }
        22 | 23 => {
            let mid = to - dir * size * 0.5;
            let diamond = polygon(&[to, mid + n * size * 0.3, to - dir * size, mid - n * size * 0.3]);
            if style == 23 {
                vec![fill(diamond.clone(), background), outline(diamond, Cap::Flat)]
            } else {
                vec![fill(diamond, color)]
            }
        }
        5 => vec![fill(polygon(&[to, base + n * size * 0.55, base - n * size * 0.55]), color)],
        _ => vec![fill(polygon(&[to, base + n * size * 0.35, base - n * size * 0.35]), color)],
    }
}
