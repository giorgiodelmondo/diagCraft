//! The raw ShapeSheet as the writer assembles it (values exactly as in the file: inches, radians,
//! y up), its XML, and the pass-through XML it is restored from (lDiagrams `io/vsdx/Sheet`).

use craft::xml::{El, Node, Writer};
use std::collections::BTreeMap;

/// A cell: value (`V`), formula (`F`) and display unit (`U`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct RawCell {
    pub v: String,
    pub f: String,
    pub u: String,
}

impl RawCell {
    pub fn new(v: impl Into<String>, f: impl Into<String>, u: impl Into<String>) -> Self {
        RawCell { v: v.into(), f: f.into(), u: u.into() }
    }

    /// A value with no formula and no unit.
    pub fn value(v: impl Into<String>) -> Self {
        RawCell { v: v.into(), ..RawCell::default() }
    }

    pub fn number(&self) -> Option<f64> {
        self.v.trim().parse::<f64>().ok()
    }
}

/// Cells by name, written in name order.
pub(super) type Cells = BTreeMap<String, RawCell>;

/// A section row: type (`T`), name (`N`, named rows), index (`IX`, -1 for none).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RawRow {
    pub t: String,
    pub n: String,
    pub ix: i64,
    pub del: bool,
    pub cells: Cells,
}

impl Default for RawRow {
    fn default() -> Self {
        RawRow { t: String::new(), n: String::new(), ix: -1, del: false, cells: Cells::new() }
    }
}

impl RawRow {
    pub fn indexed(ix: i64) -> Self {
        RawRow { ix, ..RawRow::default() }
    }

    /// The row key the model uses: the name, or the index.
    pub fn key(&self) -> String {
        if self.n.is_empty() { self.ix.to_string() } else { self.n.clone() }
    }
}

/// A section: name (`N`), index (`IX`, -1 for none), section-level cells and rows.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RawSection {
    pub n: String,
    pub ix: i64,
    pub del: bool,
    pub cells: Cells,
    pub rows: Vec<RawRow>,
}

impl RawSection {
    pub fn new(n: &str, ix: i64) -> Self {
        RawSection { n: n.to_owned(), ix, del: false, cells: Cells::new(), rows: Vec::new() }
    }
}

/// The sections of one sheet being assembled.
#[derive(Clone, Debug, Default)]
pub(super) struct SectionSet {
    pub sections: Vec<RawSection>,
}

impl SectionSet {
    /// The section named `n`, created at the end when missing.
    pub fn section(&mut self, n: &str) -> &mut RawSection {
        let i = match self.sections.iter().position(|s| s.n == n) {
            Some(i) => i,
            None => {
                self.sections.push(RawSection::new(n, -1));
                self.sections.len() - 1
            }
        };
        &mut self.sections[i]
    }

    pub fn find(&mut self, n: &str) -> Option<&mut RawSection> {
        self.sections.iter_mut().find(|s| s.n == n)
    }
}

/// The row of `sec` with `key`: an index (`"3"`, matched against unnamed rows) or a name; created
/// at the end when missing. `named`: a non-numeric key matches row names.
pub(super) fn row<'a>(sec: &'a mut RawSection, key: &str, named: bool) -> &'a mut RawRow {
    let index = key.parse::<i64>().ok();
    let found = sec.rows.iter().position(|r| match index {
        Some(ix) => r.ix == ix && r.n.is_empty(),
        None => (named && r.n == key) || r.n == key,
    });
    let i = match found {
        Some(i) => i,
        None => {
            let mut r = RawRow::default();
            match index {
                Some(ix) => r.ix = ix,
                None => r.n = key.to_owned(),
            }
            sec.rows.push(r);
            sec.rows.len() - 1
        }
    };
    &mut sec.rows[i]
}

/// Row 0 of `sec` (inserted first when missing).
pub(super) fn row0(sec: &mut RawSection) -> &mut RawRow {
    let i = match sec.rows.iter().position(|r| r.ix == 0) {
        Some(i) => i,
        None => {
            sec.rows.insert(0, RawRow::indexed(0));
            0
        }
    };
    &mut sec.rows[i]
}

/// A sheet element kept as pass-through (`vsdx.pageSheet`): style ids, cells and sections.
#[derive(Clone, Debug, Default)]
pub(super) struct RawSheet {
    pub line_style: Option<i64>,
    pub fill_style: Option<i64>,
    pub text_style: Option<i64>,
    pub cells: Cells,
    pub sections: Vec<RawSection>,
}

