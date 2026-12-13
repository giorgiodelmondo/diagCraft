//! Connectivity of a whole document: nets, buses, junction dots, unconnected pins.

use crate::cells;
use crate::roles::{Role, expand_bus_name, is_bus, label_name, net_role, pin_info};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Color, Document, GlueMode, Page, Shape, ShapeId, names, resolve_endpoint};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

/// A component pin: connection point `pin` of shape `shape` on page `page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PinRef {
    pub page: usize,
    pub shape: ShapeId,
    pub pin: usize,
}

/// A shape on page `page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemRef {
    pub page: usize,
    pub id: ShapeId,
}

/// An electrical net.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    /// Index in [`NetModel::nets`].
    pub index: usize,
    /// The net name: the first power name, else the first label name, else automatic (`N$k`).
    pub name: String,
    /// Named by a net label or power port.
    pub named: bool,
    /// Named by a power port (joins across pages).
    pub global: bool,
    /// Every label / power name on the net (powers first, each group sorted).
    pub names: Vec<String>,
    /// Component pins (symbols that are not labels, ports or junctions).
    pub pins: Vec<PinRef>,
    /// Connectors.
    pub wires: Vec<ItemRef>,
    /// Labels, power ports, flags and no-connect markers on the net.
    pub ports: Vec<ItemRef>,
    /// A no-connect marker is attached.
    pub no_connect: bool,
    /// A power flag is attached.
    pub power_flag: bool,
    /// The bus name when reached through a bus entry; empty otherwise.
    pub bus: String,
    /// The net's name is one of the members of [`bus`](Self::bus).
    pub bus_member: bool,
}

impl Net {
    /// Whether the net reaches anything electrical: a component pin, a label, power port, flag or
    /// marker, or a bus. Connectors among plain drawing shapes make nets that do not.
    pub fn is_electrical(&self) -> bool {
        !self.pins.is_empty() || !self.ports.is_empty() || self.named || !self.bus.is_empty()
    }

    /// `REF.number` of every component pin (`?` for undesignated shapes), sorted: the net list's
    /// pin column.
    pub fn pin_labels(&self, doc: &Document) -> Vec<String> {
        let mut out: Vec<String> = self
            .pins
            .iter()
            .filter_map(|p| {
                let s = doc.pages.get(p.page)?.shape(p.shape)?;
                let r = s.text_value(cells::REF_DES);
                Some(format!("{}.{}", if r.is_empty() { "?" } else { &r }, pin_info(s, p.pin).number))
            })
            .collect();
        out.sort();
        out
    }

    /// What to show when the net is picked in a list: the page of its first pin (else of its first
    /// wire, else 0) and the net's wires on that page.
    pub fn select_target(&self) -> (usize, Vec<ShapeId>) {
        let page = self.pins.first().map(|p| p.page).or_else(|| self.wires.first().map(|w| w.page)).unwrap_or(0);
        (page, self.wires.iter().filter(|w| w.page == page).map(|w| w.id).collect())
    }
}

/// A bus: connected bus wires.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bus {
    /// Index in [`NetModel::buses`].
    pub index: usize,
    /// The label on the bus (`D[0..7]`); empty if unnamed.
    pub name: String,
    /// [`expand_bus_name`] of the name.
    pub members: Vec<String>,
    pub wires: Vec<ItemRef>,
    /// Bus entry shapes.
    pub entries: Vec<ItemRef>,
    /// Indices into [`NetModel::nets`] of the nets reached through the entries.
    pub member_nets: Vec<usize>,
}

/// A junction dot to draw (page mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub pos: Point,
    /// The line colour of the first wire at the dot.
    pub color: Color,
}

// --- helpers -----------------------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
struct Dsu {
    parent: Vec<usize>,
}

