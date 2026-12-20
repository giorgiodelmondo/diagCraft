//! Automatic layout: shapes linked by glued connectors arranged in layers, top to bottom or left
//! to right, each connector running from an earlier layer to a later one where it can.
//!
//! A layered (Sugiyama-style) layout: cycles are broken by turning back edges around, each shape
//! goes to the layer after its furthest predecessor, the order within a layer is swept by the
//! barycentre of the neighbours a few times to cut crossings, and the layers are centred on one
//! axis. Shapes no connector links are left alone. Manual routes of the connectors involved are
//! reset.

use std::collections::{HashMap, HashSet};

use diagcraft_model::group::shape_bounds;
use diagcraft_model::kurbo::{Rect, Vec2};
use diagcraft_model::{Page, Shape, ShapeId, names};

use crate::edit;

/// The way the layers run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    TopToBottom,
    LeftToRight,
}

/// Space between layers, mm.
pub const LAYER_GAP: f64 = 20.0;
/// Space between shapes in one layer, mm.
pub const SHAPE_GAP: f64 = 12.0;
/// Ordering sweeps.
const SWEEPS: usize = 8;

/// The shapes `ids` names that take part (top-level shapes that are not connectors), or every such
/// shape of the page when `ids` names none.
fn nodes(page: &Page, ids: &[ShapeId]) -> Vec<ShapeId> {
    let eligible = |s: &&Shape| !s.is_connector() && s.parent_group_id().is_none();
    let picked: Vec<ShapeId> =
        page.shapes.iter().filter(eligible).filter(|s| ids.contains(&s.id)).map(|s| s.id).collect();
    if picked.len() >= 2 { picked } else { page.shapes.iter().filter(eligible).map(|s| s.id).collect() }
}

/// The top-level shape `id` belongs to (itself when it is in no group).
fn top_level(page: &Page, mut id: ShapeId) -> ShapeId {
    while let Some(parent) = page.shape(id).and_then(Shape::parent_group_id) {
        id = parent;
    }
    id
}

/// The connectors with both ends glued to different `nodes`, as (connector, from, to) indexes.
fn edges(page: &Page, nodes: &[ShapeId]) -> Vec<(ShapeId, usize, usize)> {
    let index: HashMap<ShapeId, usize> = nodes.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    page.shapes
        .iter()
        .filter(|s| s.is_connector())
        .filter_map(|c| {
            let end = |w: usize| c.ends[w].glued_to().map(|t| top_level(page, t)).and_then(|t| index.get(&t).copied());
            let (a, b) = (end(0)?, end(1)?);
            (a != b).then_some((c.id, a, b))
        })
        .collect()
}

