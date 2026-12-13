//! ERC-lite: unconnected pins, single-pin nets, shorted power nets, dangling wire ends, no-connect
//! on a connected net, bus problems, duplicate designators.

use crate::cells;
use crate::net_model::{NetModel, PinRef};
use crate::roles::{Role, label_name, net_role, pin_info, symbol_local_id};
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Document, Shape, ShapeId};
use std::collections::BTreeMap;

/// How bad an ERC issue is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
}

/// One ERC finding.
#[derive(Clone, Debug, PartialEq)]
pub struct ErcIssue {
    pub severity: Severity,
    /// `unconnected-pin`, `single-pin-net`, `no-pin-net`, `shorted-power`, `multiple-names`,
    /// `nc-connected`, `dangling-wire`, `bus-unnamed`, `bus-member`, `duplicate-refdes`.
    pub code: &'static str,
    /// The message shown to the user.
    pub message: String,
    /// The page to show.
    pub page: usize,
    /// The shapes to select (wires of the net, the component, the designated shapes).
    pub shapes: Vec<ShapeId>,
    /// Where the problem is (page mm), when it has a place.
    pub pos: Option<Point>,
}

impl ErcIssue {
    fn new(severity: Severity, code: &'static str, message: String, page: usize, shapes: Vec<ShapeId>) -> Self {
        ErcIssue { severity, code, message, page, shapes, pos: None }
    }

    fn at(mut self, pos: Option<Point>) -> Self {
        self.pos = pos;
        self
    }
}

/// The designator of a shape, else its symbol's local id.
fn ref_of(s: &Shape) -> String {
    let r = s.text_value(cells::REF_DES);
    if r.is_empty() { symbol_local_id(s) } else { r }
}

struct Ctx<'a> {
    doc: &'a Document,
}

impl Ctx<'_> {
    fn shape(&self, page: usize, id: ShapeId) -> Option<&Shape> {
        self.doc.pages.get(page).and_then(|p| p.shape(id))
    }

    /// `R1.2`, or `U1.3 (IN+)` when the pin has a distinct name.
    fn pin_label(&self, p: &PinRef) -> String {
        let Some(s) = self.shape(p.page, p.shape) else { return "?".into() };
        let info = pin_info(s, p.pin);
        let mut t = format!("{}.{}", ref_of(s), info.number);
        if !info.name.is_empty() && info.name != info.number {
            t.push_str(&format!(" ({})", info.name));
        }
        t
    }

    fn pin_pos(&self, p: &PinRef) -> Option<Point> {
        self.shape(p.page, p.shape).map(|s| s.connection_point_on_page(p.pin))
    }
}

impl NetModel {
    /// The ERC issues of `doc` (the document this model was last updated with): errors first, then
    /// by page.
    pub fn erc(&self, doc: &Document) -> Vec<ErcIssue> {
        let ctx = Ctx { doc };
        let mut out = Vec::new();
        for p in self.unconnected_pins() {
            // Only designated components.
            if ctx.shape(p.page, p.shape).is_none_or(|s| s.text_value(cells::REF_DES).is_empty()) {
                continue;
            }
            let message = format!("Unconnected pin {}", ctx.pin_label(p));
            out.push(
                ErcIssue::new(Severity::Warning, "unconnected-pin", message, p.page, vec![p.shape]).at(ctx.pin_pos(p)),
            );
        }
        self.net_issues(&ctx, &mut out);
        for (page, wire, pos) in self.dangling_ends() {
            let issue =
                ErcIssue::new(Severity::Warning, "dangling-wire", "Wire end not connected".into(), page, vec![wire]);
            out.push(issue.at(Some(pos)));
        }
        self.bus_issues(&mut out);
        duplicate_issues(doc, &mut out);
        // Stable: errors first, then by page.
        out.sort_by_key(|e| (e.severity != Severity::Error, e.page));
        out
    }

    fn net_issues(&self, ctx: &Ctx<'_>, out: &mut Vec<ErcIssue>) {
        for n in self.nets() {
            let shapes: Vec<ShapeId> = n.wires.iter().map(|w| w.id).collect();
            let page = n.pins.first().map(|p| p.page).or_else(|| n.wires.first().map(|w| w.page)).unwrap_or(0);
            let pos = n.pins.first().and_then(|p| ctx.pin_pos(p));
            let issue =
                |severity, code, message: String| ErcIssue::new(severity, code, message, page, shapes.clone()).at(pos);
            let mut powers: Vec<String> = n
                .ports
                .iter()
                .filter_map(|port| ctx.shape(port.page, port.id))
                .filter(|s| net_role(s) == Role::Power)
                .map(label_name)
                .collect();
            powers.sort();
            powers.dedup();
            if powers.len() >= 2 {
                out.push(issue(Severity::Error, "shorted-power", format!("Power nets shorted: {}", powers.join(", "))));
            } else if n.names.len() >= 2 {
                out.push(issue(
                    Severity::Warning,
                    "multiple-names",
                    format!("Net has several names: {}", n.names.join(", ")),
                ));
            }
            if n.no_connect && (n.pins.len() >= 2 || !n.wires.is_empty()) {
                out.push(issue(
                    Severity::Warning,
                    "nc-connected",
                    format!("No-connect marker on connected net {}", n.name),
                ));
            }
            // A lone power port is a supply connection.
            if let [only] = n.pins.as_slice()
                && !n.no_connect
                && !n.global
            {
                let message = format!("Net {} has only one pin ({})", n.name, ctx.pin_label(only));
                out.push(issue(Severity::Warning, "single-pin-net", message));
            }
            if n.pins.is_empty() && !n.wires.is_empty() && !n.global {
                out.push(issue(Severity::Warning, "no-pin-net", format!("Net {} connects no pins", n.name)));
            }
        }
    }

    fn bus_issues(&self, out: &mut Vec<ErcIssue>) {
        for b in self.buses() {
            if b.name.is_empty() {
                let page = b.wires.first().map_or(0, |w| w.page);
                let shapes = b.wires.iter().map(|w| w.id).collect();
                out.push(ErcIssue::new(
                    Severity::Warning,
                    "bus-unnamed",
                    "Bus without a name label".into(),
                    page,
                    shapes,
                ));
            }
        }
        for n in self.nets() {
            if n.bus.is_empty() || n.bus_member {
                continue;
            }
            let message = if n.named {
                format!("Net {} is not a member of bus {}", n.name, n.bus)
            } else {
                format!("Bus entry wire of bus {} has no member label", n.bus)
            };
            let page = n.wires.first().map_or(0, |w| w.page);
            let shapes = n.wires.iter().map(|w| w.id).collect();
            out.push(ErcIssue::new(Severity::Warning, "bus-member", message, page, shapes));
        }
    }
}

/// Duplicate designators, document-wide (designators ending in `?` are not numbered yet).
fn duplicate_issues(doc: &Document, out: &mut Vec<ErcIssue>) {
    let mut refs: BTreeMap<String, Vec<(usize, ShapeId)>> = BTreeMap::new();
    for (p, page) in doc.pages.iter().enumerate() {
        for s in &page.shapes {
            let r = s.text_value(cells::REF_DES);
            if !r.is_empty() && !r.ends_with('?') {
                refs.entry(r).or_default().push((p, s.id));
            }
        }
    }
    for (r, list) in refs {
        if list.len() < 2 {
            continue;
        }
        let message = format!("Duplicate designator {r} ({}x)", list.len());
        let shapes = list.iter().map(|&(_, id)| id).collect();
        out.push(ErcIssue::new(Severity::Error, "duplicate-refdes", message, list[0].0, shapes));
    }
}
