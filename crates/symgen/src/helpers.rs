//! The symbol drawing helpers `S` (port of lDiagrams `src/library/lua/symhelpers.lua`).
//!
//! Coordinates are symbol-local millimetres, y grows downwards, origin at the top-left of the symbol
//! box. Drawing items are maps in the library JSON format:
//!   `#{ d: "M0 0 L1 1", fill: "none"|"bg"|"solid" }`      SVG path subset (absolute M L H V C Q A Z)
//!   `#{ circle: [cx, cy, r], fill: ... }`  `#{ dot: [cx, cy, r] }`  `#{ rect: [x, y, w, h], fill: ... }`
//!   `#{ text: "&", at: [x, y], h: 2, align: "c"|"l"|"r", rot: 0 }`   (single-stroke font)
//! Pins: `#{ number: "1", name: "A", type: "passive", at: [x, y], dir: "left"|"right"|"up"|"down",
//!         length: 0 }`
//!
//! Optional trailing arguments may be left out or passed as `()` (Lua `nil`); `S::pathd`, `S::path`
//! and `S::join` take a variable number of arguments.

use rhai::{Array, Dynamic, FnPtr, ImmutableString, Map, Module, NativeCallContext};

use crate::fmt::{num, round4};
use crate::native::{MAX_ARGS, RResult, arg, as_num, err, lua_tostring, num_arg, opt_num, register, truthy};

/// The pin grid (100 mil).
pub const G: f64 = 2.54;

/// The `S` module.
pub fn module() -> Module {
    let mut m = Module::new();
    m.set_var("G", G);
    register(&mut m, "r", s_r, 1, 1);
    register(&mut m, "num", s_num, 1, 1);
    register(&mut m, "pathd", pathd, 0, MAX_ARGS);
    register(&mut m, "path", path, 1, MAX_ARGS);
    register(&mut m, "poly", poly, 1, 3);
    register(&mut m, "line", line, 4, 4);
    register(&mut m, "rect", rect, 4, 5);
    register(&mut m, "circle", circle, 3, 4);
    register(&mut m, "dot", dot, 2, 3);
    register(&mut m, "text", text, 3, 6);
    register(&mut m, "arc", arc, 7, 7);
    register(&mut m, "pin", pin, 4, 7);
    register(&mut m, "join", join, 0, MAX_ARGS);
    register(&mut m, "flat", flat, 1, 1);
    register(&mut m, "zigzag", zigzag, 5, 5);
    register(&mut m, "humps", humps, 4, 5);
    register(&mut m, "loops", loops, 5, 5);
    register(&mut m, "head", head, 4, 6);
    register(&mut m, "arrow", arrow, 4, 5);
    register(&mut m, "sine", sine, 4, 5);
    register(&mut m, "map", map, 2, 3);
    register(&mut m, "move", move_items, 3, 3);
    register(&mut m, "rot90", rot90, 3, 4);
    register(&mut m, "rotpins", rotpins, 3, 4);
    register(&mut m, "mirrorx", mirrorx, 2, 2);
    register(&mut m, "rotsym", rotsym, 2, 2);
    register(&mut m, "box", sbox, 4, 5);
    register(&mut m, "icbox", icbox, 1, 1);
    m
}

// --- small builders ---------------------------------------------------------------------------

fn fl(v: f64) -> Dynamic {
    Dynamic::from_float(v)
}

fn arr(items: impl IntoIterator<Item = Dynamic>) -> Dynamic {
    Dynamic::from_array(items.into_iter().collect())
}

fn rounded(vals: &[f64]) -> Dynamic {
    arr(vals.iter().map(|&v| fl(round4(v))))
}

/// Sets `key` unless `v` is `()` (a Lua table field assigned `nil` does not exist).
fn set(m: &mut Map, key: &str, v: Dynamic) {
    if v.is_unit() {
        m.remove(key);
    } else {
        m.insert(key.into(), v);
    }
}

fn item(key: &str, v: Dynamic, fill: Dynamic) -> Dynamic {
    let mut m = Map::new();
    set(&mut m, key, v);
    set(&mut m, "fill", fill);
    Dynamic::from_map(m)
}

fn path_item(d: String, fill: Dynamic) -> Dynamic {
    item("d", d.into(), fill)
}

fn as_array(v: &Dynamic) -> Option<Array> {
    if v.is_array() { v.clone().into_array().ok() } else { None }
}

fn as_map(v: &Dynamic) -> Option<Map> {
    if v.is_map() { v.clone().try_cast::<Map>() } else { None }
}

fn as_str(v: &Dynamic) -> Option<ImmutableString> {
    if v.is_string() { v.clone().into_immutable_string().ok() } else { None }
}

/// Element `i` (0-based) of an array, `()` when out of range (Lua `t[i + 1]` = `nil`).
fn at(a: &[Dynamic], i: usize) -> Dynamic {
    a.get(i).cloned().unwrap_or(Dynamic::UNIT)
}

