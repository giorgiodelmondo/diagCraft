//! The editing operations of the in-place waveform editor, independent of any widget. Lanes are
//! numbered in display order (groups flattened, spacers included); cells are wave character
//! indices of a lane (each character spans `period` cycles). Every operation keeps the wave
//! canonical: data labels follow their bus segments, repeated levels collapse to `.`.
//! Ported from lDiagrams objects/WaveEdit.

use crate::model::{
    WaveCell, WaveDiagram, WaveItem, WaveSignal, encode_wave, expand_wave, format_edge, is_bus_char, is_clock_char,
    parse_edge,
};
use std::collections::BTreeSet;

fn collect_paths(items: &[WaveItem], path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    for (i, it) in items.iter().enumerate() {
        path.push(i);
        match it {
            WaveItem::Group(g) => collect_paths(&g.children, path, out),
            WaveItem::Signal(_) => out.push(path.clone()),
        }
        path.pop();
    }
}

/// The paths (indices into the nested `signal` / group children) of every lane, in display order.
pub fn wave_lane_paths(d: &WaveDiagram) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    collect_paths(&d.signal, &mut Vec::new(), &mut out);
    out
}

/// The list holding the item at `path`.
fn parent_list<'a>(items: &'a mut Vec<WaveItem>, path: &[usize]) -> Option<&'a mut Vec<WaveItem>> {
    let mut list = items;
    for &ix in path.iter().take(path.len().saturating_sub(1)) {
        list = list.get_mut(ix)?.children_mut()?;
    }
    Some(list)
}

fn item_at<'a>(items: &'a mut Vec<WaveItem>, path: &[usize]) -> Option<&'a mut WaveItem> {
    let last = *path.last()?;
    parent_list(items, path)?.get_mut(last)
}

/// Drops the groups along `path` (innermost first) that are left empty.
fn drop_empty_groups(items: &mut Vec<WaveItem>, mut path: Vec<usize>) {
    while let Some(&last) = path.last() {
        let empty = item_at(items, &path).is_some_and(|g| g.is_group() && g.children().is_empty());
        if !empty {
            break;
        }
        if let Some(pl) = parent_list(items, &path) {
            pl.remove(last);
        }
        path.pop();
    }
}

/// The first cell of the segment containing `i`.
fn seg_start(c: &[WaveCell], i: usize) -> Option<usize> {
    if i >= c.len() {
        return None;
    }
    let mut i = i;
    while i > 0 && !c[i].start {
        i -= 1;
    }
    Some(i)
}

/// The last cell of the segment containing `i`.
fn seg_end(c: &[WaveCell], i: usize) -> Option<usize> {
    if i >= c.len() {
        return None;
    }
    let mut j = i + 1;
    while j < c.len() && !c[j].start {
        j += 1;
    }
    Some(j - 1)
}

/// Extends the cells to index `last` (continuing the last value; `x` when empty).
fn extend_to(c: &mut Vec<WaveCell>, last: usize) {
    while c.len() <= last {
        let n = match c.last() {
            None => WaveCell::default(),
            Some(prev) => WaveCell { v: prev.v, start: false, gap: false, label: String::new() },
        };
        c.push(n);
    }
}

/// Makes the cell after `to` explicit so a change of [.., to] does not alter it.
fn pin_follower(c: &mut [WaveCell], to: usize) {
    let j = to + 1;
    if j >= c.len() || c[j].start {
        return;
    }
    let label = seg_start(c, j).map(|s| c[s].label.clone()).unwrap_or_default();
    c[j].start = true;
    c[j].gap = false;
    c[j].label = label;
}

fn toggled(v: char) -> char {
    match v {
        '0' => '1',
        '1' => '0',
        'h' => 'l',
        'l' => 'h',
        'H' => 'L',
        'L' => 'H',
        'u' => 'd',
        'd' => 'u',
        'p' => 'n',
        'n' => 'p',
        'P' => 'N',
        'N' => 'P',
        _ => '1',
    }
}

const NODE_ALPHABET: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

