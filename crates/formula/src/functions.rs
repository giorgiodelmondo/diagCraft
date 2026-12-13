//! The built-in function library (the `functions()` table of formula/Evaluator.cpp).
//!
//! Ported from formula/Evaluator.cpp. Arguments arrive evaluated and error-free; the arity is
//! checked by the caller.

use crate::color::{from_hsl, hsl};
use crate::evaluator::{
    EvalContext, binary_op, compare_ci, err, format_value, from_working, numeric, to_working, unify,
};
use crate::parser::BinaryOp;
use crate::value::{Dim, ErrorCode, PI, Value};
use diagcraft_model::Color;

type Args = [Value];
type Fn = fn(&Args, &mut dyn EvalContext) -> Value;

/// A table function: name, arity and implementation.
pub(crate) struct FnDef {
    pub name: &'static str,
    pub min_args: usize,
    /// `usize::MAX` = variadic.
    pub max_args: usize,
    pub f: Fn,
}

const VAR: usize = usize::MAX;

pub(crate) fn find_function(name: &str) -> Option<&'static FnDef> {
    FUNCTIONS.iter().find(|d| d.name == name)
}

pub(crate) fn is_table_function(name: &str) -> bool {
    find_function(name).is_some()
}

// --- helpers -----------------------------------------------------------------------------------

/// Argument `i` as a number (strings parsed), `fallback` when absent, the error otherwise.
fn num_arg(a: &Args, i: usize, fallback: f64) -> Value {
    match a.get(i) {
        None => Value::scalar(fallback),
        Some(v) => numeric(v.clone()).unwrap_or_else(|e| e),
    }
}

fn num0(a: &Args, i: usize) -> Value {
    num_arg(a, i, 0.0)
}

fn text(a: &Args, i: usize) -> String {
    a.get(i).map(ToString::to_string).unwrap_or_default()
}

fn math_fn(a: &Args, f: fn(f64) -> f64) -> Value {
    let v = num0(a, 0);
    if v.is_error() {
        return v;
    }
    let r = f(if v.dim == Dim::Angle { v.internal() } else { to_working(&v) });
    if !r.is_finite() {
        return err(ErrorCode::Num, "");
    }
    Value::scalar(r)
}

fn inverse_trig(a: &Args, f: fn(f64) -> f64) -> Value {
    let v = num0(a, 0);
    if v.is_error() {
        return v;
    }
    let r = f(v.num);
    if r.is_finite() { Value::angle_rad(r) } else { err(ErrorCode::Num, "") }
}

fn round_fn(a: &Args, f: fn(f64) -> f64) -> Value {
    let v = num0(a, 0);
    if v.is_error() {
        return v;
    }
    let n = num_arg(a, 1, 0.0);
    if n.is_error() {
        return n;
    }
    let scale = 10f64.powf(n.num.round());
    from_working(&v, f(to_working(&v) * scale) / scale)
}

