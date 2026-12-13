//! Registration of native functions with optional / variadic arguments, argument helpers, and the
//! Lua-compatible functions available to every script: `tostring`, `tonumber` and the `math` module.

use rhai::{Dynamic, EvalAltResult, Module, NativeCallContext};

use crate::fmt::{LuaNumber, lua_float_to_string, lua_parse_number};

pub type RResult<T> = Result<T, Box<EvalAltResult>>;

/// A native function taking its arguments as a slice (missing optional arguments are absent).
pub type Native = fn(&NativeCallContext, &[Dynamic]) -> RResult<Dynamic>;

/// The largest number of arguments of a variadic function.
pub const MAX_ARGS: usize = 16;

/// Registers `f` as `name` for every argument count in `min..=max` (`max <= MAX_ARGS`).
pub fn register(m: &mut Module, name: &'static str, f: Native, min: usize, max: usize) {
    for n in min..=max.min(MAX_ARGS) {
        register_n(m, name, f, n);
    }
}

macro_rules! arities {
    ($m:ident, $name:ident, $f:ident, $n:ident; $($k:literal => [$($a:ident)*]),* $(,)?) => {
        match $n {
            $($k => {
                $m.set_native_fn($name, move |ctx: NativeCallContext, $($a: Dynamic),*| $f(&ctx, &[$($a),*]));
            })*
            _ => {}
        }
    };
}

fn register_n(m: &mut Module, name: &'static str, f: Native, n: usize) {
    arities!(m, name, f, n;
        0 => [],
        1 => [a],
        2 => [a b],
        3 => [a b c],
        4 => [a b c d],
        5 => [a b c d e],
        6 => [a b c d e g],
        7 => [a b c d e g h],
        8 => [a b c d e g h i],
        9 => [a b c d e g h i j],
        10 => [a b c d e g h i j k],
        11 => [a b c d e g h i j k l],
        12 => [a b c d e g h i j k l o],
        13 => [a b c d e g h i j k l o p],
        14 => [a b c d e g h i j k l o p q],
        15 => [a b c d e g h i j k l o p q r],
        16 => [a b c d e g h i j k l o p q r s],
    );
}

pub fn err<T>(msg: impl Into<String>) -> RResult<T> {
    Err(msg.into().into())
}

/// The number in `v` (integer or float).
pub fn as_num(v: &Dynamic) -> Option<f64> {
    if let Ok(f) = v.as_float() {
        return Some(f);
    }
    // i64 -> f64 like Lua's integer -> float conversion
    #[allow(clippy::cast_precision_loss)]
    v.as_int().ok().map(|i| i as f64)
}

/// Argument `i` (unit when missing).
pub fn arg(args: &[Dynamic], i: usize) -> Dynamic {
    args.get(i).cloned().unwrap_or(Dynamic::UNIT)
}

/// Argument `i` as a number; an error naming `func` otherwise.
pub fn num_arg(args: &[Dynamic], i: usize, func: &str) -> RResult<f64> {
    match args.get(i).and_then(as_num) {
        Some(v) => Ok(v),
        None => err(format!(
            "{func}: argument {} must be a number (got {})",
            i + 1,
            args.get(i).map_or("nothing", Dynamic::type_name)
        )),
    }
}

/// Argument `i` as a number, `default` when missing or `()`.
pub fn opt_num(args: &[Dynamic], i: usize, default: f64, func: &str) -> RResult<f64> {
    match args.get(i) {
        None => Ok(default),
        Some(v) if v.is_unit() => Ok(default),
        Some(_) => num_arg(args, i, func),
    }
}

/// Lua truthiness: everything except `()` and `false`.
pub fn truthy(v: &Dynamic) -> bool {
    !(v.is_unit() || v.as_bool().is_ok_and(|b| !b))
}

/// Lua `tostring`.
pub fn lua_tostring(v: &Dynamic) -> String {
    if v.is_unit() {
        return "nil".into();
    }
    if let Ok(i) = v.as_int() {
        return i.to_string();
    }
    if let Ok(f) = v.as_float() {
        return lua_float_to_string(f);
    }
    v.to_string()
}

/// A float result as a Lua integer when it is integral and fits (`math.floor`, `math.ceil`).
fn int_if_fits(f: f64) -> Dynamic {
    // the range check makes the cast exact
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    if f.is_finite() && f >= i64::MIN as f64 && f < i64::MAX as f64 {
        Dynamic::from_int(f as i64)
    } else {
        Dynamic::from_float(f)
    }
}

