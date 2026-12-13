//! Conversion of parsed `.kicad_sym` symbols into DiagCraft library symbol JSON.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value};

use crate::geom::{Bounds, GRID, Pt, arc_path, fmt, jnum, jpt, pt, r4, stroke_text_width};
use crate::sexpr::Node;

#[derive(Debug, Clone, Copy, PartialEq)]
enum RawKind {
    Rect,
    Poly,
    Circle,
    Arc,
    Bezier,
    Text,
}

/// A drawing item in KiCad coordinates (mm, y-up).
#[derive(Debug, Clone)]
struct RawItem {
    kind: RawKind,
    pts: Vec<Pt>,
    r: f64,
    text: String,
    h: f64,
    angle: f64,
    justify: String,
    fill: &'static str,
}

impl RawItem {
    fn new(kind: RawKind, fill: &'static str) -> Self {
        RawItem {
            kind,
            pts: Vec::new(),
            r: 0.0,
            text: String::new(),
            h: 1.27,
            angle: 0.0,
            justify: String::new(),
            fill,
        }
    }
}

#[derive(Debug, Clone)]
struct RawPin {
    at: Pt,
    angle: i64,
    length: f64,
    kind: String,
    name: String,
    number: String,
    hidden: bool,
}

#[derive(Debug, Clone)]
struct RawSymbol {
    items: Vec<RawItem>,
    pins: Vec<RawPin>,
    name_offset: f64,
    names_hidden: bool,
    numbers_hidden: bool,
}

/// Elements of a symbol / unit that carry nothing drawable here.
const IGNORED: &[&str] = &[
    "symbol",
    "property",
    "pin_names",
    "pin_numbers",
    "exclude_from_sim",
    "in_bom",
    "on_board",
    "extends",
    "power",
    "embedded_fonts",
    "unit_name",
    "body_styles",
];

/// Electrical pin types DiagCraft knows (KiCad names).
const PIN_TYPES: &[&str] = &[
    "passive",
    "input",
    "output",
    "bidirectional",
    "tri_state",
    "power_in",
    "power_out",
    "open_collector",
    "open_emitter",
    "no_connect",
    "unspecified",
];

fn pin_type(name: &str) -> &'static str {
    let n = name.trim().to_lowercase();
    let n = match n.as_str() {
        "tristate" => "tri_state",
        "bidi" | "inout" => "bidirectional",
        "free" => "unspecified",
        other => other,
    };
    PIN_TYPES.iter().copied().find(|t| *t == n).unwrap_or("unspecified")
}

/// Replaces every run of characters outside `[A-Za-z0-9_.-]` by one `_`.
pub fn sanitize_id(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_bad = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
            in_bad = false;
        } else if !in_bad {
            out.push('_');
            in_bad = true;
        }
    }
    out
}

/// `~{overbar}`, `_{sub}`, `^{super}` -> plain text (a lone `~` stays: it means "no name").
fn strip_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if matches!(c, '~' | '_' | '^')
            && let Some(body) = rest[1..].strip_prefix('{')
            && let Some(end) = body.find('}')
        {
            out.push_str(&body[..end]);
            rest = &body[end + 1..];
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

fn xy(n: Option<&Node>) -> Pt {
    n.map_or_else(Pt::default, |n| pt(n.num(0, 0.0), n.num(1, 0.0)))
}

fn fill_of(n: &Node) -> &'static str {
    match n.child("fill").and_then(|f| f.child("type")).map(|t| t.arg(0)) {
        Some("background") => "bg",
        Some("outline") => "solid",
        _ => "none",
    }
}

fn font_size(n: &Node) -> f64 {
    n.child("effects").and_then(|e| e.child("font")).and_then(|f| f.child("size")).map_or(1.27, |s| s.num(0, 1.27))
}

fn push_warning(warnings: &mut Vec<String>, w: String) {
    if !warnings.contains(&w) {
        warnings.push(w);
    }
}

