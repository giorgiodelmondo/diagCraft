//! Model cells mirrored into ShapeSheet sections: `User.<row>`, `Prop.<row>[.Label]`,
//! `Hyperlink|Actions|Control|Scratch.<row>.<cell>`, the Character / Paragraph rows of the text
//! format, and long `User.ld*` payloads split into chunks.

use super::sheet::{Cells, RawCell, RawRow, RawSection, SectionSet, row, row0};
use super::util::{is_numeric, num, quoted, value_text, writable_formula};
use diagcraft_model::runs::{self, CharFormat};
use diagcraft_model::text::{BULLET, CHAR_FONT, HORZ_ALIGN, LINE_SPACING};
use diagcraft_model::{Cell, Shape, names};
use std::collections::{HashMap, HashSet};

/// Sections mirrored from `<Section>.<row>.<cell>` model cells (besides User and Property).
const OTHER_SECTIONS: [&str; 4] = ["Hyperlink", "Actions", "Control", "Scratch"];

/// Model cells that live in a section row.
pub(super) fn is_section_cell(name: &str) -> bool {
    ["User.", "Prop.", "Hyperlink.", "Actions.", "Control.", "Scratch."].iter().any(|p| name.starts_with(p))
}

/// Sets `name` of `row` to the model cell: string values get the `STR` unit and a quoted formula.
fn value_cell(row: &mut RawRow, name: &str, c: &Cell) {
    let rc = row.cells.entry(name.to_owned()).or_default();
    rc.v = value_text(&c.value);
    rc.f = writable_formula(&c.formula);
    if !is_numeric(&c.value) {
        if rc.u.is_empty() || rc.u == "STR" {
            rc.u = "STR".into();
        }
        if rc.f.is_empty() && !rc.v.is_empty() {
            rc.f = quoted(&rc.v);
        }
    } else if rc.u == "STR" {
        rc.u.clear();
    }
}

fn ensure(cells: &mut Cells, name: &str, c: RawCell) {
    cells.entry(name.to_owned()).or_insert(c);
}

/// Row keys present in the model, per section.
#[derive(Default)]
struct Present {
    user: HashSet<String>,
    prop: HashSet<String>,
    other: HashMap<String, HashSet<String>>,
}

fn user_cell(secs: &mut SectionSet, present: &mut Present, row_name: &str, c: &Cell) {
    if row_name.contains('.') {
        return;
    }
    present.user.insert(row_name.to_owned());
    let r = row(secs.section("User"), row_name, true);
    value_cell(r, "Value", c);
    ensure(&mut r.cells, "Prompt", RawCell::default());
}

fn prop_cell(secs: &mut SectionSet, present: &mut Present, key: &str, c: &Cell) {
    let (row_name, label) = match key.strip_suffix(".Label") {
        Some(r) => (r, true),
        None => (key, false),
    };
    if row_name.contains('.') {
        return;
    }
    present.prop.insert(row_name.to_owned());
    let r = row(secs.section("Property"), row_name, true);
    if label {
        let rc = r.cells.entry("Label".to_owned()).or_default();
        rc.v = c.value.to_text();
        rc.f = writable_formula(&c.formula);
        return;
    }
    value_cell(r, "Value", c);
    ensure(&mut r.cells, "Label", RawCell::value(row_name));
    ensure(&mut r.cells, "Type", RawCell::value(if is_numeric(&c.value) { "2" } else { "0" }));
}

fn other_cell(secs: &mut SectionSet, present: &mut Present, key: &str, c: &Cell) {
    let parts: Vec<&str> = key.split('.').collect();
    let [sec_name, row_key, cell_name] = parts.as_slice() else { return };
    present.other.entry((*sec_name).to_owned()).or_default().insert((*row_key).to_owned());
    let r = row(secs.section(sec_name), row_key, *sec_name != "Scratch");
    let rc = r.cells.entry((*cell_name).to_owned()).or_default();
    rc.v = value_text(&c.value);
    rc.f = writable_formula(&c.formula);
}

