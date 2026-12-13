//! Expression evaluation: operators with unit handling, lazy/special functions, FORMAT().
//!
//! Ported from formula/Evaluator.h and formula/Evaluator.cpp (the function library is in
//! `functions.rs`).

use crate::functions::{find_function, is_table_function};
use crate::parser::{BinaryOp, Node, Ref, UnaryOp, parse};
use crate::value::{Dim, ErrorCode, MM_PER_INCH, Value, format_number};
use std::cmp::Ordering;

/// What an expression can see: cell references, the theme and the clock.
pub trait EvalContext {
    /// Value of a referenced cell, or an error ([`ErrorCode::Ref`] for unknown cells/sheets).
    fn reference(&mut self, r: &Ref) -> Value;

    /// THEMEVAL(type, fallback): `ty` is empty for THEMEVAL() (= the evaluated cell's own theme
    /// property). Default: no theme, so the fallback, or [`ErrorCode::Cached`] (keep the stored
    /// value).
    fn theme_value(&mut self, ty: &str, fallback: Option<&Value>) -> Value {
        let _ = ty;
        fallback.cloned().unwrap_or_else(|| Value::error(ErrorCode::Cached, ""))
    }

    /// Fixed "current time" for NOW()/TODAY(), as a ShapeSheet date serial (days since 1899-12-30).
    fn now(&self) -> f64 {
        46000.0
    }
}

pub(crate) fn err(code: ErrorCode, msg: impl Into<String>) -> Value {
    Value::error(code, msg)
}

/// Converts strings to numbers for arithmetic (colours become plain numbers). `Err` carries the
/// error value when not numeric.
pub(crate) fn numeric(mut v: Value) -> Result<Value, Value> {
    if v.is_error() {
        return Err(v);
    }
    if v.is_string() {
        match v.try_number() {
            Some(d) => v = Value::scalar(d),
            None => return Err(err(ErrorCode::Value, format!("\"{}\" is not a number", v.str))),
        }
    }
    if v.dim == Dim::Color {
        v.dim = Dim::Scalar;
    }
    Ok(v)
}

/// Brings two numbers to a common dimension: a dimensionless number takes the other operand's
/// internal unit (inches^power, radians).
pub(crate) fn unify(a: &mut Value, b: &mut Value) {
    if a.dim == b.dim && (a.dim != Dim::Length || a.power == b.power) {
        return;
    }
    fn lift(s: &mut Value, o: &Value) {
        if o.dim == Dim::Length {
            *s = Value::length_mm_pow(s.num * MM_PER_INCH.powi(o.power), o.power);
        } else if o.dim == Dim::Angle {
            *s = Value::angle_rad(s.num);
        }
    }
    if a.dim == Dim::Scalar {
        lift(a, b);
    } else if b.dim == Dim::Scalar {
        lift(b, a);
    } else {
        // incompatible (length vs angle, area vs length): compare internal numbers
        *a = Value::scalar(a.internal());
        *b = Value::scalar(b.internal());
    }
}

