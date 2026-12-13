//! A small single-stroke ("engineering") font for text that is part of a symbol's drawing: IEC
//! qualifying symbols (`&`, `≥1`, `=1`), pin labels, `+`/`−` marks, block captions. Text becomes
//! plain line geometry, so it scales, exports and renders like the rest of the symbol.

use crate::symbol::Align;
use diagcraft_model::kurbo::Point;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Glyphs on a 4 x 6 grid (x right, y down, 0 = cap line, 6 = baseline); polylines separated by
/// `;`, points `x,y` separated by blanks.
const GLYPHS: &[(char, &str)] = &[
    ('0', "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0;0.5,5 3.5,1"),
    ('1', "1,1 2,0 2,6;1,6 3,6"),
    ('2', "0,1 1,0 3,0 4,1 4,2 0,6 4,6"),
    ('3', "0,1 1,0 3,0 4,1 4,2 3,3 1.5,3;3,3 4,4 4,5 3,6 1,6 0,5"),
    ('4', "3,6 3,0 0,4 4,4"),
    ('5', "4,0 0,0 0,3 3,3 4,4 4,5 3,6 0,6"),
    ('6', "4,1 3,0 1,0 0,1 0,5 1,6 3,6 4,5 4,4 3,3 0,3"),
    ('7', "0,0 4,0 1.5,6"),
    ('8', "1,0 3,0 4,1 4,2 3,3 1,3 0,2 0,1 1,0;1,3 0,4 0,5 1,6 3,6 4,5 4,4 3,3"),
    ('9', "0,5 1,6 3,6 4,5 4,1 3,0 1,0 0,1 0,2 1,3 4,3"),
    ('A', "0,6 0,2 2,0 4,2 4,6;0,4 4,4"),
    ('B', "0,0 3,0 4,1 4,2 3,3 0,3;3,3 4,4 4,5 3,6 0,6 0,0"),
    ('C', "4,1 3,0 1,0 0,1 0,5 1,6 3,6 4,5"),
    ('D', "0,0 3,0 4,1 4,5 3,6 0,6 0,0"),
    ('E', "4,0 0,0 0,6 4,6;0,3 3,3"),
    ('F', "4,0 0,0 0,6;0,3 3,3"),
    ('G', "4,1 3,0 1,0 0,1 0,5 1,6 3,6 4,5 4,3 2,3"),
    ('H', "0,0 0,6;4,0 4,6;0,3 4,3"),
    ('I', "1,0 3,0;2,0 2,6;1,6 3,6"),
    ('J', "4,0 4,5 3,6 1,6 0,5"),
    ('K', "0,0 0,6;4,0 0,4;1.2,3 4,6"),
    ('L', "0,0 0,6 4,6"),
    ('M', "0,6 0,0 2,3 4,0 4,6"),
    ('N', "0,6 0,0 4,6 4,0"),
    ('O', "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0"),
    ('P', "0,6 0,0 3,0 4,1 4,2 3,3 0,3"),
    ('Q', "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0;2.5,4.5 4,6"),
    ('R', "0,6 0,0 3,0 4,1 4,2 3,3 0,3;2,3 4,6"),
    ('S', "4,1 3,0 1,0 0,1 0,2 1,3 3,3 4,4 4,5 3,6 1,6 0,5"),
    ('T', "0,0 4,0;2,0 2,6"),
    ('U', "0,0 0,5 1,6 3,6 4,5 4,0"),
    ('V', "0,0 2,6 4,0"),
    ('W', "0,0 1,6 2,3 3,6 4,0"),
    ('X', "0,0 4,6;4,0 0,6"),
    ('Y', "0,0 2,3 4,0;2,3 2,6"),
    ('Z', "0,0 4,0 0,6 4,6"),
    ('+', "0,3 4,3;2,1 2,5"),
    ('-', "0.5,3 3.5,3"),
    ('\u{2212}', "0.5,3 3.5,3"), // minus sign
    ('=', "0,2 4,2;0,4 4,4"),
    ('&', "4,6 1,2 1,1 2,0 3,1 3,2 0,4 0,5 1,6 2,6 4,4"),
    ('\u{2265}', "0,0.5 4,2 0,3.5;0,5 4,5"), // ≥
    ('\u{2264}', "4,0.5 0,2 4,3.5;0,5 4,5"), // ≤
    ('>', "0,1 4,3 0,5"),
    ('<', "4,1 0,3 4,5"),
    ('~', "0,3.5 0.5,2.8 1.3,2.6 2.7,3.4 3.5,3.2 4,2.5"),
    ('/', "0,6 4,0"),
    ('\\', "0,0 4,6"),
    ('|', "2,0 2,6"),
    ('_', "0,6.5 4,6.5"),
    ('.', "1.8,5.6 2.2,5.6 2.2,6 1.8,6 1.8,5.6"),
    (',', "2.2,5.4 2.2,6 1.6,7"),
    (':', "1.8,1.6 2.2,1.6 2.2,2 1.8,2 1.8,1.6;1.8,5.6 2.2,5.6 2.2,6 1.8,6 1.8,5.6"),
    ('(', "3,0 1.5,1.5 1.5,4.5 3,6"),
    (')', "1,0 2.5,1.5 2.5,4.5 1,6"),
    ('[', "3,0 1.5,0 1.5,6 3,6"),
    (']', "1,0 2.5,0 2.5,6 1,6"),
    ('*', "2,1 2,5;0.5,2 3.5,4;3.5,2 0.5,4"),
    ('^', "1,2 2,0 3,2"),
    ('!', "2,0 2,4;2,5.5 2,6"),
    ('?', "0,1 1,0 3,0 4,1 4,2 2,3.5 2,4.5;2,5.5 2,6"),
    ('#', "1,0.5 1,5.5;3,0.5 3,5.5;0,2 4,2;0,4 4,4"),
    ('%', "0,6 4,0;0.5,0.5 1.2,0.5 1.2,1.2 0.5,1.2 0.5,0.5;2.8,4.8 3.5,4.8 3.5,5.5 2.8,5.5 2.8,4.8"),
    ('\'', "2,0 2,1.5"),
    ('"', "1.4,0 1.4,1.5;2.6,0 2.6,1.5"),
    ('\u{00B0}', "1.5,0 2.5,0 3,0.5 3,1.5 2.5,2 1.5,2 1,1.5 1,0.5 1.5,0"), // °
    ('\u{00B5}', "0,7.5 0,2;0,4.8 1,6 3,6 4,4.8;4,2 4,6"),                 // µ
    ('\u{03BC}', "0,7.5 0,2;0,4.8 1,6 3,6 4,4.8;4,2 4,6"),                 // μ
    ('\u{03A3}', "4,0 0,0 2,3 0,6 4,6"),                                   // Σ
    ('\u{2211}', "4,0 0,0 2,3 0,6 4,6"),                                   // ∑
    ('\u{0394}', "2,0 4,6 0,6 2,0"),                                       // Δ
    ('\u{03A9}', "0,6 1.4,6 1.4,5 0.4,4 0.4,1.4 1.4,0 2.6,0 3.6,1.4 3.6,4 2.6,5 2.6,6 4,6"), // Ω
    ('\u{03C6}', "2,0 2,6;1,1.5 3,1.5 4,2.5 4,3.5 3,4.5 1,4.5 0,3.5 0,2.5 1,1.5"), // φ
    ('\u{03C0}', "0,1.5 4,1.5;1,1.5 1,6;3,1.5 3,6"),                       // π
    ('\u{00D7}', "0.5,1.5 3.5,4.5;3.5,1.5 0.5,4.5"),                       // ×
    ('\u{00F7}', "0,3 4,3;1.8,1.2 2.2,1.2;1.8,4.8 2.2,4.8"),               // ÷
    ('\u{221E}', "2,3 1,2 0,3 1,4 2,3 3,2 4,3 3,4 2,3"),                   // ∞
    ('\u{2191}', "2,6 2,0;0.8,1.4 2,0 3.2,1.4"),                           // ↑
    ('\u{2193}', "2,0 2,6;0.8,4.6 2,6 3.2,4.6"),                           // ↓
    ('\u{2192}', "0,3 4,3;2.6,1.8 4,3 2.6,4.2"),                           // →
];

