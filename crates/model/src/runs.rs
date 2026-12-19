//! Character runs: parts of a shape's text formatted apart from the rest (bold, italic, underline,
//! colour, size), kept in the [`RUNS`] cell. The text itself stays plain in `Shape::text`; runs
//! count characters (not bytes) and say the whole format of their characters. Characters outside
//! every run take the shape's format.

use crate::cell::names;
use crate::{Color, Shape};

/// The runs of a shape: `start:end:style:colour:size` entries joined by `;` (style bits as in
/// `CharStyle`; colour and size empty for the shape's own).
pub const RUNS: &str = "User.ldRuns";

/// Style bits.
pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDERLINE: u8 = 4;

/// The format of some characters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharFormat {
    /// `BOLD | ITALIC | UNDERLINE` bits.
    pub style: u8,
    /// `None`: the shape's text colour.
    pub color: Option<Color>,
    /// `None`: the shape's text size (points).
    pub size_pt: Option<f64>,
}

/// Characters `start..end` in `format`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub format: CharFormat,
}

/// The shape's own character format.
pub fn base_format(s: &Shape) -> CharFormat {
    CharFormat { style: (s.number_or(names::CHAR_STYLE, 0.0) as i64 & 7) as u8, color: None, size_pt: None }
}

/// The runs of `s`, in order, within its text, none empty.
pub fn runs(s: &Shape) -> Vec<Run> {
    let len = s.text.chars().count();
    let mut out: Vec<Run> = s
        .text_value(RUNS)
        .split(';')
        .filter_map(|entry| {
            let mut f = entry.split(':');
            let start = f.next()?.trim().parse::<usize>().ok()?;
            let end = f.next()?.trim().parse::<usize>().ok()?.min(len);
            let style = f.next().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0) & 7;
            let color = f.next().and_then(|v| Color::parse(v.trim()));
            let size_pt = f.next().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0);
            (start < end).then_some(Run { start, end, format: CharFormat { style, color, size_pt } })
        })
        .collect();
    out.sort_by_key(|r| r.start);
    out
}

/// The format of each character of `s`.
pub fn char_formats(s: &Shape) -> Vec<CharFormat> {
    let base = base_format(s);
    let mut out = vec![base; s.text.chars().count()];
    for r in runs(s) {
        for f in out.iter_mut().take(r.end).skip(r.start) {
            *f = r.format;
        }
    }
    out
}

/// Stores per-character formats as runs (characters in the shape's format need none); clears the
/// cell when every character is in it.
pub fn set_char_formats(s: &mut Shape, formats: &[CharFormat]) {
    let base = base_format(s);
    let mut entries: Vec<String> = Vec::new();
    let mut i = 0;
    while i < formats.len() {
        let f = formats[i];
        let mut j = i + 1;
        while j < formats.len() && formats[j] == f {
            j += 1;
        }
        if f != base {
            let color = f.color.map(|c| c.to_string()).unwrap_or_default();
            let size = f.size_pt.map(crate::format_number).unwrap_or_default();
            entries.push(format!("{i}:{j}:{}:{color}:{size}", f.style));
        }
        i = j;
    }
    if entries.is_empty() {
        s.remove_cell(RUNS);
    } else {
        s.set_value(RUNS, entries.join(";"));
    }
}

/// Whether `s` has text formatted apart from the rest.
pub fn has_runs(s: &Shape) -> bool {
    !runs(s).is_empty()
}

/// Turns style `bit` on or off for characters `start..end` of `s`: off when every one of them has
/// it, else on.
pub fn toggle_style(s: &mut Shape, start: usize, end: usize, bit: u8) {
    let mut formats = char_formats(s);
    let end = end.min(formats.len());
    if start >= end {
        return;
    }
    let on = !formats[start..end].iter().all(|f| f.style & bit != 0);
    for f in &mut formats[start..end] {
        f.style = if on { f.style | bit } else { f.style & !bit };
    }
    set_char_formats(s, &formats);
}

/// Turns style `bit` on or off in every run of `s` (the shape's own style has changed so).
pub fn set_style_everywhere(s: &mut Shape, bit: u8, on: bool) {
    if !s.has_cell(RUNS) {
        return;
    }
    let mut formats = char_formats(s);
    for f in &mut formats {
        f.style = if on { f.style | bit } else { f.style & !bit };
    }
    set_char_formats(s, &formats);
}