fn multiple_fn(a: &Args, f: fn(f64) -> f64) -> Value {
    let v = num0(a, 0);
    if v.is_error() {
        return v;
    }
    let mut m = 1.0;
    if a.len() > 1 {
        let mv = num0(a, 1);
        if mv.is_error() {
            return mv;
        }
        m = to_working(&mv);
    }
    if m == 0.0 {
        return from_working(&v, 0.0);
    }
    from_working(&v, f(to_working(&v) / m) * m)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aggregate {
    Min,
    Max,
    Sum,
}

fn aggregate(a: &Args, mode: Aggregate) -> Value {
    let Some(first) = a.first() else { return Value::scalar(0.0) };
    let mut acc = match numeric(first.clone()) {
        Ok(v) => v,
        Err(e) => return e,
    };
    for v in &a[1..] {
        let mut v = match numeric(v.clone()) {
            Ok(v) => v,
            Err(e) => return e,
        };
        unify(&mut acc, &mut v);
        acc.num = match mode {
            Aggregate::Min => acc.num.min(v.num),
            Aggregate::Max => acc.num.max(v.num),
            Aggregate::Sum => acc.num + v.num,
        };
    }
    acc
}

fn bit_args(a: &Args) -> (i64, i64) {
    (num0(a, 0).num as i64, num0(a, 1).num as i64)
}

// --- colours (ShapeSheet HSL: 0..240) ---------------------------------------------------------------

fn hsl_color(h: f64, s: f64, l: f64) -> Value {
    Value::color(from_hsl(
        (h / 240.0).clamp(0.0, 1.0) * (359.0 / 360.0),
        (s / 240.0).clamp(0.0, 1.0),
        (l / 240.0).clamp(0.0, 1.0),
    ))
}

fn to_hsl(c: Color) -> (f64, f64, f64) {
    let (h, s, l) = hsl(c);
    (if h < 0.0 { 0.0 } else { h * 240.0 }, s * 240.0, l * 240.0)
}

/// The VSDX colour palette (indices 0..23).
const PALETTE: [u32; 24] = [
    0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff, 0x800000, 0x008000, 0x000080,
    0x808000, 0x800080, 0x008080, 0xc0c0c0, 0xe6e6e6, 0xcdcdcd, 0xb3b3b3, 0x9a9a9a, 0x808080, 0x666666, 0x4d4d4d,
    0x333333, 0x1a1a1a,
];

/// A colour argument: a colour value, a `#...` string or a palette index.
fn color_arg(v: &Value) -> Option<Color> {
    if let Some(c) = v.to_color() {
        return Some(c);
    }
    palette_color(v.try_number()?)
}

fn channel(a: &Args, which: usize) -> Value {
    let Some(c) = a.first().and_then(color_arg) else { return err(ErrorCode::Value, "colour expected") };
    let (h, s, l) = to_hsl(c);
    let v = [f64::from(c.r), f64::from(c.g), f64::from(c.b), h.round(), s.round(), l.round()];
    Value::scalar(v[which])
}

/// TINT/SHADE (lightness) and TONE (saturation).
fn adjust(a: &Args, lum: bool, sign: f64) -> Value {
    let Some(c) = a.first().and_then(color_arg) else { return err(ErrorCode::Value, "colour expected") };
    let (h, mut s, mut l) = to_hsl(c);
    let amt = num0(a, 1).num * sign;
    if lum {
        l = (l + amt).clamp(0.0, 240.0);
    } else {
        s = (s + amt).clamp(0.0, 240.0);
    }
    hsl_color(h, s, l)
}

fn blend(a: &Args) -> Value {
    let (Some(c1), Some(c2)) = (color_arg(&a[0]), color_arg(&a[1])) else {
        return err(ErrorCode::Value, "colour expected");
    };
    let f = num0(a, 2).num.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f64::from(x) * (1.0 - f) + f64::from(y) * f).round() as u8;
    Value::color(Color::rgb(mix(c1.r, c2.r), mix(c1.g, c2.g), mix(c1.b, c2.b)))
}

fn rgb(a: &Args) -> Value {
    let c = |i: usize| num0(a, i).num.round().clamp(0.0, 255.0) as u8;
    Value::color(Color::rgb(c(0), c(1), c(2)))
}

// --- strings (QString semantics on chars) ------------------------------------------------------

