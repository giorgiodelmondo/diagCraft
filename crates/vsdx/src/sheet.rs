//! The raw ShapeSheet model as stored in VSDX XML (values exactly as in the file: inches, radians,
//! y up), master/instance merging and the XML text of sheets and sections kept as pass-through.
//!
//! Ported from lDiagrams `io/vsdx/Sheet`. Shared by the reader and the writer: the serialisation
//! (`write_cell`, `write_section`, `sections_to_xml`, `sheet_to_xml`) produces exactly the text
//! lDiagrams' `QXmlStreamWriter` did, so pass-through values compare equal across the two
//! programs, and `sections_from_xml` / `sheet_from_xml` read it back.

use crate::units::{base64_decode, parse_int, parse_number};
use craft::xml::{El, Limits, Node, Options};
use std::collections::BTreeMap;

/// Deepest group nesting read; deeper sub-shapes are left out (hostile files).
pub(crate) const MAX_GROUP_DEPTH: usize = 64;

/// One cell: `V`, `F` and `U` attributes as written.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RawCell {
    /// Evaluated value (V attribute).
    pub v: String,
    /// Formula (F attribute).
    pub f: String,
    /// Display unit (U attribute).
    pub u: String,
}

impl RawCell {
    pub(crate) fn new(v: impl Into<String>, f: impl Into<String>) -> Self {
        RawCell { v: v.into(), f: f.into(), u: String::new() }
    }

    /// Whether the value is the placeholder VSDX files hold for theme-driven cells.
    pub(crate) fn is_themed(&self) -> bool {
        self.v == "Themed"
    }

    /// The value as a finite number.
    pub(crate) fn number(&self) -> Option<f64> {
        parse_number(&self.v)
    }
}

/// A section row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawRow {
    /// Row type (T attribute: MoveTo, LineTo...); empty = inherited.
    pub t: String,
    /// Row name (N attribute of named rows: User, Property...).
    pub n: String,
    /// IX attribute; -1 when absent.
    pub ix: i32,
    pub del: bool,
    pub cells: BTreeMap<String, RawCell>,
}

impl Default for RawRow {
    fn default() -> Self {
        RawRow { t: String::new(), n: String::new(), ix: -1, del: false, cells: BTreeMap::new() }
    }
}

impl RawRow {
    pub(crate) fn cell(&self, name: &str) -> Option<&RawCell> {
        self.cells.get(name)
    }

    /// The number in cell `name`, or `fallback`.
    pub(crate) fn number(&self, name: &str, fallback: f64) -> f64 {
        self.cell(name).and_then(RawCell::number).unwrap_or(fallback)
    }
}

/// A section (Geometry, Connection, Character, User, Property...).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawSection {
    pub n: String,
    /// IX attribute; -1 when absent.
    pub ix: i32,
    pub del: bool,
    /// Section-level cells (Geometry: NoFill, NoLine, NoShow...).
    pub cells: BTreeMap<String, RawCell>,
    pub rows: Vec<RawRow>,
}

impl Default for RawSection {
    fn default() -> Self {
        RawSection { n: String::new(), ix: -1, del: false, cells: BTreeMap::new(), rows: Vec::new() }
    }
}

impl RawSection {
    /// The row with IX `ix`.
    pub(crate) fn row(&self, ix: i32) -> Option<&RawRow> {
        self.rows.iter().find(|r| r.ix == ix)
    }
}

/// A Shape, a StyleSheet, a PageSheet or a master shape.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawShape {
    pub id: i32,
    /// Type attribute: Shape, Group, Guide, Foreign.
    pub kind: String,
    pub name_u: String,
    pub name: String,
    /// Master attribute (instance of); -1 when absent.
    pub master: i32,
    /// MasterShape attribute (sub-shape of a master group); -1 when absent.
    pub master_shape: i32,
    pub line_style: i32,
    pub fill_style: i32,
    pub text_style: i32,
    pub cells: BTreeMap<String, RawCell>,
    pub sections: Vec<RawSection>,
    pub has_text: bool,
    /// Plain text (field markup stripped).
    pub text: String,
    /// The `<Text>` element's inner XML, markup included (for lossless export).
    pub text_xml: String,
    pub has_children: bool,
    pub children: Vec<RawShape>,
    /// `<ForeignData>` (pictures, OLE objects): ForeignType, CompressionType, the media part
    /// relationship id, or the inline data (base64 in the element, older writers).
    pub foreign_type: String,
    pub foreign_compression: String,
    pub foreign_rel: String,
    pub foreign_inline: Vec<u8>,
}

