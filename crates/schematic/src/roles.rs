//! Schematic roles of shapes, net names of labels and ports, pin metadata, bus names.

use crate::cells;
use diagcraft_model::Shape;

/// The schematic role of a shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Role {
    /// A component, or not electrical at all.
    #[default]
    None,
    /// A T-junction node.
    Junction,
    /// A net label (local to its page).
    Label,
    /// A power port (global net named by its text or value).
    Power,
    /// A no-connect marker.
    NoConnect,
    /// A bus entry (pin 0 on the bus, pin 1 on the member wire).
    BusEntry,
    /// A power flag (`PWR_FLAG`).
    Flag,
}

impl Role {
    /// The stored name (`User.ldNetRole`); empty for [`Role::None`].
    pub fn name(self) -> &'static str {
        match self {
            Role::Junction => "junction",
            Role::Label => "label",
            Role::Power => "power",
            Role::NoConnect => "noconnect",
            Role::BusEntry => "busentry",
            Role::Flag => "flag",
            Role::None => "",
        }
    }

    /// The role stored as `name`; [`Role::None`] for anything else.
    pub fn from_name(name: &str) -> Role {
        match name {
            "junction" => Role::Junction,
            "label" => Role::Label,
            "power" => Role::Power,
            "noconnect" => Role::NoConnect,
            "busentry" => Role::BusEntry,
            "flag" => Role::Flag,
            _ => Role::None,
        }
    }
}

/// The local part of a symbol id (`electronics:resistor` -> `resistor`).
pub(crate) fn symbol_local_id(s: &Shape) -> String {
    let id = s.text_value(cells::SYMBOL);
    id.rsplit(':').next().unwrap_or_default().to_owned()
}

/// The role of a shape: the `User.ldNetRole` cell, else derived from the library symbol id (files
/// written before the role cell existed). Connectors have none.
pub fn net_role(s: &Shape) -> Role {
    if s.is_connector() {
        return Role::None;
    }
    let r = s.text_value(cells::NET_ROLE);
    if !r.is_empty() {
        return Role::from_name(&r);
    }
    match symbol_local_id(s).as_str() {
        "" => Role::None,
        "junction" => Role::Junction,
        "no_connect" => Role::NoConnect,
        "net_label" | "global_label" => Role::Label,
        "bus_entry" => Role::BusEntry,
        "power_flag" => Role::Flag,
        _ if s.connections.len() == 1
            && s.text_value(cells::REF_DES).is_empty()
            && pin_info(s, 0).kind == "power_in"
            && !s.text_value(cells::VALUE).is_empty() =>
        {
            Role::Power
        }
        _ => Role::None,
    }
}

/// The net name carried by a label or power port: the first line of its text, else `Prop.Value`.
pub fn label_name(s: &Shape) -> String {
    let first = s.text.split('\n').next().unwrap_or_default().trim();
    if !first.is_empty() {
        return first.to_owned();
    }
    s.text_value(cells::VALUE).trim().to_owned()
}

/// Whether `c` is a bus wire (a connector with `User.ldBus` set).
pub fn is_bus(c: &Shape) -> bool {
    c.is_connector() && c.number(cells::BUS) != 0.0
}

/// Pin metadata of a library symbol connection point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinInfo {
    /// The pin number (index + 1 when the symbol has no metadata).
    pub number: String,
    /// The pin name; may be empty.
    pub name: String,
    /// The KiCad pin type name (`passive`, `power_in`, `no_connect`, ...); may be empty.
    pub kind: String,
}

/// Pin metadata of connection point `pin` (`User.ldPins` = `number|name|type;...`); the number
/// falls back to `pin + 1`.
pub fn pin_info(s: &Shape, pin: usize) -> PinInfo {
    let mut info = PinInfo { number: (pin + 1).to_string(), ..PinInfo::default() };
    let pins = s.text_value(cells::PINS);
    if pins.is_empty() {
        return info;
    }
    if let Some(part) = pins.split(';').nth(pin) {
        let mut f = part.split('|');
        let number = f.next().unwrap_or_default();
        if !number.is_empty() {
            info.number = number.to_owned();
        }
        info.name = f.next().unwrap_or_default().to_owned();
        info.kind = f.next().unwrap_or_default().to_owned();
    }
    info
}

/// `[a..b]` at byte `open` of `n` (the `[`): `(a, b, end)` with `end` just past the `]`.
fn parse_range(n: &str, open: usize) -> Option<(i64, i64, usize)> {
    let rest = &n[open + 1..];
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let la = digits(rest);
    if la == 0 {
        return None;
    }
    let mut pos = la;
    pos += rest[pos..].len() - rest[pos..].trim_start().len();
    if !rest[pos..].starts_with("..") {
        return None;
    }
    pos += 2;
    pos += rest[pos..].len() - rest[pos..].trim_start().len();
    let lb = digits(&rest[pos..]);
    if lb == 0 || !rest[pos + lb..].starts_with(']') {
        return None;
    }
    // Qt's toInt() yields 0 on overflow.
    let a = rest[..la].parse::<i32>().map_or(0, i64::from);
    let b = rest[pos..pos + lb].parse::<i32>().map_or(0, i64::from);
    Some((a, b, open + 1 + pos + lb + 1))
}

/// Bus member names: `D[0..7]` -> `D0`..`D7`, `A[3..1]` -> `A3 A2 A1`, `{SDA SCL}` / `{SDA,SCL}` ->
/// `SDA SCL` (members expanded recursively); anything else is its own single member; empty for an
/// empty name.
pub fn expand_bus_name(name: &str) -> Vec<String> {
    let n = name.trim();
    // The last `[a..b]` group (the C++ regex's greedy prefix).
    let range = n.match_indices('[').rev().find_map(|(i, _)| parse_range(n, i).map(|r| (i, r)));
    if let Some((open, (a, b, end))) = range {
        if (a - b).abs() > 4096 {
            return vec![n.to_owned()];
        }
        let (prefix, suffix) = (&n[..open], &n[end..]);
        let step = if a <= b { 1 } else { -1 };
        let mut out = Vec::new();
        let mut i = a;
        loop {
            out.push(format!("{prefix}{i}{suffix}"));
            if i == b {
                break;
            }
            i += step;
        }
        return out;
    }
    if n.len() >= 2 && n.starts_with('{') && n.ends_with('}') {
        return n[1..n.len() - 1]
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|p| !p.is_empty())
            .flat_map(expand_bus_name)
            .collect();
    }
    if n.is_empty() { Vec::new() } else { vec![n.to_owned()] }
}