fn get(m: &Map, key: &str) -> Dynamic {
    m.get(key).cloned().unwrap_or(Dynamic::UNIT)
}

fn number(v: &Dynamic, what: &str) -> RResult<f64> {
    as_num(v).map_or_else(|| err(format!("{what}: number expected, got {}", v.type_name())), Ok)
}

/// Lua `for i = 1, limit` with an integer start: the number of iterations.
fn count_to(limit: f64) -> usize {
    if limit.is_finite() && limit >= 1.0 {
        // bounded by the script's array limits in practice; truncation is the loop semantics
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = limit.floor() as usize;
        n
    } else {
        0
    }
}

// --- path data ----------------------------------------------------------------------------------

/// A path command: `["M", x, y]`, `["L", x, y]`, `["C", x1, y1, x2, y2, x, y]`, `["Q", x1, y1, x, y]`,
/// `["A", r | [rx, ry], large, sweep, x, y]`, `["Z"]`.
fn command(c: &[Dynamic]) -> RResult<String> {
    let op = as_str(&at(c, 0)).map(|s| s.to_string()).unwrap_or_else(|| lua_tostring(&at(c, 0)));
    let n = |i: usize| -> RResult<String> { Ok(num(number(&at(c, i), "pathd")?)) };
    Ok(match op.as_str() {
        "M" | "L" => format!("{op}{} {}", n(1)?, n(2)?),
        "C" => format!("C{} {} {} {} {} {}", n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?),
        "Q" => format!("Q{} {} {} {}", n(1)?, n(2)?, n(3)?, n(4)?),
        "A" => {
            let r = at(c, 1);
            let (rx, ry) = match as_array(&r) {
                Some(pair) => (number(&at(&pair, 0), "pathd")?, number(&at(&pair, 1), "pathd")?),
                None => {
                    let v = number(&r, "pathd")?;
                    (v, v)
                }
            };
            format!(
                "A{} {} 0 {} {} {} {}",
                num(rx),
                num(ry),
                u8::from(truthy(&at(c, 2))),
                u8::from(truthy(&at(c, 3))),
                n(4)?,
                n(5)?
            )
        }
        "Z" => "Z".into(),
        _ => return err(format!("pathd: unknown op {op}")),
    })
}

/// Path data from commands; an argument may also be an array of commands.
fn pathd_of(args: &[Dynamic]) -> RResult<String> {
    let mut out: Vec<String> = Vec::new();
    for a in args {
        let Some(c) = as_array(a) else {
            return err(format!("pathd: command array expected, got {}", a.type_name()));
        };
        if c.first().is_some_and(Dynamic::is_array) {
            for sub in &c {
                let Some(sc) = as_array(sub) else {
                    return err("pathd: command array expected");
                };
                out.push(command(&sc)?);
            }
        } else if !c.is_empty() {
            out.push(command(&c)?);
        }
    }
    Ok(out.join(" "))
}

fn s_r(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    Ok(fl(round4(num_arg(a, 0, "S::r")?)))
}

fn s_num(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    Ok(num(num_arg(a, 0, "S::num")?).into())
}

/// `S::pathd(cmd, ...)`: path data from commands, e.g. `S::pathd(["M", 0, 0], ["L", 1, 1], ["Z"])`.
fn pathd(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    Ok(pathd_of(a)?.into())
}

/// `S::path(fill, cmd, ...)`: a path item.
fn path(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    Ok(path_item(pathd_of(&a[1..])?, arg(a, 0)))
}

fn poly_d(pts: &[f64], closed: bool) -> String {
    let mut out = Vec::with_capacity(pts.len() / 2 + 1);
    let get = |i: usize| pts.get(i).copied().unwrap_or(f64::NAN);
    out.push(format!("M{} {}", num(get(0)), num(get(1))));
    let mut i = 2;
    while i < pts.len() {
        out.push(format!("L{} {}", num(get(i)), num(get(i + 1))));
        i += 2;
    }
    if closed {
        out.push("Z".into());
    }
    out.join(" ")
}

fn numbers(v: &Dynamic, what: &str) -> RResult<Vec<f64>> {
    let Some(a) = as_array(v) else {
        return err(format!("{what}: array of numbers expected, got {}", v.type_name()));
    };
    a.iter().map(|x| number(x, what)).collect()
}

fn poly_item(pts: &[f64], closed: bool, fill: Dynamic) -> RResult<Dynamic> {
    if pts.len() < 2 || pts.len() % 2 == 1 {
        return err("S::poly: an even number of coordinates (at least 2) expected");
    }
    Ok(path_item(poly_d(pts, closed), fill))
}

