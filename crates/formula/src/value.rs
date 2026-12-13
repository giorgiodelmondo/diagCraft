//! Values of the ShapeSheet formula language.
//!
//! Ported from formula/Value.h and formula/Value.cpp.
//!
//! Units are carried explicitly. Internal representation:
//! - `Length`: millimetres (raised to `power`: an area is a length with power 2)
//! - `Angle`: degrees, VSDX convention (counter-clockwise positive, y up)
//! - `Color`: `0xRRGGBB`
//! - `Scalar`: plain number (also booleans: TRUE = 1, FALSE = 0)
//!
//! A dimensionless number combined with a length or angle (addition, comparison, MIN/MAX,
//! assignment to a length cell) is interpreted in VSDX internal units: inches and radians. This
//! mirrors the format, whose stored values (the V attribute) are always in internal units.

use diagcraft_model::Color;
use std::fmt;

/// Millimetres per inch.
pub const MM_PER_INCH: f64 = 25.4;
/// π.
pub const PI: f64 = std::f64::consts::PI;

/// The dimension of a number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Dim {
    #[default]
    Scalar,
    Length,
    Angle,
    Color,
}

/// Formula error codes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    #[default]
    None,
    /// `#NAME?`: unknown function or unparsable formula.
    Name,
    /// `#REF!`: unknown cell or sheet.
    Ref,
    /// `#VALUE!`: type mismatch.
    Value,
    /// `#DIV/0!`.
    Div0,
    /// `#NUM!`: domain error.
    Num,
    /// Circular reference.
    Cycle,
    /// Not evaluated by us (THEMEVAL with a stored value, application-internal functions): keep the
    /// stored value.
    Cached,
}

impl ErrorCode {
    /// The ShapeSheet display name (`#NAME?`, ...); empty for `None`. Ported from `errorCodeName`.
    pub fn name(self) -> &'static str {
        match self {
            ErrorCode::None => "",
            ErrorCode::Name => "#NAME?",
            ErrorCode::Ref => "#REF!",
            ErrorCode::Value => "#VALUE!",
            ErrorCode::Div0 => "#DIV/0!",
            ErrorCode::Num => "#NUM!",
            ErrorCode::Cycle => "#CIRC!",
            ErrorCode::Cached => "#CACHED",
        }
    }
}

/// What a [`Value`] holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ValueType {
    #[default]
    Number,
    String,
    Error,
}

/// A formula value. Mirrors the C++ struct field by field.
#[derive(Clone, Debug)]
pub struct Value {
    pub ty: ValueType,
    pub num: f64,
    pub dim: Dim,
    /// Exponent of a length (1 = length, 2 = area); 1 otherwise.
    pub power: i32,
    /// String text, or the error message.
    pub str: String,
    pub error: ErrorCode,
}

impl Default for Value {
    fn default() -> Self {
        Value::scalar(0.0)
    }
}

impl Value {
    fn number(num: f64, dim: Dim, power: i32) -> Self {
        Value { ty: ValueType::Number, num, dim, power, str: String::new(), error: ErrorCode::None }
    }

    pub fn scalar(v: f64) -> Self {
        Self::number(v, Dim::Scalar, 1)
    }

    pub fn boolean(b: bool) -> Self {
        Self::scalar(if b { 1.0 } else { 0.0 })
    }

    /// A length in mm raised to `power`; power 0 is a plain number.
    pub fn length_mm_pow(mm: f64, power: i32) -> Self {
        if power == 0 {
            return Self::scalar(mm);
        }
        Self::number(mm, Dim::Length, power)
    }

    pub fn length_mm(mm: f64) -> Self {
        Self::length_mm_pow(mm, 1)
    }

    pub fn length_in(inches: f64) -> Self {
        Self::length_mm(inches * MM_PER_INCH)
    }

    pub fn angle_deg(deg: f64) -> Self {
        Self::number(deg, Dim::Angle, 1)
    }

    pub fn angle_rad(rad: f64) -> Self {
        Self::angle_deg(rad * 180.0 / PI)
    }

    /// A colour from `0xRRGGBB` (higher bits ignored).
    pub fn color_rgb(rgb: u32) -> Self {
        Self::number(f64::from(rgb & 0x00ff_ffff), Dim::Color, 1)
    }

    /// A colour (alpha ignored).
    pub fn color(c: Color) -> Self {
        Self::color_rgb(rgb_of(c))
    }

    pub fn string(s: impl Into<String>) -> Self {
        Value { ty: ValueType::String, num: 0.0, dim: Dim::Scalar, power: 1, str: s.into(), error: ErrorCode::None }
    }

    /// An error value. Ported from `Value::makeError`.
    pub fn error(code: ErrorCode, message: impl Into<String>) -> Self {
        Value { ty: ValueType::Error, num: 0.0, dim: Dim::Scalar, power: 1, str: message.into(), error: code }
    }

    pub fn is_number(&self) -> bool {
        self.ty == ValueType::Number
    }

    pub fn is_string(&self) -> bool {
        self.ty == ValueType::String
    }

    pub fn is_error(&self) -> bool {
        self.ty == ValueType::Error
    }

    pub fn is_length(&self) -> bool {
        self.is_number() && self.dim == Dim::Length
    }

    /// Numeric value; strings are parsed (TRUE/FALSE, numbers). `None` for non-numeric values.
    pub fn try_number(&self) -> Option<f64> {
        match self.ty {
            ValueType::Number => Some(self.num),
            ValueType::String => {
                let t = self.str.trim();
                if t.eq_ignore_ascii_case("TRUE") {
                    Some(1.0)
                } else if t.eq_ignore_ascii_case("FALSE") {
                    Some(0.0)
                } else {
                    parse_double(t)
                }
            }
            ValueType::Error => None,
        }
    }

