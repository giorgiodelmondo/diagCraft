//! Layout: a diagram laid out in a box (shape-local mm, y down). Resizing the box re-lays the
//! diagram out: lanes and cycles share the space, text keeps its size (up to what fits).
//! Ported from lDiagrams objects/WaveRender (`layoutWave`, `naturalWaveSize`).

use crate::metrics::{TextMetrics, text_width};
use crate::model::{WaveDiagram, WaveItem, WaveSignal};
use diagcraft_model::Color;
use diagcraft_model::kurbo::{Point, Rect, Size};
use std::collections::BTreeMap;

/// How a waveform is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveStyle {
    pub line: Color,
    pub text: Color,
    /// `None` = transparent.
    pub background: Option<Color>,
    /// Edge annotations.
    pub edge: Color,
    /// mm.
    pub line_width: f64,
    /// Preferred text height (em), mm.
    pub font_mm: f64,
    /// Empty = the application font.
    pub font_family: String,
    pub metrics: TextMetrics,
}

impl Default for WaveStyle {
    fn default() -> Self {
        WaveStyle {
            line: Color::rgb(0x1f, 0x29, 0x37),
            text: Color::rgb(0x1f, 0x29, 0x37),
            background: None,
            edge: Color::rgb(0x25, 0x63, 0xeb),
            line_width: 0.25,
            font_mm: 2.8,
            font_family: String::new(),
            metrics: TextMetrics::Helvetica,
        }
    }
}

impl WaveStyle {
    /// The width (mm) of `text` at em height `size` in this style's metrics.
    pub fn text_width(&self, text: &str, size: f64, bold: bool) -> f64 {
        text_width(text, size, bold, self.metrics)
    }
}

/// A lane: one signal entry (spacers included), in display order.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveLaneGeom {
    /// Indices into the nested `WaveDiagram::signal` / group children.
    pub path: Vec<usize>,
    pub signal: WaveSignal,
    /// Group nesting.
    pub depth: usize,
    pub top: f64,
    pub bottom: f64,
    pub y_high: f64,
    pub y_low: f64,
    pub y_mid: f64,
}

/// A group bracket.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveGroupGeom {
    pub path: Vec<usize>,
    pub label: String,
    pub depth: usize,
    pub first_lane: usize,
    /// `None` for a group without lanes.
    pub last_lane: Option<usize>,
    pub top: f64,
    pub bottom: f64,
    pub x: f64,
}

/// A laid-out diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveLayout {
    pub rect: Rect,
    /// Lane text height, mm.
    pub font_mm: f64,
    /// Left of the name column.
    pub name_x: f64,
    pub wave_x0: f64,
    pub wave_x1: f64,
    pub lanes_top: f64,
    pub lanes_bottom: f64,
    /// Vertical centres of the head text, tick, tock and foot text rows (when present).
    pub head_text_y: f64,
    pub tick_y: f64,
    pub tock_y: f64,
    pub foot_text_y: f64,
    /// Diagram length in cycles.
    pub cycles: f64,
    /// mm per cycle.
    pub cycle_w: f64,
    pub lane_h: f64,
    /// Transition width, mm.
    pub slope_mm: f64,
    pub group_col_w: f64,
    pub lanes: Vec<WaveLaneGeom>,
    pub groups: Vec<WaveGroupGeom>,
    /// Node positions (lane centre at the node's character, after the slope's half).
    pub nodes: BTreeMap<char, Point>,
}

impl WaveLayout {
    /// The x of cycle time `t`.
    pub fn x_at(&self, t: f64) -> f64 {
        self.wave_x0 + t * self.cycle_w
    }

    /// The cycle time at `x`.
    pub fn t_at(&self, x: f64) -> f64 {
        if self.cycle_w > 0.0 { (x - self.wave_x0) / self.cycle_w } else { 0.0 }
    }

    /// The lane at `y`; `None` outside the lanes.
    pub fn lane_at(&self, y: f64) -> Option<usize> {
        if self.lanes.is_empty() || y < self.lanes_top || y >= self.lanes_bottom || self.lane_h <= 0.0 {
            return None;
        }
        Some((((y - self.lanes_top) / self.lane_h) as usize).min(self.lanes.len() - 1))
    }

    /// The cycle time where wave character `cell` of `lane` starts.
    pub fn cell_t0(&self, lane: usize, cell: i64) -> f64 {
        match self.lanes.get(lane) {
            Some(g) => cell as f64 * g.signal.period_or_1() - g.signal.phase_or_0(),
            None => cell as f64,
        }
    }

