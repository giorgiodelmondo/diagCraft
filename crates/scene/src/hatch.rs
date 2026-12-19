//! Hatched fills: the background, then the pattern's lines or dots cut to the fill path (even-odd),
//! as ordinary fills and strokes every renderer draws. Patterns sit on the page's grid, so the
//! hatching of shapes side by side lines up.

use crate::{Cap, Join, Prim, Stroke};
use diagcraft_model::FillHatch;
use diagcraft_model::kurbo::{self, BezPath, Circle, PathEl, Point, Rect, Shape as _, Vec2};
use diagcraft_model::patterns::HatchKind;

/// At most this many lines in one direction, or dots, per shape: finer patterns over larger
/// shapes are spread out.
const MAX_LINES: f64 = 4000.0;
const MAX_DOTS: f64 = 20000.0;
/// How closely curves are followed, mm.
const TOLERANCE: f64 = 0.02;

/// What a hatched fill of `path` draws.
pub fn prims(path: &BezPath, h: &FillHatch) -> Vec<Prim> {
    let mut out = Vec::new();
    if h.background.a > 0 {
        out.push(Prim::Fill { path: path.clone(), color: h.background });
    }
    let edges = edges(path);
    let bb = path.bounding_box();
    if edges.is_empty() || h.color.a == 0 || bb.area() <= 0.0 {
        return out;
    }
    let p = h.pattern;
    match p.kind {
        HatchKind::Dots => {
            let sp = p.spacing * (bb.area() / (p.spacing * p.spacing) / MAX_DOTS).sqrt().max(1.0);
            let r = (p.spacing * 0.18).max(0.12);
            let mut dots = BezPath::new();
            for y in ((bb.y0 / sp).ceil() as i64)..=((bb.y1 / sp).floor() as i64) {
                for x in ((bb.x0 / sp).ceil() as i64)..=((bb.x1 / sp).floor() as i64) {
                    let at = Point::new(x as f64 * sp, y as f64 * sp);
                    // whole dots only: none sticks out over the outline
                    let fits = [(0.0, 0.0), (r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)]
                        .iter()
                        .all(|&(dx, dy)| inside(&edges, at + Vec2::new(dx, dy)));
                    if fits {
                        dots.extend(Circle::new(at, r).path_elements(TOLERANCE));
                    }
                }
            }
            if !dots.elements().is_empty() {
                out.push(Prim::Fill { path: dots, color: h.color });
            }
        }
        HatchKind::Lines | HatchKind::Cross => {
            let mut lines = BezPath::new();
            hatch(&edges, bb, p.angle_deg, p.spacing, &mut lines);
            if p.kind == HatchKind::Cross {
                hatch(&edges, bb, p.angle_deg + 90.0, p.spacing, &mut lines);
            }
            if !lines.elements().is_empty() {
                let width = (p.spacing * 0.12).clamp(0.1, 0.35);
                let stroke = Stroke { color: h.color, width, dash: &[], join: Join::Miter, cap: Cap::Flat };
                out.push(Prim::Stroke { path: lines, stroke });
            }
        }
    }
    out
}

/// The straight edges of `path` flattened, each subpath closed.
fn edges(path: &BezPath) -> Vec<(Vec2, Vec2)> {
    let mut edges = Vec::new();
    let (mut start, mut last) = (None::<Vec2>, Vec2::ZERO);
    let close = |edges: &mut Vec<(Vec2, Vec2)>, start: Option<Vec2>, last: Vec2| {
        if let Some(s) = start
            && s != last
        {
            edges.push((last, s));
        }
    };
    kurbo::flatten(path, TOLERANCE, |el| match el {
        PathEl::MoveTo(p) => {
            close(&mut edges, start, last);
            start = Some(p.to_vec2());
            last = p.to_vec2();
        }
        PathEl::LineTo(p) => {
            edges.push((last, p.to_vec2()));
            last = p.to_vec2();
        }
        PathEl::ClosePath => {
            close(&mut edges, start, last);
            if let Some(s) = start {
                last = s;
            }
        }
        _ => {}
    });
    close(&mut edges, start, last);
    edges
}

/// Whether `p` is inside the edges, even-odd.
fn inside(edges: &[(Vec2, Vec2)], p: Point) -> bool {
    let mut odd = false;
    for &(a, b) in edges {
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if x > p.x {
                odd = !odd;
            }
        }
    }
    odd
}

