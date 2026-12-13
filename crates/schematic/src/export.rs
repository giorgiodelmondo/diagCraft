//! Netlist and bill-of-materials export.

use crate::annotate::{ref_des_cmp, ref_des_prefix};
use crate::cells;
use crate::net_model::{Net, NetModel};
use crate::roles::{PinInfo, Role, net_role, pin_info};
use diagcraft_model::{Document, ShapeId};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// A designated component.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Component {
    pub page: usize,
    pub id: ShapeId,
    /// `Prop.RefDes`, trimmed.
    pub reference: String,
    /// `Prop.Value`.
    pub value: String,
    /// `Prop.Footprint`.
    pub footprint: String,
    /// The library symbol id `<library>:<symbol>`.
    pub symbol: String,
    /// `Prop.Description`.
    pub description: String,
    /// Other `Prop.*` fields (without the `Prop.` prefix), by name.
    pub fields: BTreeMap<String, String>,
    /// Pin metadata per connection point.
    pub pins: Vec<PinInfo>,
}

fn library_part(symbol: &str) -> (&str, &str) {
    symbol.split_once(':').unwrap_or((symbol, ""))
}

/// Designated components of the document (`Prop.RefDes` set and not starting with `#`; labels and
/// ports excluded), in natural designator order.
pub fn components(doc: &Document) -> Vec<Component> {
    let mut out = Vec::new();
    for (p, page) in doc.pages.iter().enumerate() {
        for s in &page.shapes {
            if s.is_connector() || net_role(s) != Role::None {
                continue;
            }
            let reference = s.text_value(cells::REF_DES).trim().to_owned();
            if reference.is_empty() || reference.starts_with('#') {
                continue;
            }
            let fixed = [cells::REF_DES, cells::VALUE, cells::FOOTPRINT, cells::DESCRIPTION];
            let fields = s
                .cells
                .iter()
                .filter(|(k, _)| k.starts_with("Prop.") && k.matches('.').count() == 1 && !fixed.contains(&k.as_str()))
                .map(|(k, c)| (k["Prop.".len()..].to_owned(), c.value.to_text()))
                .collect();
            out.push(Component {
                page: p,
                id: s.id,
                reference,
                value: s.text_value(cells::VALUE),
                footprint: s.text_value(cells::FOOTPRINT),
                symbol: s.text_value(cells::SYMBOL),
                description: s.text_value(cells::DESCRIPTION),
                fields,
                pins: (0..s.connections.len()).map(|k| pin_info(s, k)).collect(),
            });
        }
    }
    out.sort_by(|a, b| ref_des_cmp(&a.reference, &b.reference));
    out
}

/// An S-expression string.
fn sx(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A CSV field, quoted when needed.
fn csv(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_owned() }
}

