//! Reference designator numbering.

use crate::cells;
use crate::roles::{Role, net_role};
use diagcraft_model::{Document, ShapeId};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

/// `(prefix, digits, rest)` of a designator (`^([A-Za-z_#]+)(\d*)(.*)$`), trimmed.
fn split_ref(r: &str) -> Option<(&str, &str)> {
    let r = r.trim();
    let p = r.bytes().take_while(|b| b.is_ascii_alphabetic() || *b == b'_' || *b == b'#').count();
    if p == 0 {
        return None;
    }
    let d = r[p..].bytes().take_while(u8::is_ascii_digit).count();
    Some((&r[..p], &r[p..p + d]))
}

/// The letters before the number: `R12` -> `R`, `R?` -> `R`, `U3A` -> `U`; empty for no designator.
pub fn ref_des_prefix(r: &str) -> &str {
    split_ref(r).map_or("", |(p, _)| p)
}

/// The number: `R12` -> 12; 0 when there is none (`R?`).
pub fn ref_des_number(r: &str) -> u32 {
    split_ref(r).and_then(|(_, d)| d.parse().ok()).unwrap_or(0)
}

/// Natural designator order: prefix, then number (`R2` < `R10`), then the text.
pub fn ref_des_cmp(a: &str, b: &str) -> Ordering {
    ref_des_prefix(a)
        .cmp(ref_des_prefix(b))
        .then_with(|| ref_des_number(a).cmp(&ref_des_number(b)))
        .then_with(|| a.cmp(b))
}

/// Whether `a` sorts before `b` in natural designator order.
pub fn ref_des_less(a: &str, b: &str) -> bool {
    ref_des_cmp(a, b) == Ordering::Less
}

/// Designators used more than once in the document (all pages), in natural order.
pub fn duplicate_ref_des(doc: &Document) -> Vec<String> {
    let mut count: HashMap<String, usize> = HashMap::new();
    for s in doc.pages.iter().flat_map(|p| &p.shapes) {
        let r = s.text_value(cells::REF_DES).trim().to_owned();
        if !r.is_empty() && !r.ends_with('?') {
            *count.entry(r).or_default() += 1;
        }
    }
    let mut out: Vec<String> = count.into_iter().filter(|(_, n)| *n > 1).map(|(r, _)| r).collect();
    out.sort_by(|a, b| ref_des_cmp(a, b));
    out
}

/// How [`annotate`] numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnnotateOptions {
    /// Keep valid, unique designators and only number new (`R?`, `R`), unnumbered and duplicate
    /// ones, with the lowest free numbers. `false` renumbers everything from 1.
    pub keep_existing: bool,
}

impl Default for AnnotateOptions {
    fn default() -> Self {
        AnnotateOptions { keep_existing: true }
    }
}

struct Item {
    page: usize,
    id: ShapeId,
    reference: String,
    prefix: String,
    row: f64,
    x: f64,
}

/// New designators per prefix, numbered in the items' order.
fn renumber(list: &[&Item], prefix: &str, options: AnnotateOptions, out: &mut HashMap<ShapeId, String>) {
    let mut used: HashSet<u32> = HashSet::new();
    let mut todo: Vec<&Item> = Vec::new();
    if options.keep_existing {
        for &it in list {
            let n = ref_des_number(&it.reference);
            let valid = n > 0 && it.reference == format!("{prefix}{n}");
            if valid && used.insert(n) {
                continue;
            }
            todo.push(it);
        }
    } else {
        todo = list.to_vec();
    }
    let mut next = 1;
    for it in todo {
        while used.contains(&next) {
            next += 1;
        }
        used.insert(next);
        let r = format!("{prefix}{next}");
        if r != it.reference {
            out.insert(it.id, r);
        }
    }
}

/// Renumbers `Prop.RefDes` per prefix in reading order: page by page, top to bottom (pin rows
/// rounded to 1 mm), then left to right. Labels, ports and junctions, and prefixes starting with
/// `#` (power symbols), are left alone. Symbol texts whose first line shows the old designator are
/// updated. Returns the number of renumbered components (0 = nothing changed).
pub fn annotate(doc: &mut Document, options: AnnotateOptions) -> usize {
    let mut items: Vec<Item> = Vec::new();
    for (p, page) in doc.pages.iter().enumerate() {
        for s in &page.shapes {
            if s.is_connector() || !s.has_cell(cells::REF_DES) || net_role(s) != Role::None {
                continue;
            }
            let reference = s.text_value(cells::REF_DES).trim().to_owned();
            let prefix = ref_des_prefix(&reference).to_owned();
            if prefix.is_empty() || prefix.starts_with('#') {
                continue;
            }
            let pin = s.pin();
            items.push(Item { page: p, id: s.id, reference, prefix, row: pin.y.round(), x: pin.x });
        }
    }
    items.sort_by(|a, b| a.page.cmp(&b.page).then(a.row.total_cmp(&b.row)).then(a.x.total_cmp(&b.x)));

    let mut by_prefix: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    for it in &items {
        by_prefix.entry(it.prefix.as_str()).or_default().push(it);
    }
    let mut new_ref: HashMap<ShapeId, String> = HashMap::new();
    for (prefix, list) in &by_prefix {
        renumber(list, prefix, options, &mut new_ref);
    }

    for it in &items {
        let Some(r) = new_ref.get(&it.id) else { continue };
        let Some(s) = doc.pages[it.page].shape_mut(it.id) else { continue };
        s.set_value(cells::REF_DES, r.as_str());
        // Symbol labels show "RefDes\nValue": keep them in sync.
        let mut lines: Vec<&str> = s.text.split('\n').collect();
        if !it.reference.is_empty() && lines.first().is_some_and(|l| l.trim() == it.reference) {
            lines[0] = r;
            s.text = lines.join("\n");
        }
    }
    new_ref.len()
}