/// Drops the rows of `sec_name` the model no longer has.
fn prune(secs: &mut SectionSet, sec_name: &str, keep: Option<&HashSet<String>>) {
    if let Some(sec) = secs.find(sec_name) {
        sec.rows.retain(|r| keep.is_some_and(|k| k.contains(&r.key())));
    }
}

/// User / Property / other section rows from the model cells; rows deleted in the model are dropped,
/// and so are mirrored sections left empty.
pub(super) fn apply_section_cells(s: &Shape, secs: &mut SectionSet) {
    let mut present = Present::default();
    for (key, c) in &s.cells {
        if let Some(r) = key.strip_prefix("User.") {
            user_cell(secs, &mut present, r, c);
        } else if let Some(r) = key.strip_prefix("Prop.") {
            prop_cell(secs, &mut present, r, c);
        } else if is_section_cell(key) {
            other_cell(secs, &mut present, key, c);
        }
    }
    prune(secs, "User", Some(&present.user));
    prune(secs, "Property", Some(&present.prop));
    for n in OTHER_SECTIONS {
        prune(secs, n, present.other.get(n));
    }
    secs.sections.retain(|sec| {
        let mirrored = sec.n == "User" || sec.n == "Property" || OTHER_SECTIONS.contains(&sec.n.as_str());
        !(mirrored && sec.rows.is_empty())
    });
}

/// Sets `name` unless the row already holds the same value (an imported formula such as a
/// THEMEVAL() font is kept); a changed value is written as a constant.
fn set_kept(row: &mut RawRow, name: &str, v: String) {
    if let Some(old) = row.cells.get(name) {
        let same_number =
            matches!((old.number(), v.trim().parse::<f64>().ok()), (Some(a), Some(b)) if (a - b).abs() < 1e-9);
        if old.v == v || same_number {
            return;
        }
    }
    row.cells.insert(name.to_owned(), RawCell::value(v));
}

fn formula_of(s: &Shape, name: &str) -> String {
    s.cell(name).map(|c| writable_formula(&c.formula)).unwrap_or_default()
}

/// Character row 0 (size, colour, style, font) and Paragraph row 0 (alignment, spacing, bullet).
pub(super) fn apply_text_format(s: &Shape, secs: &mut SectionSet) {
    let r0 = row0(secs.section("Character"));
    r0.cells.insert("Size".into(), RawCell::new(num(s.char_size() / 72.0), formula_of(s, names::CHAR_SIZE), "PT"));
    r0.cells.insert(
        "Color".into(),
        RawCell::new(super::util::color_name(s.text_color()), formula_of(s, names::CHAR_COLOR), ""),
    );
    if s.has_cell(names::CHAR_STYLE) {
        let bits = (s.number(names::CHAR_STYLE) as i64) & 7;
        r0.cells.insert("Style".into(), RawCell::new(bits.to_string(), formula_of(s, names::CHAR_STYLE), ""));
    }
    let font = s.text_value(CHAR_FONT).trim().to_owned();
    if !font.is_empty() {
        set_kept(r0, "Font", font);
    }
    if !keeps_text_markup(s) {
        write_run_rows(s, secs.section("Character"));
    }
    if !(s.has_cell(HORZ_ALIGN) || s.has_cell(LINE_SPACING) || s.has_cell(BULLET)) {
        return;
    }
    let p0 = row0(secs.section("Paragraph"));
    if s.has_cell(HORZ_ALIGN) {
        set_kept(p0, "HorzAlign", (s.number_or(HORZ_ALIGN, 1.0) as i64).clamp(0, 4).to_string());
    }
    if s.has_cell(LINE_SPACING) {
        // A multiple of single spacing -> a percentage of the font size.
        let k = s.number_or(LINE_SPACING, 1.0).clamp(0.25, 10.0);
        set_kept(p0, "SpLine", num((-1.2e6 * k).round() / 1e6));
    }
    if s.has_cell(BULLET) {
        set_kept(p0, "Bullet", (s.number(BULLET) as i64).max(0).to_string());
    }
}

