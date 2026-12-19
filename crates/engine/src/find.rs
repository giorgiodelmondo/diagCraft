//! Find and Replace over the shapes' text and, optionally, their shape data values.

use crate::Editor;
use diagcraft_model::{CellValue, Document, Page, Shape, ShapeId};

/// The prefix of shape data cells.
const DATA: &str = "Prop.";

/// What a search looks at and how it compares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindOptions {
    /// Upper and lower case differ.
    pub match_case: bool,
    /// Shape data values are searched too, not only the shapes' text.
    pub shape_data: bool,
    /// Every page, from the shown one on; else the shown page only.
    pub all_pages: bool,
}

/// The byte range of the first `needle` in `hay` at or after `from`.
fn find_in(hay: &str, needle: &str, from: usize, match_case: bool) -> Option<(usize, usize)> {
    if needle.is_empty() {
        return None;
    }
    if match_case {
        return hay[from..].find(needle).map(|i| (from + i, from + i + needle.len()));
    }
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    hay[from..].char_indices().map(|(i, _)| from + i).find_map(|start| {
        let mut end = start;
        let mut rest = hay[start..].chars();
        for n in needle.chars() {
            let c = rest.next().filter(|c| same(*c, n))?;
            end += c.len_utf8();
        }
        Some((start, end))
    })
}

/// `hay` with every `needle` replaced by `with`, and how many were.
fn replace_in(hay: &str, needle: &str, with: &str, match_case: bool) -> (String, usize) {
    let (mut out, mut at, mut n) = (String::new(), 0, 0);
    while let Some((start, end)) = find_in(hay, needle, at, match_case) {
        out.push_str(&hay[at..start]);
        out.push_str(with);
        at = end;
        n += 1;
    }
    out.push_str(&hay[at..]);
    (out, n)
}

/// Whether `s` holds `needle` where `options` look.
fn holds(s: &Shape, needle: &str, options: FindOptions) -> bool {
    let has = |t: &str| find_in(t, needle, 0, options.match_case).is_some();
    has(&s.text)
        || (options.shape_data
            && s.cells.iter().any(|(k, c)| k.starts_with(DATA) && matches!(&c.value, CellValue::Text(t) if has(t))))
}

/// The shapes of `page` that hold `needle`, back to front.
pub fn matches(page: &Page, needle: &str, options: FindOptions) -> Vec<ShapeId> {
    page.shapes.iter().filter(|s| holds(s, needle, options)).map(|s| s.id).collect()
}

/// Replaces `needle` with `with` on page `index` of `doc`; how many were replaced.
fn replace_page(doc: &mut Document, index: usize, needle: &str, with: &str, options: FindOptions) -> usize {
    let Some(page) = doc.pages.get_mut(index) else { return 0 };
    let mut total = 0;
    for s in &mut page.shapes {
        let (text, n) = replace_in(&s.text, needle, with, options.match_case);
        if n > 0 {
            s.text = text;
            total += n;
        }
        if options.shape_data {
            for cell in s.cells.iter_mut().filter(|(k, _)| k.starts_with(DATA)).map(|(_, c)| c) {
                if let CellValue::Text(t) = &cell.value {
                    let (value, n) = replace_in(t, needle, with, options.match_case);
                    if n > 0 {
                        cell.value = CellValue::Text(value);
                        total += n;
                    }
                }
            }
        }
    }
    total
}

impl Editor {
    /// Selects the shapes holding `needle` on the shown page or, with `all_pages`, on the first page
    /// from the shown one on (wrapping round) that has any, which it shows. The page and how many.
    pub fn find(&mut self, needle: &str, options: FindOptions) -> Option<(usize, usize)> {
        let pages = self.session.document().pages.len();
        let here = self.page_index();
        let order: Vec<usize> =
            if options.all_pages { (0..pages).map(|k| (here + k) % pages).collect() } else { vec![here] };
        let (index, found) = order.into_iter().find_map(|i| {
            let found = matches(&self.session.document().pages[i], needle, options);
            (!found.is_empty()).then_some((i, found))
        })?;
        self.set_page(index);
        self.set_selection(&found);
        Some((index, found.len()))
    }

    /// Replaces every `needle` with `with` on the shown page or on all pages, one undo step; how
    /// many were replaced.
    pub fn replace_all(&mut self, needle: &str, with: &str, options: FindOptions) -> usize {
        if needle.is_empty() {
            return 0;
        }
        let here = self.page_index();
        self.cancel();
        self.session.edit("Replace", |d| {
            let pages: Vec<usize> = if options.all_pages { (0..d.pages.len()).collect() } else { vec![here] };
            pages.into_iter().map(|i| replace_page(d, i, needle, with, options)).sum()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_ignoring_case() {
        assert_eq!(replace_in("Switch SWITCH sw", "switch", "router", false), ("router router sw".into(), 2));
        assert_eq!(replace_in("Switch SWITCH", "switch", "router", true), ("Switch SWITCH".into(), 0));
        assert_eq!(replace_in("àÀ", "à", "a", false), ("aa".into(), 2));
        assert_eq!(replace_in("abc", "", "x", false), ("abc".into(), 0));
    }
}