fn poly_item(n: &Node, fill: &'static str) -> Option<RawItem> {
    let mut kind = if n.head == "bezier" { RawKind::Bezier } else { RawKind::Poly };
    let mut it = RawItem::new(kind, fill);
    if let Some(pts) = n.child("pts") {
        it.pts = pts.children("xy").map(|p| xy(Some(p))).collect();
    }
    if it.pts.len() < 2 {
        return None;
    }
    if kind == RawKind::Bezier && it.pts.len() != 4 {
        kind = RawKind::Poly;
    }
    it.kind = kind;
    Some(it)
}

fn circle_item(n: &Node, fill: &'static str) -> Option<RawItem> {
    let mut it = RawItem::new(RawKind::Circle, fill);
    it.pts = vec![xy(n.child("center"))];
    it.r = n.child("radius").map_or(0.0, |r| r.num(0, 0.0));
    (it.r > 0.0).then_some(it)
}

fn arc_item(n: &Node, fill: &'static str) -> Option<RawItem> {
    let mut it = RawItem::new(RawKind::Arc, fill);
    let s = xy(n.child("start"));
    let e = xy(n.child("end"));
    if let Some(m) = n.child("mid") {
        it.pts = vec![s, xy(Some(m)), e];
    } else {
        let rad = n.child("radius")?;
        // legacy form (early KiCad 6): centre, radius and angles
        let c = xy(rad.child("at"));
        let r = rad.child("length").map_or_else(|| (s.x - c.x).hypot(s.y - c.y), |l| l.num(0, 0.0));
        let ang = rad.child("angles");
        let a0 = ang.map_or(0.0, |a| a.num(0, 0.0));
        let mut a1 = ang.map_or(90.0, |a| a.num(1, 0.0));
        if a1 < a0 {
            a1 += 360.0;
        }
        let am = (a0 + a1) / 2.0 * std::f64::consts::PI / 180.0;
        it.pts = vec![s, c + pt(am.cos(), am.sin()) * r, e];
    }
    Some(it)
}

fn text_item(n: &Node, fill: &'static str) -> Option<RawItem> {
    let effects = n.child("effects");
    if effects.is_some_and(|e| e.has_flag("hide")) {
        return None;
    }
    let mut it = RawItem::new(RawKind::Text, fill);
    it.text = strip_markup(n.arg(0));
    let at = n.child("at");
    it.pts = vec![xy(at)];
    it.angle = at.map_or(0.0, |a| a.num(2, 0.0));
    it.h = font_size(n);
    if let Some(j) = effects.and_then(|e| e.child("justify")) {
        j.arg(0).clone_into(&mut it.justify);
    }
    (!it.text.trim().is_empty()).then_some(it)
}

fn raw_pin(n: &Node) -> RawPin {
    let at = n.child("at");
    #[allow(clippy::cast_possible_truncation, reason = "angles are small; saturating cast is fine")]
    let angle = at.map_or(0.0, |a| a.num(2, 0.0)).round() as i64;
    RawPin {
        at: xy(at),
        angle,
        length: n.child("length").map_or(2.54, |l| l.num(0, 0.0)),
        kind: n.arg(0).to_owned(),
        name: n.child("name").map(|nm| strip_markup(nm.arg(0))).unwrap_or_default(),
        number: n.child("number").map(|nb| nb.arg(0).to_owned()).unwrap_or_default(),
        hidden: n.has_flag("hide"),
    }
}

/// Collects the drawing items and pins of one symbol / unit node.
fn collect(unit: &Node, raw: &mut RawSymbol, warnings: &mut Vec<String>) {
    for n in unit.items.iter().filter(|n| n.is_list) {
        let fill = fill_of(n);
        let item = match n.head.as_str() {
            "rectangle" => {
                let mut it = RawItem::new(RawKind::Rect, fill);
                it.pts = vec![xy(n.child("start")), xy(n.child("end"))];
                Some(it)
            }
            "polyline" | "bezier" => poly_item(n, fill),
            "circle" => circle_item(n, fill),
            "arc" => arc_item(n, fill),
            "text" => text_item(n, fill),
            "pin" => {
                raw.pins.push(raw_pin(n));
                None
            }
            h if IGNORED.contains(&h) => None,
            h => {
                push_warning(warnings, format!("unsupported element: {h}"));
                None
            }
        };
        raw.items.extend(item);
    }
}