impl Dsu {
    fn add(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    /// Joins the sets of `a` and `b`; the smaller root stays the root.
    fn unite(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}

/// Coincidence key of a page position (0.01 mm grid).
pub(crate) fn point_key(p: Point) -> (i64, i64) {
    ((p.x * 100.0).round() as i64, (p.y * 100.0).round() as i64)
}

/// Whether `s` takes part in connectivity: library symbols, pins-only shapes, role shapes.
pub(crate) fn is_electrical(s: &Shape) -> bool {
    s.number(names::PINS_ONLY) != 0.0 || s.has_cell(names::NET_ROLE) || s.has_cell(cells::SYMBOL)
}

/// Reading order: page, then y (1e-6 tolerance), then x.
pub(crate) fn less_pos(page_a: usize, a: Point, page_b: usize, b: Point) -> bool {
    if page_a != page_b {
        return page_a < page_b;
    }
    if (a.y - b.y).abs() > 1e-6 {
        return a.y < b.y;
    }
    a.x < b.x
}

/// `k` of an automatic name `N$k`; 0 for other names.
fn auto_number(name: &str) -> u64 {
    name.strip_prefix("N$")
        .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|d| d.parse::<u32>().ok())
        .map_or(0, u64::from)
}

fn sort_dedup(v: &mut Vec<String>) {
    v.sort();
    v.dedup();
}

// --- per-page connectivity -----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum NodeKey {
    Pin(ShapeId, usize),
    Wire(ShapeId),
    /// A shape glued to without a pin (Perimeter / Dynamic glue).
    Body(ShapeId),
}

#[derive(Default)]
struct Graph {
    dsu: Dsu,
    nodes: HashMap<NodeKey, usize>,
}

impl Graph {
    fn node(&mut self, key: NodeKey) -> usize {
        if let Some(&n) = self.nodes.get(&key) {
            return n;
        }
        let n = self.dsu.add();
        self.nodes.insert(key, n);
        n
    }
}

/// A connected component of one page.
#[derive(Clone, Debug, Default)]
struct Comp {
    pins: Vec<PinRef>,
    wires: Vec<ShapeId>,
    ports: Vec<ShapeId>,
    labels: Vec<String>,
    powers: Vec<String>,
    role_pins: usize,
    bus: bool,
    no_connect: bool,
    flag: bool,
    anchor: Option<Point>,
}

impl Comp {
    fn add_anchor(&mut self, p: Point) {
        if self.anchor.is_none_or(|a| less_pos(0, p, 0, a)) {
            self.anchor = Some(p);
        }
    }
}

#[derive(Clone, Debug)]
struct Entry {
    id: ShapeId,
    bus_comp: Option<usize>,
    net_comp: Option<usize>,
}

#[derive(Default)]
struct DotAcc {
    pos: Point,
    ends: usize,
    pin: bool,
    color: Option<Color>,
    junction: Option<ShapeId>,
}

#[derive(Clone, Debug, Default)]
struct PageData {
    comps: Vec<Comp>,
    comp_of_pin: HashMap<(ShapeId, usize), usize>,
    lone_pins: Vec<PinRef>,
    entries: Vec<Entry>,
    dots: Vec<Dot>,
    visible_junctions: HashSet<ShapeId>,
    dangling_ends: Vec<(ShapeId, Point)>,
}

impl PageData {
    fn build(page: &Page, page_index: usize) -> PageData {
        let mut data = PageData::default();
        let mut g = Graph::default();
        join_coinciding_pins(page, &mut g);
        data.join_wires(page, &mut g);
        data.collect_components(page, page_index, &mut g);
        data
    }

