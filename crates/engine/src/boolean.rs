//! Shape operations on the areas of the selected shapes: Union, Combine, Fragment, Intersect and
//! Subtract. The sources are replaced by drawn (Path) shapes that carry the format of the shape
//! each piece comes from.

use craft::geom::{FillRule, PathData};
use craft::pathops::{PathfinderOp, Shape as Piece, pathfinder};
use diagcraft_model::kurbo::{BezPath, PathEl, Point, Shape as _};
use diagcraft_model::{GeomRowType, GeometryRow, GeometrySection, Page, Shape, ShapeId, ShapeKind, names};

use crate::edit;

/// A shape operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeOp {
    /// One shape covering every source.
    Union,
    /// One shape covering the area covered by an odd number of sources: overlaps become holes.
    Combine,
    /// Every non-overlapping piece of the sources as a shape of its own.
    Fragment,
    /// One shape covering only the area every source covers.
    Intersect,
    /// The back-most source minus every source in front of it.
    Subtract,
}

impl ShapeOp {
    /// The undo label.
    pub fn label(self) -> &'static str {
        match self {
            ShapeOp::Union => "Union",
            ShapeOp::Combine => "Combine",
            ShapeOp::Fragment => "Fragment",
            ShapeOp::Intersect => "Intersect",
            ShapeOp::Subtract => "Subtract",
        }
    }

    fn pathfinder(self) -> PathfinderOp {
        match self {
            ShapeOp::Union => PathfinderOp::Unite,
            ShapeOp::Combine => PathfinderOp::Exclude,
            ShapeOp::Fragment => PathfinderOp::Divide,
            ShapeOp::Intersect => PathfinderOp::Intersect,
            ShapeOp::Subtract => PathfinderOp::MinusFront,
        }
    }
}

/// The cells a piece takes from the shape it comes from.
const KEPT_CELLS: [&str; 8] = [
    names::FILL_TRANS,
    names::LINE_TRANS,
    names::SHADOW_PATTERN,
    names::SHADOW_COLOR,
    names::SHADOW_TRANS,
    names::SHADOW_OFFSET_X,
    names::SHADOW_OFFSET_Y,
    names::LAYER_MEMBER,
];

/// The area of a shape in page coordinates; empty for connectors, groups, lines and shapes
/// inside groups.
fn area(s: &Shape) -> BezPath {
    if s.is_connector() || s.is_group() || s.parent_group_id().is_some() {
        return BezPath::new();
    }
    s.draw_paths().fill
}

/// The shapes among `ids` that take part, back to front, with their areas.
fn operands(page: &Page, ids: &[ShapeId]) -> Vec<(ShapeId, BezPath)> {
    page.shapes
        .iter()
        .filter(|s| ids.contains(&s.id))
        .map(|s| (s.id, area(s)))
        .filter(|(_, a)| !a.elements().is_empty() && a.bounding_box().area() > 1e-9)
        .collect()
}

/// Whether the shape operations apply to `ids`: at least two of them have an area.
pub fn can_operate(page: &Page, ids: &[ShapeId]) -> bool {
    operands(page, ids).len() >= 2
}

/// Runs `op` on the shapes among `ids` that have an area and replaces them by the result, on top
/// of the page. Returns the new shapes; empty (and the page untouched) when fewer than two shapes
/// take part.
pub fn shape_op(page: &mut Page, ids: &[ShapeId], op: ShapeOp) -> Vec<ShapeId> {
    let sources = operands(page, ids);
    if sources.len() < 2 {
        return Vec::new();
    }
    let pieces: Vec<Piece> = sources
        .iter()
        .enumerate()
        .map(|(i, (_, a))| Piece::new(PathData::from_bezpath(a), FillRule::EvenOdd, i as u64))
        .collect();
    let mut made = Vec::new();
    let mut from_ids = Vec::new();
    for piece in pathfinder(op.pathfinder(), &pieces) {
        let Some(&(source, _)) = usize::try_from(piece.key).ok().and_then(|k| sources.get(k)) else { continue };
        let Some(from) = page.shape(source) else { continue };
        if let Some(s) = path_shape(&piece.path.to_bezpath(), from) {
            made.push(s);
            from_ids.push(source);
        }
    }
    // One result keeps the text of the shape it takes its format from.
    if let ([only], [source]) = (made.as_mut_slice(), from_ids.as_slice())
        && let Some(from) = page.shape(*source)
    {
        only.text = from.text.clone();
    }
    let gone: Vec<ShapeId> = sources.iter().map(|(id, _)| *id).collect();
    edit::remove_shapes(page, &gone);
    edit::insert_shapes(page, made)
}

