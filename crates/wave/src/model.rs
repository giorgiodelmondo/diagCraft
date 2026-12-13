//! The WaveDrom-compatible timing diagram model (WaveJSON).
//!
//! Parsing accepts strict JSON and the relaxed JavaScript object syntax WaveDrom users paste
//! (unquoted keys, single quotes, trailing commas, comments). Serialisation writes canonical JSON
//! (valid JavaScript too) with WaveDrom's usual key order, one signal per line. Keys the model does
//! not understand are kept in `extra` and written back, so unknown WaveDrom features survive.
//! Ported from lDiagrams objects/WaveModel.

use crate::json::{JsonObject, JsonValue, WaveParseError, number_g, parse_relaxed_json, quote};

/// One signal (a lane): name, wave characters, bus labels, timing and node names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveSignal {
    pub name: String,
    pub wave: String,
    /// Labels of the bus segments (`=`, `2`-`9`), in order.
    pub data: Vec<String>,
    /// `data` was a space-separated string.
    pub data_as_string: bool,
    pub period: Option<f64>,
    pub phase: Option<f64>,
    /// Node names aligned with the wave characters (`.` = none).
    pub node: String,
    /// Unknown keys.
    pub extra: JsonObject,
}

impl WaveSignal {
    /// A signal with a name and a wave.
    pub fn new(name: impl Into<String>, wave: impl Into<String>) -> Self {
        WaveSignal { name: name.into(), wave: wave.into(), ..WaveSignal::default() }
    }

    /// The period in cycles (1 when absent or not positive).
    pub fn period_or_1(&self) -> f64 {
        match self.period {
            Some(p) if p > 0.0 => p,
            _ => 1.0,
        }
    }

    /// The phase in cycles (0 when absent).
    pub fn phase_or_0(&self) -> f64 {
        self.phase.unwrap_or(0.0)
    }

    /// An empty entry (`{}`): a gap between lanes.
    pub fn is_spacer(&self) -> bool {
        self.name.is_empty()
            && self.wave.is_empty()
            && self.node.is_empty()
            && self.data.is_empty()
            && self.extra.is_empty()
            && self.period.is_none()
            && self.phase.is_none()
    }
}

/// A group of entries (a nested array, the first element its label).
#[derive(Clone, Debug, PartialEq)]
pub struct WaveGroup {
    pub label: String,
    /// The array started with a string.
    pub has_label: bool,
    /// Unused, reserved for future group options.
    pub extra: JsonObject,
    pub children: Vec<WaveItem>,
}

/// An entry of a `signal` array: a signal object or a group.
#[derive(Clone, Debug, PartialEq)]
pub enum WaveItem {
    Signal(WaveSignal),
    Group(WaveGroup),
}

impl WaveItem {
    pub fn signal(s: WaveSignal) -> Self {
        WaveItem::Signal(s)
    }

    /// A labelled group.
    pub fn group(label: impl Into<String>, children: Vec<WaveItem>) -> Self {
        WaveItem::Group(WaveGroup { label: label.into(), has_label: true, extra: JsonObject::new(), children })
    }

    pub fn is_group(&self) -> bool {
        matches!(self, WaveItem::Group(_))
    }

    /// The signal of a signal entry.
    pub fn as_signal(&self) -> Option<&WaveSignal> {
        if let WaveItem::Signal(s) = self { Some(s) } else { None }
    }

    pub fn as_signal_mut(&mut self) -> Option<&mut WaveSignal> {
        if let WaveItem::Signal(s) = self { Some(s) } else { None }
    }

    pub fn as_group(&self) -> Option<&WaveGroup> {
        if let WaveItem::Group(g) = self { Some(g) } else { None }
    }

    /// A group's label; empty for signals.
    pub fn label(&self) -> &str {
        self.as_group().map_or("", |g| g.label.as_str())
    }