    /// Numeric value, 0 when not numeric (the C++ `toNumber()` without `ok`).
    pub fn to_number(&self) -> f64 {
        self.try_number().unwrap_or(0.0)
    }

    pub fn to_bool(&self) -> bool {
        self.to_number() != 0.0
    }

    /// Value in VSDX internal units: inches (^power) for lengths, radians for angles.
    pub fn internal(&self) -> f64 {
        match self.dim {
            Dim::Length => self.num / MM_PER_INCH.powi(self.power),
            Dim::Angle => self.num * PI / 180.0,
            _ => self.to_number(),
        }
    }

    /// Value in millimetres for lengths; dimensionless numbers are taken as inches.
    pub fn as_mm(&self) -> f64 {
        if self.dim == Dim::Length { self.num } else { self.to_number() * MM_PER_INCH }
    }

    /// Value in degrees for angles; dimensionless numbers are taken as radians.
    pub fn as_degrees(&self) -> f64 {
        if self.dim == Dim::Angle { self.num } else { self.to_number() * 180.0 / PI }
    }

    /// The colour of a colour value or of a `#...` string.
    pub fn to_color(&self) -> Option<Color> {
        if self.ty == ValueType::Number && self.dim == Dim::Color {
            return Some(color_of(self.num as u32));
        }
        if self.ty == ValueType::String && self.str.starts_with('#') {
            return Color::parse(&self.str);
        }
        None
    }
}

/// Display text (`toString()` in C++): strings as they are, numbers in shortest form, lengths in
/// inches and angles in radians (like the ShapeSheet FORMAT), colours as `#rrggbb`, errors by code name.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.ty {
            ValueType::String => f.write_str(&self.str),
            ValueType::Error => f.write_str(self.error.name()),
            ValueType::Number => match self.dim {
                Dim::Color => write!(f, "{}", opaque(color_of(self.num as u32))),
                Dim::Length | Dim::Angle => f.write_str(&format_number(self.internal())),
                Dim::Scalar => f.write_str(&format_number(self.num)),
            },
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, o: &Self) -> bool {
        if self.ty != o.ty {
            return false;
        }
        match self.ty {
            ValueType::String => return self.str == o.str,
            ValueType::Error => return self.error == o.error,
            ValueType::Number => {}
        }
        if self.dim != o.dim || (self.dim == Dim::Length && self.power != o.power) {
            return false;
        }
        (self.num - o.num).abs() <= 1e-9 * 1.0f64.max(self.num.abs()).max(o.num.abs())
    }
}

/// `0xRRGGBB` of a colour.
pub(crate) fn rgb_of(c: Color) -> u32 {
    (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

/// The opaque colour `0xRRGGBB`.
pub(crate) fn color_of(rgb: u32) -> Color {
    Color::rgb(((rgb >> 16) & 0xff) as u8, ((rgb >> 8) & 0xff) as u8, (rgb & 0xff) as u8)
}

fn opaque(c: Color) -> Color {
    Color { a: 255, ..c }
}

/// `#rrggbb` of a colour (alpha ignored), as `QColor::name()`.
pub fn color_name(c: Color) -> String {
    opaque(c).to_string()
}

/// `QString::toDouble`: surrounding whitespace ignored, `None` when not a number.
pub(crate) fn parse_double(t: &str) -> Option<f64> {
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    t.parse::<f64>().ok()
}

/// Parses a stored VSDX V attribute / cell value string (`1.5`, `#ff0000`, `Themed`, text).
pub fn value_from_raw(text: &str, dim: Dim) -> Value {
    let t = text.trim();
    if t.starts_with('#')
        && t.chars().count() == 7
        && let Some(c) = Color::parse(t)
    {
        return Value::color(c);
    }
    let Some(d) = parse_double(t) else { return Value::string(text) };
    match dim {
        Dim::Length => Value::length_in(d),
        Dim::Angle => Value::angle_rad(d),
        _ => Value::scalar(d),
    }
}

/// Shortest round-trip representation, as `QString::number(v, 'g', QLocale::FloatingPointShortest)`
/// (exponent form when shorter: `1e+06`, `1e-05`).
pub fn format_number(v: f64) -> String {
    if v.abs() < 1e-15 {
        return "0".to_owned();
    }
    if !v.is_finite() {
        return if v.is_nan() {
            "nan".to_owned()
        } else if v > 0.0 {
            "inf".to_owned()
        } else {
            "-inf".to_owned()
        };
    }
    let sci = format!("{v:e}");
    let (mantissa, exp) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let neg = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let n = digits.len() as i32;
    let decpt = exp + 1;
    const BIAS: i32 = 4; // 2 + two exponent digits
    let use_decimal = if decpt <= 0 { 1 - decpt <= BIAS } else { decpt <= n + BIAS };
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if use_decimal {
        if decpt <= 0 {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', (-decpt) as usize));
            out.push_str(&digits);
        } else if decpt >= n {
            out.push_str(&digits);
            out.extend(std::iter::repeat_n('0', (decpt - n) as usize));
        } else {
            let (int, frac) = digits.split_at(decpt as usize);
            out.push_str(int);
            out.push('.');
            out.push_str(frac);
        }
    } else {
        let (first, rest) = digits.split_at(1);
        out.push_str(first);
        if !rest.is_empty() {
            out.push('.');
            out.push_str(rest);
        }
        out.push('e');
        out.push(if exp < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exp.abs()));
    }
    out
}