    /// The wave character index of `lane` under `x` (may be negative or past the wave's end);
    /// `None` for a missing lane.
    pub fn cell_at(&self, lane: usize, x: f64) -> Option<i64> {
        let s = &self.lanes.get(lane)?.signal;
        Some(((self.t_at(x) + s.phase_or_0()) / s.period_or_1()).floor() as i64)
    }

    /// The x where character `cell` of `lane` starts.
    pub fn cell_x0(&self, lane: usize, cell: i64) -> f64 {
        self.x_at(self.cell_t0(lane, cell))
    }

    /// The x where character `cell` of `lane` ends.
    pub fn cell_x1(&self, lane: usize, cell: i64) -> f64 {
        self.x_at(self.cell_t0(lane, cell + 1))
    }
}

fn flatten(items: &[WaveItem], path: &mut Vec<usize>, depth: usize, l: &mut WaveLayout, max_depth: &mut usize) {
    for (i, it) in items.iter().enumerate() {
        path.push(i);
        match it {
            WaveItem::Group(g) => {
                let gi = l.groups.len();
                l.groups.push(WaveGroupGeom {
                    path: path.clone(),
                    label: g.label.clone(),
                    depth,
                    first_lane: l.lanes.len(),
                    last_lane: None,
                    top: 0.0,
                    bottom: 0.0,
                    x: 0.0,
                });
                *max_depth = (*max_depth).max(depth + 1);
                flatten(&g.children, path, depth + 1, l, max_depth);
                let first = l.groups[gi].first_lane;
                l.groups[gi].last_lane = (l.lanes.len() > first).then(|| l.lanes.len() - 1);
            }
            WaveItem::Signal(s) => l.lanes.push(WaveLaneGeom {
                path: path.clone(),
                signal: s.clone(),
                depth,
                top: 0.0,
                bottom: 0.0,
                y_high: 0.0,
                y_low: 0.0,
                y_mid: 0.0,
            }),
        }
        path.pop();
    }
}

fn empty_layout(rect: Rect) -> WaveLayout {
    WaveLayout {
        rect,
        font_mm: 2.8,
        name_x: 0.0,
        wave_x0: 0.0,
        wave_x1: 0.0,
        lanes_top: 0.0,
        lanes_bottom: 0.0,
        head_text_y: 0.0,
        tick_y: 0.0,
        tock_y: 0.0,
        foot_text_y: 0.0,
        cycles: 1.0,
        cycle_w: 1.0,
        lane_h: 1.0,
        slope_mm: 0.5,
        group_col_w: 0.0,
        lanes: Vec::new(),
        groups: Vec::new(),
        nodes: BTreeMap::new(),
    }
}

/// The widest signal name plus its gap (0 without names).
fn name_column(l: &WaveLayout, f: f64, style: &WaveStyle) -> f64 {
    let w = l.lanes.iter().map(|g| style.text_width(&g.signal.name, f, false)).fold(0.0, f64::max);
    if w > 0.0 { w + f * 0.9 } else { 0.0 }
}

/// The vertical bands: captions, ticks, lanes.
fn layout_rows(d: &WaveDiagram, l: &mut WaveLayout, f0: f64, pad: f64) {
    let b = l.rect;
    let head_text_h = if d.head.text.is_empty() { 0.0 } else { f0 * 1.7 };
    let tick_h = if d.head.tick.is_some() { f0 * 1.3 } else { 0.0 };
    let tock_h = if d.foot.tock.is_some() { f0 * 1.3 } else { 0.0 };
    let foot_text_h = if d.foot.text.is_empty() { 0.0 } else { f0 * 1.7 };
    let mut y = b.y0 + pad;
    l.head_text_y = y + head_text_h / 2.0;
    y += head_text_h;
    l.tick_y = y + tick_h / 2.0;
    y += tick_h;
    l.lanes_top = y;
    l.lanes_bottom = (l.lanes_top + 0.1).max(b.y1 - pad - foot_text_h - tock_h);
    l.tock_y = l.lanes_bottom + tock_h / 2.0;
    l.foot_text_y = l.lanes_bottom + tock_h + foot_text_h / 2.0;
}