/// Case-insensitive string comparison (`Qt::CaseInsensitive`).
pub(crate) fn compare_ci(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

fn compare_values(a: Value, b: Value) -> Ordering {
    if a.is_string() && b.is_string() {
        return compare_ci(&a.str, &b.str);
    }
    let (mut a, mut b) = match (numeric(a.clone()), numeric(b.clone())) {
        (Ok(a), Ok(b)) => (a, b),
        // string vs non-numeric: compare texts
        _ => return compare_ci(&a.to_string(), &b.to_string()),
    };
    unify(&mut a, &mut b);
    let tol = 1e-12 * 1.0f64.max(a.num.abs()).max(b.num.abs());
    if (a.num - b.num).abs() <= tol {
        Ordering::Equal
    } else if a.num < b.num {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

/// Applies a binary operator.
pub(crate) fn binary_op(op: BinaryOp, a: Value, b: Value) -> Value {
    if a.is_error() {
        return a;
    }
    if b.is_error() {
        return b;
    }
    if op == BinaryOp::Concat {
        return Value::string(format!("{a}{b}"));
    }
    if op.is_comparison() {
        let c = compare_values(a, b);
        return Value::boolean(match op {
            BinaryOp::Eq => c.is_eq(),
            BinaryOp::Ne => c.is_ne(),
            BinaryOp::Lt => c.is_lt(),
            BinaryOp::Gt => c.is_gt(),
            BinaryOp::Le => c.is_le(),
            _ => c.is_ge(),
        });
    }
    let (a, b) = match (numeric(a), numeric(b)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    match op {
        BinaryOp::Add | BinaryOp::Sub => add_sub(op, a, b),
        BinaryOp::Mul => mul(a, b),
        BinaryOp::Div => div(a, b),
        BinaryOp::Pow => pow(a, b),
        _ => err(ErrorCode::Name, format!("unknown operator {}", op.symbol())),
    }
}

fn add_sub(op: BinaryOp, mut a: Value, mut b: Value) -> Value {
    unify(&mut a, &mut b);
    let mut r = a.clone();
    r.num = if op == BinaryOp::Add { a.num + b.num } else { a.num - b.num };
    r
}

fn mul(mut a: Value, mut b: Value) -> Value {
    if a.dim == Dim::Length && b.dim == Dim::Length {
        return Value::length_mm_pow(a.num * b.num, a.power + b.power);
    }
    if a.dim == Dim::Scalar {
        std::mem::swap(&mut a, &mut b);
    }
    let mut r = a.clone(); // a carries the dimension (or both scalar)
    r.num = a.num * b.num;
    r
}

fn div(a: Value, b: Value) -> Value {
    if b.num == 0.0 {
        return err(ErrorCode::Div0, "division by zero");
    }
    match (a.dim, b.dim) {
        (Dim::Length, Dim::Length) => Value::length_mm_pow(a.num / b.num, a.power - b.power),
        (Dim::Angle, Dim::Angle) => Value::scalar(a.num / b.num),
        (Dim::Scalar, Dim::Length) => Value::length_mm_pow(a.num / b.num, -b.power),
        (Dim::Scalar, Dim::Angle) => Value::scalar(a.num / b.internal()),
        _ => {
            let mut r = a.clone();
            r.num = a.num / b.num;
            r
        }
    }
}

fn pow(a: Value, b: Value) -> Value {
    let ex = if b.dim == Dim::Scalar { b.num } else { b.internal() };
    if a.dim == Dim::Length && (ex - ex.round()).abs() < 1e-12 {
        let p = ex.round() as i32;
        return Value::length_mm_pow(a.num.powi(p), a.power * p);
    }
    let r = (if a.dim == Dim::Scalar { a.num } else { a.internal() }).powf(ex);
    if !r.is_finite() {
        return err(ErrorCode::Num, "invalid power");
    }
    Value::scalar(r)
}

/// Evaluates an expression tree.
pub fn evaluate(node: &Node, ctx: &mut dyn EvalContext) -> Value {
    match node {
        Node::Literal(v) => v.clone(),
        Node::Reference(r) => ctx.reference(r),
        Node::Unary(op, a) => match numeric(evaluate(a, ctx)) {
            Ok(mut v) => {
                if *op == UnaryOp::Neg {
                    v.num = -v.num;
                }
                v
            }
            Err(e) => e,
        },
        Node::Binary(op, a, b) => {
            let a = evaluate(a, ctx);
            let b = evaluate(b, ctx);
            binary_op(*op, a, b)
        }
        Node::Call(name, args) => call_function(name, args, ctx),
    }
}

/// Parses and evaluates `formula` (convenience for tests and scripting). A parse error gives an
/// [`ErrorCode::Name`] error whose message is the parse error.
pub fn evaluate_formula(formula: &str, ctx: &mut dyn EvalContext) -> Value {
    match parse(formula) {
        Ok(root) => evaluate(&root, ctx),
        Err(e) => err(ErrorCode::Name, e.message),
    }
}

/// Functions with special argument handling (lazy evaluation / error handling / theme).
const SPECIAL_FUNCTIONS: &[&str] =
    &["IF", "AND", "OR", "ISERROR", "ISERR", "ISERRNA", "ISERRVALUE", "THEMEVAL", "IFERROR"];

fn call_function(name: &str, args: &[Node], ctx: &mut dyn EvalContext) -> Value {
    match name {
        "IF" => return call_if(args, ctx),
        "AND" | "OR" => return call_and_or(name == "AND", args, ctx),
        "IFERROR" => {
            let [a, b] = args else { return err(ErrorCode::Value, "") };
            let v = evaluate(a, ctx);
            return if v.is_error() && v.error != ErrorCode::Cached { evaluate(b, ctx) } else { v };
        }
        "THEMEVAL" => return call_themeval(args, ctx),
        _ => {}
    }
    if name.starts_with("ISERR") {
        let [a] = args else { return err(ErrorCode::Value, "") };
        let v = evaluate(a, ctx);
        return Value::boolean(v.is_error() && v.error != ErrorCode::Cached);
    }
    if is_cached_function(name) {
        return err(ErrorCode::Cached, name);
    }
    let Some(def) = find_function(name) else {
        return err(ErrorCode::Name, format!("unknown function {name}()"));
    };
    if args.len() < def.min_args || args.len() > def.max_args {
        return err(ErrorCode::Value, format!("wrong number of arguments for {name}()"));
    }
    let mut values = Vec::with_capacity(args.len());
    for a in args {
        let v = evaluate(a, ctx);
        if v.is_error() {
            return v;
        }
        values.push(v);
    }
    (def.f)(&values, ctx)
}

fn call_if(args: &[Node], ctx: &mut dyn EvalContext) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return err(ErrorCode::Value, "IF expects 2 or 3 arguments");
    }
    let c = evaluate(&args[0], ctx);
    if c.is_error() {
        return c;
    }
    if c.to_bool() {
        return evaluate(&args[1], ctx);
    }
    match args.get(2) {
        Some(e) => evaluate(e, ctx),
        None => Value::boolean(false),
    }
}

fn call_and_or(is_and: bool, args: &[Node], ctx: &mut dyn EvalContext) -> Value {
    let mut acc = is_and;
    for a in args {
        let v = evaluate(a, ctx);
        if v.is_error() {
            return v;
        }
        if is_and {
            acc = acc && v.to_bool();
        } else {
            acc = acc || v.to_bool();
        }
    }
    Value::boolean(acc)
}

fn call_themeval(args: &[Node], ctx: &mut dyn EvalContext) -> Value {
    let mut ty = String::new();
    if let Some(a) = args.first() {
        let t = evaluate(a, ctx);
        if t.is_error() {
            return t;
        }
        ty = t.to_string();
    }
    let fallback = args.get(1).map(|a| evaluate(a, ctx)).filter(|v| !v.is_error());
    ctx.theme_value(&ty, fallback.as_ref())
}

/// Functions implemented by [`evaluate`] (upper-case names).
pub fn is_known_function(name: &str) -> bool {
    is_table_function(name) || SPECIAL_FUNCTIONS.contains(&name)
}

/// ShapeSheet functions deliberately not evaluated (glue, text metrics, UI): they yield
/// [`ErrorCode::Cached`] so the stored value is kept without a diagnostic.
const CACHED_FUNCTIONS: &[&str] = &[
    "PAR",
    "PNT",
    "PNTX",
    "PNTY",
    "TEXTWIDTH",
    "TEXTHEIGHT",
    "LOCTOPAR",
    "LOCTOLOC",
    "PAGECOUNT",
    "PAGENUMBER",
    "DOCLASTSAVE",
    "DOCCREATION",
    "DOCLASTEDIT",
    "DOCLASTPRINT",
    "RUNADDON",
    "RUNADDONWARGS",
    "OPENTEXTWIN",
    "OPENSHEETWIN",
    "OPENGROUPWIN",
    "DOOLEVERB",
    "DOCMD",
    "GOTOPAGE",
    "HELP",
    "PLAYSOUND",
    "CALLTHIS",
    "SHEETREF",
    "CELLISTHEMED",
    "USERUI",
    "SHAPETEXT",
    "FIELDPICTURE",
    "CONTAINERSHEETREF",
    "CALLOUTTARGETREF",
    "LISTMEMBERCOUNT",
    "LISTORDER",
    "CONTAINERCOUNT",
    "CONTAINERMEMBERCOUNT",
    "SEGMENTCOUNT",
    "PATHLENGTH",
    "PATHSEGMENT",
    "ANGLEALONGPATH",
    "POINTALONGPATH",
    "NEARESTPOINTONPATH",
    "DISTTOPATH",
    "INTERSECTX",
    "INTERSECTY",
    "GRAVITY",
    "REF",
    "EVALTEXT",
    "DATA1",
    "DATA2",
    "DATA3",
    "ISLOCALIZED",
    "LOCALFORMULAEXISTS",
    "BKGPAGENAME",
    "PAGENAME",
    "MASTERNAME",
    "STRING",
    "DATETIME",
    "DATEVALUE",
    "TIMEVALUE",
    "CY",
    "ID",
    "INDEX0",
    "NURBS",
    "POLYLINE",
    "ONLAYER",
    "HASCATEGORY",
    "IS1D",
    "ISERRNA",
];

/// ShapeSheet functions we deliberately do not evaluate: names starting with `_` and the list above.
pub fn is_cached_function(name: &str) -> bool {
    name.starts_with('_') || CACHED_FUNCTIONS.contains(&name)
}

/// The value in its working unit: inches (^power) for lengths, the number otherwise.
pub(crate) fn to_working(v: &Value) -> f64 {
    if v.dim == Dim::Length { v.num / MM_PER_INCH.powi(v.power) } else { v.num }
}

/// A value like `like` holding working-unit number `w`.
pub(crate) fn from_working(like: &Value, w: f64) -> Value {
    let mut r = like.clone();
    r.num = if like.dim == Dim::Length { w * MM_PER_INCH.powi(like.power) } else { w };
    r
}

/// Basic ShapeSheet FORMAT(): `0`, `0.00`, `#,##0.0`, `0.00 u` (appends the unit), `@` (text).
pub fn format_value(v: &Value, picture: &str) -> String {
    if v.is_error() {
        return v.to_string();
    }
    if picture.contains('@') || v.is_string() {
        return if picture.contains('@') { picture.replace('@', &v.to_string()) } else { v.to_string() };
    }
    let x = to_working(v);
    // locate the numeric part of the picture: [prefix] [#,0]+ [. [0#]+] [suffix]
    let p: Vec<char> = picture.chars().collect();
    let mut start: Option<usize> = None;
    let mut end = 0;
    for (i, &c) in p.iter().enumerate() {
        let num_ch = c == '0' || c == '#' || ((c == ',' || c == '.') && start.is_some());
        if num_ch {
            start.get_or_insert(i);
            end = i + 1;
        } else if start.is_some() {
            break;
        }
    }
    let Some(start) = start else {
        return if p.is_empty() { format_number(x) } else { picture.to_owned() };
    };
    let num: String = p[start..end].iter().collect();
    let dot = num.find('.');
    let decimals = dot.map_or(0, |d| num.len() - d - 1);
    let grouping = num[..dot.unwrap_or(num.len())].contains(',');
    let mut body = format!("{:.*}", decimals, x.abs());
    if grouping {
        let int_end = body.find('.').unwrap_or(body.len());
        let mut i = int_end as isize - 3;
        while i > 0 {
            body.insert(i as usize, ',');
            i -= 3;
        }
    }
    // "#" integer part may be empty for |x| < 1 ("#.00" -> ".50")
    if num.starts_with('#') && !num.contains('0') && body.starts_with("0.") {
        body.remove(0);
    }
    if x < 0.0 && format!("{:.*}", decimals, x.abs()).parse::<f64>().is_ok_and(|d| d != 0.0) {
        body.insert(0, '-');
    }
    let mut suffix: String = p[end..].iter().collect();
    if suffix.trim().eq_ignore_ascii_case("u") {
        let unit = match v.dim {
            Dim::Length => "in.",
            Dim::Angle => "deg.",
            _ => "",
        };
        suffix = if unit.is_empty() {
            String::new()
        } else {
            let cut = suffix.find(['u', 'U']).unwrap_or(suffix.len());
            format!("{}{unit}", &suffix[..cut])
        };
    }
    let prefix: String = p[..start].iter().collect();
    format!("{prefix}{body}{suffix}")
}