/// `S::poly(pts, closed, fill)`: open or closed polyline through `[x1, y1, x2, y2, ...]`.
fn poly(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let pts = numbers(&arg(a, 0), "S::poly")?;
    poly_item(&pts, truthy(&arg(a, 1)), arg(a, 2))
}

fn line_item(x1: f64, y1: f64, x2: f64, y2: f64) -> Dynamic {
    path_item(poly_d(&[x1, y1, x2, y2], false), Dynamic::UNIT)
}

fn nums<const N: usize>(a: &[Dynamic], func: &str) -> RResult<[f64; N]> {
    let mut out = [0.0; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = num_arg(a, i, func)?;
    }
    Ok(out)
}

/// `S::line(x1, y1, x2, y2)`.
fn line(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let [x1, y1, x2, y2] = nums::<4>(a, "S::line")?;
    Ok(line_item(x1, y1, x2, y2))
}

/// `S::rect(x, y, w, h, fill)`.
fn rect(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let v = nums::<4>(a, "S::rect")?;
    Ok(item("rect", rounded(&v), arg(a, 4)))
}

/// `S::box(x, y, w, h, fill = "bg")`: box-style block (RF / instrument blocks).
fn sbox(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let v = nums::<4>(a, "S::box")?;
    let fill = if truthy(&arg(a, 4)) { arg(a, 4) } else { "bg".into() };
    Ok(item("rect", rounded(&v), fill))
}

/// `S::circle(cx, cy, r, fill)`.
fn circle(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let v = nums::<3>(a, "S::circle")?;
    Ok(item("circle", rounded(&v), arg(a, 3)))
}

/// `S::dot(cx, cy, r = 0.4)`.
fn dot(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let [cx, cy] = nums::<2>(a, "S::dot")?;
    let r = opt_num(a, 2, 0.4, "S::dot")?;
    Ok(item("dot", rounded(&[cx, cy, r]), Dynamic::UNIT))
}

fn text_item(s: Dynamic, x: f64, y: f64, h: Dynamic, align: &Dynamic, rot: &Dynamic) -> Dynamic {
    let mut t = Map::new();
    set(&mut t, "text", s);
    t.insert("at".into(), rounded(&[x, y]));
    t.insert("h".into(), if truthy(&h) { h } else { Dynamic::from_int(2) });
    if truthy(align) && as_str(align).is_none_or(|s| s != "c") {
        t.insert("align".into(), align.clone());
    }
    #[allow(clippy::float_cmp)]
    if truthy(rot) && as_num(rot).is_none_or(|r| r != 0.0) {
        t.insert("rot".into(), rot.clone());
    }
    Dynamic::from_map(t)
}

/// `S::text(s, x, y, h = 2, align = "c", rot = 0)`.
fn text(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let x = num_arg(a, 1, "S::text")?;
    let y = num_arg(a, 2, "S::text")?;
    Ok(text_item(arg(a, 0), x, y, arg(a, 3), &arg(a, 4), &arg(a, 5)))
}

fn arc_cmd(r: f64, large: bool, sweep: bool, x: f64, y: f64) -> String {
    format!("A{} {} 0 {} {} {} {}", num(r), num(r), u8::from(large), u8::from(sweep), num(x), num(y))
}

/// `S::arc(x1, y1, r, large, sweep, x2, y2)`: circular arc from (x1, y1) to (x2, y2) with radius r.
fn arc(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let x1 = num_arg(a, 0, "S::arc")?;
    let y1 = num_arg(a, 1, "S::arc")?;
    let r = num_arg(a, 2, "S::arc")?;
    let x2 = num_arg(a, 5, "S::arc")?;
    let y2 = num_arg(a, 6, "S::arc")?;
    let d = format!("M{} {} {}", num(x1), num(y1), arc_cmd(r, truthy(&arg(a, 3)), truthy(&arg(a, 4)), x2, y2));
    Ok(path_item(d, Dynamic::UNIT))
}

fn pin_item(
    numv: &Dynamic,
    name: &Dynamic,
    x: f64,
    y: f64,
    dir: Dynamic,
    ptype: &Dynamic,
    length: &Dynamic,
) -> RResult<Dynamic> {
    let numstr = lua_tostring(numv);
    let mut p = Map::new();
    p.insert("number".into(), numstr.clone().into());
    p.insert("at".into(), rounded(&[x, y]));
    set(&mut p, "dir", dir);
    if truthy(name) && as_str(name).is_none_or(|s| !s.is_empty() && s != numstr.as_str()) {
        p.insert("name".into(), name.clone());
    }
    if truthy(ptype) && as_str(ptype).is_none_or(|s| s != "passive") {
        p.insert("type".into(), ptype.clone());
    }
    if truthy(length) {
        let l = number(length, "S::pin")?;
        if l > 0.0 {
            p.insert("length".into(), fl(round4(l)));
        }
    }
    Ok(Dynamic::from_map(p))
}