    /// Wires join what their ends are glued to; collects dangling ends and junction dots.
    fn join_wires(&mut self, page: &Page, g: &mut Graph) {
        let mut acc: HashMap<(i64, i64), DotAcc> = HashMap::new();
        for c in page.shapes.iter().filter(|s| s.is_connector()) {
            let w = g.node(NodeKey::Wire(c.id));
            for e in 0..2 {
                let ep = &c.ends[e];
                let target = if ep.mode == GlueMode::Free { None } else { ep.target.and_then(|t| page.shape(t)) };
                let Some(target) = target else {
                    self.dangling_ends.push((c.id, resolve_endpoint(page, c, e)));
                    continue;
                };
                match ep.pin.filter(|&p| ep.mode == GlueMode::Pinned && p < target.connections.len()) {
                    Some(pin) => {
                        let n = g.node(NodeKey::Pin(target.id, pin));
                        g.dsu.unite(w, n);
                        let p = target.connection_point_on_page(pin);
                        let a = acc.entry(point_key(p)).or_default();
                        a.pos = p;
                        a.ends += 1;
                        a.color.get_or_insert_with(|| c.line_color());
                        match net_role(target) {
                            Role::Junction => a.junction = Some(target.id),
                            Role::None if is_electrical(target) => a.pin = true,
                            _ => {}
                        }
                    }
                    None => {
                        let n = g.node(NodeKey::Body(target.id));
                        g.dsu.unite(w, n);
                    }
                }
            }
        }
        for a in acc.into_values() {
            if a.ends >= 3 || (a.ends >= 2 && a.pin) {
                self.dots.push(Dot { pos: a.pos, color: a.color.unwrap_or(Color::BLACK) });
                if let Some(j) = a.junction {
                    self.visible_junctions.insert(j);
                }
            }
        }
        self.dots.sort_by(|a, b| {
            if less_pos(0, a.pos, 0, b.pos) {
                std::cmp::Ordering::Less
            } else if less_pos(0, b.pos, 0, a.pos) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
    }

    fn collect_components(&mut self, page: &Page, page_index: usize, g: &mut Graph) {
        let mut comp_of_root: HashMap<usize, usize> = HashMap::new();
        let mut comp_of = |g: &mut Graph, comps: &mut Vec<Comp>, key: NodeKey| -> usize {
            let n = g.node(key);
            let r = g.dsu.find(n);
            *comp_of_root.entry(r).or_insert_with(|| {
                comps.push(Comp::default());
                comps.len() - 1
            })
        };
        for s in &page.shapes {
            if s.is_connector() {
                let ci = comp_of(g, &mut self.comps, NodeKey::Wire(s.id));
                let comp = &mut self.comps[ci];
                comp.wires.push(s.id);
                comp.bus |= is_bus(s);
                for e in 0..2 {
                    comp.add_anchor(resolve_endpoint(page, s, e));
                }
                continue;
            }
            if !is_electrical(s) {
                continue;
            }
            let role = net_role(s);
            for k in 0..s.connections.len() {
                let ci = comp_of(g, &mut self.comps, NodeKey::Pin(s.id, k));
                self.comp_of_pin.insert((s.id, k), ci);
                add_role_pin(&mut self.comps[ci], s, k, role, page_index);
            }
            if role == Role::BusEntry && s.connections.len() >= 2 {
                self.entries.push(Entry {
                    id: s.id,
                    bus_comp: self.comp_of_pin.get(&(s.id, 0)).copied(),
                    net_comp: self.comp_of_pin.get(&(s.id, 1)).copied(),
                });
            }
        }
        for c in &mut self.comps {
            c.labels.retain(|l| !l.is_empty());
            c.powers.retain(|l| !l.is_empty());
            if c.pins.len() == 1 && c.wires.is_empty() && c.role_pins == 0 {
                self.lone_pins.push(c.pins[0]);
            }
        }
    }
}

/// Pins of electrical shapes; exactly coinciding pins of different shapes are joined.
fn join_coinciding_pins(page: &Page, g: &mut Graph) {
    let mut at_point: HashMap<(i64, i64), (usize, ShapeId)> = HashMap::new();
    for s in page.shapes.iter().filter(|s| !s.is_connector() && is_electrical(s)) {
        for k in 0..s.connections.len() {
            let n = g.node(NodeKey::Pin(s.id, k));
            match at_point.get(&point_key(s.connection_point_on_page(k))) {
                None => {
                    at_point.insert(point_key(s.connection_point_on_page(k)), (n, s.id));
                }
                Some(&(other, id)) if id != s.id => g.dsu.unite(n, other),
                Some(_) => {}
            }
        }
    }
}

fn add_role_pin(comp: &mut Comp, s: &Shape, k: usize, role: Role, page_index: usize) {
    match role {
        Role::None => {
            comp.pins.push(PinRef { page: page_index, shape: s.id, pin: k });
            comp.add_anchor(s.connection_point_on_page(k));
        }
        Role::Label | Role::Power => {
            if role == Role::Label {
                comp.labels.push(label_name(s));
            } else {
                comp.powers.push(label_name(s));
            }
            comp.ports.push(s.id);
            comp.role_pins += 1;
        }
        Role::NoConnect | Role::Flag => {
            if role == Role::NoConnect {
                comp.no_connect = true;
            } else {
                comp.flag = true;
            }
            comp.ports.push(s.id);
            comp.role_pins += 1;
        }
        Role::Junction => comp.add_anchor(s.connection_point_on_page(k)),
        Role::BusEntry => {}
    }
}

/// Topology signature of a page: glue, roles, names, pin positions, wire cells. Equal signatures
/// mean equal per-page connectivity.
fn page_signature(page: &Page) -> String {
    let mut sig = String::with_capacity(page.shapes.len() * 64);
    let _ = write!(sig, "{:?}", page.id);
    for s in &page.shapes {
        let _ = write!(sig, "{}", s.id);
        if s.is_connector() {
            for ep in &s.ends {
                let _ = write!(sig, "{:?}{:?}{:?}", ep.mode, ep.target, ep.pin);
                if ep.mode == GlueMode::Free {
                    let _ = write!(sig, "{:?}", point_key(ep.point));
                }
            }
            let _ = write!(
                sig,
                "{}#{}#{}",
                s.text_value(cells::BUS),
                s.text_value(cells::NET_HINT),
                s.text_value(names::LINE_COLOR)
            );
            continue;
        }
        if !is_electrical(s) {
            continue;
        }
        let _ = write!(sig, "{}#{}#{}#", net_role(s).name(), label_name(s), s.text_value(cells::PINS));
        for k in 0..s.connections.len() {
            let _ = write!(sig, "{:?}", point_key(s.connection_point_on_page(k)));
        }
    }
    sig
}

// --- the model -----------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ItemKey {
    Wire(ShapeId),
    Pin(ShapeId, usize),
}

fn item_keys(n: &Net) -> impl Iterator<Item = ItemKey> + '_ {
    n.wires.iter().map(|w| ItemKey::Wire(w.id)).chain(n.pins.iter().map(|p| ItemKey::Pin(p.shape, p.pin)))
}