    /// A group's children; empty for signals.
    pub fn children(&self) -> &[WaveItem] {
        self.as_group().map_or(&[], |g| g.children.as_slice())
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<WaveItem>> {
        if let WaveItem::Group(g) = self { Some(&mut g.children) } else { None }
    }
}

/// `head` / `foot`: title text plus tick (head) / tock (foot) cycle numbering.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveCaption {
    /// Plain text (a JsonML text value is kept verbatim in `raw_text`, its text here).
    pub text: String,
    /// Non-string text (JsonML), written back as is.
    pub raw_text: Option<JsonValue>,
    pub tick: Option<f64>,
    pub tock: Option<f64>,
    pub every: Option<f64>,
    pub extra: JsonObject,
}

impl WaveCaption {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
            && self.raw_text.is_none()
            && self.tick.is_none()
            && self.tock.is_none()
            && self.every.is_none()
            && self.extra.is_empty()
    }
}

/// Extension (not WaveDrom): a vertical time marker, in cycles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveMarker {
    pub at: f64,
    pub label: String,
    pub color: String,
}

/// Extension (not WaveDrom): a highlighted time region, in cycles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveRegion {
    pub from: f64,
    pub to: f64,
    pub label: String,
    pub color: String,
}

/// `config`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveConfig {
    pub hscale: Option<f64>,
    pub skin: String,
    /// Extension: transition (rise / fall) time in cycles.
    pub slope: Option<f64>,
    pub extra: JsonObject,
    /// A `config` object was given (written back even when empty).
    pub present: bool,
}

/// A timing diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveDiagram {
    pub signal: Vec<WaveItem>,
    pub edge: Vec<String>,
    pub config: WaveConfig,
    pub head: WaveCaption,
    pub foot: WaveCaption,
    pub markers: Vec<WaveMarker>,
    pub regions: Vec<WaveRegion>,
    /// Unknown top-level keys.
    pub extra: JsonObject,
}

impl WaveDiagram {
    /// `config.hscale` (1 when absent or not positive).
    pub fn hscale(&self) -> f64 {
        match self.config.hscale {
            Some(h) if h > 0.0 => h,
            _ => 1.0,
        }
    }

    /// The transition time in cycles (`config.slope`, default 0.12).
    pub fn slope(&self) -> f64 {
        self.config.slope.unwrap_or(0.12)
    }
}

// --- model <-> JSON -------------------------------------------------------------------------------

/// A number, or a string holding one; anything else goes to `extra` verbatim.
fn opt_num(o: &JsonObject, key: &str, extra: &mut JsonObject) -> Option<f64> {
    let v = o.get(key)?;
    match v {
        JsonValue::Number(n) => return Some(*n),
        JsonValue::String(s) => {
            if let Ok(n) = s.trim().parse::<f64>() {
                return Some(n);
            }
        }
        _ => {}
    }
    extra.insert(key.to_owned(), v.clone());
    None
}

/// The text of a scalar (numbers as `'g'` with 15 digits).
fn value_text(v: &JsonValue) -> String {
    match v {
        JsonValue::String(s) => s.clone(),
        JsonValue::Number(n) => number_g(*n, 15),
        JsonValue::Bool(b) => if *b { "true" } else { "false" }.into(),
        _ => String::new(),
    }
}

fn signal_from_json(o: &JsonObject) -> WaveSignal {
    let mut s = WaveSignal::default();
    for (k, v) in o {
        match (k.as_str(), v) {
            ("name", JsonValue::String(_) | JsonValue::Number(_)) => s.name = value_text(v),
            ("wave", JsonValue::String(w)) => s.wave = w.clone(),
            ("node", JsonValue::String(n)) => s.node = n.clone(),
            ("data", JsonValue::Array(a)) => s.data = a.iter().map(value_text).collect(),
            ("data", JsonValue::String(d)) => {
                s.data = d.split(' ').filter(|p| !p.is_empty()).map(str::to_owned).collect();
                s.data_as_string = true;
            }
            ("period", _) => s.period = opt_num(o, k, &mut s.extra),
            ("phase", _) => s.phase = opt_num(o, k, &mut s.extra),
            _ => {
                s.extra.insert(k.clone(), v.clone());
            }
        }
    }
    s
}

