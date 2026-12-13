//! Number formatting with Lua 5.4 semantics (the generators were written against Lua's output).

/// `S.r`: rounds to 4 decimals (half up), never returns `-0`.
pub fn round4(v: f64) -> f64 {
    let r = (v * 10000.0 + 0.5).floor() / 10000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// `S.num`: a coordinate for path data: rounded to 4 decimals, integers without a decimal point,
/// otherwise without trailing zeros (`2.54`, `-1.27`, `0.635`).
pub fn num(v: f64) -> String {
    let r = round4(v);
    if r == r.floor() && r.abs() < 1e9 {
        // in range of i64 by the check above
        #[allow(clippy::cast_possible_truncation)]
        let i = r as i64;
        return i.to_string();
    }
    let s = format!("{r:.4}");
    let s = s.trim_end_matches('0');
    s.strip_suffix('.').unwrap_or(s).to_string()
}

/// C `printf("%.<prec>g", v)`.
pub fn format_g(v: f64, prec: usize) -> String {
    if v.is_nan() {
        return if v.is_sign_negative() { "-nan".into() } else { "nan".into() };
    }
    if v.is_infinite() {
        return if v < 0.0 { "-inf".into() } else { "inf".into() };
    }
    let prec = prec.max(1);
    if v == 0.0 {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    // exponent after rounding to `prec` significant digits
    let sci = format!("{:.*e}", prec - 1, v);
    let (mant, exp) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let prec_i = i32::try_from(prec).unwrap_or(i32::MAX);
    if exp < -4 || exp >= prec_i {
        let mant = trim_fraction(mant);
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{mant}e{sign}{:02}", exp.abs())
    } else {
        let decimals = usize::try_from(prec_i - 1 - exp).unwrap_or(0);
        trim_fraction(&format!("{v:.decimals$}")).to_string()
    }
}

fn trim_fraction(s: &str) -> &str {
    if s.contains('.') {
        let t = s.trim_end_matches('0');
        t.strip_suffix('.').unwrap_or(t)
    } else {
        s
    }
}

/// Lua `tostring` of a float (`%.14g`, plus `.0` when the result looks like an integer).
pub fn lua_float_to_string(v: f64) -> String {
    let s = format_g(v, 14);
    if s.bytes().all(|b| b.is_ascii_digit() || b == b'-') { format!("{s}.0") } else { s }
}

/// Lua `tonumber` of a string: decimal integers and floats, hexadecimal integers; surrounding
/// whitespace allowed. Integers that do not fit an `i64` become floats.
pub fn lua_parse_number(s: &str) -> Option<LuaNumber> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let (neg, body) = match t.as_bytes()[0] {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t),
    };
    if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            // Lua wraps around on overflow
            let mut v: i64 = 0;
            for b in hex.bytes() {
                let d = i64::from(char::from(b).to_digit(16).unwrap_or(0));
                v = v.wrapping_mul(16).wrapping_add(d);
            }
            return Some(LuaNumber::Int(if neg { v.wrapping_neg() } else { v }));
        }
        return None;
    }
    if body.bytes().all(|b| b.is_ascii_digit())
        && !body.is_empty()
        && let Ok(v) = t.parse::<i64>()
    {
        return Some(LuaNumber::Int(v));
    }
    let ok = body.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'));
    if !ok || !body.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<f64>().ok().map(LuaNumber::Float)
}

/// A Lua number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LuaNumber {
    Int(i64),
    Float(f64),
}