/// `S::pin(number, name, x, y, dir, type = "passive", length = 0)`.
fn pin(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let x = num_arg(a, 2, "S::pin")?;
    let y = num_arg(a, 3, "S::pin")?;
    pin_item(&arg(a, 0), &arg(a, 1), x, y, arg(a, 4), &arg(a, 5), &arg(a, 6))
}

// --- item lists -------------------------------------------------------------------------------

fn is_item(m: &Map) -> bool {
    ["d", "circle", "dot", "rect", "text"].iter().any(|k| m.get(*k).is_some_and(truthy))
}

fn flatten(v: &Dynamic, out: &mut Array, depth: usize) -> RResult<()> {
    if depth > 64 {
        return err("S::join: nesting too deep");
    }
    if v.is_unit() {
        return Ok(());
    }
    if let Some(m) = as_map(v) {
        if is_item(&m) {
            out.push(v.clone());
        }
        return Ok(());
    }
    match as_array(v) {
        Some(a) => {
            for x in &a {
                flatten(x, out, depth + 1)?;
            }
            Ok(())
        }
        None => err(format!("S::join: item or list of items expected, got {}", v.type_name())),
    }
}

/// `S::join(a, b, ...)`: concatenates item lists and single items (nested lists are flattened).
fn join(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let mut out = Array::new();
    for v in a {
        flatten(v, &mut out, 0)?;
    }
    Ok(Dynamic::from_array(out))
}

/// `S::flat(items)`: flattens nested item lists.
fn flat(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let mut out = Array::new();
    flatten(&arg(a, 0), &mut out, 0)?;
    Ok(Dynamic::from_array(out))
}

// --- shapes -------------------------------------------------------------------------------------

/// `S::zigzag(x1, x2, y, n, a)`: zigzag (ANSI resistor) along x at height y: n full periods,
/// amplitude a.
fn zigzag(_: &NativeCallContext, args: &[Dynamic]) -> RResult<Dynamic> {
    let [x1, x2, y, n, a] = nums::<5>(args, "S::zigzag")?;
    let mut pts = vec![x1, y];
    let step = (x2 - x1) / (2.0 * n);
    for i in 1..=count_to(2.0 * n) {
        #[allow(clippy::cast_precision_loss)]
        let fi = i as f64;
        pts.push(x1 + (fi - 0.5) * step);
        pts.push(y + if i % 2 == 1 { -a } else { a });
    }
    pts.push(x2);
    pts.push(y);
    poly_item(&pts, false, Dynamic::UNIT)
}

/// `S::humps(x1, x2, y, n, down)`: n semicircular humps along x at height y (inductor), bulging up
/// (or down).
fn humps(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let [x1, x2, y, n] = nums::<4>(a, "S::humps")?;
    let down = truthy(&arg(a, 4));
    let w = (x2 - x1) / n;
    let mut out = vec![format!("M{} {}", num(x1), num(y))];
    for i in 1..=count_to(n) {
        #[allow(clippy::cast_precision_loss)]
        let fi = i as f64;
        out.push(arc_cmd(w / 2.0, false, !down, x1 + fi * w, y));
    }
    Ok(path_item(out.join(" "), Dynamic::UNIT))
}

fn curve(v: [f64; 6]) -> String {
    format!("C{} {} {} {} {} {}", num(v[0]), num(v[1]), num(v[2]), num(v[3]), num(v[4]), num(v[5]))
}

/// `S::loops(x1, x2, y, n, h)`: loops (ANSI coil drawing) along x.
fn loops(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let [x1, x2, y, n, h] = nums::<5>(a, "S::loops")?;
    let w = (x2 - x1) / n;
    let mut out = vec![format!("M{} {}", num(x1), num(y))];
    for i in 1..=count_to(n) {
        #[allow(clippy::cast_precision_loss)]
        let x0 = x1 + (i as f64 - 1.0) * w;
        out.push(curve([x0 + w * 0.1, y - h * 1.3, x0 + w * 1.25, y - h * 1.3, x0 + w * 0.8, y - h * 0.45]));
        out.push(curve([x0 + w * 0.6, y - h * 0.05, x0 + w * 0.75, y, x0 + w, y]));
    }
    Ok(path_item(out.join(" "), Dynamic::UNIT))
}

fn head_item(x: f64, y: f64, dx: f64, dy: f64, l: f64, w: f64) -> RResult<Dynamic> {
    let len = (dx * dx + dy * dy).sqrt();
    let (dx, dy) = (dx / len, dy / len);
    let (bx, by) = (x - dx * l, y - dy * l);
    poly_item(&[x, y, bx - dy * w, by + dx * w, bx + dy * w, by - dx * w], true, "solid".into())
}