fn item_from_json(v: &JsonValue, depth: usize) -> WaveItem {
    if let JsonValue::Array(a) = v
        && depth < 64
    {
        let mut g = WaveGroup { label: String::new(), has_label: true, extra: JsonObject::new(), children: Vec::new() };
        let mut first = 0;
        match a.first() {
            Some(l @ (JsonValue::String(_) | JsonValue::Number(_))) => {
                g.label = value_text(l);
                first = 1;
            }
            _ => g.has_label = false,
        }
        for c in &a[first.min(a.len())..] {
            if c.is_object() || c.is_array() {
                g.children.push(item_from_json(c, depth + 1));
            }
        }
        return WaveItem::Group(g);
    }
    WaveItem::Signal(signal_from_json(v.as_object().unwrap_or(&JsonObject::new())))
}

fn caption_from_json(o: &JsonObject) -> WaveCaption {
    let mut c = WaveCaption::default();
    for (k, v) in o {
        match k.as_str() {
            "text" => match v {
                JsonValue::String(t) => c.text = t.clone(),
                other => c.raw_text = Some(other.clone()),
            },
            "tick" | "tock" | "every" => {}
            _ => {
                c.extra.insert(k.clone(), v.clone());
            }
        }
    }
    c.tick = opt_num(o, "tick", &mut c.extra);
    c.tock = opt_num(o, "tock", &mut c.extra);
    c.every = opt_num(o, "every", &mut c.extra);
    c
}

/// Plain text of a JsonML value (`["tspan", {...}, "text", ...]`).
fn json_ml_text(v: &JsonValue) -> String {
    match v {
        JsonValue::String(s) => s.clone(),
        JsonValue::Array(a) => a.iter().skip(1).filter(|x| !x.is_object()).map(json_ml_text).collect(),
        _ => String::new(),
    }
}

/// An integer when the number is whole, else `'g'` with 15 digits.
pub(crate) fn num_text(d: f64) -> String {
    if d.is_finite() && (d - d.round()).abs() < 1e-12 && d.abs() < 1e15 {
        return format!("{}", d.round() as i64);
    }
    number_g(d, 15)
}

/// Arrays with `, ` separators (WaveDrom style), objects compact.
fn pretty_text(v: &JsonValue) -> String {
    match v {
        JsonValue::Array(a) => format!("[{}]", a.iter().map(pretty_text).collect::<Vec<_>>().join(", ")),
        JsonValue::Number(n) => num_text(*n),
        other => other.to_compact(),
    }
}

fn signal_to_json(s: &WaveSignal) -> JsonObject {
    let mut o = s.extra.clone();
    if !s.name.is_empty() {
        o.insert("name".into(), s.name.clone().into());
    }
    if !s.wave.is_empty() {
        o.insert("wave".into(), s.wave.clone().into());
    }
    if !s.data.is_empty() || s.data_as_string {
        let v = if s.data_as_string {
            JsonValue::String(s.data.join(" "))
        } else {
            JsonValue::Array(s.data.iter().map(|d| JsonValue::String(d.clone())).collect())
        };
        o.insert("data".into(), v);
    }
    if !s.node.is_empty() {
        o.insert("node".into(), s.node.clone().into());
    }
    if let Some(p) = s.period {
        o.insert("period".into(), p.into());
    }
    if let Some(p) = s.phase {
        o.insert("phase".into(), p.into());
    }
    o
}