#[derive(Clone, Copy, Debug)]
struct Anchor {
    page: usize,
    pos: Point,
}

impl Default for Anchor {
    fn default() -> Self {
        Anchor { page: usize::MAX, pos: Point::ZERO }
    }
}

/// A component of the whole document: page and component index on that page.
#[derive(Clone, Copy, Debug)]
struct GComp {
    page: usize,
    comp: usize,
}

#[derive(Default)]
struct Group {
    members: Vec<usize>,
    bus: bool,
}

/// Connectivity of a whole document.
///
/// Call [`update`](Self::update) after every document change (it only rebuilds the pages whose
/// topology signature changed, and does nothing when none did), then query. Automatic net names
/// (`N$k`) stay with the wires and pins that carried them across updates; a fresh model takes them
/// from the `User.ldNet` hints of the wires.
#[derive(Clone, Debug, Default)]
pub struct NetModel {
    revision: u64,
    pages: Vec<PageData>,
    page_signatures: Vec<String>,
    nets: Vec<Net>,
    buses: Vec<Bus>,
    unconnected: Vec<PinRef>,
    net_by_name: HashMap<String, usize>,
    net_by_pin: HashMap<(usize, ShapeId, usize), usize>,
    net_by_wire: HashMap<(usize, ShapeId), usize>,
    net_by_shape: HashMap<(usize, ShapeId), usize>,
    bus_by_wire: HashMap<(usize, ShapeId), usize>,
    prev_name_by_item: HashMap<ItemKey, String>,
    auto_counter: u64,
}