fn collect_nodes(items: &[WaveItem], out: &mut BTreeSet<char>) {
    for it in items {
        match it {
            WaveItem::Group(g) => collect_nodes(&g.children, out),
            WaveItem::Signal(s) => out.extend(s.node.chars().filter(|&c| c != '.' && !c.is_whitespace())),
        }
    }
}

/// The canonical form: first cell explicit, repeated levels / clocks collapsed (buses never).
pub fn normalize_wave_cells(c: &mut [WaveCell]) {
    for i in 0..c.len() {
        let prev_v = if i > 0 { c[i - 1].v } else { 'x' };
        let x = &mut c[i];
        if i == 0 {
            x.start = true;
            x.gap = false;
        } else if !x.start {
            x.v = prev_v;
            x.label.clear();
            continue;
        } else if !is_bus_char(x.v) && x.v == prev_v {
            x.start = false;
        }
        if x.start {
            x.gap = false;
        }
        if !x.start || !is_bus_char(x.v) {
            x.label.clear();
        }
    }
}

/// The editing operations on a diagram (lDiagrams `WaveEditController`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveEditController {
    d: WaveDiagram,
}

impl WaveEditController {
    pub fn new(d: WaveDiagram) -> Self {
        WaveEditController { d }
    }

    pub fn diagram(&self) -> &WaveDiagram {
        &self.d
    }

    pub fn set_diagram(&mut self, d: WaveDiagram) {
        self.d = d;
    }

    pub fn into_diagram(self) -> WaveDiagram {
        self.d
    }

    /// Direct access, for edits not covered here (captions, config).
    pub fn diagram_mut(&mut self) -> &mut WaveDiagram {
        &mut self.d
    }

    pub fn lane_count(&self) -> usize {
        wave_lane_paths(&self.d).len()
    }

    pub fn signal(&self, lane: usize) -> Option<&WaveSignal> {
        let paths = wave_lane_paths(&self.d);
        let path = paths.get(lane)?;
        let mut list: &[WaveItem] = &self.d.signal;
        for &ix in &path[..path.len() - 1] {
            list = list.get(ix)?.children();
        }
        list.get(*path.last()?)?.as_signal()
    }

    fn sig(&mut self, lane: usize) -> Option<&mut WaveSignal> {
        let paths = wave_lane_paths(&self.d);
        item_at(&mut self.d.signal, paths.get(lane)?)?.as_signal_mut()
    }

    /// The number of wave characters.
    pub fn lane_length(&self, lane: usize) -> usize {
        self.signal(lane).map_or(0, |s| s.wave.chars().count())
    }

    pub fn is_clock_lane(&self, lane: usize) -> bool {
        self.signal(lane).is_some_and(|s| s.wave.chars().any(is_clock_char))
    }

    fn cells(&self, lane: usize) -> Vec<WaveCell> {
        self.signal(lane).map(expand_wave).unwrap_or_default()
    }

    fn store(&mut self, lane: usize, mut c: Vec<WaveCell>) {
        if let Some(s) = self.sig(lane) {
            normalize_wave_cells(&mut c);
            encode_wave(&c, s);
        }
    }

    /// The resolved value of a cell; `None` out of range.
    pub fn value_at(&self, lane: usize, cell: usize) -> Option<char> {
        self.cells(lane).get(cell).map(|c| c.v)
    }

    /// The label of the bus segment containing `cell`.
    pub fn label_at(&self, lane: usize, cell: usize) -> String {
        let c = self.cells(lane);
        seg_start(&c, cell).map(|s| c[s].label.clone()).unwrap_or_default()
    }

    /// The first cell of the segment containing `cell`.
    pub fn segment_start(&self, lane: usize, cell: usize) -> Option<usize> {
        seg_start(&self.cells(lane), cell)
    }

    /// The last cell of the segment containing `cell`.
    pub fn segment_end(&self, lane: usize, cell: usize) -> Option<usize> {
        seg_end(&self.cells(lane), cell)
    }