/// Numeric pin numbers first, in numeric order; then the others as text.
fn pin_number_cmp(a: &str, b: &str) -> Ordering {
    match (a.trim().parse::<i32>(), b.trim().parse::<i32>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

struct Node {
    reference: String,
    pin: String,
    name: String,
    kind: String,
}

/// The designated pins of a net, by designator and pin number.
fn net_nodes(doc: &Document, net: &Net) -> Vec<Node> {
    let mut out: Vec<Node> = net
        .pins
        .iter()
        .filter_map(|p| {
            let s = doc.pages.get(p.page)?.shape(p.shape)?;
            let reference = s.text_value(cells::REF_DES).trim().to_owned();
            if reference.is_empty() {
                return None;
            }
            let info = pin_info(s, p.pin);
            Some(Node { reference, pin: info.number, name: info.name, kind: info.kind })
        })
        .collect();
    out.sort_by(|a, b| ref_des_cmp(&a.reference, &b.reference).then_with(|| pin_number_cmp(&a.pin, &b.pin)));
    out
}

/// Whether a net is only a no-connect marker on one pin (left out of netlists).
fn is_nc_only(n: &Net) -> bool {
    n.no_connect && n.pins.len() <= 1
}

/// Nets in export order: named nets first (alphabetically), then automatic ones (N$1, N$2, ...).
/// Nets without pins and single-pin no-connect nets are left out.
fn export_nets(nets: &NetModel) -> Vec<&Net> {
    let mut out: Vec<&Net> = nets.nets().iter().filter(|n| !is_nc_only(n) && !n.pins.is_empty()).collect();
    out.sort_by(|a, b| b.named.cmp(&a.named).then_with(|| ref_des_cmp(&a.name, &b.name)));
    out
}

/// KiCad netlist (S-expression, version "E"): components with lib source and fields, nets with
/// nodes (ref, pin, pin function, pin type). `source` is the design file name.
pub fn kicad_netlist(doc: &Document, nets: &NetModel, source: &str) -> String {
    let mut o = String::from("(export (version \"E\")\n");
    o += &format!("  (design\n    (source {})\n    (tool \"lDiagrams\"))\n", sx(source));
    o += "  (components";
    for c in components(doc) {
        o += &format!(
            "\n    (comp (ref {})\n      (value {})\n      (footprint {})",
            sx(&c.reference),
            sx(&c.value),
            sx(&c.footprint)
        );
        if !c.description.is_empty() {
            o += &format!("\n      (description {})", sx(&c.description));
        }
        let (lib, part) = library_part(&c.symbol);
        o += &format!("\n      (libsource (lib {}) (part {}) (description {}))", sx(lib), sx(part), sx(&c.description));
        for (k, v) in &c.fields {
            o += &format!("\n      (property (name {}) (value {}))", sx(k), sx(v));
        }
        o += &format!("\n      (tstamps {}))", sx(&c.id.to_string()));
    }
    o += ")\n  (nets";
    for (code, n) in export_nets(nets).into_iter().enumerate() {
        o += &format!("\n    (net (code {}) (name {})", sx(&(code + 1).to_string()), sx(&n.name));
        for node in net_nodes(doc, n) {
            o += &format!("\n      (node (ref {}) (pin {})", sx(&node.reference), sx(&node.pin));
            if !node.name.is_empty() {
                o += &format!(" (pinfunction {})", sx(&node.name));
            }
            if !node.kind.is_empty() {
                o += &format!(" (pintype {})", sx(&node.kind));
            }
            o.push(')');
        }
        o.push(')');
    }
    o += "))\n";
    o
}

/// A SPICE node name: ground nets (GND, 0, AGND, GNDA) are `0`; blanks and `(),=` become `_`.
fn spice_node(name: &str) -> String {
    if matches!(name.to_uppercase().as_str(), "GND" | "0" | "AGND" | "GNDA") {
        return "0".into();
    }
    name.chars().map(|c| if c.is_whitespace() || "(),=".contains(c) { '_' } else { c }).collect()
}

/// SPICE element letters; J (JFET) only for JFET symbols, since J is the usual connector prefix.
const ELEMENT_LETTERS: &str = "RCLDQMVIEFGHB";

fn spice_line(c: &Component, nets: &NetModel) -> String {
    let mut order: Vec<usize> = (0..c.pins.len()).collect();
    order.sort_by(|&a, &b| pin_number_cmp(&c.pins[a].number, &c.pins[b].number));
    let first = c.reference.chars().next().map(|ch| ch.to_uppercase().next().unwrap_or(ch));
    let element = first.is_some_and(|f| ELEMENT_LETTERS.contains(f) || (f == 'J' && c.symbol.contains("jfet")));
    let mut fields = vec![if element { c.reference.clone() } else { format!("X{}", c.reference) }];
    for k in order {
        fields.push(match nets.net_of_pin(c.page, c.id, k) {
            Some(n) if !is_nc_only(n) => spice_node(&n.name),
            _ => format!("NC_{}_{}", c.reference, c.pins[k].number),
        });
    }
    let mut value = c.value.clone();
    if value.is_empty() {
        value = if element { "?".into() } else { library_part(&c.symbol).1.to_owned() };
    }
    fields.push(if value.contains(' ') { format!("{{{value}}}") } else { value });
    fields.join(" ")
}

/// SPICE-style netlist: one element line per component, nodes in pin-number order (ground nets
/// GND / 0 -> 0, unconnected pins -> `NC_<ref>_<pin>`); designators not starting with a SPICE
/// element letter become subcircuit instances `X<ref> ... <value>`.
pub fn spice_netlist(doc: &Document, nets: &NetModel, title: &str) -> String {
    let mut o = format!("* {}\n* generated by lDiagrams\n", if title.is_empty() { "netlist" } else { title });
    for c in components(doc) {
        o += &spice_line(&c, nets);
        o.push('\n');
    }
    o += ".end\n";
    o
}

/// Flat CSV netlist: `Net,Ref,Pin,PinName,PinType`.
pub fn csv_netlist(doc: &Document, nets: &NetModel) -> String {
    let mut o = String::from("Net,Ref,Pin,PinName,PinType\n");
    for n in export_nets(nets) {
        for node in net_nodes(doc, n) {
            let row = [&n.name, &node.reference, &node.pin, &node.name, &node.kind].map(|s| csv(s));
            o += &row.join(",");
            o.push('\n');
        }
    }
    o
}

/// BOM CSV grouped by value + footprint + symbol + fields:
/// `Item,Qty,Reference,Value,Footprint,Symbol,<fields>`.
pub fn bom_csv(doc: &Document) -> String {
    let comps = components(doc);
    let mut field_names: Vec<&str> = comps.iter().flat_map(|c| c.fields.keys().map(String::as_str)).collect();
    field_names.sort_unstable();
    field_names.dedup();

    struct Group<'a> {
        refs: Vec<&'a str>,
        first: &'a Component,
    }
    let mut groups: Vec<Group<'_>> = Vec::new();
    let mut by_key: HashMap<Vec<&str>, usize> = HashMap::new();
    for c in &comps {
        let mut key = vec![c.value.as_str(), c.footprint.as_str(), c.symbol.as_str()];
        key.extend(field_names.iter().map(|f| c.fields.get(*f).map_or("", String::as_str)));
        let gi = *by_key.entry(key).or_insert_with(|| {
            groups.push(Group { refs: Vec::new(), first: c });
            groups.len() - 1
        });
        groups[gi].refs.push(&c.reference);
    }
    groups.sort_by(|a, b| {
        let (ra, rb) = (a.refs.first().copied().unwrap_or_default(), b.refs.first().copied().unwrap_or_default());
        ref_des_prefix(ra).cmp(ref_des_prefix(rb)).then_with(|| ref_des_cmp(ra, rb))
    });

    let mut header = vec!["Item", "Qty", "Reference", "Value", "Footprint", "Symbol"];
    header.extend(field_names.iter().copied());
    let mut o = header.join(",");
    o.push('\n');
    for (item, g) in groups.iter_mut().enumerate() {
        g.refs.sort_by(|a, b| ref_des_cmp(a, b));
        let mut row = vec![
            (item + 1).to_string(),
            g.refs.len().to_string(),
            csv(&g.refs.join(", ")),
            csv(&g.first.value),
            csv(&g.first.footprint),
            csv(&g.first.symbol),
        ];
        row.extend(field_names.iter().map(|f| csv(g.first.fields.get(*f).map_or("", String::as_str))));
        o += &row.join(",");
        o.push('\n');
    }
    o
}

/// Writes `text` to `path` as UTF-8, through a temporary file renamed into place.
pub fn write_text_file(path: &Path, text: &str) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, text.as_bytes())?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}
