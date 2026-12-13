//! Text layout shared by the SVG and PDF writers (and so by PNG, drawn from the SVG).
//!
//! Ported from lDiagrams core/TextFormat (`text::layout`): the block less its margins (when it is
//! larger than them), word wrapping (long words broken anywhere), bullets with a hanging indent,
//! horizontal and vertical alignment, line spacing as a multiple of the line height. Widths come
//! from the Adobe standard-14 metrics (Helvetica, Times, Courier and their styles), which match
//! Arial, Times New Roman and Courier New, so the PDF (which names those fonts) and the SVG agree.

use craft::pdf::fonts::{Std14, win_ansi_byte};
use diagcraft_model::kurbo::{Point, Rect};
use diagcraft_model::text::{BULLET_PREFIX, HAlign, PT_TO_MM, VAlign};
use diagcraft_scene::TextBlock;

/// Line height as a multiple of the font size (as the canvas lays out).
pub(crate) const LINE_HEIGHT: f64 = 1.2;
/// Baseline below the top of a line, in font sizes: the em box (ascent 0.905, descent 0.212 for
/// Arial / Helvetica) centred in the line.
const BASELINE: f64 = (LINE_HEIGHT - 1.117) / 2.0 + 0.905;
/// Padding of a connector label's knockout, mm.
const KNOCKOUT_PAD: f64 = 0.4;

/// Where a line's `x` is: its start, middle or end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    Start,
    Middle,
    End,
}

impl Anchor {
    /// The left edge of a line `width` wide anchored at `x`.
    pub(crate) fn left(self, x: f64, width: f64) -> f64 {
        match self {
            Anchor::Start => x,
            Anchor::Middle => x - width / 2.0,
            Anchor::End => x - width,
        }
    }
}

/// One laid-out line, in block coordinates (origin at the block centre, unrotated, y down).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    pub x: f64,
    pub baseline: f64,
    pub width: f64,
}

/// A laid-out text block.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Laid {
    /// The block centre on the page.
    pub origin: Point,
    /// Clockwise degrees.
    pub angle: f64,
    /// Font size, mm.
    pub size: f64,
    pub face: Std14,
    pub anchor: Anchor,
    pub lines: Vec<Line>,
    /// The knockout rectangle (block coordinates), for connector labels.
    pub knockout: Option<Rect>,
}

/// The standard font for a family name and style: Times for serif names, Courier for monospaced
/// ones, Helvetica otherwise (Arial, Segoe UI, Calibri, the default ...).
pub(crate) fn face(family: &str, bold: bool, italic: bool) -> Std14 {
    let base = Std14::from_base_font(family).unwrap_or(Std14::Helvetica);
    let faces = match base {
        Std14::TimesRoman | Std14::TimesBold | Std14::TimesItalic | Std14::TimesBoldItalic => {
            [Std14::TimesRoman, Std14::TimesBold, Std14::TimesItalic, Std14::TimesBoldItalic]
        }
        Std14::Courier | Std14::CourierBold | Std14::CourierOblique | Std14::CourierBoldOblique => {
            [Std14::Courier, Std14::CourierBold, Std14::CourierOblique, Std14::CourierBoldOblique]
        }
        _ => [Std14::Helvetica, Std14::HelveticaBold, Std14::HelveticaOblique, Std14::HelveticaBoldOblique],
    };
    faces[usize::from(bold) | (usize::from(italic) << 1)]
}

/// Whether a standard face is a serif (Times) or a monospaced (Courier) one.
pub(crate) fn family_kind(face: Std14) -> (bool, bool) {
    let serif = matches!(face, Std14::TimesRoman | Std14::TimesBold | Std14::TimesItalic | Std14::TimesBoldItalic);
    (serif, face.is_fixed_pitch())
}

/// Is `c` drawn about one em wide (CJK, Hangul, full-width forms)?
fn wide(c: char) -> bool {
    matches!(u32::from(c), 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x20000..=0x3FFFD)
}

/// The advance of `c` in thousandths of an em.
fn advance(face: Std14, c: char) -> f64 {
    let c = if c == '\t' { ' ' } else { c };
    match win_ansi_byte(c) {
        Some(code) => {
            let w = face.width(code);
            if w > 0.0 { w } else { 556.0 }
        }
        None if wide(c) => 1000.0,
        None => 600.0,
    }
}

/// The width of `text` at `size` mm.
pub(crate) fn width(face: Std14, text: &str, size: f64) -> f64 {
    text.chars().map(|c| advance(face, c)).sum::<f64>() * size / 1000.0
}

/// Can every character of `text` be written with a standard font (WinAnsi)?
pub(crate) fn encodable(text: &str) -> bool {
    text.chars().all(|c| c == '\t' || win_ansi_byte(c).is_some())
}