impl Default for RawShape {
    fn default() -> Self {
        RawShape {
            id: -1,
            kind: String::new(),
            name_u: String::new(),
            name: String::new(),
            master: -1,
            master_shape: -1,
            line_style: -1,
            fill_style: -1,
            text_style: -1,
            cells: BTreeMap::new(),
            sections: Vec::new(),
            has_text: false,
            text: String::new(),
            text_xml: String::new(),
            has_children: false,
            children: Vec::new(),
            foreign_type: String::new(),
            foreign_compression: String::new(),
            foreign_rel: String::new(),
            foreign_inline: Vec::new(),
        }
    }
}

impl RawShape {
    pub(crate) fn cell(&self, name: &str) -> Option<&RawCell> {
        self.cells.get(name)
    }

    /// The number in cell `name`, or `fallback`.
    pub(crate) fn number(&self, name: &str, fallback: f64) -> f64 {
        self.cell(name).and_then(RawCell::number).unwrap_or(fallback)
    }

    /// The first section named `name`.
    pub(crate) fn section(&self, name: &str) -> Option<&RawSection> {
        self.sections.iter().find(|s| s.n == name)
    }

    /// Sections named `name` in IX order (stable).
    pub(crate) fn sections_named(&self, name: &str) -> Vec<&RawSection> {
        let mut out: Vec<&RawSection> = self.sections.iter().filter(|s| s.n == name).collect();
        out.sort_by_key(|s| s.ix);
        out
    }
}

/// A `<Connect>` element.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawConnect {
    pub from_sheet: i32,
    pub from_cell: String,
    pub to_sheet: i32,
    pub to_cell: String,
}

/// The contents of a page or master part (`pageN.xml`, `masterN.xml`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RawPageContents {
    pub shapes: Vec<RawShape>,
    pub connects: Vec<RawConnect>,
    /// Groups nested deeper than [`MAX_GROUP_DEPTH`] were cut.
    pub too_deep: bool,
}

// --- reading -----------------------------------------------------------------------------------

/// The XML reader options for package parts: local names, bounded.
pub(crate) fn xml_options(max_input: usize) -> Options<'static> {
    Options::local().with_limits(Limits { max_input, ..Limits::DEFAULT })
}

fn int_attr(el: &El, name: &str) -> i32 {
    el.attr(name).and_then(parse_int).unwrap_or(-1)
}

fn parse_cell(el: &El) -> RawCell {
    RawCell {
        v: el.attr("V").unwrap_or_default().to_owned(),
        f: el.attr("F").unwrap_or_default().to_owned(),
        u: el.attr("U").unwrap_or_default().to_owned(),
    }
}

fn cell_name(el: &El) -> String {
    el.attr("N").unwrap_or_default().to_owned()
}

fn parse_row(el: &El) -> RawRow {
    let mut r = RawRow {
        t: el.attr("T").unwrap_or_default().to_owned(),
        n: el.attr("N").unwrap_or_default().to_owned(),
        ix: int_attr(el, "IX"),
        del: el.attr("Del") == Some("1"),
        cells: BTreeMap::new(),
    };
    for c in el.children("Cell") {
        r.cells.insert(cell_name(c), parse_cell(c));
    }
    r
}

pub(crate) fn parse_section(el: &El) -> RawSection {
    let mut s = RawSection {
        n: el.attr("N").unwrap_or_default().to_owned(),
        ix: int_attr(el, "IX"),
        del: el.attr("Del") == Some("1"),
        ..RawSection::default()
    };
    for c in el.elements() {
        match c.name.as_str() {
            "Cell" => {
                s.cells.insert(cell_name(c), parse_cell(c));
            }
            "Row" => s.rows.push(parse_row(c)),
            _ => {}
        }
    }
    s
}