fn item_to_json(it: &WaveItem) -> JsonValue {
    match it {
        WaveItem::Signal(s) => JsonValue::Object(signal_to_json(s)),
        WaveItem::Group(g) => {
            let mut a = Vec::new();
            if g.has_label {
                a.push(JsonValue::String(g.label.clone()));
            }
            a.extend(g.children.iter().map(item_to_json));
            JsonValue::Array(a)
        }
    }
}

fn caption_to_json(c: &WaveCaption) -> JsonObject {
    let mut o = c.extra.clone();
    if let Some(raw) = &c.raw_text {
        o.insert("text".into(), raw.clone());
    } else if !c.text.is_empty() {
        o.insert("text".into(), c.text.clone().into());
    }
    for (k, v) in [("tick", c.tick), ("tock", c.tock), ("every", c.every)] {
        if let Some(v) = v {
            o.insert(k.into(), v.into());
        }
    }
    o
}

/// An object with the keys of `order` first (in that order), then the rest sorted.
fn object_text(o: &JsonObject, order: &[&str]) -> String {
    let put = |k: &str, v: &JsonValue| format!("{}: {}", quote(k), pretty_text(v));
    let mut parts: Vec<String> = order.iter().filter_map(|k| o.get(*k).map(|v| put(k, v))).collect();
    parts.extend(o.iter().filter(|(k, _)| !order.contains(&k.as_str())).map(|(k, v)| put(k, v)));
    if parts.is_empty() { "{}".into() } else { format!("{{ {} }}", parts.join(", ")) }
}

const SIGNAL_KEY_ORDER: [&str; 6] = ["name", "wave", "data", "node", "period", "phase"];

fn item_text(it: &WaveItem, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent * 2);
    let g = match it {
        WaveItem::Signal(s) => {
            out.push_str(&pad);
            out.push_str(&object_text(&signal_to_json(s), &SIGNAL_KEY_ORDER));
            return;
        }
        WaveItem::Group(g) => g,
    };
    out.push_str(&pad);
    out.push('[');
    let mut first = true;
    if g.has_label {
        out.push_str(&quote(&g.label));
        first = false;
    }
    if g.children.is_empty() {
        out.push(']');
        return;
    }
    for c in &g.children {
        if !first {
            out.push(',');
        }
        out.push('\n');
        item_text(c, indent + 1, out);
        first = false;
    }
    out.push('\n');
    out.push_str(&pad);
    out.push(']');
}

/// A diagram from a parsed JSON object.
pub fn wave_from_json(root: &JsonObject) -> WaveDiagram {
    let mut d = WaveDiagram::default();
    for (k, v) in root {
        match (k.as_str(), v) {
            ("signal", JsonValue::Array(a)) => {
                d.signal = a.iter().filter(|s| s.is_object() || s.is_array()).map(|s| item_from_json(s, 0)).collect();
            }
            ("edge", JsonValue::Array(a)) => d.edge = a.iter().filter_map(|e| e.as_str().map(str::to_owned)).collect(),
            ("config", JsonValue::Object(c)) => {
                d.config.present = true;
                for (ck, cv) in c {
                    match (ck.as_str(), cv) {
                        ("skin", JsonValue::String(s)) => d.config.skin = s.clone(),
                        ("hscale" | "slope", _) => {}
                        _ => {
                            d.config.extra.insert(ck.clone(), cv.clone());
                        }
                    }
                }
                d.config.hscale = opt_num(c, "hscale", &mut d.config.extra);
                d.config.slope = opt_num(c, "slope", &mut d.config.extra);
            }
            ("head", JsonValue::Object(o)) => d.head = caption_from_json(o),
            ("foot", JsonValue::Object(o)) => d.foot = caption_from_json(o),
            ("markers", JsonValue::Array(a)) => {
                d.markers = a
                    .iter()
                    .map(|m| {
                        let o = m.as_object().cloned().unwrap_or_default();
                        let get = |k: &str| o.get(k).cloned().unwrap_or(JsonValue::Null);
                        WaveMarker {
                            at: get("at").to_f64(),
                            label: get("label").to_string_value(),
                            color: get("color").to_string_value(),
                        }
                    })
                    .collect();
            }
            ("regions", JsonValue::Array(a)) => {
                d.regions = a
                    .iter()
                    .map(|m| {
                        let o = m.as_object().cloned().unwrap_or_default();
                        let get = |k: &str| o.get(k).cloned().unwrap_or(JsonValue::Null);
                        WaveRegion {
                            from: get("from").to_f64(),
                            to: get("to").to_f64(),
                            label: get("label").to_string_value(),
                            color: get("color").to_string_value(),
                        }
                    })
                    .collect();
            }
            _ => {
                d.extra.insert(k.clone(), v.clone());
            }
        }
    }
    // JsonML captions: keep the markup, show its text.
    if let Some(raw) = &d.head.raw_text {
        d.head.text = json_ml_text(raw);
    }
    if let Some(raw) = &d.foot.raw_text {
        d.foot.text = json_ml_text(raw);
    }
    d
}