/// Unit / body-style suffix `_U_D` of a sub-symbol name.
fn unit_of(name: &str) -> Option<(i32, i32)> {
    let digits = |s: &str| -> Option<usize> {
        let n = s.bytes().rev().take_while(u8::is_ascii_digit).count();
        (n > 0).then_some(n)
    };
    let n2 = digits(name)?;
    let rest = name[..name.len() - n2].strip_suffix('_')?;
    let n1 = digits(rest)?;
    rest[..rest.len() - n1].strip_suffix('_')?;
    let parse = |s: &str| s.parse::<i32>().unwrap_or(0);
    Some((parse(&rest[rest.len() - n1..]), parse(&name[name.len() - n2..])))
}

/// Direction a wire leaves a pin at KiCad angle `angle` (local, y-down).
fn pin_dir(angle: i64) -> Pt {
    match angle.rem_euclid(360) {
        0 => pt(-1.0, 0.0),
        90 => pt(0.0, 1.0),
        180 => pt(1.0, 0.0),
        270 => pt(0.0, -1.0),
        _ => {
            #[allow(clippy::cast_precision_loss, reason = "angle in degrees")]
            let a = angle as f64 * std::f64::consts::PI / 180.0;
            pt(-a.cos(), a.sin())
        }
    }
}

/// The symbol box origin in KiCad coordinates: local = (x - ox, oy - y).
#[derive(Debug, Clone, Copy)]
struct Frame {
    ox: f64,
    oy: f64,
    w: f64,
    h: f64,
}

impl Frame {
    fn local(&self, p: Pt) -> Pt {
        pt(r4(p.x - self.ox), r4(self.oy - p.y))
    }

    /// Box snapped outward to the grid so pins on KiCad's grid stay on grid.
    fn of(raw: &RawSymbol) -> Frame {
        let mut b = Bounds::default();
        for it in &raw.items {
            match it.kind {
                RawKind::Circle => {
                    b.add(it.pts[0] - pt(it.r, it.r));
                    b.add(it.pts[0] + pt(it.r, it.r));
                }
                RawKind::Text => {
                    let w = stroke_text_width(&it.text, it.h * 0.8) / 2.0;
                    b.add(it.pts[0] - pt(w, it.h / 2.0));
                    b.add(it.pts[0] + pt(w, it.h / 2.0));
                }
                RawKind::Arc => b.add_arc(&it.pts),
                _ => it.pts.iter().for_each(|&p| b.add(p)),
            }
        }
        for p in &raw.pins {
            b.add(p.at);
            let d = pin_dir(p.angle);
            b.add(p.at - pt(d.x, -d.y) * p.length);
        }
        let ox = (b.left / GRID + 1e-6).floor() * GRID;
        let oy = (b.bottom / GRID - 1e-6).ceil() * GRID; // KiCad top (y-up)
        let w = GRID.max(((b.right - ox) / GRID - 1e-6).ceil() * GRID);
        let h = GRID.max(((oy - b.top) / GRID - 1e-6).ceil() * GRID);
        Frame { ox, oy, w, h }
    }
}

struct OutPin {
    number: String,
    name: String,
    kind: &'static str,
    pos: Pt,
    dir: Pt,
    length: f64,
}

/// One converted symbol (the fields of lDiagrams `Symbol` an import fills).
pub(crate) struct OutSymbol {
    pub local_id: String,
    name: String,
    description: String,
    keywords: Vec<String>,
    prefix: String,
    value: String,
    label: &'static str,
    data: BTreeMap<String, String>,
    size: (f64, f64),
    graphics: Vec<Value>,
    pins: Vec<OutPin>,
}

fn obj(entries: Vec<(&str, Value)>) -> Value {
    let mut entries = entries;
    entries.sort_by(|a, b| a.0.cmp(b.0)); // Qt writes keys sorted
    Value::Object(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect::<Map<String, Value>>())
}