/// The edges with back edges of a depth-first search turned around, so the graph has no cycle.
fn acyclic(n: usize, edges: &[(usize, usize)], order: &[usize]) -> Vec<(usize, usize)> {
    let mut out_of: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in edges {
        out_of[a].push(b);
    }
    // 0 unseen, 1 on the stack, 2 done
    let mut state = vec![0u8; n];
    let mut back: HashSet<(usize, usize)> = HashSet::new();
    for &root in order {
        if state[root] != 0 {
            continue;
        }
        let mut stack = vec![(root, 0usize)];
        state[root] = 1;
        while let Some(&mut (v, ref mut next)) = stack.last_mut() {
            if let Some(&w) = out_of[v].get(*next) {
                *next += 1;
                match state[w] {
                    0 => {
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => {
                        back.insert((v, w));
                    }
                    _ => {}
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    edges.iter().map(|&(a, b)| if back.contains(&(a, b)) { (b, a) } else { (a, b) }).collect()
}

/// Each node's layer: one after its furthest predecessor (longest path from the sources).
fn layers_of(n: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut indegree = vec![0usize; n];
    let mut out_of: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in edges {
        out_of[a].push(b);
        indegree[b] += 1;
    }
    let mut layer = vec![0usize; n];
    let mut ready: Vec<usize> = (0..n).filter(|&v| indegree[v] == 0).collect();
    while let Some(v) = ready.pop() {
        for &w in &out_of[v] {
            layer[w] = layer[w].max(layer[v] + 1);
            indegree[w] -= 1;
            if indegree[w] == 0 {
                ready.push(w);
            }
        }
    }
    layer
}

/// The mean position of `v`'s neighbours in `pos`, if it has any there.
fn barycentre(v: usize, neighbours: &[Vec<usize>], pos: &[Option<f64>]) -> Option<f64> {
    let known: Vec<f64> = neighbours[v].iter().filter_map(|&w| pos[w]).collect();
    (!known.is_empty()).then(|| known.iter().sum::<f64>() / known.len() as f64)
}

/// Lays out the shapes `ids` names (two or more), or the whole page when it names fewer. The shapes
/// keep the top-left corner of their bounds. Returns whether anything moved.
pub fn layout(page: &mut Page, ids: &[ShapeId], direction: Direction) -> bool {
    // shapes no connector links (titles, notes) stay where they are
    let all = nodes(page, ids);
    let linked: HashSet<usize> = edges(page, &all).iter().flat_map(|&(_, a, b)| [a, b]).collect();
    let nodes: Vec<ShapeId> = all.iter().enumerate().filter(|(i, _)| linked.contains(i)).map(|(_, id)| *id).collect();
    if nodes.len() < 2 {
        return false;
    }
    let n = nodes.len();
    let bounds: Vec<Rect> =
        nodes.iter().map(|id| page.shape(*id).map_or(Rect::ZERO, |s| shape_bounds(page, s))).collect();
    let links = edges(page, &nodes);
    let vertical = direction == Direction::TopToBottom;
    // along the layers ("across") and from layer to layer ("down")
    let across = |r: &Rect| if vertical { r.center().x } else { r.center().y };
    let mut by_place: Vec<usize> = (0..n).collect();
    by_place.sort_by(|&a, &b| across(&bounds[a]).total_cmp(&across(&bounds[b])));
    let pairs: Vec<(usize, usize)> = links.iter().map(|&(_, a, b)| (a, b)).collect();
    let dag = acyclic(n, &pairs, &by_place);
    let layer = layers_of(n, &dag);
    let mut up: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut down: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in &dag {
        down[a].push(b);
        up[b].push(a);
    }
    let count = layer.iter().max().map_or(0, |m| m + 1);
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); count];
    for &v in &by_place {
        rows[layer[v]].push(v);
    }
    // crossing reduction: sweep down by the predecessors, then up by the successors
    let mut slot = vec![0.0; n];
    let place = |rows: &[Vec<usize>], slot: &mut [f64]| {
        for row in rows {
            for (i, &v) in row.iter().enumerate() {
                slot[v] = i as f64 - (row.len() as f64 - 1.0) / 2.0;
            }
        }
    };
    place(&rows, &mut slot);
    for sweep in 0..SWEEPS {
        let downward = sweep % 2 == 0;
        let order: Vec<usize> =
            if downward { (1..count).collect() } else { (0..count.saturating_sub(1)).rev().collect() };
        for l in order {
            let neighbours = if downward { &up } else { &down };
            let known: Vec<Option<f64>> = (0..n).map(|v| Some(slot[v])).collect();
            let mut keyed: Vec<(f64, usize)> = rows[l]
                .iter()
                .enumerate()
                .map(|(i, &v)| (barycentre(v, neighbours, &known).unwrap_or(slot[v]), i))
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            rows[l] = keyed.iter().map(|&(_, i)| rows[l][i]).collect();
            for (i, &v) in rows[l].iter().enumerate() {
                slot[v] = i as f64 - (rows[l].len() as f64 - 1.0) / 2.0;
            }
        }
    }
    // coordinates: layers one after the other, each centred on one axis
    let extent = |r: &Rect| if vertical { (r.width(), r.height()) } else { (r.height(), r.width()) };
    let origin = bounds.iter().copied().reduce(|a, b| a.union(b)).unwrap_or(Rect::ZERO);
    let widest = rows
        .iter()
        .map(|row| row.iter().map(|&v| extent(&bounds[v]).0).sum::<f64>() + SHAPE_GAP * (row.len().max(1) - 1) as f64)
        .fold(0.0, f64::max);
    let mut target = vec![(0.0, 0.0); n];
    let mut depth = 0.0;
    for row in &rows {
        let breadth: f64 =
            row.iter().map(|&v| extent(&bounds[v]).0).sum::<f64>() + SHAPE_GAP * (row.len().max(1) - 1) as f64;
        let thickness = row.iter().map(|&v| extent(&bounds[v]).1).fold(0.0, f64::max);
        let mut along = (widest - breadth) / 2.0;
        for &v in row {
            let (w, _) = extent(&bounds[v]);
            // centre of the shape, relative to the layout's top-left corner
            target[v] = (along + w / 2.0, depth + thickness / 2.0);
            along += w + SHAPE_GAP;
        }
        depth += thickness + LAYER_GAP;
    }
    let mut moved = false;
    for v in 0..n {
        let (a, d) = target[v];
        let centre = if vertical { origin.origin() + Vec2::new(a, d) } else { origin.origin() + Vec2::new(d, a) };
        let delta = centre - bounds[v].center();
        if delta.hypot() > 1e-9 {
            edit::move_unlocked(page, &[nodes[v]], delta);
            moved = true;
        }
    }
    // the connectors between them route afresh
    let reroute: Vec<ShapeId> = links.iter().map(|&(c, _, _)| c).collect();
    edit::set_cell(page, &reroute, names::WAYPOINTS, None);
    moved
}

#[cfg(test)]
mod tests {
    use diagcraft_model::kurbo::{Point, Size};
    use diagcraft_model::{Endpoint, GlueMode, ShapeKind};

    use super::*;

    fn boxed(page: &mut Page, x: f64, y: f64) -> ShapeId {
        page.insert(Shape::create(ShapeKind::Rectangle, Point::new(x, y), Size::new(30.0, 20.0)), None)
    }

    fn link(page: &mut Page, a: ShapeId, b: ShapeId) {
        let mut c = Shape::new(ShapeKind::Connector);
        let glued = |t| Endpoint { mode: GlueMode::Dynamic, target: Some(t), ..Endpoint::default() };
        c.ends = [glued(a), glued(b)];
        page.insert(c, None);
    }

    #[test]
    fn a_tree_runs_top_to_bottom() {
        let mut page = Page::new("p");
        let root = boxed(&mut page, 100.0, 150.0);
        let left = boxed(&mut page, 20.0, 20.0);
        let right = boxed(&mut page, 200.0, 30.0);
        link(&mut page, root, left);
        link(&mut page, root, right);
        assert!(layout(&mut page, &[], Direction::TopToBottom));
        let pin = |id| page.shape(id).unwrap().pin();
        assert!(pin(root).y < pin(left).y && (pin(left).y - pin(right).y).abs() < 1e-9);
        assert!(pin(left).x < pin(right).x, "the order across is kept");
        assert!((pin(root).x - (pin(left).x + pin(right).x) / 2.0).abs() < 1e-9, "the layers are centred");
        assert!((pin(right).x - pin(left).x - 30.0 - SHAPE_GAP).abs() < 1e-9);
    }

    #[test]
    fn cycles_and_left_to_right() {
        let mut page = Page::new("p");
        let a = boxed(&mut page, 0.0, 0.0);
        let b = boxed(&mut page, 0.0, 50.0);
        let c = boxed(&mut page, 0.0, 100.0);
        link(&mut page, a, b);
        link(&mut page, b, c);
        link(&mut page, c, a);
        assert!(layout(&mut page, &[a, b, c], Direction::LeftToRight));
        let pin = |id| page.shape(id).unwrap().pin();
        assert!(pin(a).x < pin(b).x && pin(b).x < pin(c).x);
    }

    #[test]
    fn unlinked_shapes_stay() {
        let mut page = Page::new("p");
        let title = boxed(&mut page, 150.0, 10.0);
        let a = boxed(&mut page, 0.0, 100.0);
        let b = boxed(&mut page, 100.0, 100.0);
        link(&mut page, a, b);
        assert!(layout(&mut page, &[], Direction::TopToBottom));
        assert_eq!(page.shape(title).unwrap().pin(), Point::new(150.0, 10.0));
        assert!(page.shape(a).unwrap().pin().y < page.shape(b).unwrap().pin().y);
    }
}