/// Whether the imported text markup (character and paragraph runs, fields) is written back: the
/// text and its character runs are the ones read. Else the text, its `<cp>` markers and Character
/// rows 1.. are written afresh.
pub(super) fn keeps_text_markup(s: &Shape) -> bool {
    let pt = |k| super::util::pt_str(&s.pass_through, k);
    !pt("vsdx.textXml").is_empty() && pt("vsdx.text") == s.text && s.text_value(runs::RUNS) == pt("vsdx.runs")
}

/// The distinct formats of the shape's runs, in order: Character rows 1, 2...
pub(super) fn run_formats(s: &Shape) -> Vec<CharFormat> {
    let mut out: Vec<CharFormat> = Vec::new();
    for r in runs::runs(s) {
        if !out.contains(&r.format) {
            out.push(r.format);
        }
    }
    out
}

/// Character rows 1.. for the shape's runs (the cells row 0 has stand for the rest).
fn write_run_rows(s: &Shape, sec: &mut RawSection) {
    sec.rows.retain(|r| r.ix == 0);
    let r0 = sec.rows.first().cloned().unwrap_or_else(|| RawRow::indexed(0));
    for (i, f) in run_formats(s).into_iter().enumerate() {
        let mut row = RawRow::indexed(i as i64 + 1);
        if let Some(font) = r0.cells.get("Font") {
            row.cells.insert("Font".into(), font.clone());
        }
        let size = f.size_pt.unwrap_or_else(|| s.char_size());
        row.cells.insert("Size".into(), RawCell::new(num(size / 72.0), String::new(), "PT"));
        let color = f.color.unwrap_or_else(|| s.text_color());
        row.cells.insert("Color".into(), RawCell::new(super::util::color_name(color), String::new(), ""));
        row.cells.insert("Style".into(), RawCell::value(f.style.to_string()));
        sec.rows.push(row);
    }
}

/// Splits `text` into User rows `<base>`, `<base>_2`, `<base>_3`... of at most 2000 characters
/// (well below the format's formula length limit); the reader joins them back.
pub(super) fn write_chunked_user_rows(base: &str, text: &str, secs: &mut SectionSet) {
    const CHUNK: usize = 2000;
    let user = secs.section("User");
    let prefix = format!("{base}_");
    user.rows.retain(|r| r.n != base && !r.n.starts_with(&prefix));
    let chars: Vec<char> = text.chars().collect();
    let mut chunks: Vec<String> = chars.chunks(CHUNK).map(|c| c.iter().collect()).collect();
    if chunks.is_empty() {
        chunks.push(String::new());
    }
    for (i, chunk) in chunks.into_iter().enumerate() {
        let name = if i == 0 { base.to_owned() } else { format!("{base}_{}", i + 1) };
        let r = row(user, &name, true);
        r.cells.insert("Value".into(), RawCell::new(chunk.clone(), quoted(&chunk), "STR"));
        r.cells.insert("Prompt".into(), RawCell::default());
    }
}

/// A User row holding a string (`ldKind`, `ldGenConnRows`).
pub(super) fn set_user_string(secs: &mut SectionSet, name: &str, v: &str) {
    let r = row(secs.section("User"), name, true);
    r.cells.insert("Value".into(), RawCell::new(v, quoted(v), "STR"));
    r.cells.insert("Prompt".into(), RawCell::default());
}

/// A User row holding a number written as `v`.
pub(super) fn set_user_number(secs: &mut SectionSet, name: &str, v: String) {
    let r = row(secs.section("User"), name, true);
    r.cells.insert("Value".into(), RawCell::value(v));
    r.cells.insert("Prompt".into(), RawCell::default());
}