    /// Is there a visible transition at the start of `cell`?
    pub fn is_transition(&self, lane: usize, cell: usize) -> bool {
        let c = self.cells(lane);
        cell > 0 && cell < c.len() && c[cell].start
    }

    /// Click: 0↔1 (h↔l, H↔L, u↔d; x / z / bus → 1). On a clock the whole clock run toggles p↔n /
    /// P↔N. Returns the new value of the cell; `None` for a missing lane.
    pub fn toggle(&mut self, lane: usize, cell: usize) -> Option<char> {
        self.sig(lane)?;
        let Some(v) = self.value_at(lane, cell) else {
            self.set_value(lane, cell, cell, '1');
            return Some('1');
        };
        let nv = toggled(v);
        if is_clock_char(v) {
            let (s, e) = (self.segment_start(lane, cell), self.segment_end(lane, cell));
            self.set_value(lane, s.unwrap_or(cell), e.unwrap_or(cell), nv);
        } else {
            self.set_value(lane, cell, cell, nv);
        }
        Some(nv)
    }

    /// Sets cells [from, to] to `v` (one segment for bus values), extending the wave if needed. The
    /// value after the range is kept.
    pub fn set_value(&mut self, lane: usize, from: usize, to: usize, v: char) {
        if self.signal(lane).is_none() {
            return;
        }
        let (from, to) = if to < from { (to, from) } else { (from, to) };
        let mut c = self.cells(lane);
        extend_to(&mut c, to);
        pin_follower(&mut c, to);
        let keep = if is_bus_char(v) && is_bus_char(c[from].v) {
            seg_start(&c, from).map(|s| c[s].label.clone()).unwrap_or_default()
        } else {
            String::new()
        };
        for (i, x) in c.iter_mut().enumerate().take(to + 1).skip(from) {
            *x = WaveCell {
                v,
                start: i == from,
                gap: false,
                label: if i == from { keep.clone() } else { String::new() },
            };
        }
        self.store(lane, c);
    }

    /// Sets the label of the bus segment containing `cell`; false when it is not a bus or unchanged.
    pub fn set_label(&mut self, lane: usize, cell: usize, label: &str) -> bool {
        let mut c = self.cells(lane);
        let Some(s) = seg_start(&c, cell).filter(|&s| is_bus_char(c[s].v)) else { return false };
        if c[s].label == label {
            return false;
        }
        c[s].label = label.to_owned();
        self.store(lane, c);
        true
    }

    /// Toggles a gap marker (`|`) on a continuation cell.
    pub fn toggle_gap(&mut self, lane: usize, cell: usize) -> bool {
        let mut c = self.cells(lane);
        if cell == 0 || cell >= c.len() || c[cell].start {
            return false;
        }
        c[cell].gap = !c[cell].gap;
        self.store(lane, c);
        true
    }

    /// Moves the transition at the start of `cell` to the start of `to_cell` (clamped between the
    /// neighbouring transitions). Returns false if nothing changed.
    pub fn retime(&mut self, lane: usize, cell: usize, to_cell: usize) -> bool {
        let mut c = self.cells(lane);
        if cell == 0 || cell >= c.len() || !c[cell].start {
            return false;
        }
        let prev_start = seg_start(&c, cell - 1).unwrap_or(0);
        let next_start = seg_end(&c, cell).map_or(c.len(), |e| e + 1); // == len at the end
        let lo = prev_start + 1;
        let mut to = to_cell.clamp(lo, lo.max(next_start.saturating_sub(1)));
        if next_start >= c.len() {
            to = to.min(c.len() - 1);
        }
        if to == cell {
            return false;
        }
        let seg = c[cell].clone();
        let prev_v = c[cell - 1].v;
        if to < cell {
            for (i, x) in c.iter_mut().enumerate().take(cell).skip(to) {
                let first = i == to;
                *x = WaveCell {
                    v: seg.v,
                    start: first,
                    gap: false,
                    label: if first { seg.label.clone() } else { String::new() },
                };
            }
            c[cell].start = false;
            c[cell].label.clear();
        } else {
            for x in c.iter_mut().take(to).skip(cell) {
                *x = WaveCell { v: prev_v, start: false, gap: false, label: String::new() };
            }
            c[to] = WaveCell { v: seg.v, start: true, gap: false, label: seg.label };
        }
        self.store(lane, c);
        true
    }