/// Parses WaveJSON (strict or relaxed). The error carries the position (line, column, offset) for
/// the source editor.
pub fn parse_wave_json(text: &str) -> Result<WaveDiagram, WaveParseError> {
    let v = parse_relaxed_json(text)?;
    let JsonValue::Object(o) = v else {
        return Err(WaveParseError {
            message: "WaveJSON must be an object like { signal: [ … ] }".into(),
            line: 1,
            column: 1,
            offset: Some(0),
        });
    };
    if o.get("signal").is_some_and(|s| !s.is_array()) {
        return Err(WaveParseError::new("\"signal\" must be an array"));
    }
    Ok(wave_from_json(&o))
}

/// The diagram as a JSON object.
pub fn wave_to_json_object(d: &WaveDiagram) -> JsonObject {
    let mut o = d.extra.clone();
    o.insert("signal".into(), JsonValue::Array(d.signal.iter().map(item_to_json).collect()));
    if !d.edge.is_empty() {
        o.insert("edge".into(), JsonValue::Array(d.edge.iter().map(|e| e.as_str().into()).collect()));
    }
    let c = &d.config;
    if c.present || c.hscale.is_some() || c.slope.is_some() || !c.skin.is_empty() || !c.extra.is_empty() {
        let mut co = c.extra.clone();
        if let Some(h) = c.hscale {
            co.insert("hscale".into(), h.into());
        }
        if !c.skin.is_empty() {
            co.insert("skin".into(), c.skin.clone().into());
        }
        if let Some(s) = c.slope {
            co.insert("slope".into(), s.into());
        }
        o.insert("config".into(), JsonValue::Object(co));
    }
    if !d.head.is_empty() {
        o.insert("head".into(), JsonValue::Object(caption_to_json(&d.head)));
    }
    if !d.foot.is_empty() {
        o.insert("foot".into(), JsonValue::Object(caption_to_json(&d.foot)));
    }
    let labelled = |mut mo: JsonObject, label: &str, color: &str| {
        if !label.is_empty() {
            mo.insert("label".into(), label.into());
        }
        if !color.is_empty() {
            mo.insert("color".into(), color.into());
        }
        JsonValue::Object(mo)
    };
    if !d.markers.is_empty() {
        let a = d
            .markers
            .iter()
            .map(|m| labelled(JsonObject::from([("at".into(), m.at.into())]), &m.label, &m.color))
            .collect();
        o.insert("markers".into(), JsonValue::Array(a));
    }
    if !d.regions.is_empty() {
        let a = d
            .regions
            .iter()
            .map(|r| {
                let ro = JsonObject::from([("from".into(), r.from.into()), ("to".into(), r.to.into())]);
                labelled(ro, &r.label, &r.color)
            })
            .collect();
        o.insert("regions".into(), JsonValue::Array(a));
    }
    o
}