/// `S::head(x, y, dx, dy, l = 1, w = 0.4 l)`: filled arrow head with its tip at (x, y) pointing
/// along (dx, dy); length l, half width w.
fn head(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let [x, y, dx, dy] = nums::<4>(a, "S::head")?;
    let l = opt_num(a, 4, 1.0, "S::head")?;
    let w = opt_num(a, 5, l * 0.4, "S::head")?;
    head_item(x, y, dx, dy, l, w)
}

/// `S::arrow(x1, y1, x2, y2, l)`: line with an arrow head at (x2, y2).
fn arrow(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let [x1, y1, x2, y2] = nums::<4>(a, "S::arrow")?;
    let l = opt_num(a, 4, 1.0, "S::arrow")?;
    Ok(arr([line_item(x1, y1, x2, y2), head_item(x2, y2, x2 - x1, y2 - y1, l, l * 0.4)?]))
}

/// `S::sine(x1, x2, y, a, periods = 1)`: sine wave across [x1, x2] at height y, amplitude a.
fn sine(_: &NativeCallContext, args: &[Dynamic]) -> RResult<Dynamic> {
    let [x1, x2, y, a] = nums::<4>(args, "S::sine")?;
    let periods = opt_num(args, 4, 1.0, "S::sine")?;
    let w = (x2 - x1) / (2.0 * periods);
    let mut out = vec![format!("M{} {}", num(x1), num(y))];
    for i in 1..=count_to(2.0 * periods) {
        #[allow(clippy::cast_precision_loss)]
        let x0 = x1 + (i as f64 - 1.0) * w;
        let s = if i % 2 == 1 { -1.0 } else { 1.0 };
        out.push(curve([x0 + w * 0.36, y + s * a * 1.33, x0 + w * 0.64, y + s * a * 1.33, x0 + w, y]));
    }
    Ok(path_item(out.join(" "), Dynamic::UNIT))
}

// --- transformations ----------------------------------------------------------------------------

fn tokens(d: &str) -> RResult<Vec<String>> {
    let b = d.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic() {
            out.push((c as char).to_string());
            i += 1;
        } else if c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+') {
            // ^[-+]?%d*%.?%d*
            let s = i;
            if matches!(b[i], b'-' | b'+') {
                i += 1;
            }
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i < b.len() && b[i] == b'.' {
                i += 1;
            }
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i == s {
                return err(format!("S::map: bad number in path at {}", s + 1));
            }
            out.push(d[s..i].to_string());
        } else {
            i += 1;
        }
    }
    Ok(out)
}

type PointFn<'a> = dyn FnMut(Dynamic, Dynamic) -> RResult<(f64, f64)> + 'a;

fn tok_num(t: &[String], i: usize) -> RResult<f64> {
    match t.get(i).and_then(|s| crate::fmt::lua_parse_number(s)) {
        Some(crate::fmt::LuaNumber::Int(v)) =>
        {
            #[allow(clippy::cast_precision_loss)]
            Ok(v as f64)
        }
        Some(crate::fmt::LuaNumber::Float(v)) => Ok(v),
        None => err(format!("S::map: number expected in path, got {:?}", t.get(i))),
    }
}

fn map_path(d: &str, f: &mut PointFn, mirror: bool) -> RResult<String> {
    let t = tokens(d)?;
    let mut res: Vec<String> = Vec::new();
    let mut i = 0;
    let mut op = String::new();
    let mut cur = (0.0, 0.0);
    let is_op = |s: &str| s.bytes().next().is_some_and(|c| c.is_ascii_alphabetic());
    while i < t.len() {
        if is_op(&t[i]) {
            op.clone_from(&t[i]);
            i += 1;
        }
        let n = |k: usize| tok_num(&t, i + k);
        match op.as_str() {
            "M" | "L" => {
                let (x, y) = f(fl(n(0)?), fl(n(1)?))?;
                res.push(format!("{op}{} {}", num(x), num(y)));
                cur = (n(0)?, n(1)?);
                i += 2;
            }
            "H" | "V" => {
                let (mut x0, mut y0) = cur;
                if op == "H" {
                    x0 = n(0)?;
                } else {
                    y0 = n(0)?;
                }
                let (x, y) = f(fl(x0), fl(y0))?;
                res.push(format!("L{} {}", num(x), num(y)));
                cur = (x0, y0);
                i += 1;
            }
            "C" => {
                let (a, b) = f(fl(n(0)?), fl(n(1)?))?;
                let (c, dd) = f(fl(n(2)?), fl(n(3)?))?;
                let (x, y) = f(fl(n(4)?), fl(n(5)?))?;
                res.push(curve([a, b, c, dd, x, y]));
                cur = (n(4)?, n(5)?);
                i += 6;
            }
            "Q" => {
                let (a, b) = f(fl(n(0)?), fl(n(1)?))?;
                let (x, y) = f(fl(n(2)?), fl(n(3)?))?;
                res.push(format!("Q{} {} {} {}", num(a), num(b), num(x), num(y)));
                cur = (n(2)?, n(3)?);
                i += 4;
            }
            "A" => {
                let (rx, ry, rot) = (n(0)?, n(1)?, n(2)?);
                let large = n(3)?;
                let mut sweep = n(4)?;
                if mirror {
                    sweep = 1.0 - sweep;
                }
                let (x, y) = f(fl(n(5)?), fl(n(6)?))?;
                res.push(format!(
                    "A{} {} {} {} {} {} {}",
                    num(rx),
                    num(ry),
                    num(rot),
                    crate::fmt::format_g(large, 17),
                    crate::fmt::format_g(sweep, 17),
                    num(x),
                    num(y)
                ));
                cur = (n(5)?, n(6)?);
                i += 7;
            }
            "Z" => {
                res.push("Z".into());
                if i < t.len() && !is_op(&t[i]) {
                    return err("S::map: numbers after Z in path");
                }
            }
            _ => return err(format!("S::map: unsupported path command {op}")),
        }
    }
    Ok(res.join(" "))
}