fn text_json(text: &str, at: Pt, h: f64, align: &str, rot: f64) -> Value {
    let mut e = vec![("text", Value::from(text)), ("at", jpt(at)), ("h", jnum(h))];
    if align != "c" {
        e.push(("align", Value::from(align)));
    }
    if rot != 0.0 {
        e.push(("rot", jnum(rot)));
    }
    obj(e)
}

fn with_fill(mut e: Vec<(&'static str, Value)>, fill: &str) -> Value {
    if fill != "none" {
        e.push(("fill", Value::from(fill)));
    }
    obj(e)
}

fn item_json(it: &RawItem, f: &Frame) -> Value {
    match it.kind {
        RawKind::Rect => {
            let (a, b) = (f.local(it.pts[0]), f.local(it.pts[1]));
            let (mut x, mut w) = (a.x, b.x - a.x);
            let (mut y, mut h) = (a.y, b.y - a.y);
            if w < 0.0 {
                x += w;
                w = -w;
            }
            if h < 0.0 {
                y += h;
                h = -h;
            }
            with_fill(vec![("rect", Value::Array(vec![jnum(x), jnum(y), jnum(w), jnum(h)]))], it.fill)
        }
        RawKind::Poly => {
            let mut d = String::new();
            for (i, p) in it.pts.iter().enumerate() {
                let p = f.local(*p);
                d.push_str(if i == 0 { "M" } else { " L" });
                d.push_str(&format!("{} {}", fmt(p.x), fmt(p.y)));
            }
            with_fill(vec![("d", Value::from(d))], it.fill)
        }
        RawKind::Bezier => {
            let p: Vec<Pt> = it.pts.iter().map(|&p| f.local(p)).collect();
            let d = format!(
                "M{} {} C{} {} {} {} {} {}",
                fmt(p[0].x),
                fmt(p[0].y),
                fmt(p[1].x),
                fmt(p[1].y),
                fmt(p[2].x),
                fmt(p[2].y),
                fmt(p[3].x),
                fmt(p[3].y)
            );
            with_fill(vec![("d", Value::from(d))], it.fill)
        }
        RawKind::Circle => {
            let c = f.local(it.pts[0]);
            with_fill(vec![("circle", Value::Array(vec![jnum(c.x), jnum(c.y), jnum(r4(it.r))]))], it.fill)
        }
        RawKind::Arc => {
            let d = arc_path(f.local(it.pts[0]), f.local(it.pts[1]), f.local(it.pts[2]));
            with_fill(vec![("d", Value::from(d))], it.fill)
        }
        RawKind::Text => {
            let align = match it.justify.as_str() {
                "left" => "l",
                "right" => "r",
                _ => "c",
            };
            #[allow(clippy::cast_possible_truncation, reason = "angles are small; saturating cast is fine")]
            let vertical = (it.angle.round() as i64) % 180 == 90;
            text_json(&it.text, f.local(it.pts[0]), r4(it.h * 0.8), align, if vertical { -90.0 } else { 0.0 })
        }
    }
}

fn rpt(p: Pt) -> Pt {
    pt(r4(p.x), r4(p.y))
}

/// Pin name inside the body and pin number along the pin line, like KiCad draws them.
fn pin_texts(raw: &RawSymbol, rp: &RawPin, p: &OutPin, graphics: &mut Vec<Value>) {
    const NH: f64 = 1.0;
    let inner = p.pos - p.dir * p.length;
    let vertical = p.dir.y.abs() > 0.5;
    let rot = if vertical { -90.0 } else { 0.0 };
    let mid = (p.pos + inner) / 2.0;
    if !raw.names_hidden && !rp.name.is_empty() && rp.name != "~" {
        let (c, align) = if raw.name_offset > 0.0 {
            let towards_positive = if vertical { p.dir.y < 0.0 } else { p.dir.x < 0.0 }; // body side is +x / +y
            let align = match (vertical, towards_positive) {
                (true, true) | (false, false) => "r",
                _ => "l",
            };
            (inner - p.dir * raw.name_offset, align)
        } else if vertical {
            (mid - pt(0.5 + NH / 2.0, 0.0), "c")
        } else {
            (mid - pt(0.0, 0.5 + NH / 2.0), "c")
        };
        graphics.push(text_json(&rp.name, rpt(c), NH, align, rot));
    }
    if !raw.numbers_hidden && p.length >= 1.0 {
        let off = if raw.name_offset > 0.0 { 0.45 + NH / 2.0 } else { -(0.45 + NH / 2.0) };
        let c = if vertical { mid - pt(off, 0.0) } else { mid - pt(0.0, off) };
        graphics.push(text_json(&rp.number, rpt(c), NH, "c", rot));
    }
}

/// Converts the pins (with their name / number texts) of `raw`.
fn add_pins(raw: &RawSymbol, f: &Frame, out: &mut OutSymbol) {
    let mut numbers = HashSet::new();
    let mut next_suffix: HashMap<String, usize> = HashMap::new();
    for rp in &raw.pins {
        let mut number = if rp.number.is_empty() { (out.pins.len() + 1).to_string() } else { rp.number.clone() };
        if numbers.contains(&number) {
            let k = next_suffix.entry(rp.number.clone()).or_insert(2);
            while numbers.contains(&format!("{}_{}", rp.number, k)) {
                *k += 1;
            }
            number = format!("{}_{}", rp.number, k);
        }
        numbers.insert(number.clone());
        let name = if rp.name.is_empty() || rp.name == "~" { number.clone() } else { rp.name.clone() };
        let p = OutPin {
            number,
            name,
            kind: pin_type(&rp.kind),
            pos: f.local(rp.at),
            dir: pin_dir(rp.angle),
            length: if rp.hidden { 0.0 } else { r4(rp.length) },
        };
        if !rp.hidden {
            pin_texts(raw, rp, &p, &mut out.graphics);
        }
        out.pins.push(p);
    }
}

fn apply_properties(sym: &Node, out: &mut OutSymbol) {
    for prop in sym.children("property") {
        let (key, val) = (prop.arg(0), prop.arg(1));
        match key {
            "Reference" => {
                let r = val.trim_end_matches(|c: char| c == '?' || c.is_ascii_digit());
                out.prefix = if r.starts_with('#') { String::new() } else { r.to_owned() };
            }
            "Value" => val.clone_into(&mut out.value),
            "Description" | "ki_description" => val.clone_into(&mut out.description),
            "ki_keywords" => out.keywords = val.split(' ').filter(|s| !s.is_empty()).map(str::to_owned).collect(),
            "Datasheet" if !val.is_empty() && val != "~" => {
                out.data.insert("Datasheet".to_owned(), val.to_owned());
            }
            "Footprint" if !val.is_empty() => {
                out.data.insert("Footprint".to_owned(), val.to_owned());
            }
            _ => {}
        }
    }
}

/// Follows `extends` to the symbol whose geometry is used.
fn geometry_source<'a>(
    name: &str,
    sym: &'a Node,
    by_name: &HashMap<&str, &'a Node>,
    warnings: &mut Vec<String>,
) -> Option<&'a Node> {
    let mut src = sym;
    let mut seen = HashSet::new();
    while let Some(ext) = src.child("extends") {
        let parent = ext.arg(0);
        match by_name.get(parent) {
            Some(p) if seen.insert(parent) => src = p,
            _ => {
                warnings.push(format!("{name}: parent symbol \"{parent}\" not found"));
                return None;
            }
        }
    }
    Some(src)
}