/// Canonical text: WaveDrom key order, one signal per line, 2-space indent.
pub fn to_wave_json(d: &WaveDiagram) -> String {
    let root = wave_to_json_object(d);
    let mut out = String::from("{\n  \"signal\": [");
    if d.signal.is_empty() {
        out.push(']');
    } else {
        for (i, it) in d.signal.iter().enumerate() {
            out.push_str(if i == 0 { "\n" } else { ",\n" });
            item_text(it, 2, &mut out);
        }
        out.push_str("\n  ]");
    }
    const ROOT_ORDER: [&str; 7] = ["signal", "edge", "config", "head", "foot", "markers", "regions"];
    let mut put = |key: &str, text: &str| {
        out.push_str(",\n  ");
        out.push_str(&quote(key));
        out.push_str(": ");
        out.push_str(text);
    };
    let empty = JsonObject::new();
    let obj = |k: &str| root.get(k).and_then(JsonValue::as_object).unwrap_or(&empty);
    if root.contains_key("edge") {
        let e: Vec<String> = d.edge.iter().map(|s| quote(s)).collect();
        put("edge", &format!("[{}]", e.join(", ")));
    }
    if root.contains_key("config") {
        put("config", &object_text(obj("config"), &["hscale", "skin"]));
    }
    for cap in ["head", "foot"] {
        if root.contains_key(cap) {
            put(cap, &object_text(obj(cap), &["text", "tick", "tock", "every"]));
        }
    }
    for list in ["markers", "regions"] {
        if !root.contains_key(list) {
            continue;
        }
        let items: Vec<String> = root
            .get(list)
            .and_then(JsonValue::as_array)
            .unwrap_or_default()
            .iter()
            .map(|v| object_text(v.as_object().unwrap_or(&empty), &["at", "from", "to", "label", "color"]))
            .collect();
        put(list, &format!("[{}]", items.join(", ")));
    }
    for (k, v) in &root {
        if !ROOT_ORDER.contains(&k.as_str()) {
            put(k, &pretty_text(v));
        }
    }
    out.push_str("\n}\n");
    out
}

/// The default waveform for a new shape: clock, data bus and enable.
pub fn default_wave_diagram() -> WaveDiagram {
    let clk = WaveSignal::new("clk", "p.......");
    let mut data = WaveSignal::new("data", "x.3.4.x.");
    data.data = vec!["D0".into(), "D1".into()];
    let en = WaveSignal::new("enable", "0.1...0.");
    WaveDiagram {
        signal: vec![WaveItem::Signal(clk), WaveItem::Signal(data), WaveItem::Signal(en)],
        ..WaveDiagram::default()
    }
}

// --- edges --------------------------------------------------------------------------------------

/// The shape of an edge annotation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaveEdgeShape {
    #[default]
    Straight,
    Spline,
    SplineH0,
    SplineH1,
    Hv,
    Vh,
    Hvh,
    Bar,
}

/// An edge annotation: `<from><arrow><to>[ label]`, e.g. `a~>b tSU`, `c<->d`, `e-|>f`, `g+h 5ns`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveEdgeSpec {
    pub from: char,
    pub to: char,
    /// The arrow token as written (`~>`, `-|->`, `<->`, ...).
    pub arrow: String,
    pub label: String,
    pub start_arrow: bool,
    pub end_arrow: bool,
    pub shape: WaveEdgeShape,
    pub valid: bool,
}