fn map_items(items: &Dynamic, f: &mut PointFn, mirror: bool) -> RResult<Array> {
    let Some(list) = as_array(items) else {
        return err(format!("S::map: list of items expected, got {}", items.type_name()));
    };
    let mut out = Array::with_capacity(list.len());
    for it in &list {
        let Some(mut n) = as_map(it) else {
            return err("S::map: item expected");
        };
        if n.get("d").is_some_and(truthy) {
            let d = lua_tostring(&get(&n, "d"));
            n.insert("d".into(), map_path(&d, f, mirror)?.into());
        } else if n.get("circle").is_some_and(truthy) || n.get("dot").is_some_and(truthy) {
            let key = if n.get("circle").is_some_and(truthy) { "circle" } else { "dot" };
            let v = as_array(&get(&n, key)).unwrap_or_default();
            let (x, y) = f(at(&v, 0), at(&v, 1))?;
            n.insert(key.into(), arr([fl(round4(x)), fl(round4(y)), at(&v, 2)]));
        } else if n.get("rect").is_some_and(truthy) {
            let r = numbers(&get(&n, "rect"), "S::map")?;
            if r.len() < 4 {
                return err("S::map: rect needs 4 numbers");
            }
            let (x1, y1) = f(fl(r[0]), fl(r[1]))?;
            let (x2, y2) = f(fl(r[0] + r[2]), fl(r[1] + r[3]))?;
            n.insert("rect".into(), rounded(&[x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs()]));
        } else if n.get("text").is_some_and(truthy) {
            let a = as_array(&get(&n, "at")).unwrap_or_default();
            let (x, y) = f(at(&a, 0), at(&a, 1))?;
            n.insert("at".into(), rounded(&[x, y]));
        }
        out.push(Dynamic::from_map(n));
    }
    Ok(out)
}

fn xy(v: &Dynamic) -> RResult<(f64, f64)> {
    let a = as_array(v).unwrap_or_default();
    match (a.first().and_then(as_num), a.get(1).and_then(as_num)) {
        (Some(x), Some(y)) if a.len() == 2 => Ok((x, y)),
        _ => err("S::map: the point function must return [x, y]"),
    }
}

fn point(v: &Dynamic) -> RResult<f64> {
    number(v, "S::map")
}

/// `S::map(items, f, mirror)`: maps every point of the items with `f(x, y) -> [x', y']`; `mirror` =
/// the map flips orientation (arc sweep flags are inverted). Only absolute path commands.
fn map(ctx: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let Some(fp) = arg(a, 1).try_cast::<FnPtr>() else {
        return err("S::map: function expected as the second argument");
    };
    let mut f = |x: Dynamic, y: Dynamic| -> RResult<(f64, f64)> {
        let r: Dynamic = fp.call_within_context(ctx, (x, y))?;
        xy(&r)
    };
    Ok(Dynamic::from_array(map_items(&arg(a, 0), &mut f, truthy(&arg(a, 2)))?))
}

/// `S::move(items, dx, dy)`.
fn move_items(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let dx = num_arg(a, 1, "S::move")?;
    let dy = num_arg(a, 2, "S::move")?;
    let mut f = |x: Dynamic, y: Dynamic| Ok((point(&x)? + dx, point(&y)? + dy));
    Ok(Dynamic::from_array(map_items(&arg(a, 0), &mut f, false)?))
}

/// `S::mirrorx(items, w)`: mirrors items at the vertical centre line of a box of width w.
fn mirrorx(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let w = num_arg(a, 1, "S::mirrorx")?;
    let mut f = |x: Dynamic, y: Dynamic| Ok((w - point(&x)?, point(&y)?));
    Ok(Dynamic::from_array(map_items(&arg(a, 0), &mut f, true)?))
}