impl NetModel {
    /// An empty model; call [`update`](Self::update).
    pub fn new() -> Self {
        NetModel::default()
    }

    /// The connectivity of `doc`.
    pub fn from_document(doc: &Document) -> Self {
        let mut m = NetModel::new();
        m.update(doc);
        m
    }

    /// Brings the model up to date with `doc`; returns whether the connectivity was rebuilt (the
    /// [`revision`](Self::revision) then increased).
    pub fn update(&mut self, doc: &Document) -> bool {
        if !self.scan_pages(doc) {
            return false;
        }
        self.revision += 1;
        self.rebuild(doc);
        true
    }

    /// Increases whenever the connectivity was rebuilt.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Every net (component pins, wires and ports), in a stable order.
    pub fn nets(&self) -> &[Net] {
        &self.nets
    }

    /// Every bus.
    pub fn buses(&self) -> &[Bus] {
        &self.buses
    }

    /// The net named `name`.
    pub fn net(&self, name: &str) -> Option<&Net> {
        self.net_by_name.get(name).map(|&i| &self.nets[i])
    }

    /// The net of connection point `pin` of `shape` (component pins and role pins: labels, ports).
    pub fn net_of_pin(&self, page: usize, shape: ShapeId, pin: usize) -> Option<&Net> {
        self.net_by_pin.get(&(page, shape, pin)).map(|&i| &self.nets[i])
    }

    /// The net of a wire (none for bus wires).
    pub fn net_of_wire(&self, page: usize, wire: ShapeId) -> Option<&Net> {
        self.net_by_wire.get(&(page, wire)).map(|&i| &self.nets[i])
    }

    /// The net of a wire, or of the first connected pin of a shape (a label, port or component).
    pub fn net_of_shape(&self, page: usize, shape: ShapeId) -> Option<&Net> {
        self.net_of_wire(page, shape).or_else(|| self.net_by_shape.get(&(page, shape)).map(|&i| &self.nets[i]))
    }

    /// The bus a bus wire belongs to.
    pub fn bus_of_wire(&self, page: usize, wire: ShapeId) -> Option<&Bus> {
        self.bus_by_wire.get(&(page, wire)).map(|&i| &self.buses[i])
    }

    /// Pins of symbols on no net (no wire, no coinciding pin); pins of type `no_connect` excluded.
    pub fn unconnected_pins(&self) -> &[PinRef] {
        &self.unconnected
    }

    /// Junction dots of a page: junction nodes with 3 or more wire ends, pins with 2 or more, in
    /// reading order.
    pub fn junction_dots(&self, page: usize) -> &[Dot] {
        self.pages.get(page).map_or(&[], |p| &p.dots)
    }

    /// Whether junction node `junction` of a page has a dot (3 or more wire ends).
    pub fn is_junction_visible(&self, page: usize, junction: ShapeId) -> bool {
        self.pages.get(page).is_some_and(|p| p.visible_junctions.contains(&junction))
    }