    /// Repeats cells [src_from, src_to] of `src_lane` over [dst_from, dst_to] of `dst_lane`.
    pub fn copy_pattern(
        &mut self,
        src_lane: usize,
        (src_from, src_to): (usize, usize),
        dst_lane: usize,
        (dst_from, dst_to): (usize, usize),
    ) {
        let (src_from, src_to) = (src_from.min(src_to), src_from.max(src_to));
        let (dst_from, dst_to) = (dst_from.min(dst_to), dst_from.max(dst_to));
        let src = self.cells(src_lane);
        if self.signal(dst_lane).is_none() || src_to >= src.len() {
            return;
        }
        let mut pattern = src[src_from..=src_to].to_vec();
        // the label of a bus segment continued at the pattern start
        if !pattern[0].start {
            pattern[0].start = true;
            pattern[0].label = seg_start(&src, src_from).map(|s| src[s].label.clone()).unwrap_or_default();
        }
        let mut c = self.cells(dst_lane);
        extend_to(&mut c, dst_to);
        pin_follower(&mut c, dst_to);
        let n = pattern.len();
        for i in dst_from..=dst_to {
            let mut x = pattern[(i - dst_from) % n].clone();
            if (i - dst_from) % n == 0 {
                x.start = true;
            }
            c[i] = x;
        }
        self.store(dst_lane, c);
    }

    /// Inserts `count` cycles at cycle time `t` on every lane (each lane in its own period).
    pub fn insert_cycles(&mut self, t: f64, count: usize) {
        if count == 0 {
            return;
        }
        for lane in 0..self.lane_count() {
            let Some(s) = self.sig(lane) else { continue };
            if s.wave.is_empty() {
                continue;
            }
            let p = s.period_or_1();
            let n = (count as f64 / p).round();
            if n <= 0.0 {
                continue;
            }
            let n = n as usize;
            let mut c = expand_wave(s);
            let k = (((t + s.phase_or_0()) / p + 1e-9).floor().max(0.0) as usize).min(c.len());
            if k == 0 {
                let mut first = c[0].clone();
                c[0].start = false;
                first.start = true;
                c.splice(0..0, std::iter::repeat_n(first, n));
                for x in &mut c[1..n] {
                    x.start = false;
                    x.label.clear();
                }
                c[n].label.clear();
            } else {
                let cont = WaveCell { v: c[k - 1].v, start: false, gap: false, label: String::new() };
                c.splice(k..k, std::iter::repeat_n(cont, n));
            }
            let mut node: Vec<char> = s.node.chars().collect();
            if !node.is_empty() && k <= node.len() {
                node.splice(k..k, std::iter::repeat_n('.', n));
                s.node = node.into_iter().collect();
            }
            normalize_wave_cells(&mut c);
            encode_wave(&c, s);
        }
    }

    /// Deletes `count` cycles at cycle time `t` on every lane; edges left without a node go too.
    pub fn delete_cycles(&mut self, t: f64, count: usize) {
        if count == 0 {
            return;
        }
        for lane in 0..self.lane_count() {
            let Some(s) = self.sig(lane) else { continue };
            if s.wave.is_empty() {
                continue;
            }
            let p = s.period_or_1();
            let mut c = expand_wave(s);
            let k = ((t + s.phase_or_0()) / p + 1e-9).floor();
            if k < 0.0 || k >= c.len() as f64 {
                continue;
            }
            let k = k as usize;
            let n = ((count as f64 / p).round().max(0.0) as usize).min(c.len() - k);
            if n == 0 {
                continue;
            }
            let j = k + n;
            if j < c.len()
                && !c[j].start
                && let Some(st) = seg_start(&c, j).filter(|&st| st >= k)
            {
                c[j].start = true;
                c[j].gap = false;
                c[j].label = c[st].label.clone();
            }
            c.drain(k..j);
            let mut node: Vec<char> = s.node.chars().collect();
            if k < node.len() {
                node.drain(k..j.min(node.len()));
                s.node = node.into_iter().collect();
            }
            normalize_wave_cells(&mut c);
            encode_wave(&c, s);
        }
        self.prune_edges();
    }

