//! Point arithmetic and number formatting shared by the conversion.

use std::ops::{Add, Div, Mul, Sub};

use serde_json::Value;

/// The KiCad symbol grid (50 mil) in mm.
pub(crate) const GRID: f64 = 1.27;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Pt {
    pub x: f64,
    pub y: f64,
}

pub(crate) const fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

impl Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        pt(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        pt(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for Pt {
    type Output = Pt;
    fn mul(self, k: f64) -> Pt {
        pt(self.x * k, self.y * k)
    }
}

impl Div<f64> for Pt {
    type Output = Pt;
    fn div(self, k: f64) -> Pt {
        pt(self.x / k, self.y / k)
    }
}

fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Rounds to 4 decimals (0.1 µm), without a negative zero.
pub(crate) fn r4(v: f64) -> f64 {
    let r = (v * 10000.0).round() / 10000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// `r4(v)` with at most 10 significant digits, shortest form ("2.54", "0", "-1.27").
pub(crate) fn fmt(v: f64) -> String {
    let v = r4(v);
    if v == 0.0 || !v.is_finite() {
        return "0".to_owned();
    }
    let rounded: f64 = format!("{v:.9e}").parse().unwrap_or(v);
    let (neg, digits, decpt) = shortest_digits(rounded);
    // QString::number(v, 'g', 10): exponent form when the exponent is < -4 or >= 10
    let body = if !(-3..=10).contains(&decpt) { scientific(&digits, decpt) } else { decimal(&digits, decpt) };
    if neg { format!("-{body}") } else { body }
}

/// Shortest round-trip digits of `v` (no leading zeros) and the decimal point position:
/// `|v| = 0.d1d2... * 10^decpt`.
fn shortest_digits(v: f64) -> (bool, String, i32) {
    let s = format!("{:e}", v.abs());
    let (mantissa, exp) = s.split_once('e').unwrap_or((s.as_str(), "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    (v.is_sign_negative(), digits, exp.parse::<i32>().unwrap_or(0) + 1)
}

fn decimal(digits: &str, decpt: i32) -> String {
    let n = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    if decpt <= 0 {
        format!("0.{}{digits}", "0".repeat(decpt.unsigned_abs() as usize))
    } else if decpt >= n {
        format!("{digits}{}", "0".repeat((decpt - n).unsigned_abs() as usize))
    } else {
        let (a, b) = digits.split_at(decpt.unsigned_abs() as usize);
        format!("{a}.{b}")
    }
}

/// Qt exponent form: "1e-04", "1.5e+17" (sign and at least two exponent digits).
fn scientific(digits: &str, decpt: i32) -> String {
    let (first, rest) = digits.split_at(1.min(digits.len()));
    let exp = decpt - 1;
    let sign = if exp < 0 { '-' } else { '+' };
    let dot = if rest.is_empty() { "" } else { "." };
    format!("{first}{dot}{rest}e{sign}{:02}", exp.unsigned_abs())
}

/// A non-integral JSON number as Qt's JSON writer formats it
/// (`QByteArray::number(v, 'g', QLocale::FloatingPointShortest)`): the shorter of the decimal and
/// the exponent form, the decimal one on a tie ("0.001", "1e-04", "1e+17").
pub(crate) fn qt_json_double(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".to_owned();
    }
    let (neg, digits, decpt) = shortest_digits(v);
    let dec = decimal(&digits, decpt);
    let sci = scientific(&digits, decpt);
    let body = if dec.len() <= sci.len() { dec } else { sci };
    if neg { format!("-{body}") } else { body }
}

/// A JSON number stored like Qt does: integral values below 2^53 as integers ("0", "10").
pub(crate) fn jnum(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9_007_199_254_740_992.0 {
        #[allow(clippy::cast_possible_truncation, reason = "integral and below 2^53")]
        let i = v as i64;
        Value::from(i)
    } else {
        Value::from(v)
    }
}

pub(crate) fn jpt(p: Pt) -> Value {
    Value::Array(vec![jnum(p.x), jnum(p.y)])
}

/// Circle through three points; `None` when they are collinear.
pub(crate) fn circle_through(a: Pt, b: Pt, c: Pt) -> Option<(Pt, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let a2 = a.x * a.x + a.y * a.y;
    let b2 = b.x * b.x + b.y * b.y;
    let c2 = c.x * c.x + c.y * c.y;
    let centre = pt(
        (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d,
        (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d,
    );
    Some((centre, (a.x - centre.x).hypot(a.y - centre.y)))
}

/// SVG path of the arc start -> mid -> end (local, y-down); a line when the points are collinear.
pub(crate) fn arc_path(s: Pt, m: Pt, e: Pt) -> String {
    let Some((c, r)) = circle_through(s, m, e) else {
        return format!("M{} {} L{} {}", fmt(s.x), fmt(s.y), fmt(e.x), fmt(e.y));
    };
    let sweep = cross(m - s, e - m) > 0.0; // clockwise on screen (y-down)
    let large = (cross(e - s, m - s) > 0.0) == (cross(e - s, c - s) > 0.0);
    format!(
        "M{} {} A{} {} 0 {} {} {} {}",
        fmt(s.x),
        fmt(s.y),
        fmt(r),
        fmt(r),
        u8::from(large),
        u8::from(sweep),
        fmt(e.x),
        fmt(e.y)
    )
}

/// Width of a stroke-font text of cap height `h` (lDiagrams StrokeFont: 4-unit glyphs on a
/// 5.6-unit advance, 6 units = `h`).
pub(crate) fn stroke_text_width(text: &str, h: f64) -> f64 {
    const GLYPH_W: f64 = 4.0;
    const ADVANCE: f64 = 5.6;
    let n = text.encode_utf16().count();
    if n == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss, reason = "text lengths are far below 2^52")]
    let n = n as f64;
    ((n - 1.0) * ADVANCE + GLYPH_W) * (h / 6.0)
}

/// Bounding box built from points, each counted as a 1e-6 square (as QRectF::united does).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub set: bool,
}

impl Bounds {
    pub fn add(&mut self, p: Pt) {
        const E: f64 = 1e-6;
        if self.set {
            self.left = self.left.min(p.x);
            self.top = self.top.min(p.y);
            self.right = self.right.max(p.x + E);
            self.bottom = self.bottom.max(p.y + E);
        } else {
            *self = Bounds { left: p.x, top: p.y, right: p.x + E, bottom: p.y + E, set: true };
        }
    }

    /// Adds the quadrant extremes an arc through `pts` (start, mid, end) passes, then its points.
    pub fn add_arc(&mut self, pts: &[Pt]) {
        if let [a, m, b] = *pts
            && let Some((c, r)) = circle_through(a, m, b)
        {
            let tau = std::f64::consts::TAU;
            let norm = |x: f64| ((x % tau) + tau) % tau;
            let a0 = (a.y - c.y).atan2(a.x - c.x);
            let am = (m.y - c.y).atan2(m.x - c.x);
            let a1 = (b.y - c.y).atan2(b.x - c.x);
            let ccw = norm(am - a0) < norm(a1 - a0);
            for q in 0..4 {
                let ang = f64::from(q) * std::f64::consts::FRAC_PI_2;
                let inside = if ccw { norm(ang - a0) < norm(a1 - a0) } else { norm(a0 - ang) < norm(a0 - a1) };
                if inside {
                    self.add(c + pt(ang.cos(), ang.sin()) * r);
                }
            }
        }
        for &p in pts {
            self.add(p);
        }
    }
}