    /// Wire ends glued to nothing, per page: (wire, page position).
    pub(crate) fn dangling_ends(&self) -> impl Iterator<Item = (usize, ShapeId, Point)> + '_ {
        self.pages.iter().enumerate().flat_map(|(p, d)| d.dangling_ends.iter().map(move |&(w, pos)| (p, w, pos)))
    }

    // --- rebuild ---------------------------------------------------------------------------------

    /// Step 1: Per-page connectivity, rebuilt only where the topology signature changed.
    fn scan_pages(&mut self, doc: &Document) -> bool {
        let count = doc.pages.len();
        let mut any = self.pages.len() != count;
        self.pages.resize_with(count, PageData::default);
        self.page_signatures.resize(count, String::new());
        for (p, page) in doc.pages.iter().enumerate() {
            let sig = page_signature(page);
            if self.revision == 0 || self.page_signatures[p] != sig {
                self.pages[p] = PageData::build(page, p);
                self.page_signatures[p] = sig;
                any = true;
            }
        }
        any
    }

    fn rebuild(&mut self, doc: &Document) {
        let (all, global_index, groups) = self.merge_components();
        self.nets.clear();
        self.buses.clear();
        let mut net_of_global = vec![None; all.len()];
        let mut bus_of_global = vec![None; all.len()];
        let mut anchors = Vec::new();
        for g in groups.values() {
            if g.bus {
                let bi = self.buses.len();
                self.buses.push(self.make_bus(&all, g, bi));
                for &gi in &g.members {
                    bus_of_global[gi] = Some(bi);
                }
            } else if let Some((net, anchor)) = self.make_net(&all, g) {
                for &gi in &g.members {
                    net_of_global[gi] = Some(self.nets.len());
                }
                self.nets.push(Net { index: self.nets.len(), ..net });
                anchors.push(anchor);
            }
        }
        self.assign_auto_names(doc, &anchors);
        let global = |p: usize, c: Option<usize>, of: &[Option<usize>]| c.and_then(|c| of[global_index[p][c]]);
        self.build_lookups(doc, &|p, c| global(p, c, &net_of_global), &|p, c| global(p, c, &bus_of_global));
    }

    fn comp(&self, g: GComp) -> &Comp {
        &self.pages[g.page].comps[g.comp]
    }

    /// Step 2: Components merged across labels (per page) and power names (document-wide).
    fn merge_components(&self) -> (Vec<GComp>, Vec<Vec<usize>>, BTreeMap<usize, Group>) {
        let mut all = Vec::new();
        let mut global_index = Vec::with_capacity(self.pages.len());
        let mut power_names: HashSet<&str> = HashSet::new();
        for (p, d) in self.pages.iter().enumerate() {
            let mut idx = Vec::with_capacity(d.comps.len());
            for (c, comp) in d.comps.iter().enumerate() {
                idx.push(all.len());
                all.push(GComp { page: p, comp: c });
                power_names.extend(comp.powers.iter().map(String::as_str));
            }
            global_index.push(idx);
        }
        let mut dsu = Dsu::default();
        for _ in &all {
            dsu.add();
        }
        let mut by_key: HashMap<String, usize> = HashMap::new();
        let mut join = |dsu: &mut Dsu, key: String, gi: usize| match by_key.get(&key) {
            Some(&other) => dsu.unite(gi, other),
            None => {
                by_key.insert(key, gi);
            }
        };
        for (gi, &gc) in all.iter().enumerate() {
            let c = self.comp(gc);
            if c.bus {
                for n in &c.labels {
                    join(&mut dsu, format!("B|{}|{n}", gc.page), gi);
                }
                continue;
            }
            for n in &c.powers {
                join(&mut dsu, format!("P|{n}"), gi);
            }
            for n in &c.labels {
                let key =
                    if power_names.contains(n.as_str()) { format!("P|{n}") } else { format!("L|{}|{n}", gc.page) };
                join(&mut dsu, key, gi);
            }
        }
        let mut groups: BTreeMap<usize, Group> = BTreeMap::new();
        for (gi, &gc) in all.iter().enumerate() {
            let g = groups.entry(dsu.find(gi)).or_default();
            g.members.push(gi);
            g.bus |= self.comp(gc).bus;
        }
        (all, global_index, groups)
    }

    fn make_bus(&self, all: &[GComp], g: &Group, index: usize) -> Bus {
        let mut bus = Bus { index, ..Bus::default() };
        let mut labels = Vec::new();
        for &gi in &g.members {
            let gc = all[gi];
            let c = self.comp(gc);
            labels.extend(c.labels.iter().cloned());
            bus.wires.extend(c.wires.iter().map(|&id| ItemRef { page: gc.page, id }));
        }
        sort_dedup(&mut labels);
        bus.name = labels.into_iter().next().unwrap_or_default();
        bus.members = expand_bus_name(&bus.name);
        bus
    }

    /// Step 3: A net from a group of components; `None` when it is not relevant (a lone pin or port).
    fn make_net(&self, all: &[GComp], g: &Group) -> Option<(Net, Anchor)> {
        let mut net = Net::default();
        let (mut powers, mut labels) = (Vec::new(), Vec::new());
        let mut role_pins = 0;
        let mut anchor = Anchor::default();
        for &gi in &g.members {
            let gc = all[gi];
            let c = self.comp(gc);
            powers.extend(c.powers.iter().cloned());
            labels.extend(c.labels.iter().cloned());
            role_pins += c.role_pins;
            net.pins.extend_from_slice(&c.pins);
            net.wires.extend(c.wires.iter().map(|&id| ItemRef { page: gc.page, id }));
            net.ports.extend(c.ports.iter().map(|&id| ItemRef { page: gc.page, id }));
            net.no_connect |= c.no_connect;
            net.power_flag |= c.flag;
            if let Some(a) = c.anchor
                && less_pos(gc.page, a, anchor.page, anchor.pos)
            {
                anchor = Anchor { page: gc.page, pos: a };
            }
        }
        if net.wires.is_empty() && net.pins.len() + role_pins < 2 {
            return None;
        }
        sort_dedup(&mut powers);
        sort_dedup(&mut labels);
        labels.retain(|l| !powers.contains(l));
        if let Some(p) = powers.first() {
            net.name = p.clone();
            net.named = true;
            net.global = true;
        } else if let Some(l) = labels.first() {
            net.name = l.clone();
            net.named = true;
        }
        net.names = powers.into_iter().chain(labels).collect();
        Some((net, anchor))
    }

    /// Step 4: Automatic names: keep the previous name of the wires / pins, else the stored hint, else
    /// the next free `N$k`.
    fn assign_auto_names(&mut self, doc: &Document, anchors: &[Anchor]) {
        let mut used: HashSet<String> = self.nets.iter().filter(|n| n.named).map(|n| n.name.clone()).collect();
        let mut max_auto = self.auto_counter;
        for name in self.prev_name_by_item.values() {
            max_auto = max_auto.max(auto_number(name));
        }
        let mut unnamed: Vec<usize> = self.nets.iter().filter(|n| !n.named).map(|n| n.index).collect();
        unnamed.sort_by(|&a, &b| {
            let (x, y) = (anchors[a], anchors[b]);
            x.page
                .cmp(&y.page)
                .then_with(|| {
                    if (x.pos.y - y.pos.y).abs() > 1e-6 {
                        x.pos.y.total_cmp(&y.pos.y)
                    } else {
                        x.pos.x.total_cmp(&y.pos.x)
                    }
                })
                .then(a.cmp(&b))
        });
        let mut hint_votes: HashMap<usize, HashMap<String, usize>> = HashMap::new();
        for &idx in &unnamed {
            for w in &self.nets[idx].wires {
                let hint = doc.pages.get(w.page).and_then(|p| p.shape(w.id)).map(|s| s.text_value(cells::NET_HINT));
                if let Some(hint) = hint.filter(|h| !h.is_empty()) {
                    max_auto = max_auto.max(auto_number(&hint));
                    *hint_votes.entry(idx).or_default().entry(hint).or_default() += 1;
                }
            }
        }
        for &idx in &unnamed {
            let mut prev_votes: HashMap<String, usize> = HashMap::new();
            for k in item_keys(&self.nets[idx]) {
                if let Some(name) = self.prev_name_by_item.get(&k) {
                    *prev_votes.entry(name.clone()).or_default() += 1;
                }
            }
            let mut name = pick_vote(&prev_votes, &used);
            if name.is_empty() {
                name = hint_votes.get(&idx).map(|v| pick_vote(v, &used)).unwrap_or_default();
            }
            while name.is_empty() || used.contains(&name) {
                max_auto += 1;
                name = format!("N${max_auto}");
            }
            used.insert(name.clone());
            let n = &mut self.nets[idx];
            n.names = vec![name.clone()];
            n.name = name;
        }
        self.auto_counter = max_auto;
        self.prev_name_by_item.clear();
        for n in &self.nets {
            for k in item_keys(n) {
                self.prev_name_by_item.insert(k, n.name.clone());
            }
        }
    }

    /// Step 5: Lookups, bus members, unconnected pins.
    fn build_lookups(
        &mut self,
        doc: &Document,
        net_of: &dyn Fn(usize, Option<usize>) -> Option<usize>,
        bus_of: &dyn Fn(usize, Option<usize>) -> Option<usize>,
    ) {
        self.net_by_name.clear();
        self.net_by_pin.clear();
        self.net_by_wire.clear();
        self.net_by_shape.clear();
        self.bus_by_wire.clear();
        self.unconnected.clear();
        for n in &self.nets {
            self.net_by_name.insert(n.name.clone(), n.index);
            for w in &n.wires {
                self.net_by_wire.insert((w.page, w.id), n.index);
            }
            for p in &n.pins {
                self.net_by_pin.insert((p.page, p.shape, p.pin), n.index);
            }
        }
        for b in &self.buses {
            for w in &b.wires {
                self.bus_by_wire.insert((w.page, w.id), b.index);
            }
        }
        for p in 0..self.pages.len() {
            // Role pins (labels, ports) map to their net too, so that net_of_shape() works for them.
            for (&(shape, pin), &c) in &self.pages[p].comp_of_pin {
                if let Some(ni) = net_of(p, Some(c)) {
                    self.net_by_pin.entry((p, shape, pin)).or_insert(ni);
                }
            }
            for e in self.pages[p].entries.clone() {
                let Some(bi) = bus_of(p, e.bus_comp) else { continue };
                self.buses[bi].entries.push(ItemRef { page: p, id: e.id });
                let Some(ni) = net_of(p, e.net_comp) else { continue };
                let b = &mut self.buses[bi];
                let n = &mut self.nets[ni];
                n.bus = b.name.clone();
                n.bus_member = b.members.contains(&n.name);
                if !b.member_nets.contains(&ni) {
                    b.member_nets.push(ni);
                }
            }
            let page = &doc.pages[p];
            for pin in &self.pages[p].lone_pins {
                if page.shape(pin.shape).is_some_and(|s| pin_info(s, pin.pin).kind == "no_connect") {
                    continue;
                }
                self.unconnected.push(*pin);
            }
            for s in page.shapes.iter().filter(|s| !s.is_connector()) {
                if let Some(ni) = (0..s.connections.len()).find_map(|k| self.net_by_pin.get(&(p, s.id, k))) {
                    self.net_by_shape.insert((p, s.id), *ni);
                }
            }
        }
    }
}

/// The name with the most votes (ties: the smallest name), skipping used names; empty if none.
fn pick_vote(votes: &HashMap<String, usize>, used: &HashSet<String>) -> String {
    let mut best: Option<(&String, usize)> = None;
    for (name, &count) in votes {
        if used.contains(name) {
            continue;
        }
        if best.is_none_or(|(b, c)| count > c || (count == c && name < b)) {
            best = Some((name, count));
        }
    }
    best.map(|(n, _)| n.clone()).unwrap_or_default()
}