const GLYPH_W: f64 = 4.0;
/// Glyph width + spacing, grid units.
const ADVANCE: f64 = 5.6;
const SMALL_CAPS: f64 = 0.75;

type Glyph = Vec<Vec<Point>>;

static PARSED: LazyLock<HashMap<char, Glyph>> = LazyLock::new(|| {
    let parse_point = |pt: &str| {
        let (x, y) = pt.split_once(',')?;
        Some(Point::new(x.parse().ok()?, y.parse().ok()?))
    };
    GLYPHS
        .iter()
        .map(|&(c, src)| {
            let lines = src
                .split(';')
                .filter(|l| !l.is_empty())
                .map(|l| l.split(' ').filter(|p| !p.is_empty()).filter_map(parse_point).collect::<Vec<_>>())
                .filter(|poly| poly.len() >= 2)
                .collect();
            (c, lines)
        })
        .collect()
});

/// The glyph drawn for `c` and whether it is a small capital (lowercase letters).
fn glyph_for(c: char) -> (char, bool) {
    if c.is_lowercase() {
        let mut up = c.to_uppercase();
        if let (Some(u), None) = (up.next(), up.next())
            && PARSED.contains_key(&u)
        {
            return (u, true);
        }
    }
    (c, false)
}

/// Whether the font draws `c` (blanks count as drawn).
pub fn stroke_font_has(c: char) -> bool {
    c == ' ' || PARSED.contains_key(&glyph_for(c).0)
}

/// The width of `text` at cap height `h` (mm).
pub fn stroke_text_width(text: &str, h: f64) -> f64 {
    let n = text.chars().count();
    if n == 0 {
        return 0.0;
    }
    ((n - 1) as f64 * ADVANCE + GLYPH_W) * h / 6.0
}

/// Polylines of `text` at cap height `h` (mm). `anchor` is the centre of the text line, its left
/// end or its right end (by `align`), vertically centred on the cap height. Lowercase letters are
/// drawn as small capitals; unsupported characters leave a gap.
pub fn stroke_text(text: &str, anchor: Point, h: f64, align: Align) -> Vec<Vec<Point>> {
    let unit = h / 6.0;
    let width = stroke_text_width(text, h);
    let x0 = match align {
        Align::Center => anchor.x - width / 2.0,
        Align::Left => anchor.x,
        Align::Right => anchor.x - width,
    };
    let top = anchor.y - h / 2.0;
    let mut out = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let (c, small) = glyph_for(ch);
        let Some(glyph) = PARSED.get(&c) else { continue };
        let s = if small { SMALL_CAPS } else { 1.0 };
        let gx = x0 + i as f64 * ADVANCE * unit + (1.0 - s) * GLYPH_W * unit / 2.0;
        let gy = top + (1.0 - s) * 6.0 * unit;
        for line in glyph {
            out.push(line.iter().map(|p| Point::new(gx + p.x * unit * s, gy + p.y * unit * s)).collect());
        }
    }
    out
}