    // --- structure --------------------------------------------------------------------------

    /// Moves lane `from` to position `to` (groups emptied by the move are dropped).
    pub fn move_lane(&mut self, from: usize, to: usize) -> bool {
        let paths = wave_lane_paths(&self.d);
        let n = paths.len();
        if from >= n || to >= n || from == to {
            return false;
        }
        let fp = &paths[from];
        let Some(src) = parent_list(&mut self.d.signal, fp) else { return false };
        let moved = src.remove(fp[fp.len() - 1]);
        drop_empty_groups(&mut self.d.signal, fp[..fp.len() - 1].to_vec());
        let after = wave_lane_paths(&self.d);
        let target = if to > from { to - 1 } else { to };
        let Some(tp) = after.get(target) else {
            self.d.signal.push(moved);
            return true;
        };
        let ix = tp[tp.len() - 1] + usize::from(to > from);
        match parent_list(&mut self.d.signal, tp) {
            Some(dst) => dst.insert(ix, moved),
            None => self.d.signal.push(moved),
        }
        true
    }

    /// Adds a signal after `after_lane` (in its group; at the end when `None` or out of range).
    /// An empty wave becomes `0` held over the diagram's length. Returns the new lane.
    pub fn add_signal(&mut self, after_lane: Option<usize>, name: &str, wave: &str) -> usize {
        let mut s = WaveSignal::new(name, wave);
        if s.wave.is_empty() {
            let n = ((self.cycles() - 1e-9).ceil() as usize).max(1);
            s.wave = format!("0{}", ".".repeat(n - 1));
        }
        let paths = wave_lane_paths(&self.d);
        let Some((lane, p)) = after_lane.and_then(|l| paths.get(l).map(|p| (l, p))) else {
            self.d.signal.push(WaveItem::Signal(s));
            return self.lane_count() - 1;
        };
        let ix = p[p.len() - 1] + 1;
        match parent_list(&mut self.d.signal, p) {
            Some(list) => list.insert(ix, WaveItem::Signal(s)),
            None => self.d.signal.push(WaveItem::Signal(s)),
        }
        lane + 1
    }

    /// Removes a lane (and the groups it leaves empty, and edges left without a node).
    pub fn remove_signal(&mut self, lane: usize) -> bool {
        let paths = wave_lane_paths(&self.d);
        let Some(p) = paths.get(lane) else { return false };
        if let Some(list) = parent_list(&mut self.d.signal, p) {
            list.remove(p[p.len() - 1]);
        }
        drop_empty_groups(&mut self.d.signal, p[..p.len() - 1].to_vec());
        self.prune_edges();
        true
    }

    pub fn rename_signal(&mut self, lane: usize, name: &str) -> bool {
        match self.sig(lane) {
            Some(s) if s.name != name => {
                s.name = name.to_owned();
                true
            }
            _ => false,
        }
    }

    /// Groups lanes [first_lane, last_lane] (the outermost items holding them, at one level).
    pub fn group(&mut self, first_lane: usize, last_lane: usize, label: &str) -> bool {
        let (first, last) = (first_lane.min(last_lane), first_lane.max(last_lane));
        let paths = wave_lane_paths(&self.d);
        let (Some(a), Some(b)) = (paths.get(first), paths.get(last)) else { return false };
        // climb to a common parent: the outermost items containing each lane at the same level
        let mut common = 0;
        while common + 1 < a.len() && common + 1 < b.len() && a[common] == b[common] {
            common += 1;
        }
        let (a, b) = (&a[..=common], &b[..=common]);
        if a[..common] != b[..common] {
            return false;
        }
        let (i0, i1) = (a[common], b[common]);
        let Some(list) = parent_list(&mut self.d.signal, a) else { return false };
        if i1 < i0 || i1 >= list.len() {
            return false;
        }
        let kids: Vec<WaveItem> = list.drain(i0..=i1).collect();
        list.insert(i0, WaveItem::group(label, kids));
        true
    }