// --- XML in ----------------------------------------------------------------------------------

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn int_attr(el: &El, name: &str) -> Option<i64> {
    el.attr(name).and_then(|v| v.trim().parse::<i64>().ok())
}

fn parse_cell(el: &El) -> (String, RawCell) {
    let a = |n: &str| el.attr(n).unwrap_or_default().to_owned();
    (a("N"), RawCell { v: a("V"), f: a("F"), u: a("U") })
}

fn parse_row(el: &El) -> RawRow {
    let mut r = RawRow {
        t: el.attr("T").unwrap_or_default().to_owned(),
        n: el.attr("N").unwrap_or_default().to_owned(),
        ix: int_attr(el, "IX").unwrap_or(-1),
        del: el.attr("Del") == Some("1"),
        cells: Cells::new(),
    };
    for c in el.elements().filter(|c| local(&c.name) == "Cell") {
        let (n, cell) = parse_cell(c);
        r.cells.insert(n, cell);
    }
    r
}

fn parse_section(el: &El) -> RawSection {
    let mut s = RawSection::new(el.attr("N").unwrap_or_default(), int_attr(el, "IX").unwrap_or(-1));
    s.del = el.attr("Del") == Some("1");
    for c in el.elements() {
        match local(&c.name) {
            "Cell" => {
                let (n, cell) = parse_cell(c);
                s.cells.insert(n, cell);
            }
            "Row" => s.rows.push(parse_row(c)),
            _ => {}
        }
    }
    s
}

/// The `<Section>` children of a `<Sections>` element (`vsdx.sections`); empty when unreadable.
pub(super) fn sections_from_xml(xml: &str) -> Vec<RawSection> {
    if xml.trim().is_empty() {
        return Vec::new();
    }
    let Ok(root) = craft::xml::parse(xml.as_bytes()) else { return Vec::new() };
    root.elements().filter(|e| local(&e.name) == "Section").map(parse_section).collect()
}

/// A sheet element (`<PageSheet>`) with its cells and sections; `None` when unreadable.
pub(super) fn sheet_from_xml(xml: &str) -> Option<RawSheet> {
    let root = craft::xml::parse(xml.as_bytes()).ok()?;
    let mut sheet = RawSheet {
        line_style: int_attr(&root, "LineStyle"),
        fill_style: int_attr(&root, "FillStyle"),
        text_style: int_attr(&root, "TextStyle"),
        ..RawSheet::default()
    };
    for c in root.elements() {
        match local(&c.name) {
            "Cell" => {
                let (n, cell) = parse_cell(c);
                sheet.cells.insert(n, cell);
            }
            "Section" => sheet.sections.push(parse_section(c)),
            _ => {}
        }
    }
    Some(sheet)
}

/// The nodes of an XML fragment (the inner XML of a `<Text>` element); `None` when unreadable.
pub(super) fn fragment_nodes(xml: &str) -> Option<Vec<Node>> {
    let wrapped = format!("<r>{xml}</r>");
    craft::xml::parse(wrapped.as_bytes()).ok().map(|r| r.children)
}

// --- XML out ---------------------------------------------------------------------------------

/// `<Cell N V U F/>`.
pub(super) fn write_cell(w: &mut Writer, name: &str, c: &RawCell) {
    w.tag("Cell")
        .attr("N", name)
        .attr("V", &c.v)
        .attr_opt("U", (!c.u.is_empty()).then_some(&c.u))
        .attr_opt("F", (!c.f.is_empty()).then_some(&c.f))
        .empty();
}

pub(super) fn write_cells(w: &mut Writer, cells: &Cells) {
    for (n, c) in cells {
        write_cell(w, n, c);
    }
}

/// `<Section N IX Del>` with its cells and rows.
pub(super) fn write_section(w: &mut Writer, s: &RawSection) {
    w.tag("Section")
        .attr("N", &s.n)
        .attr_opt("IX", (s.ix >= 0).then_some(s.ix))
        .attr_opt("Del", s.del.then_some("1"))
        .open();
    write_cells(w, &s.cells);
    for r in &s.rows {
        let tag = w
            .tag("Row")
            .attr_opt("N", (!r.n.is_empty()).then_some(&r.n))
            .attr_opt("T", (!r.t.is_empty()).then_some(&r.t))
            .attr_opt("IX", (r.ix >= 0).then_some(r.ix))
            .attr_opt("Del", r.del.then_some("1"));
        if r.cells.is_empty() {
            tag.empty();
        } else {
            tag.open();
            write_cells(w, &r.cells);
            w.close();
        }
    }
    w.close();
}