/// Sets the colour (`None`: the shape's) of characters `start..end` of `s`.
pub fn set_range_color(s: &mut Shape, start: usize, end: usize, color: Option<Color>) {
    let mut formats = char_formats(s);
    for f in formats.iter_mut().take(end).skip(start) {
        f.color = color;
    }
    set_char_formats(s, &formats);
}

/// Sets the size (`None`: the shape's) of characters `start..end` of `s`.
pub fn set_range_size(s: &mut Shape, start: usize, end: usize, size_pt: Option<f64>) {
    let mut formats = char_formats(s);
    for f in formats.iter_mut().take(end).skip(start) {
        f.size_pt = size_pt;
    }
    set_char_formats(s, &formats);
}

/// The per-character formats of `old` carried over to `new` after an edit: the characters kept
/// before and after the changed part keep theirs; inserted characters take the format of the
/// character before them (the first one's when they start the text).
pub fn carry_formats(old: &str, formats: &[CharFormat], new: &str, base: CharFormat) -> Vec<CharFormat> {
    let a: Vec<char> = old.chars().collect();
    let b: Vec<char> = new.chars().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let max_suffix = a.len().min(b.len()) - prefix;
    let suffix = a.iter().rev().zip(b.iter().rev()).take(max_suffix).take_while(|(x, y)| x == y).count();
    let at = |i: usize| formats.get(i).copied().unwrap_or(base);
    let inserted = if prefix > 0 { at(prefix - 1) } else { at(0) };
    let mut out = Vec::with_capacity(b.len());
    out.extend((0..prefix).map(at));
    out.extend(std::iter::repeat_n(inserted, b.len() - prefix - suffix));
    out.extend((a.len() - suffix..a.len()).map(at));
    out
}

/// Replaces the text of `s`, carrying its runs over the edit.
pub fn set_text_keeping_runs(s: &mut Shape, text: &str) {
    if !s.has_cell(RUNS) {
        s.text = text.to_owned();
        return;
    }
    let formats = carry_formats(&s.text, &char_formats(s), text, base_format(s));
    s.text = text.to_owned();
    set_char_formats(s, &formats);
}

#[cfg(test)]
mod tests {
    use kurbo::{Point, Size};

    use super::*;
    use crate::ShapeKind;

    fn shape(text: &str) -> Shape {
        let mut s = Shape::create(ShapeKind::Rectangle, Point::ZERO, Size::new(10.0, 10.0));
        s.text = text.to_owned();
        s
    }

    #[test]
    fn toggling_a_style_over_a_range_round_trips_through_the_cell() {
        let mut s = shape("Hello world");
        toggle_style(&mut s, 6, 11, BOLD);
        assert_eq!(s.text_value(RUNS), "6:11:1::");
        let f = char_formats(&s);
        assert_eq!(f[5].style, 0);
        assert_eq!(f[6].style, BOLD);
        // all bold already: toggles off, and no run is left
        toggle_style(&mut s, 6, 11, BOLD);
        assert!(!s.has_cell(RUNS));
        set_range_color(&mut s, 0, 5, Color::parse("#ff0000"));
        set_range_size(&mut s, 3, 5, Some(14.0));
        assert_eq!(runs(&s).len(), 2);
        assert_eq!(runs(&s)[1].format.size_pt, Some(14.0));
    }

    #[test]
    fn edits_carry_the_runs() {
        let mut s = shape("ab CD ef");
        toggle_style(&mut s, 3, 5, ITALIC);
        set_text_keeping_runs(&mut s, "ab CDX ef");
        assert_eq!((runs(&s)[0].start, runs(&s)[0].end), (3, 6), "inserted characters take the format before them");
        set_text_keeping_runs(&mut s, "xx ab CDX ef");
        assert_eq!((runs(&s)[0].start, runs(&s)[0].end), (6, 9));
        set_text_keeping_runs(&mut s, "plain");
        assert!(!s.has_cell(RUNS));
    }

    #[test]
    fn a_bold_shape_can_have_plain_words() {
        let mut s = shape("Bold but plain");
        s.set_value(names::CHAR_STYLE, 1.0);
        toggle_style(&mut s, 9, 14, BOLD);
        assert_eq!(s.text_value(RUNS), "9:14:0::");
        assert_eq!(char_formats(&s)[0].style, BOLD);
    }
}