/// Writes the inner XML of `el` as Qt's `QXmlStreamWriter` would and collects its character data.
fn text_markup(el: &El, plain: &mut String, raw: &mut String, depth: usize) {
    for node in &el.children {
        match node {
            Node::Text(t) | Node::CData(t) => {
                plain.push_str(t);
                push_text(raw, t);
            }
            Node::El(child) if depth < 64 => {
                raw.push('<');
                raw.push_str(&child.name);
                for (k, v) in &child.attrs {
                    push_attr(raw, k, v);
                }
                if child.children.iter().any(|n| matches!(n, Node::El(_) | Node::Text(_) | Node::CData(_))) {
                    raw.push('>');
                    text_markup(child, plain, raw, depth + 1);
                    raw.push_str("</");
                    raw.push_str(&child.name);
                    raw.push('>');
                } else {
                    raw.push_str("/>");
                }
            }
            _ => {}
        }
    }
}

/// The plain text of a `<Text>` element (fields included, cp/pp/tp markers dropped, paragraph and
/// line separators as `\n`, without the format's final newline) and its inner XML.
fn parse_text(el: &El) -> (String, String) {
    let (mut out, mut raw) = (String::new(), String::new());
    text_markup(el, &mut out, &mut raw, 0);
    let mut out: String = out
        .chars()
        .filter(|c| *c != '\r')
        .map(|c| if matches!(c, '\u{2028}' | '\u{2029}') { '\n' } else { c })
        .collect();
    while out.ends_with('\n') {
        out.pop();
    }
    (out, raw)
}

fn parse_foreign(el: &El, s: &mut RawShape) {
    s.foreign_type = el.attr("ForeignType").unwrap_or_default().to_owned();
    s.foreign_compression = el.attr("CompressionType").unwrap_or_default().to_owned();
    if let Some(rel) = el.find("Rel") {
        s.foreign_rel = rel.attr("id").unwrap_or_default().to_owned();
    }
    if s.foreign_rel.is_empty() {
        let text = el.deep_text();
        if !text.trim().is_empty() {
            s.foreign_inline = base64_decode(text.trim());
        }
    }
}

/// Parses a `<Shape>`, `<StyleSheet>` or `<PageSheet>` element. `too_deep` is set when sub-shapes
/// below [`MAX_GROUP_DEPTH`] were left out.
pub(crate) fn parse_shape(el: &El, depth: usize, too_deep: &mut bool) -> RawShape {
    let mut s = RawShape {
        id: int_attr(el, "ID"),
        kind: el.attr("Type").unwrap_or_default().to_owned(),
        name_u: el.attr("NameU").unwrap_or_default().to_owned(),
        name: el.attr("Name").unwrap_or_default().to_owned(),
        master: int_attr(el, "Master"),
        master_shape: int_attr(el, "MasterShape"),
        line_style: int_attr(el, "LineStyle"),
        fill_style: int_attr(el, "FillStyle"),
        text_style: int_attr(el, "TextStyle"),
        ..RawShape::default()
    };
    if s.name_u.is_empty() {
        s.name_u = s.name.clone();
    }
    for c in el.elements() {
        match c.name.as_str() {
            "Cell" => {
                s.cells.insert(cell_name(c), parse_cell(c));
            }
            "Section" => s.sections.push(parse_section(c)),
            "Text" => {
                s.has_text = true;
                (s.text, s.text_xml) = parse_text(c);
            }
            "Shapes" => {
                s.has_children = true;
                s.children = parse_shapes(c, depth + 1, too_deep);
            }
            "ForeignData" => parse_foreign(c, &mut s),
            _ => {}
        }
    }
    s
}

/// The `<Shape>` children of a `<Shapes>` element.
pub(crate) fn parse_shapes(el: &El, depth: usize, too_deep: &mut bool) -> Vec<RawShape> {
    if depth > MAX_GROUP_DEPTH {
        *too_deep = true;
        return Vec::new();
    }
    el.children("Shape").map(|c| parse_shape(c, depth, too_deep)).collect()
}

/// A page or master contents part.
pub(crate) fn parse_contents(bytes: &[u8], max_input: usize) -> Result<RawPageContents, String> {
    let root = xml_options(max_input).parse(bytes).map_err(|e| e.to_string())?;
    let mut out = RawPageContents::default();
    for c in root.elements() {
        match c.name.as_str() {
            "Shapes" => out.shapes = parse_shapes(c, 0, &mut out.too_deep),
            "Connects" => {
                out.connects = c
                    .children("Connect")
                    .map(|k| RawConnect {
                        from_sheet: int_attr(k, "FromSheet"),
                        from_cell: k.attr("FromCell").unwrap_or_default().to_owned(),
                        to_sheet: int_attr(k, "ToSheet"),
                        to_cell: k.attr("ToCell").unwrap_or_default().to_owned(),
                    })
                    .collect();
            }
            _ => {}
        }
    }
    Ok(out)
}