fn raw_symbol(src: &Node, warnings: &mut Vec<String>) -> RawSymbol {
    let mut raw = RawSymbol {
        items: Vec::new(),
        pins: Vec::new(),
        name_offset: 0.508,
        names_hidden: false,
        numbers_hidden: false,
    };
    if let Some(pn) = src.child("pin_names") {
        if let Some(off) = pn.child("offset") {
            raw.name_offset = off.num(0, 0.0);
        }
        raw.names_hidden = pn.has_flag("hide");
    }
    if let Some(pn) = src.child("pin_numbers") {
        raw.numbers_hidden = pn.has_flag("hide");
    }
    collect(src, &mut raw, warnings); // KiCad 5 converted files may have graphics at top level
    for sub in src.children("symbol") {
        // unit 1 and the shared unit 0, normal body style (1, or 0 = all)
        if let Some((unit, style)) = unit_of(sub.arg(0))
            && unit <= 1
            && style <= 1
        {
            collect(sub, &mut raw, warnings);
        }
    }
    raw
}

/// Converts one top-level `(symbol ...)`; `None` (with a warning) when it cannot be imported.
pub(crate) fn convert(
    name: &str,
    sym: &Node,
    by_name: &HashMap<&str, &Node>,
    warnings: &mut Vec<String>,
) -> Option<OutSymbol> {
    let src = geometry_source(name, sym, by_name, warnings)?;
    let raw = raw_symbol(src, warnings);
    if raw.items.is_empty() && raw.pins.is_empty() {
        warnings.push(format!("{name}: no graphics"));
        return None;
    }
    let f = Frame::of(&raw);
    let mut out = OutSymbol {
        local_id: sanitize_id(name),
        name: name.to_owned(),
        description: String::new(),
        keywords: Vec::new(),
        prefix: String::new(),
        value: String::new(),
        label: if f.h > f.w * 1.2 { "right" } else { "below" },
        data: BTreeMap::new(),
        size: (r4(f.w), r4(f.h)),
        graphics: raw.items.iter().map(|it| item_json(it, &f)).collect(),
        pins: Vec::new(),
    };
    apply_properties(sym, &mut out);
    if out.value.is_empty() {
        name.clone_into(&mut out.value);
    }
    add_pins(&raw, &f, &mut out);
    Some(out)
}

