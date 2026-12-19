//! Snap to shapes (a dynamic grid): a moved selection's edges and centre line up with those of the
//! other shapes on the page, and the lines they meet on are shown while the move lasts.

use diagcraft_model::group::{is_descendant_of, shapes_bounds};
use diagcraft_model::kurbo::{Line, Point, Rect, Vec2};
use diagcraft_model::{Page, Shape, ShapeId};

/// How close, in device points, an edge or centre must come to another's to snap to it.
pub const SNAP_POINTS: f64 = 6.0;

/// The lines a moved box may line up with: on each axis, the edges and centres of the other shapes,
/// each with its shape's bounds (where the guide runs to).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Targets {
    xs: Vec<(f64, Rect)>,
    ys: Vec<(f64, Rect)>,
}

impl Targets {
    /// The targets on `page` for moving `moving`: every other shape that is no connector, no member
    /// of a group outside `entered` and no part of what moves.
    pub fn of(page: &Page, moving: &[ShapeId], entered: Option<ShapeId>) -> Targets {
        let mut out = Targets::default();
        let moves = |s: &Shape| moving.iter().any(|m| *m == s.id || is_descendant_of(page, s.id, *m));
        for s in page.shapes.iter().filter(|s| !s.is_connector() && s.parent_group_id() == entered && !moves(s)) {
            let Some(b) = shapes_bounds(page, &[s.id]) else { continue };
            out.xs.extend([b.x0, b.center().x, b.x1].map(|x| (x, b)));
            out.ys.extend([b.y0, b.center().y, b.y1].map(|y| (y, b)));
        }
        out
    }

    /// How far to shift `moved` so that an edge or the centre meets a target within `tolerance` on
    /// each axis, and the guides it then meets on.
    pub fn snap(&self, moved: Rect, tolerance: f64) -> (Vec2, Vec<Line>) {
        let nearest = |lines: [f64; 3], targets: &[(f64, Rect)]| {
            lines
                .iter()
                .flat_map(|m| targets.iter().map(move |(t, _)| t - m))
                .filter(|d| d.abs() <= tolerance)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                .unwrap_or(0.0)
        };
        let shift = Vec2::new(
            nearest([moved.x0, moved.center().x, moved.x1], &self.xs),
            nearest([moved.y0, moved.center().y, moved.y1], &self.ys),
        );
        let r = moved + shift;
        let on = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let mut guides = Vec::new();
        if shift.x != 0.0 || self.xs.iter().any(|(t, _)| [r.x0, r.center().x, r.x1].iter().any(|m| on(*m, *t))) {
            for x in [r.x0, r.center().x, r.x1] {
                for (_, b) in self.xs.iter().filter(|(t, _)| on(*t, x)) {
                    guides.push(Line::new(Point::new(x, r.y0.min(b.y0)), Point::new(x, r.y1.max(b.y1))));
                }
            }
        }
        if shift.y != 0.0 || self.ys.iter().any(|(t, _)| [r.y0, r.center().y, r.y1].iter().any(|m| on(*m, *t))) {
            for y in [r.y0, r.center().y, r.y1] {
                for (_, b) in self.ys.iter().filter(|(t, _)| on(*t, y)) {
                    guides.push(Line::new(Point::new(r.x0.min(b.x0), y), Point::new(r.x1.max(b.x1), y)));
                }
            }
        }
        (shift, guides)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_the_nearest_edge_or_centre() {
        let other = Rect::new(100.0, 0.0, 120.0, 20.0);
        let t = Targets {
            xs: [other.x0, other.center().x, other.x1].map(|x| (x, other)).to_vec(),
            ys: [other.y0, other.center().y, other.y1].map(|y| (y, other)).to_vec(),
        };
        // the moved box's left edge is 1 mm right of the other's left edge, its top 50 mm below
        let (shift, guides) = t.snap(Rect::new(101.0, 50.0, 111.0, 60.0), 2.0);
        assert_eq!(shift, Vec2::new(-1.0, 0.0));
        assert_eq!(guides, vec![Line::new(Point::new(100.0, 0.0), Point::new(100.0, 60.0))]);
        // nothing near
        assert_eq!(t.snap(Rect::new(30.0, 50.0, 40.0, 60.0), 2.0), (Vec2::ZERO, Vec::new()));
    }
}