// --- master inheritance ------------------------------------------------------------------------

fn row_matches(a: &RawRow, b: &RawRow) -> bool {
    if a.ix >= 0 || b.ix >= 0 { a.ix == b.ix } else { a.n == b.n }
}

fn section_matches(a: &RawSection, b: &RawSection) -> bool {
    a.n == b.n && (if a.ix >= 0 || b.ix >= 0 { a.ix == b.ix } else { true })
}

fn merge_section(target: &mut RawSection, inst: &RawSection) {
    target.cells.extend(inst.cells.iter().map(|(k, v)| (k.clone(), v.clone())));
    for ir in &inst.rows {
        let pos = target.rows.iter().position(|x| row_matches(x, ir));
        match (ir.del, pos) {
            (true, Some(i)) => {
                target.rows.remove(i);
            }
            (true, None) => {}
            (false, None) => target.rows.push(ir.clone()),
            (false, Some(i)) => {
                if let Some(row) = target.rows.get_mut(i) {
                    if !ir.t.is_empty() {
                        row.t.clone_from(&ir.t);
                    }
                    row.cells.extend(ir.cells.iter().map(|(k, v)| (k.clone(), v.clone())));
                }
            }
        }
    }
    if target.rows.iter().all(|r| r.ix >= 0) {
        target.rows.sort_by_key(|r| r.ix);
    }
}

/// Overlays `inst` on `master` (cells, sections, rows, text, styles). Children are not merged.
pub(crate) fn merge_shape(master: &RawShape, inst: &RawShape) -> RawShape {
    let mut r = RawShape { children: Vec::new(), has_children: false, ..master.clone() };
    r.id = inst.id;
    if !inst.kind.is_empty() {
        r.kind.clone_from(&inst.kind);
    }
    r.name_u.clone_from(&inst.name_u);
    r.name.clone_from(&inst.name);
    r.master = inst.master;
    r.master_shape = inst.master_shape;
    for (dst, src) in [
        (&mut r.line_style, inst.line_style),
        (&mut r.fill_style, inst.fill_style),
        (&mut r.text_style, inst.text_style),
    ] {
        if src >= 0 {
            *dst = src;
        }
    }
    r.cells.extend(inst.cells.iter().map(|(k, v)| (k.clone(), v.clone())));
    for is in &inst.sections {
        let pos = r.sections.iter().position(|s| section_matches(s, is));
        match (is.del, pos) {
            (true, Some(i)) => {
                r.sections.remove(i);
            }
            (true, None) => {}
            (false, None) => {
                let mut copy = is.clone();
                copy.rows.retain(|x| !x.del);
                r.sections.push(copy);
            }
            (false, Some(i)) => {
                if let Some(target) = r.sections.get_mut(i) {
                    merge_section(target, is);
                }
            }
        }
    }
    if inst.has_text {
        r.has_text = true;
        r.text.clone_from(&inst.text);
        r.text_xml.clone_from(&inst.text_xml);
    }
    r
}

// --- writing (Qt QXmlStreamWriter compatible) --------------------------------------------------