fn steps_arg(v: &Dynamic) -> RResult<i64> {
    if v.is_unit() {
        return Ok(1);
    }
    if let Ok(i) = v.as_int() {
        return Ok(i);
    }
    let f = number(v, "steps")?;
    if f.floor() == f && f.abs() < 1e15 {
        // integral, in range
        #[allow(clippy::cast_possible_truncation)]
        return Ok(f as i64);
    }
    err("steps must be an integer")
}

fn rot90_items(items: &Dynamic, w: f64, h: f64, steps: i64) -> RResult<Dynamic> {
    let steps = steps.rem_euclid(4);
    let mut f = |x: Dynamic, y: Dynamic| -> RResult<(f64, f64)> {
        let (x, y) = (point(&x)?, point(&y)?);
        Ok(match steps {
            1 => (h - y, x),
            2 => (w - x, h - y),
            _ => (y, w - x),
        })
    };
    if steps == 0 {
        return Ok(items.clone());
    }
    let mut out = map_items(items, &mut f, false)?;
    for it in &mut out {
        if let Some(mut m) = it.write_lock::<Map>()
            && m.get("text").is_some_and(truthy)
        {
            m.insert("rot".into(), Dynamic::from_int(0)); // keep stroke text upright
        }
    }
    Ok(Dynamic::from_array(out))
}

/// `S::rot90(items, w, h, steps = 1)`: rotates items by 90 degree steps (clockwise on screen) inside
/// a box of width w / height h so the result again starts at the origin (new box: h x w for
/// 90/270).
fn rot90(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let w = num_arg(a, 1, "S::rot90")?;
    let h = num_arg(a, 2, "S::rot90")?;
    rot90_items(&arg(a, 0), w, h, steps_arg(&arg(a, 3))?)
}

fn rot_dir(d: &Dynamic) -> Dynamic {
    match as_str(d).as_deref() {
        Some("left") => "up".into(),
        Some("up") => "right".into(),
        Some("right") => "down".into(),
        Some("down") => "left".into(),
        _ => Dynamic::UNIT,
    }
}

fn rotpins_list(pins: &Dynamic, w: f64, h: f64, steps: i64) -> RResult<Dynamic> {
    let steps = steps.rem_euclid(4);
    let list = as_array(pins).unwrap_or_default();
    let mut out = Array::with_capacity(list.len());
    for p in &list {
        let Some(mut n) = as_map(p) else {
            return err("S::rotpins: pin expected");
        };
        let at_v = as_array(&get(&n, "at")).unwrap_or_default();
        let (mut x, mut y) = (number(&at(&at_v, 0), "S::rotpins")?, number(&at(&at_v, 1), "S::rotpins")?);
        let mut d = get(&n, "dir");
        let (mut cw, mut ch) = (w, h);
        for _ in 0..steps {
            (x, y) = (ch - y, x);
            (cw, ch) = (ch, cw);
            d = rot_dir(&d);
        }
        n.insert("at".into(), rounded(&[x, y]));
        set(&mut n, "dir", d);
        out.push(Dynamic::from_map(n));
    }
    Ok(Dynamic::from_array(out))
}

/// `S::rotpins(pins, w, h, steps = 1)`: pins rotated like `S::rot90`.
fn rotpins(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let w = num_arg(a, 1, "S::rotpins")?;
    let h = num_arg(a, 2, "S::rotpins")?;
    rotpins_list(&arg(a, 0), w, h, steps_arg(&arg(a, 3))?)
}

/// `S::rotsym(sym, steps)`: rotated copy of a whole symbol (graphics, styles, pins, size).
fn rotsym(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let Some(sym) = as_map(&arg(a, 0)) else {
        return err("S::rotsym: symbol map expected");
    };
    let steps = steps_arg(&arg(a, 1))?;
    let size = as_array(&get(&sym, "size")).unwrap_or_default();
    let w = number(&at(&size, 0), "S::rotsym size")?;
    let h = number(&at(&size, 1), "S::rotsym size")?;
    let mut n = sym.clone();
    let g = get(&sym, "graphics");
    set(&mut n, "graphics", if truthy(&g) { rot90_items(&g, w, h, steps)? } else { Dynamic::UNIT });
    if let Some(styles) = as_map(&get(&sym, "styles")) {
        let mut ns = Map::new();
        for (k, v) in &styles {
            ns.insert(k.clone(), rot90_items(v, w, h, steps)?);
        }
        n.insert("styles".into(), Dynamic::from_map(ns));
    }
    n.insert("pins".into(), rotpins_list(&get(&sym, "pins"), w, h, steps)?);
    if steps.rem_euclid(2) == 1 {
        n.insert("size".into(), arr([at(&size, 1), at(&size, 0)]));
    }
    Ok(Dynamic::from_map(n))
}

// --- IC box -------------------------------------------------------------------------------------