fn split_list(list: &str, delim: &str) -> Vec<String> {
    let d = if delim.is_empty() { ";" } else { delim };
    list.split(d).map(str::to_owned).collect()
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// `QString::left(n)`: the whole string when n < 0 or n >= len.
fn left(s: &str, n: i64) -> String {
    if n < 0 { s.to_owned() } else { s.chars().take(n as usize).collect() }
}

/// `QString::right(n)`.
fn right(s: &str, n: i64) -> String {
    let c = chars(s);
    if n < 0 || n as usize >= c.len() { s.to_owned() } else { c[c.len() - n as usize..].iter().collect() }
}

/// `QString::mid(pos, n)`: n < 0 = to the end.
fn mid(s: &str, pos: i64, n: i64) -> String {
    let c = chars(s);
    let pos = pos.max(0) as usize;
    if pos >= c.len() {
        return String::new();
    }
    let end = if n < 0 { c.len() } else { (pos + n as usize).min(c.len()) };
    c[pos..end].iter().collect()
}

/// `QString::replace(pos, n, after)`.
fn replace_at(s: &str, pos: i64, n: i64, after: &str) -> String {
    let c = chars(s);
    let pos = (pos.max(0) as usize).min(c.len());
    let end = if n < 0 { c.len() } else { (pos + n as usize).min(c.len()) };
    let mut out: String = c[..pos].iter().collect();
    out.push_str(after);
    out.extend(c[end..].iter());
    out
}

/// `QString::indexOf(needle, from, cs)` in chars; `None` when absent.
fn index_of(hay: &str, needle: &str, from: usize, ignore_case: bool) -> Option<usize> {
    let norm = |s: &str| if ignore_case { s.to_lowercase() } else { s.to_owned() };
    let h = chars(&norm(hay));
    let n = chars(&norm(needle));
    if from > h.len() {
        return None;
    }
    if n.is_empty() {
        return Some(from);
    }
    (from..=h.len().saturating_sub(n.len())).find(|&i| i + n.len() <= h.len() && h[i..i + n.len()] == n[..])
}

/// `QString::simplified()`: trimmed, internal whitespace runs collapsed to one space.
fn simplified(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn index_fn(a: &Args) -> Value {
    let items = split_list(&text(a, 1), &text(a, 2));
    let i = num0(a, 0).num.floor();
    if i < 0.0 || i >= items.len() as f64 {
        return a.get(3).cloned().unwrap_or_else(|| Value::string(""));
    }
    Value::string(items[i as usize].clone())
}

fn lookup_fn(a: &Args) -> Value {
    let key = a[0].to_string();
    if key.is_empty() {
        return Value::scalar(-1.0);
    }
    let items = split_list(&text(a, 1), &text(a, 2));
    match items.iter().position(|it| compare_ci(it, &key).is_eq()) {
        Some(i) => Value::scalar(i as f64),
        None => Value::scalar(-1.0),
    }
}

fn find_fn(a: &Args) -> Value {
    let start = if a.len() > 2 { (num0(a, 2).num as i64).max(1) } else { 1 };
    let ic = a.len() > 3 && a[3].to_bool();
    match index_of(&a[1].to_string(), &a[0].to_string(), (start - 1) as usize, ic) {
        Some(i) => Value::scalar((i + 1) as f64),
        None => Value::scalar(0.0),
    }
}

fn concatenate(a: &Args) -> Value {
    Value::string(a.iter().map(ToString::to_string).collect::<String>())
}

// --- misc --------------------------------------------------------------------------------------

fn ang360(a: &Args) -> Value {
    let v = num0(a, 0);
    if v.is_error() {
        return v;
    }
    let mut d = v.as_degrees() % 360.0;
    if d < 0.0 {
        d += 360.0;
    }
    Value::angle_deg(d)
}

fn sqrt_fn(a: &Args) -> Value {
    let v = num0(a, 0);
    if v.is_error() {
        return v;
    }
    if v.num < 0.0 {
        return err(ErrorCode::Num, "SQRT of a negative number");
    }
    if v.dim == Dim::Length && v.power % 2 == 0 {
        return Value::length_mm_pow(v.num.sqrt(), v.power / 2);
    }
    Value::scalar(to_working(&v).sqrt())
}

fn sign_fn(a: &Args) -> Value {
    let v = num0(a, 0);
    if v.is_error() {
        return v;
    }
    let tol = if a.len() > 1 { num0(a, 1).num.abs() } else { 0.0 };
    Value::scalar(if v.num.abs() <= tol {
        0.0
    } else if v.num < 0.0 {
        -1.0
    } else {
        1.0
    })
}

fn atan2_fn(a: &Args) -> Value {
    let mut y = num0(a, 0);
    let mut x = num0(a, 1);
    if y.is_error() {
        return y;
    }
    if x.is_error() {
        return x;
    }
    unify(&mut y, &mut x);
    Value::angle_rad(y.num.atan2(x.num))
}

fn modulus(a: &Args) -> Value {
    let v = num0(a, 0);
    let n = num0(a, 1);
    if v.is_error() {
        return v;
    }
    if n.is_error() {
        return n;
    }
    let nv = to_working(&n);
    if nv == 0.0 {
        return err(ErrorCode::Div0, "");
    }
    let x = to_working(&v);
    from_working(&v, x - nv * (x / nv).floor())
}

fn magnitude(a: &Args) -> Value {
    let vals = [num0(a, 0), num0(a, 1), num0(a, 2), num0(a, 3)];
    if let Some(e) = vals.iter().find(|v| v.is_error()) {
        return e.clone();
    }
    let [ca, mut va, cb, mut vb] = vals;
    unify(&mut va, &mut vb);
    let mut r = va.clone();
    r.num = (ca.num * va.num).hypot(cb.num * vb.num);
    r
}

fn bound(a: &Args) -> Value {
    let mut v = num0(a, 0);
    if v.is_error() || a[2].to_bool() {
        return v; // ignore flag
    }
    let exclusive = num0(a, 1).num != 0.0;
    let mut best = v.num;
    let mut best_dist = -1.0;
    let mut i = 3;
    while i + 1 < a.len() {
        let (lo, hi) = match (numeric(a[i].clone()), numeric(a[i + 1].clone())) {
            (Ok(lo), Ok(hi)) => (lo, hi),
            (Err(e), _) | (_, Err(e)) => return e,
        };
        let (mut lo, mut hi) = (lo, hi);
        let mut vv = v.clone();
        unify(&mut vv, &mut lo);
        unify(&mut vv, &mut hi);
        let l = lo.num.min(hi.num);
        let h = lo.num.max(hi.num);
        let inside = if exclusive { vv.num < l || vv.num > h } else { vv.num >= l && vv.num <= h };
        if inside {
            return v;
        }
        let cand =
            if exclusive { if (vv.num - l).abs() < (vv.num - h).abs() { l } else { h } } else { vv.num.clamp(l, h) };
        let dist = (cand - vv.num).abs();
        if best_dist < 0.0 || dist < best_dist {
            best_dist = dist;
            best = cand;
            v.dim = vv.dim;
            v.power = vv.power;
        }
        i += 2;
    }
    v.num = best;
    v
}

fn first(a: &Args) -> Value {
    a[0].clone()
}

fn zero(_: &Args, _: &mut dyn EvalContext) -> Value {
    Value::scalar(0.0)
}

fn char_fn(a: &Args) -> Value {
    let code = num0(a, 0).num as i64;
    Value::string(u32::try_from(code).ok().and_then(char::from_u32).map(String::from).unwrap_or_default())
}

macro_rules! def {
    ($name:literal, $min:expr, $max:expr, $f:expr) => {
        FnDef { name: $name, min_args: $min, max_args: $max, f: $f }
    };
}

static FUNCTIONS: &[FnDef] = &[
    def!("GUARD", 1, 1, |a, _| first(a)),
    def!("THEMEGUARD", 1, 1, |a, _| first(a)),
    def!("NOT", 1, 1, |a, _| {
        let v = num0(a, 0);
        if v.is_error() { v } else { Value::boolean(v.num == 0.0) }
    }),
    def!("MIN", 1, VAR, |a, _| aggregate(a, Aggregate::Min)),
    def!("MAX", 1, VAR, |a, _| aggregate(a, Aggregate::Max)),
    def!("SUM", 0, VAR, |a, _| aggregate(a, Aggregate::Sum)),
    def!("AVG", 1, VAR, |a, _| {
        let mut s = aggregate(a, Aggregate::Sum);
        if !s.is_error() {
            s.num /= a.len() as f64;
        }
        s
    }),
    def!("ABS", 1, 1, |a, _| {
        let mut v = num0(a, 0);
        if !v.is_error() {
            v.num = v.num.abs();
        }
        v
    }),
    def!("SIGN", 1, 2, |a, _| sign_fn(a)),
    def!("SQRT", 1, 1, |a, _| sqrt_fn(a)),
    def!("SIN", 1, 1, |a, _| math_fn(a, f64::sin)),
    def!("COS", 1, 1, |a, _| math_fn(a, f64::cos)),
    def!("TAN", 1, 1, |a, _| math_fn(a, f64::tan)),
    def!("LN", 1, 1, |a, _| math_fn(a, f64::ln)),
    def!("LOG10", 1, 1, |a, _| math_fn(a, f64::log10)),
    def!("EXP", 1, 1, |a, _| math_fn(a, f64::exp)),
    def!("ASIN", 1, 1, |a, _| inverse_trig(a, f64::asin)),
    def!("ACOS", 1, 1, |a, _| inverse_trig(a, f64::acos)),
    def!("ATAN", 1, 1, |a, _| inverse_trig(a, f64::atan)),
    def!("ATAN2", 2, 2, |a, _| atan2_fn(a)),
    def!("PI", 0, 0, |_, _| Value::scalar(PI)),
    def!("RAD", 1, 1, |a, _| {
        let v = num0(a, 0);
        if v.is_error() {
            return v;
        }
        Value::scalar(if v.dim == Dim::Angle { v.internal() } else { v.num * PI / 180.0 })
    }),
    def!("DEG", 1, 1, |a, _| {
        let v = num0(a, 0);
        if v.is_error() {
            return v;
        }
        Value::scalar(if v.dim == Dim::Angle { v.num } else { v.num * 180.0 / PI })
    }),
    def!("ANG360", 1, 1, |a, _| ang360(a)),
    def!("POW", 2, 2, |a, _| binary_op(BinaryOp::Pow, a[0].clone(), a[1].clone())),
    def!("INT", 1, 1, |a, _| {
        let v = num0(a, 0);
        if v.is_error() { v } else { from_working(&v, to_working(&v).floor()) }
    }),
    def!("INTUP", 1, 1, |a, _| {
        let v = num0(a, 0);
        if v.is_error() { v } else { from_working(&v, to_working(&v).ceil()) }
    }),
    // std::round rounds half away from zero, like f64::round
    def!("ROUND", 1, 2, |a, _| round_fn(a, f64::round)),
    def!("TRUNC", 1, 2, |a, _| round_fn(a, f64::trunc)),
    def!("CEILING", 1, 2, |a, _| multiple_fn(a, f64::ceil)),
    def!("FLOOR", 1, 2, |a, _| multiple_fn(a, f64::floor)),
    def!("MODULUS", 2, 2, |a, _| modulus(a)),
    def!("BITAND", 2, 2, |a, _| {
        let (x, y) = bit_args(a);
        Value::scalar((x & y) as f64)
    }),
    def!("BITOR", 2, 2, |a, _| {
        let (x, y) = bit_args(a);
        Value::scalar((x | y) as f64)
    }),
    def!("BITXOR", 2, 2, |a, _| {
        let (x, y) = bit_args(a);
        Value::scalar((x ^ y) as f64)
    }),
    def!("BITNOT", 1, 1, |a, _| Value::scalar(!(num0(a, 0).num as i64) as f64)),
    // colours
    def!("RGB", 3, 3, |a, _| rgb(a)),
    def!("HSL", 3, 3, |a, _| hsl_color(num0(a, 0).num, num0(a, 1).num, num0(a, 2).num)),
    def!("RED", 1, 1, |a, _| channel(a, 0)),
    def!("GREEN", 1, 1, |a, _| channel(a, 1)),
    def!("BLUE", 1, 1, |a, _| channel(a, 2)),
    def!("HUE", 1, 1, |a, _| channel(a, 3)),
    def!("SAT", 1, 1, |a, _| channel(a, 4)),
    def!("LUM", 1, 1, |a, _| channel(a, 5)),
    def!("TINT", 2, 2, |a, _| adjust(a, true, 1.0)),
    def!("SHADE", 2, 2, |a, _| adjust(a, true, -1.0)),
    def!("TONE", 2, 2, |a, _| adjust(a, false, -1.0)),
    def!("BLEND", 3, 3, |a, _| blend(a)),
    // strings
    def!("INDEX", 2, 4, |a, _| index_fn(a)),
    def!("LOOKUP", 2, 3, |a, _| lookup_fn(a)),
    def!("STRSAME", 2, 3, |a, _| {
        let ignore_case = a.len() > 2 && a[2].to_bool();
        let (x, y) = (a[0].to_string(), a[1].to_string());
        Value::boolean(if ignore_case { compare_ci(&x, &y).is_eq() } else { x == y })
    }),
    def!("STRSAMEEX", 2, 4, |a, _| Value::boolean(compare_ci(&a[0].to_string(), &a[1].to_string()).is_eq())),
    def!("LEN", 1, 1, |a, _| Value::scalar(a[0].to_string().chars().count() as f64)),
    def!("LOWER", 1, 1, |a, _| Value::string(a[0].to_string().to_lowercase())),
    def!("UPPER", 1, 1, |a, _| Value::string(a[0].to_string().to_uppercase())),
    def!("TRIM", 1, 1, |a, _| Value::string(simplified(&a[0].to_string()))),
    def!("LEFT", 1, 2, |a, _| {
        let n = if a.len() > 1 { num0(a, 1).num as i64 } else { 1 };
        Value::string(left(&a[0].to_string(), n))
    }),
    def!("RIGHT", 1, 2, |a, _| {
        let n = if a.len() > 1 { num0(a, 1).num as i64 } else { 1 };
        Value::string(right(&a[0].to_string(), n))
    }),
    def!("MID", 3, 3, |a, _| {
        Value::string(mid(&a[0].to_string(), (num0(a, 1).num as i64 - 1).max(0), num0(a, 2).num as i64))
    }),
    def!("FIND", 2, 4, |a, _| find_fn(a)),
    def!("SUBSTITUTE", 3, 4, |a, _| Value::string(a[0].to_string().replace(&a[1].to_string(), &a[2].to_string()))),
    def!("REPLACE", 4, 4, |a, _| {
        let pos = (num0(a, 1).num as i64 - 1).max(0);
        Value::string(replace_at(&a[0].to_string(), pos, num0(a, 2).num as i64, &a[3].to_string()))
    }),
    def!("CHAR", 1, 1, |a, _| char_fn(a)),
    def!("CONCATENATE", 0, VAR, |a, _| concatenate(a)),
    def!("FORMAT", 2, 2, |a, _| Value::string(format_value(&a[0], &a[1].to_string()))),
    def!("FORMATEX", 2, 4, |a, _| Value::string(format_value(&a[0], &a[1].to_string()))),
    def!("LISTSEP", 0, 0, |_, _| Value::string(",")),
    // misc
    def!("DEPENDSON", 0, VAR, zero),
    def!("SETF", 2, 2, zero),
    def!("SETATREF", 1, 3, |a, _| first(a)),
    def!("SETATREFEXPR", 0, 1, |a, _| a.first().cloned().unwrap_or_else(|| Value::scalar(0.0))),
    def!("SETATREFEVAL", 1, 1, |a, _| first(a)),
    def!("USE", 1, 1, zero),
    def!("NOW", 0, 0, |_, c| Value::scalar(c.now())),
    def!("TODAY", 0, 0, |_, c| Value::scalar(c.now().floor())),
    def!("MAGNITUDE", 4, 4, |a, _| magnitude(a)),
    def!("BOUND", 4, VAR, |a, _| bound(a)),
];

/// VSDX palette colour `d` (0..23).
pub(crate) fn palette_color(d: f64) -> Option<Color> {
    (0.0..24.0).contains(&d).then(|| {
        let rgb = PALETTE[d as usize];
        Color::rgb((rgb >> 16) as u8, ((rgb >> 8) & 0xff) as u8, (rgb & 0xff) as u8)
    })
}