/// Lays `d` out in `rect` (shape-local mm).
pub fn layout_wave(d: &WaveDiagram, rect: Rect, style: &WaveStyle) -> WaveLayout {
    let mut l = empty_layout(rect);
    let mut max_depth = 0;
    flatten(&d.signal, &mut Vec::new(), 0, &mut l, &mut max_depth);

    let f0 = style.font_mm.max(0.5);
    let pad = (rect.width().min(rect.height()) * 0.03).clamp(0.4, 1.2);
    layout_rows(d, &mut l, f0, pad);

    let n = l.lanes.len().max(1);
    l.lane_h = (l.lanes_bottom - l.lanes_top) / n as f64;
    l.font_mm = f0.min(l.lane_h * 0.55);
    let f = l.font_mm;
    let amp = l.lane_h * 0.62;
    let (top, lane_h) = (l.lanes_top, l.lane_h);
    for (i, g) in l.lanes.iter_mut().enumerate() {
        g.top = top + i as f64 * lane_h;
        g.bottom = g.top + lane_h;
        g.y_mid = (g.top + g.bottom) / 2.0;
        g.y_high = g.y_mid - amp / 2.0;
        g.y_low = g.y_mid + amp / 2.0;
    }
    l.group_col_w = if max_depth > 0 { f * 1.5 } else { 0.0 };
    for gi in 0..l.groups.len() {
        let (first, last, depth) = (l.groups[gi].first_lane, l.groups[gi].last_lane, l.groups[gi].depth);
        let (gt, gb) = match last {
            Some(last) => (l.lanes[first].top, l.lanes[last].bottom),
            None => (l.lanes_top, l.lanes_top),
        };
        let g = &mut l.groups[gi];
        g.top = gt;
        g.bottom = gb;
        g.x = rect.x0 + pad + depth as f64 * l.group_col_w;
    }

    let name_w = name_column(&l, f, style);
    l.name_x = rect.x0 + pad + max_depth as f64 * l.group_col_w;
    l.wave_x0 = (l.name_x + name_w).min(rect.x0 + rect.width() * 0.7);
    l.wave_x1 = (l.wave_x0 + 0.1).max(rect.x1 - pad - f * 0.2);

    let mut cycles: f64 = 0.0;
    let mut min_half: f64 = 1e9;
    for g in &l.lanes {
        let s = &g.signal;
        cycles = cycles.max(s.wave.chars().count() as f64 * s.period_or_1() - s.phase_or_0());
        if !s.wave.is_empty() {
            min_half = min_half.min(s.period_or_1() / 2.0);
        }
    }
    if min_half > 1e8 {
        min_half = 0.5;
    }
    l.cycles = cycles.max(1.0);
    l.cycle_w = (l.wave_x1 - l.wave_x0) / l.cycles;
    l.slope_mm = (d.slope() * l.cycle_w).clamp(0.0, (0.45 * min_half * l.cycle_w).min(amp * 0.5).max(0.0));

    let mut nodes = BTreeMap::new();
    for (li, g) in l.lanes.iter().enumerate() {
        for (k, c) in g.signal.node.chars().enumerate() {
            if c == '.' || c.is_whitespace() {
                continue;
            }
            nodes.insert(c, Point::new(l.x_at(l.cell_t0(li, k as i64)) + l.slope_mm / 2.0, g.y_mid));
        }
    }
    l.nodes = nodes;
    l
}

/// The suggested box size (mm) for a diagram: ~7 mm per cycle × hscale, ~7.5 mm per lane.
pub fn natural_wave_size(d: &WaveDiagram, style: &WaveStyle) -> Size {
    let probe = layout_wave(d, Rect::new(0.0, 0.0, 1000.0, 1000.0), style);
    let f = style.font_mm.max(0.5);
    let name_w = name_column(&probe, f, style);
    let depth = probe.groups.iter().map(|g| g.depth + 1).max().unwrap_or(0);
    let w = 2.4 + depth as f64 * f * 1.5 + name_w + probe.cycles * 7.0 * d.hscale();
    let mut h = 2.4 + probe.lanes.len().max(1) as f64 * (f * 2.6).max(7.5);
    if !d.head.text.is_empty() {
        h += f * 1.7;
    }
    if d.head.tick.is_some() {
        h += f * 1.3;
    }
    if d.foot.tock.is_some() {
        h += f * 1.3;
    }
    if !d.foot.text.is_empty() {
        h += f * 1.7;
    }
    Size::new(w.round(), h.round())
}