/// Splits `token` into pieces no wider than `max` (at least one character each).
fn break_word(face: Std14, token: &str, size: f64, max: f64, out: &mut Vec<String>) {
    let mut piece = String::new();
    let mut w = 0.0;
    for c in token.chars() {
        let a = advance(face, c) * size / 1000.0;
        if !piece.is_empty() && w + a > max {
            out.push(std::mem::take(&mut piece));
            w = 0.0;
        }
        piece.push(c);
        w += a;
    }
    if !piece.is_empty() {
        out.push(piece);
    }
}

/// Wraps one paragraph into lines no wider than `first` (the first line) / `rest` (the others);
/// `None` = no wrapping. Lines break after spaces; a word wider than a line is broken anywhere.
fn wrap(face: Std14, para: &str, size: f64, widths: Option<(f64, f64)>) -> Vec<String> {
    let Some((first, rest)) = widths else {
        return vec![para.to_owned()];
    };
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for token in para.split_inclusive(' ') {
        let max = if lines.is_empty() { first } else { rest };
        let candidate = format!("{current}{token}");
        if width(face, candidate.trim_end(), size) <= max {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            lines.push(current.trim_end().to_owned());
            current.clear();
        }
        let max = if lines.is_empty() { first } else { rest };
        if width(face, token.trim_end(), size) <= max {
            current = token.to_owned();
            continue;
        }
        let mut pieces = Vec::new();
        break_word(face, token, size, max, &mut pieces);
        if let Some(last) = pieces.pop() {
            lines.extend(pieces);
            current = last;
        }
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current.trim_end().to_owned());
    }
    lines
}

/// Lays out `block`; `None` when there is nothing to draw.
pub(crate) fn lay_out(block: &TextBlock) -> Option<Laid> {
    let f = &block.format;
    let size = f.size_pt * PT_TO_MM;
    if block.text.is_empty() || size.is_nan() || size <= 0.0 || !size.is_finite() {
        return None;
    }
    let face = face(&f.family, f.bold, f.italic);
    let bounded = block.size.width > 0.0 && block.size.height > 0.0;
    let half = block.size.to_vec2() / 2.0;
    let mut content = Rect::new(-half.x, -half.y, half.x, half.y);
    let m = f.margins_mm;
    if bounded && block.size.width > m.left + m.right && block.size.height > m.top + m.bottom {
        content = Rect::new(content.x0 + m.left, content.y0 + m.top, content.x1 - m.right, content.y1 - m.bottom);
    }
    let anchor = match f.h_align {
        _ if !bounded => Anchor::Middle,
        HAlign::Left | HAlign::Justify | HAlign::Distributed => Anchor::Start,
        HAlign::Center => Anchor::Middle,
        HAlign::Right => Anchor::End,
    };
    let x = match anchor {
        Anchor::Start => content.x0,
        Anchor::Middle => content.center().x,
        Anchor::End => content.x1,
    };
    let indent = if f.bullet { width(face, BULLET_PREFIX, size) } else { 0.0 };
    let wrap_width = content.width().max(1.0);
    // (text, x offset of the hanging indent)
    let mut rows: Vec<(String, f64)> = Vec::new();
    for para in block.text.split('\n') {
        let para = para.strip_suffix('\r').unwrap_or(para);
        let bulleted = f.bullet && !para.trim().is_empty();
        let text = if bulleted { format!("{BULLET_PREFIX}{para}") } else { para.to_owned() };
        let hang = if bulleted { indent } else { 0.0 };
        let widths = bounded.then_some((wrap_width, (wrap_width - hang).max(1.0)));
        for (i, line) in wrap(face, &text, size, widths).into_iter().enumerate() {
            let dx = if i > 0 && anchor == Anchor::Start { hang } else { 0.0 };
            rows.push((line, dx));
        }
    }
    let line_h = LINE_HEIGHT * size;
    let step = line_h * f.line_spacing;
    let height = (rows.len().saturating_sub(1)) as f64 * step + line_h;
    let top = match f.v_align {
        _ if !bounded => -height / 2.0,
        VAlign::Top => content.y0,
        VAlign::Middle => content.center().y - height / 2.0,
        VAlign::Bottom => content.y1 - height,
    };
    let lines: Vec<Line> = rows
        .into_iter()
        .enumerate()
        .map(|(i, (text, dx))| {
            let w = width(face, &text, size);
            Line { text, x: x + dx, baseline: top + i as f64 * step + BASELINE * size, width: w }
        })
        .collect();
    let knockout = block.knockout.map(|_| {
        let widest = lines.iter().map(|l| l.width).fold(0.0, f64::max);
        let left = anchor.left(x, widest);
        Rect::new(left, top, left + widest, top + height).inflate(KNOCKOUT_PAD, KNOCKOUT_PAD)
    });
    Some(Laid { origin: block.center, angle: block.angle_deg, size, face, anchor, lines, knockout })
}