fn tonumber(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let v = arg(a, 0);
    if v.as_int().is_ok() || v.as_float().is_ok() {
        return Ok(v);
    }
    if v.is_string() {
        let s = v.into_immutable_string().unwrap_or_default();
        return Ok(match lua_parse_number(&s) {
            Some(LuaNumber::Int(i)) => Dynamic::from_int(i),
            Some(LuaNumber::Float(f)) => Dynamic::from_float(f),
            None => Dynamic::UNIT,
        });
    }
    Ok(Dynamic::UNIT)
}

fn tostring(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    Ok(lua_tostring(&arg(a, 0)).into())
}

/// Registers `tostring(v)` and `tonumber(v)` (Lua semantics) into the global module `m`.
pub fn register_globals(m: &mut Module) {
    register(m, "tostring", tostring, 1, 1);
    register(m, "tonumber", tonumber, 1, 1);
}

fn floor(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    if let Ok(i) = arg(a, 0).as_int() {
        return Ok(Dynamic::from_int(i));
    }
    Ok(int_if_fits(num_arg(a, 0, "math::floor")?.floor()))
}

fn ceil(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    if let Ok(i) = arg(a, 0).as_int() {
        return Ok(Dynamic::from_int(i));
    }
    Ok(int_if_fits(num_arg(a, 0, "math::ceil")?.ceil()))
}

fn abs(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    if let Ok(i) = arg(a, 0).as_int() {
        return Ok(Dynamic::from_int(i.wrapping_abs()));
    }
    Ok(Dynamic::from_float(num_arg(a, 0, "math::abs")?.abs()))
}

/// `math.min` / `math.max`: the original argument (integer or float) that compares smallest /
/// largest.
fn pick(a: &[Dynamic], func: &str, better: fn(f64, f64) -> bool) -> RResult<Dynamic> {
    let mut best = num_arg(a, 0, func)?;
    let mut idx = 0;
    for i in 1..a.len() {
        let v = num_arg(a, i, func)?;
        if better(v, best) {
            best = v;
            idx = i;
        }
    }
    Ok(arg(a, idx))
}

fn min(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    pick(a, "math::min", |v, b| v < b)
}

fn max(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    pick(a, "math::max", |v, b| v > b)
}

fn float1(a: &[Dynamic], func: &str, f: fn(f64) -> f64) -> RResult<Dynamic> {
    Ok(Dynamic::from_float(f(num_arg(a, 0, func)?)))
}

fn sqrt(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    float1(a, "math::sqrt", f64::sqrt)
}
fn sin(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    float1(a, "math::sin", f64::sin)
}
fn cos(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    float1(a, "math::cos", f64::cos)
}
fn tan(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    float1(a, "math::tan", f64::tan)
}
fn exp(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    float1(a, "math::exp", f64::exp)
}
fn rad(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    float1(a, "math::rad", |x| x * (std::f64::consts::PI / 180.0))
}
fn deg(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    float1(a, "math::deg", |x| x * (180.0 / std::f64::consts::PI))
}

fn atan(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let y = num_arg(a, 0, "math::atan")?;
    let x = opt_num(a, 1, 1.0, "math::atan")?;
    Ok(Dynamic::from_float(y.atan2(x)))
}

/// `math.log(x [, base])` like Lua 5.4 (exact `log2` / `log10` for bases 2 and 10).
fn log(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let x = num_arg(a, 0, "math::log")?;
    if a.len() < 2 || a[1].is_unit() {
        return Ok(Dynamic::from_float(x.ln()));
    }
    let b = num_arg(a, 1, "math::log")?;
    #[allow(clippy::float_cmp)]
    let r = if b == 2.0 {
        x.log2()
    } else if b == 10.0 {
        x.log10()
    } else {
        x.ln() / b.ln()
    };
    Ok(Dynamic::from_float(r))
}

/// The `math` module: Lua's `math` library as far as symbol scripts need it. `floor` / `ceil`
/// return integers (like Lua 5.4); `min` / `max` take any number of arguments.
pub fn math_module() -> Module {
    let mut m = Module::new();
    m.set_var("pi", std::f64::consts::PI);
    m.set_var("huge", f64::INFINITY);
    register(&mut m, "floor", floor, 1, 1);
    register(&mut m, "ceil", ceil, 1, 1);
    register(&mut m, "abs", abs, 1, 1);
    register(&mut m, "min", min, 1, MAX_ARGS);
    register(&mut m, "max", max, 1, MAX_ARGS);
    register(&mut m, "sqrt", sqrt, 1, 1);
    register(&mut m, "sin", sin, 1, 1);
    register(&mut m, "cos", cos, 1, 1);
    register(&mut m, "tan", tan, 1, 1);
    register(&mut m, "exp", exp, 1, 1);
    register(&mut m, "rad", rad, 1, 1);
    register(&mut m, "deg", deg, 1, 1);
    register(&mut m, "atan", atan, 1, 2);
    register(&mut m, "log", log, 1, 2);
    m
}
