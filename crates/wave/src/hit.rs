//! Hit testing for the in-place editor, in shape-local mm (map page / screen points with
//! [`crate::wave_page_to_local`] first). Ported from lDiagrams ui/WaveformEditor (`hitTest`,
//! `nearestBoundary`, `cellRectScreen`), with the tolerances given in mm.

use crate::layout::WaveLayout;
use crate::model::{WaveDiagram, expand_wave, parse_edge};
use crate::render::{WavePrimKind, WaveRole, build_wave_scene, wave_edge_geometry};
use diagcraft_model::kurbo::{Point, Rect};

/// What is under a point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaveHitKind {
    #[default]
    None,
    /// Outside the box (plus the tolerance): leave edit mode.
    Outside,
    /// Inside the box but above / below the lanes (title, ticks).
    Header,
    /// The name column of `lane`.
    Name,
    /// Cell `cell` of `lane`.
    Cell,
    /// The transition at the start of `cell` of `lane` (grab to retime / draw an edge).
    Transition,
    /// The label of edge `edge`.
    EdgeLabel,
}

/// A hit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaveHit {
    pub kind: WaveHitKind,
    pub lane: Option<usize>,
    pub cell: Option<usize>,
    pub edge: Option<usize>,
}

/// The cell boundary of `lane` nearest to `x` (the index of the cell it starts); `None` for a
/// missing lane.
pub fn nearest_boundary(l: &WaveLayout, lane: usize, x: f64) -> Option<i64> {
    let s = &l.lanes.get(lane)?.signal;
    Some(((l.t_at(x) + s.phase_or_0()) / s.period_or_1()).round() as i64)
}

/// The hit box of an edge label (`None` when the edge is not drawn): where the renderer put the
/// label (moved off bus values and other labels), or a small box at the edge's midpoint for an
/// edge without a label.
pub fn edge_label_rect(d: &WaveDiagram, l: &WaveLayout, edge: usize, style: &crate::WaveStyle) -> Option<Rect> {
    edge_label_rects(d, l, style).get(edge).copied().flatten()
}

/// [`edge_label_rect`] of every edge, the scene built once.
fn edge_label_rects(d: &WaveDiagram, l: &WaveLayout, style: &crate::WaveStyle) -> Vec<Option<Rect>> {
    let ts = l.font_mm * 0.85;
    let scene = if d.edge.is_empty() { Vec::new() } else { build_wave_scene(d, l, style) };
    // the renderer draws one label text per drawn labelled edge, in edge order
    let mut texts = scene.iter().filter(|p| p.kind == WavePrimKind::Text && p.role == WaveRole::EdgeLabel);
    d.edge
        .iter()
        .map(|text| {
            let e = parse_edge(text);
            let g = wave_edge_geometry(l, &e)?;
            if !e.label.is_empty()
                && let Some(p) = texts.next()
            {
                return Some(p.text_rect().inflate(ts * 0.25, ts * 0.1));
            }
            let w = style.text_width(&e.label, ts, false).max(ts);
            Some(Rect::new(
                g.mid.x - w / 2.0 - ts * 0.3,
                g.mid.y - ts * 0.7,
                g.mid.x + w / 2.0 + ts * 0.3,
                g.mid.y + ts * 0.7,
            ))
        })
        .collect()
}

/// Is there a visible transition at the start of `cell` of `lane`?
fn is_transition(l: &WaveLayout, lane: usize, cell: i64) -> bool {
    let Ok(cell) = usize::try_from(cell) else { return false };
    let cells = expand_wave(&l.lanes[lane].signal);
    cell > 0 && cell < cells.len() && cells[cell].start
}

/// What is at local point `p`: edge labels first (drawn on top), then the lanes: the name column,
/// a transition within `grab` mm of a cell boundary, a cell. `tolerance` widens the box.
pub fn wave_hit_test(
    d: &WaveDiagram,
    l: &WaveLayout,
    style: &crate::WaveStyle,
    p: Point,
    (tolerance, grab): (f64, f64),
) -> WaveHit {
    let mut h = WaveHit::default();
    if !l.rect.inflate(tolerance, tolerance).contains(p) {
        h.kind = WaveHitKind::Outside;
        return h;
    }
    if let Some(i) = edge_label_rects(d, l, style).iter().position(|r| r.is_some_and(|r| r.contains(p))) {
        h.kind = WaveHitKind::EdgeLabel;
        h.edge = Some(i);
        return h;
    }
    let Some(lane) = l.lane_at(p.y) else {
        h.kind = WaveHitKind::Header;
        return h;
    };
    h.lane = Some(lane);
    if p.x < l.wave_x0 {
        h.kind = WaveHitKind::Name;
        return h;
    }
    h.cell = l.cell_at(lane, p.x).map(|c| c.max(0) as usize);
    if let Some(b) = nearest_boundary(l, lane, p.x).filter(|&b| is_transition(l, lane, b)) {
        let xb = l.cell_x0(lane, b) + l.slope_mm / 2.0;
        if (xb - p.x).abs() <= grab {
            h.kind = WaveHitKind::Transition;
            h.cell = Some(b as usize);
            return h;
        }
    }
    h.kind = WaveHitKind::Cell;
    h
}

/// The local rectangle of cells [from, to] of `lane`, clipped to the wave area (selection and
/// inline label editor); `None` for a missing lane.
pub fn cell_rect(l: &WaveLayout, lane: usize, from: usize, to: usize) -> Option<Rect> {
    let g = l.lanes.get(lane)?;
    let (from, to) = (from.min(to) as i64, from.max(to) as i64);
    let x0 = l.wave_x0.max(l.cell_x0(lane, from));
    let x1 = l.wave_x1.min(l.cell_x1(lane, to));
    Some(Rect::new(x0, g.top, x0.max(x1), g.bottom))
}

/// The local rectangle of a lane's name (inline rename).
pub fn name_rect(l: &WaveLayout, lane: usize) -> Option<Rect> {
    let g = l.lanes.get(lane)?;
    Some(Rect::new(l.name_x, g.top, l.wave_x0, g.bottom))
}

/// The cycle time an insert / delete applies at for a cell of a lane.
pub fn cell_time(l: &WaveLayout, lane: usize, cell: usize) -> f64 {
    l.cell_t0(lane, cell as i64)
}