/// Appends character data escaped as `QXmlStreamWriter::writeCharacters` does.
pub(crate) fn push_text(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

/// Appends ` name="value"` escaped as `QXmlStreamWriter::writeAttribute` does.
pub(crate) fn push_attr(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    for c in value.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `<Cell N=".." V=".." U=".." F=".."/>` (U and F only when set).
pub(crate) fn write_cell(out: &mut String, name: &str, c: &RawCell) {
    out.push_str("<Cell");
    push_attr(out, "N", name);
    push_attr(out, "V", &c.v);
    if !c.u.is_empty() {
        push_attr(out, "U", &c.u);
    }
    if !c.f.is_empty() {
        push_attr(out, "F", &c.f);
    }
    out.push_str("/>");
}

fn close_element(out: &mut String, name: &str, body: &str) {
    if body.is_empty() {
        out.push_str("/>");
    } else {
        out.push('>');
        out.push_str(body);
        out.push_str("</");
        out.push_str(name);
        out.push('>');
    }
}

fn write_row(out: &mut String, r: &RawRow) {
    out.push_str("<Row");
    if !r.n.is_empty() {
        push_attr(out, "N", &r.n);
    }
    if !r.t.is_empty() {
        push_attr(out, "T", &r.t);
    }
    if r.ix >= 0 {
        push_attr(out, "IX", &r.ix.to_string());
    }
    if r.del {
        push_attr(out, "Del", "1");
    }
    let mut body = String::new();
    for (k, c) in &r.cells {
        write_cell(&mut body, k, c);
    }
    close_element(out, "Row", &body);
}

/// A `<Section>` element with its cells and rows.
pub(crate) fn write_section(out: &mut String, s: &RawSection) {
    out.push_str("<Section");
    push_attr(out, "N", &s.n);
    if s.ix >= 0 {
        push_attr(out, "IX", &s.ix.to_string());
    }
    if s.del {
        push_attr(out, "Del", "1");
    }
    let mut body = String::new();
    for (k, c) in &s.cells {
        write_cell(&mut body, k, c);
    }
    for r in &s.rows {
        write_row(&mut body, r);
    }
    close_element(out, "Section", &body);
}

/// A `<Sections>` wrapper holding `<Section>` children (the `vsdx.sections` pass-through).
pub(crate) fn sections_to_xml(sections: &[RawSection]) -> String {
    let mut body = String::new();
    for s in sections {
        write_section(&mut body, s);
    }
    let mut out = String::from("<Sections");
    close_element(&mut out, "Sections", &body);
    out
}

/// The sections of a `<Sections>` wrapper written by [`sections_to_xml`].
#[allow(dead_code, reason = "shared with the writer, which reads pass-through sheets back")]
pub(crate) fn sections_from_xml(xml: &str) -> Vec<RawSection> {
    match xml_options(xml.len().saturating_add(1)).parse(xml.as_bytes()) {
        Ok(root) => root.children("Section").map(parse_section).collect(),
        Err(_) => Vec::new(),
    }
}

/// A sheet element (`<PageSheet>`...) with its style attributes, cells and sections (no text or
/// sub-shapes): the `vsdx.pageSheet` pass-through.
pub(crate) fn sheet_to_xml(sheet: &RawShape, element: &str) -> String {
    let mut out = String::from("<");
    out.push_str(element);
    for (name, v) in [("LineStyle", sheet.line_style), ("FillStyle", sheet.fill_style), ("TextStyle", sheet.text_style)]
    {
        if v >= 0 {
            push_attr(&mut out, name, &v.to_string());
        }
    }
    let mut body = String::new();
    for (k, c) in &sheet.cells {
        write_cell(&mut body, k, c);
    }
    for s in &sheet.sections {
        write_section(&mut body, s);
    }
    close_element(&mut out, element, &body);
    out
}

/// A sheet written by [`sheet_to_xml`]; the default sheet when it does not parse.
#[allow(dead_code, reason = "shared with the writer, which reads pass-through sheets back")]
pub(crate) fn sheet_from_xml(xml: &str) -> RawShape {
    match xml_options(xml.len().saturating_add(1)).parse(xml.as_bytes()) {
        Ok(root) => parse_shape(&root, 0, &mut false),
        Err(_) => RawShape::default(),
    }
}

/// The `<cp IX>` markers of a `<Text>` element's inner XML: (character index in the plain text,
/// IX), in order.
pub(crate) fn char_marks(text_xml: &str) -> Vec<(usize, i32)> {
    fn walk(nodes: &[Node], at: &mut usize, out: &mut Vec<(usize, i32)>, depth: usize) {
        for node in nodes {
            match node {
                Node::Text(t) | Node::CData(t) => *at += t.chars().filter(|c| *c != '\r').count(),
                Node::El(el) if el.name == "cp" => {
                    out.push((*at, el.attr("IX").and_then(|v| v.trim().parse().ok()).unwrap_or(0)));
                }
                Node::El(el) if depth < 64 => walk(&el.children, at, out, depth + 1),
                _ => {}
            }
        }
    }
    let wrapped = format!("<r>{text_xml}</r>");
    let Ok(root) = craft::xml::parse(wrapped.as_bytes()) else { return Vec::new() };
    let mut out = Vec::new();
    walk(&root.children, &mut 0, &mut out, 0);
    out
}