/// A filled Path shape drawing `path` (page coordinates) with the format of `from`.
fn path_shape(path: &BezPath, from: &Shape) -> Option<Shape> {
    let b = path.bounding_box();
    if !(b.width() > 1e-6 && b.height() > 1e-6) {
        return None;
    }
    let o = Point::new(b.x0, b.y0).to_vec2();
    let mut rows = Vec::new();
    let mut start = Point::ZERO;
    let mut last = Point::ZERO;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                let p = p - o;
                rows.push(GeometryRow::new(GeomRowType::MoveTo, p.x, p.y));
                (start, last) = (p, p);
            }
            PathEl::LineTo(p) => {
                last = p - o;
                rows.push(GeometryRow::new(GeomRowType::LineTo, last.x, last.y));
            }
            PathEl::QuadTo(c, p) => {
                let (c, p) = (c - o, p - o);
                rows.push(GeometryRow::with_abcd(GeomRowType::QuadTo, p.x, p.y, c.x, c.y, 0.0, 0.0));
                last = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                let (c1, c2, p) = (c1 - o, c2 - o, p - o);
                rows.push(GeometryRow::with_abcd(GeomRowType::CubicTo, p.x, p.y, c1.x, c1.y, c2.x, c2.y));
                last = p;
            }
            PathEl::ClosePath => {
                if (last - start).hypot() > 1e-9 {
                    rows.push(GeometryRow::new(GeomRowType::LineTo, start.x, start.y));
                }
                last = start;
            }
        }
    }
    let mut s = Shape::create(ShapeKind::Path, b.center(), b.size());
    s.geometry = vec![GeometrySection { rows, ..GeometrySection::default() }];
    s.ref_size = b.size();
    for name in edit::format_cells().chain(KEPT_CELLS) {
        match from.value(name) {
            Some(v) => s.set_value(name, v.clone()),
            None => {
                s.remove_cell(name);
            }
        }
    }
    s.set_value(names::BEGIN_ARROW, 0);
    s.set_value(names::END_ARROW, 0);
    Some(s)
}

#[cfg(test)]
mod tests {
    use diagcraft_model::kurbo::Size;

    use super::*;

    fn page_with_squares() -> (Page, ShapeId, ShapeId) {
        let mut page = Page::new("p");
        let a = Shape::create(ShapeKind::Rectangle, Point::new(20.0, 20.0), Size::new(20.0, 20.0));
        let mut b = Shape::create(ShapeKind::Rectangle, Point::new(30.0, 30.0), Size::new(20.0, 20.0));
        b.set_value(names::FILL_FOREGND, "#ff0000");
        let (ia, ib) = (a.id, b.id);
        page.insert(a, None);
        page.insert(b, None);
        (page, ia, ib)
    }

    fn area_of(page: &Page, ids: &[ShapeId]) -> f64 {
        ids.iter().filter_map(|id| page.shape(*id)).map(|s| s.draw_paths().fill.area().abs()).sum()
    }

    #[test]
    fn union_intersect_and_subtract_make_one_shape() {
        for (op, expected) in [(ShapeOp::Union, 700.0), (ShapeOp::Intersect, 100.0), (ShapeOp::Subtract, 300.0)] {
            let (mut page, a, b) = page_with_squares();
            let made = shape_op(&mut page, &[a, b], op);
            assert_eq!(made.len(), 1, "{op:?}");
            assert_eq!(page.shapes.len(), 1, "{op:?}");
            assert!((area_of(&page, &made) - expected).abs() < 0.5, "{op:?}: {}", area_of(&page, &made));
        }
    }

    #[test]
    fn fragment_keeps_every_piece_with_its_format() {
        let (mut page, a, b) = page_with_squares();
        let made = shape_op(&mut page, &[a, b], ShapeOp::Fragment);
        assert_eq!(made.len(), 3);
        assert!((area_of(&page, &made) - 700.0).abs() < 0.5);
        let red =
            made.iter().filter(|id| page.shape(**id).is_some_and(|s| s.text_value(names::FILL_FOREGND) == "#ff0000"));
        assert_eq!(red.count(), 2, "the overlap takes the front shape's format");
    }

    #[test]
    fn one_shape_is_left_alone() {
        let (mut page, a, _) = page_with_squares();
        assert!(!can_operate(&page, &[a]));
        assert!(shape_op(&mut page, &[a], ShapeOp::Union).is_empty());
        assert_eq!(page.shapes.len(), 2);
    }
}