fn dir_json(d: Pt) -> Value {
    let name = if d == pt(-1.0, 0.0) {
        "left"
    } else if d == pt(1.0, 0.0) {
        "right"
    } else if d == pt(0.0, -1.0) {
        "up"
    } else if d == pt(0.0, 1.0) {
        "down"
    } else {
        return jpt(d);
    };
    Value::from(name)
}

impl OutSymbol {
    /// The symbol as lDiagrams `symbolToJson` writes it.
    pub fn to_json(&self) -> Value {
        let mut e = vec![("id", Value::from(self.local_id.as_str())), ("name", Value::from(self.name.as_str()))];
        let mut opt = |key: &'static str, v: &str| {
            if !v.is_empty() {
                e.push((key, Value::from(v)));
            }
        };
        opt("description", &self.description);
        opt("keywords", &self.keywords.join(" "));
        opt("prefix", &self.prefix);
        opt("value", &self.value);
        if self.label != "below" {
            e.push(("label", Value::from(self.label)));
        }
        if !self.data.is_empty() {
            let data = self.data.iter().map(|(k, v)| (k.clone(), Value::from(v.as_str()))).collect();
            e.push(("data", Value::Object(data)));
        }
        if self.size.0 > 0.0 && self.size.1 > 0.0 {
            e.push(("size", Value::Array(vec![jnum(self.size.0), jnum(self.size.1)])));
        }
        if !self.graphics.is_empty() {
            e.push(("graphics", Value::Array(self.graphics.clone())));
        }
        if !self.pins.is_empty() {
            e.push(("pins", Value::Array(self.pins.iter().map(pin_json).collect())));
        }
        obj(e)
    }
}

fn pin_json(p: &OutPin) -> Value {
    let mut e = vec![("number", Value::from(p.number.as_str())), ("at", jpt(p.pos)), ("dir", dir_json(p.dir))];
    if p.name != p.number {
        e.push(("name", Value::from(p.name.as_str())));
    }
    if p.kind != "passive" {
        e.push(("type", Value::from(p.kind)));
    }
    if p.length > 0.0 {
        e.push(("length", jnum(p.length)));
    }
    obj(e)
}