/// Parses an edge annotation; `valid` is false when it is not one.
pub fn parse_edge(edge: &str) -> WaveEdgeSpec {
    let mut e = WaveEdgeSpec::default();
    let s: Vec<char> = edge.trim().chars().collect();
    if s.len() < 3 {
        return e;
    }
    const ARROW_CHARS: &str = "-~<>|+";
    e.from = s[0];
    let mut i = 1;
    while i < s.len() && ARROW_CHARS.contains(s[i]) {
        i += 1;
    }
    // the target node may itself be an arrow character only if nothing else follows
    if i >= s.len() || s[i].is_whitespace() {
        if i - 1 < 2 {
            return e;
        }
        i -= 1; // the last arrow character is the target
    }
    e.arrow = s[1..i].iter().collect();
    e.to = s[i];
    e.label = s[i + 1..].iter().collect::<String>().trim().to_owned();
    let mut core = e.arrow.as_str();
    if let Some(c) = core.strip_prefix('<') {
        e.start_arrow = true;
        core = c;
    }
    if let Some(c) = core.strip_suffix('>') {
        e.end_arrow = true;
        core = c;
    }
    e.shape = match core {
        "~" => WaveEdgeShape::Spline,
        "-~" => WaveEdgeShape::SplineH0,
        "~-" => WaveEdgeShape::SplineH1,
        "-|" => WaveEdgeShape::Hv,
        "|-" => WaveEdgeShape::Vh,
        "-|-" => WaveEdgeShape::Hvh,
        "+" => WaveEdgeShape::Bar,
        _ => WaveEdgeShape::Straight,
    };
    e.valid = !e.arrow.is_empty();
    e
}

/// The edge as WaveJSON text.
pub fn format_edge(e: &WaveEdgeSpec) -> String {
    let mut s = format!("{}{}{}", e.from, e.arrow, e.to);
    if !e.label.is_empty() {
        s.push(' ');
        s.push_str(&e.label);
    }
    s
}

// --- wave characters ----------------------------------------------------------------------------

/// `p n P N`.
pub fn is_clock_char(c: char) -> bool {
    matches!(c, 'p' | 'n' | 'P' | 'N')
}

/// `=` and `2`-`9`.
pub fn is_bus_char(c: char) -> bool {
    c == '=' || ('2'..='9').contains(&c)
}

/// `0 1 l h L H u d x z`.
pub fn is_level_char(c: char) -> bool {
    "01lhLHudxz".contains(c)
}

/// Anything that starts a segment.
pub fn is_wave_value_char(c: char) -> bool {
    is_clock_char(c) || is_bus_char(c) || is_level_char(c)
}

/// One wave character, resolved: `v` is the value in effect (`.` and `|` resolved to the previous
/// value), `start` = an explicit value character, `gap` = `|`. Bus starts carry their data label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaveCell {
    pub v: char,
    pub start: bool,
    pub gap: bool,
    pub label: String,
}

impl Default for WaveCell {
    fn default() -> Self {
        WaveCell { v: 'x', start: true, gap: false, label: String::new() }
    }
}

/// The cells of a signal's wave.
pub fn expand_wave(s: &WaveSignal) -> Vec<WaveCell> {
    let mut out = Vec::with_capacity(s.wave.len());
    let mut prev = 'x';
    let mut bus = 0;
    for c in s.wave.chars() {
        let mut cell = WaveCell::default();
        if c == '.' || c == '|' {
            cell.v = prev;
            cell.start = false;
            cell.gap = c == '|';
        } else {
            cell.v = c;
            if is_bus_char(c) {
                cell.label = s.data.get(bus).cloned().unwrap_or_default();
                bus += 1;
            }
        }
        prev = cell.v;
        out.push(cell);
    }
    out
}

/// Rewrites `s.wave` and `s.data` from cells (the inverse of [`expand_wave`]).
pub fn encode_wave(cells: &[WaveCell], s: &mut WaveSignal) {
    let mut wave = String::new();
    let mut data = Vec::new();
    for c in cells {
        wave.push(if c.gap {
            '|'
        } else if !c.start {
            '.'
        } else {
            c.v
        });
        if c.start && !c.gap && is_bus_char(c.v) {
            data.push(c.label.clone());
        }
    }
    while data.last().is_some_and(String::is_empty) {
        data.pop();
    }
    s.wave = wave;
    s.data = data;
}