    /// Dissolves the group containing `lane`.
    pub fn ungroup(&mut self, lane: usize) -> bool {
        let paths = wave_lane_paths(&self.d);
        let Some(p) = paths.get(lane) else { return false };
        let gp = &p[..p.len() - 1];
        let Some(&gi) = gp.last() else { return false };
        let Some(list) = parent_list(&mut self.d.signal, gp) else { return false };
        let g = list.remove(gi);
        let kids = match g {
            WaveItem::Group(g) => g.children,
            other => vec![other],
        };
        list.splice(gi..gi, kids);
        true
    }

    /// The group nesting of a lane.
    pub fn group_depth(&self, lane: usize) -> usize {
        wave_lane_paths(&self.d).get(lane).map_or(0, |p| p.len() - 1)
    }

    // --- edges ------------------------------------------------------------------------------

    /// The node at a cell, created with the first free name when there is none.
    pub fn ensure_node(&mut self, lane: usize, cell: usize) -> Option<char> {
        let mut used = BTreeSet::new();
        collect_nodes(&self.d.signal, &mut used);
        let s = self.sig(lane)?;
        let mut node: Vec<char> = s.node.chars().collect();
        if let Some(&c) = node.get(cell)
            && c != '.'
            && !c.is_whitespace()
        {
            return Some(c);
        }
        let pick = NODE_ALPHABET.chars().find(|c| !used.contains(c))?;
        if node.len() <= cell {
            node.resize(cell + 1, '.');
        }
        node[cell] = pick;
        s.node = node.into_iter().collect();
        Some(pick)
    }

    /// Creates / reuses nodes at the two cells and appends an edge; returns its index.
    pub fn add_edge(&mut self, from: (usize, usize), to: (usize, usize), arrow: &str, label: &str) -> Option<usize> {
        let a = self.ensure_node(from.0, from.1)?;
        let b = self.ensure_node(to.0, to.1)?;
        if a == b {
            return None;
        }
        let mut e = parse_edge(&format!("{a}{arrow}{b}"));
        e.label = label.to_owned();
        self.d.edge.push(format_edge(&e));
        Some(self.d.edge.len() - 1)
    }

    pub fn set_edge_label(&mut self, index: usize, label: &str) -> bool {
        let Some(text) = self.d.edge.get_mut(index) else { return false };
        let mut e = parse_edge(text);
        if !e.valid || e.label == label {
            return false;
        }
        e.label = label.to_owned();
        *text = format_edge(&e);
        true
    }

    pub fn set_edge_arrow(&mut self, index: usize, arrow: &str) -> bool {
        let Some(text) = self.d.edge.get_mut(index) else { return false };
        let mut e = parse_edge(text);
        if !e.valid || e.arrow == arrow {
            return false;
        }
        e.arrow = arrow.to_owned();
        *text = format_edge(&e);
        true
    }

    pub fn remove_edge(&mut self, index: usize) -> bool {
        if index >= self.d.edge.len() {
            return false;
        }
        self.d.edge.remove(index);
        true
    }

    /// Removes the edges whose nodes no longer exist.
    pub fn prune_edges(&mut self) {
        let mut nodes = BTreeSet::new();
        collect_nodes(&self.d.signal, &mut nodes);
        self.d.edge.retain(|s| {
            let e = parse_edge(s);
            !(e.valid && (!nodes.contains(&e.from) || !nodes.contains(&e.to)))
        });
    }

    /// The diagram length in cycles.
    pub fn cycles(&self) -> f64 {
        (0..self.lane_count())
            .filter_map(|i| self.signal(i))
            .map(|s| s.wave.chars().count() as f64 * s.period_or_1() - s.phase_or_0())
            .fold(0.0, f64::max)
    }
}
