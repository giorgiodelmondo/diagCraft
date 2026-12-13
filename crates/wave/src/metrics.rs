//! Text widths for the layout. The renderers (canvas, SVG, PDF, PNG) draw the scene's text with a
//! sans-serif face; the Helvetica / Arial advance widths (Adobe standard-14 metrics, as the
//! exporters measure) keep the name column and bus labels fitted. lDiagrams' headless estimate
//! (0.56 em per character) is available to reproduce its command-line output exactly.

/// How text is measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextMetrics {
    /// Helvetica / Arial advance widths (bold: Helvetica-Bold).
    #[default]
    Helvetica,
    /// lDiagrams without a GUI: 0.56 em per character (bold 6 % wider).
    Estimate,
}

/// Helvetica advance widths of U+0020..U+007E, thousandths of an em.
#[rustfmt::skip]
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Helvetica-Bold advance widths of U+0020..U+007E.
#[rustfmt::skip]
const HELVETICA_BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611,
    975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556,
    333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611,
    611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// Is `c` drawn about one em wide (CJK, Hangul, full-width forms)?
fn wide(c: char) -> bool {
    matches!(u32::from(c), 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x20000..=0x3FFFD)
}

fn advance(c: char, bold: bool) -> f64 {
    let c = if c == '\t' { ' ' } else { c };
    let table = if bold { &HELVETICA_BOLD } else { &HELVETICA };
    match u32::from(c) {
        code @ 0x20..=0x7e => f64::from(table[(code - 0x20) as usize]),
        0x2026 => 1000.0, // …
        0xb0 => 400.0,    // °
        0xb5 => 556.0,    // µ
        _ if wide(c) => 1000.0,
        _ => 556.0,
    }
}

/// The width (mm) of `text` at em height `size_mm`.
pub fn text_width(text: &str, size_mm: f64, bold: bool, metrics: TextMetrics) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    match metrics {
        TextMetrics::Estimate => size_mm * 0.56 * text.encode_utf16().count() as f64 * if bold { 1.06 } else { 1.0 },
        TextMetrics::Helvetica => text.chars().map(|c| advance(c, bold)).sum::<f64>() * size_mm / 1000.0,
    }
}
