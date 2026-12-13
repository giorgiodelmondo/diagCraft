//! The pins of a shape: library symbols describe theirs in `User.ldPins`; other shapes list their
//! connection points.

use diagcraft_library::cells;
use diagcraft_model::{Endpoint, GlueMode, Shape};

/// One pin of a shape.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinInfo {
    /// The connection point index ([`Endpoint::pin`]).
    pub index: usize,
    /// The library pin number (`1`, `2`, ...), else the 1-based index.
    pub number: String,
    /// The library pin name (`IN`, `OUT`, ...), else the connection point's row name; may be empty.
    pub name: String,
    /// The electrical type (`passive`, `input`, ...); may be empty.
    pub kind: String,
}

impl PinInfo {
    /// The name, or the number when the pin has no name.
    pub fn label(&self) -> &str {
        if self.name.is_empty() { &self.number } else { &self.name }
    }
}

/// The pins of `s`, one per connection point: number, name and type from `User.ldPins`
/// (`number|name|type;...`), else the 1-based index and the connection point name.
pub fn pins(s: &Shape) -> Vec<PinInfo> {
    let meta = s.text_value(cells::PINS);
    let lib: Vec<&str> = meta.split(';').filter(|p| !p.is_empty()).collect();
    s.connections
        .iter()
        .enumerate()
        .map(|(i, cp)| {
            let mut p = PinInfo { index: i, number: (i + 1).to_string(), name: cp.name.clone(), kind: String::new() };
            if let Some(entry) = lib.get(i) {
                let mut f = entry.split('|');
                let number = f.next().unwrap_or_default();
                let name = f.next().unwrap_or_default();
                if !number.is_empty() {
                    number.clone_into(&mut p.number);
                }
                if !name.is_empty() {
                    name.clone_into(&mut p.name);
                }
                p.kind = f.next().unwrap_or_default().to_owned();
            }
            p
        })
        .collect()
}

fn same_text(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

/// The connection point index of the pin given by name (case-insensitive), number or 1-based
/// index (`"3"`). The error lists the pins.
pub fn resolve_pin(s: &Shape, spec: &str) -> Result<usize, String> {
    let spec = spec.trim();
    let list = pins(s);
    if list.is_empty() {
        return Err("shape has no pins (connection points)".to_owned());
    }
    if let Some(p) = list.iter().find(|p| !p.name.is_empty() && same_text(&p.name, spec)) {
        return Ok(p.index);
    }
    if let Some(p) = list.iter().find(|p| same_text(&p.number, spec)) {
        return Ok(p.index);
    }
    if let Ok(i) = spec.parse::<i64>()
        && i >= 1
        && let Ok(i) = usize::try_from(i)
        && i <= list.len()
    {
        return Ok(i - 1);
    }
    let known: Vec<String> = list
        .iter()
        .map(|p| if p.name.is_empty() { p.number.clone() } else { format!("{} ({})", p.name, p.number) })
        .collect();
    Err(format!("no pin '{spec}' (pins: {})", known.join(", ")))
}

/// A pinned endpoint on pin `pin` of `target`, at the pin's page position.
pub fn pinned_endpoint(target: &Shape, pin: usize) -> Endpoint {
    Endpoint {
        mode: GlueMode::Pinned,
        target: Some(target.id),
        t: 0.0,
        point: target.connection_point_on_page(pin),
        pin: Some(pin),
    }
}