/// Adds the lines at `angle_deg`, `spacing` apart, that lie inside the edges.
fn hatch(edges: &[(Vec2, Vec2)], bb: Rect, angle_deg: f64, spacing: f64, out: &mut BezPath) {
    let a = angle_deg.to_radians();
    let (d, n) = (Vec2::new(a.cos(), a.sin()), Vec2::new(-a.sin(), a.cos()));
    let corners = [(bb.x0, bb.y0), (bb.x1, bb.y0), (bb.x0, bb.y1), (bb.x1, bb.y1)].map(|(x, y)| Vec2::new(x, y).dot(n));
    let lo = corners.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = corners.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let sp = spacing * ((hi - lo) / spacing / MAX_LINES).max(1.0);
    let mut cuts: Vec<f64> = Vec::new();
    for k in ((lo / sp).ceil() as i64)..=((hi / sp).floor() as i64) {
        let c = k as f64 * sp;
        cuts.clear();
        for &(p, q) in edges {
            let (hp, hq) = (p.dot(n) - c, q.dot(n) - c);
            if (hp < 0.0) != (hq < 0.0) {
                let at = p + (q - p) * (hp / (hp - hq));
                cuts.push(at.dot(d));
            }
        }
        cuts.sort_by(f64::total_cmp);
        for &[from, to] in cuts.as_chunks::<2>().0 {
            out.move_to((n * c + d * from).to_point());
            out.line_to((n * c + d * to).to_point());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diagcraft_model::Color;
    use diagcraft_model::patterns::fill_pattern;

    fn hatch_of(index: i32) -> FillHatch {
        FillHatch { pattern: *fill_pattern(index).unwrap(), color: Color::BLACK, background: Color::WHITE }
    }

    #[test]
    fn horizontal_lines_fill_a_square_and_stay_inside() {
        let square = Rect::new(0.0, 0.0, 15.0, 15.0).to_path(0.1);
        let prims = prims(&square, &hatch_of(3)); // 1.5 mm apart
        assert_eq!(prims.len(), 2);
        let Prim::Stroke { path, .. } = &prims[1] else { panic!("{prims:?}") };
        let moves = path.elements().iter().filter(|e| matches!(e, PathEl::MoveTo(_))).count();
        assert_eq!(moves, 10); // y = 1.5 … 15: a line along an edge counts on one side only
        assert!(path.bounding_box().inflate(-1e-9, -1e-9).width() <= 15.0);
    }

    #[test]
    fn a_ring_is_hatched_around_its_hole() {
        let mut ring = Circle::new((10.0, 10.0), 8.0).to_path(0.01);
        ring.extend(Circle::new((10.0, 10.0), 4.0).path_elements(0.01));
        let prims = prims(&ring, &hatch_of(4));
        let Prim::Stroke { path, .. } = &prims[1] else { panic!() };
        // the vertical line through the centre is cut in two by the hole
        let at_centre =
            path.elements().iter().filter(|e| matches!(e, PathEl::MoveTo(p) if (p.x - 10.5).abs() < 1e-6)).count();
        assert_eq!(at_centre, 2);
    }

    #[test]
    fn dots_only_inside() {
        let tri = BezPath::from_vec(vec![
            PathEl::MoveTo((0.0, 0.0).into()),
            PathEl::LineTo((20.0, 0.0).into()),
            PathEl::LineTo((0.0, 20.0).into()),
            PathEl::ClosePath,
        ]);
        let prims = prims(&tri, &hatch_of(15));
        let Prim::Fill { path, color } = &prims[1] else { panic!() };
        assert_eq!(*color, Color::BLACK);
        assert!(path.bounding_box().x1 < 20.0 && path.bounding_box().y1 < 20.0);
        // a huge shape spreads its dots out
        let big = Rect::new(0.0, 0.0, 2000.0, 2000.0).to_path(0.1);
        let Prim::Fill { path, .. } = &super::prims(&big, &hatch_of(2))[1] else { panic!() };
        let dots = path.elements().iter().filter(|e| matches!(e, PathEl::MoveTo(_))).count();
        assert!(dots as f64 <= MAX_DOTS * 1.1, "{dots}");
    }
}