fn side_list(spec: &Map, key: &str) -> Vec<Array> {
    as_array(&get(spec, key)).unwrap_or_default().iter().map(|p| as_array(p).unwrap_or_default()).collect()
}

/// The `#` length of a pin name (bytes, like Lua).
fn name_len(v: &Dynamic) -> usize {
    if v.is_unit() { 0 } else { lua_tostring(v).len() }
}

fn ptype_or_passive(p: &[Dynamic]) -> Dynamic {
    let t = at(p, 2);
    if truthy(&t) { t } else { "passive".into() }
}

fn has_name(p: &[Dynamic]) -> bool {
    let n = at(p, 1);
    truthy(&n) && as_str(&n).is_none_or(|s| !s.is_empty())
}

fn ceil_int(v: f64) -> i64 {
    // pin counts and widths: far inside the i64 range
    #[allow(clippy::cast_possible_truncation)]
    let r = v.ceil() as i64;
    r
}

/// `S::icbox(spec)`: generic IC box from pin lists. `spec = #{ left: [[num, name, type], ...],
/// right: ..., top: ..., bottom: ..., width: () }` (width in mm, auto when missing). Pins are
/// 2.54 mm apart with 2.54 mm pin lines.
fn icbox(_: &NativeCallContext, a: &[Dynamic]) -> RResult<Dynamic> {
    let Some(spec) = as_map(&arg(a, 0)) else {
        return err("S::icbox: spec map expected");
    };
    let (l, r) = (side_list(&spec, "left"), side_list(&spec, "right"));
    let (t, b) = (side_list(&spec, "top"), side_list(&spec, "bottom"));
    let rows = l.len().max(r.len()).max(1);
    let cols = t.len().max(b.len());
    let namew = l.iter().chain(r.iter()).map(|p| name_len(&at(p, 1))).max().unwrap_or(0);
    #[allow(clippy::cast_precision_loss)]
    let (rows_f, cols_f, namew_f) = (rows as f64, cols as f64, namew as f64);
    let cols_i = i64::try_from(cols).unwrap_or(i64::MAX);
    let mut units = 4.max(ceil_int((2.3 * namew_f + 3.6) / G)).max(cols_i + 1);
    let width = get(&spec, "width");
    if truthy(&width) {
        units = units.max(ceil_int(number(&width, "S::icbox width")? / G));
    }
    units += units.rem_euclid(2); // even: the body centre stays on the grid
    #[allow(clippy::cast_precision_loss)]
    let bodyw = units as f64 * G;
    let mut bodyh = (rows_f + 1.0) * G;
    if cols > 0 {
        bodyh += 2.0 * G;
    }
    let pad_top = if t.is_empty() { 0.0 } else { G };
    let pad_bottom = if b.is_empty() { 0.0 } else { G };
    let (ox, oy) = (G, G * 0.0 + pad_top);
    let (w, h) = (bodyw + 2.0 * G, bodyh + pad_top + pad_bottom);
    let mut g: Array = vec![item("rect", rounded(&[ox, oy, bodyw, bodyh]), "bg".into())];
    let mut pins = Array::new();
    let nh = Dynamic::from_float(1.2);
    let none = Dynamic::UNIT;
    let len = fl(G);
    let y0 = oy + G + if cols > 0 { G } else { 0.0 };
    let mut add = |p: &Array, x: f64, y: f64, dir: &str, tx: f64, ty: f64, align: &str, rot: &Dynamic| -> RResult<()> {
        pins.push(pin_item(&at(p, 0), &at(p, 1), x, y, dir.into(), &ptype_or_passive(p), &len)?);
        if has_name(p) {
            g.push(text_item(at(p, 1), tx, ty, nh.clone(), &align.into(), rot));
        }
        Ok(())
    };
    for (i, p) in l.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let y = y0 + i as f64 * G;
        add(p, 0.0, y, "left", ox + 0.8, y, "l", &none)?;
    }
    for (i, p) in r.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let y = y0 + i as f64 * G;
        add(p, w, y, "right", ox + bodyw - 0.8, y, "r", &none)?;
    }
    let x0 = ox + (bodyw - (cols_f - 1.0) * G) / 2.0;
    let x0 = (x0 / G + 0.5).floor() * G;
    let rot = Dynamic::from_int(-90);
    for (i, p) in t.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = x0 + i as f64 * G;
        add(p, x, 0.0, "up", x, oy + 0.8, "r", &rot)?;
    }
    for (i, p) in b.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = x0 + i as f64 * G;
        add(p, x, h, "down", x, oy + bodyh - 0.8, "l", &rot)?;
    }
    let mut sym = Map::new();
    sym.insert("size".into(), arr([fl(w), fl(h)]));
    sym.insert("graphics".into(), Dynamic::from_array(g));
    sym.insert("pins".into(), Dynamic::from_array(pins));
    Ok(Dynamic::from_map(sym))
}
