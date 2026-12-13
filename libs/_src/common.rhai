// common.rhai — shared building blocks for the built-in library sources (libs/_src).
// Imported by the library scripts (`import "common" as C;`); S (symbol helpers) and G are available.
//
// Conventions of the library sources (Rhai port of the Lua originals):
// - a category is a map #{ id, name, symbols }; each library script defines the method
//   `fn add(sym) { this.symbols.push(sym); sym }` and adds symbols with `CAT.add(sym)`;
// - maps are values: a symbol is completed before it is added (or changed in place through
//   `CAT.symbols[-1]`), and the categories are collected into the library map at the end;
// - absent fields are `()` (Lua nil) and do not appear in the JSON.

// Lua truthiness: everything except () and false.
fn truthy(v) { v != () && v != false }

// A category list: #{ id, name, symbols }.
fn category(id, name) {
    #{ id: id, name: name, symbols: [] }
}

// with_(base, extra) (Lua C.with; `with` is a Rhai keyword): merges `extra` into a copy of `base` (shallow; () values of `extra` are skipped like Lua nils).
fn with_(base, extra) {
    let n = base;
    if extra != () {
        for k in extra.keys() {
            if extra[k] != () { n[k] = extra[k] }
        }
    }
    n
}

// --- two-terminal horizontal parts: box 4G x 2G, pins at (0, G) and (4G, G) -------------------

// Leads from the pins to x1 / x2 (body between them).
fn leads(x1, x2, y, w) {
    [S::line(0, y, x1, y), S::line(x2, y, w, y)]
}

// t: id, name, keywords, prefix, value, graphics / styles (body only), w, h, y (pin row), lead = [x1, x2],
// pins = [name1, name2], types = [t1, t2]
fn two(t) {
    let w = t.w ?? 4 * G;
    let h = t.h ?? 2 * G;
    let y = t.y ?? h / 2;
    let x1 = G;
    let x2 = w - G;
    if t.lead != () {
        x1 = t.lead[0];
        x2 = t.lead[1];
    }
    let sym = #{
        id: t.id, name: t.name, keywords: t.keywords, prefix: t.prefix, value: t.value,
        description: t.description, data: t.data, label: t.label,
        size: [w, h],
        graphics: S::join(if truthy(t.noLeads) { [] } else { leads(x1, x2, y, w) }, t.graphics ?? []),
        styles: t.styles,
        pins: [
            S::pin(1, t.pins?[0] ?? "1", 0, y, "left", t.types?[0]),
            S::pin(2, t.pins?[1] ?? "2", w, y, "right", t.types?[1]),
        ],
    };
    sym
}

// --- two-terminal vertical parts: box 4G x 6G (default), pins at (2G, 0) and (2G, 6G) -----------

fn vtwo(t) {
    let w = t.w ?? 4 * G;
    let h = t.h ?? 6 * G;
    let x = t.x ?? w / 2;
    let y1 = G * 1.5;
    let y2 = h - G * 1.5;
    if t.lead != () {
        y1 = t.lead[0];
        y2 = t.lead[1];
    }
    let leads = [S::line(x, 0, x, y1), S::line(x, y2, x, h)];
    #{
        id: t.id, name: t.name, keywords: t.keywords, prefix: t.prefix, value: t.value,
        description: t.description, data: t.data, label: t.label ?? "right",
        size: [w, h],
        graphics: S::join(if truthy(t.noLeads) { [] } else { leads }, t.graphics ?? []),
        styles: t.styles,
        pins: [
            S::pin(1, t.pins?[0] ?? "1", x, 0, "up", t.types?[0]),
            S::pin(2, t.pins?[1] ?? "2", x, h, "down", t.types?[1]),
        ],
    }
}

// --- drawing pieces ------------------------------------------------------------------------------

// Diode glyph pointing right (anode left): triangle base at x1, tip/bar at x2, half height hh, row y.
// style "iec": outlined triangle crossed by the conductor; "ansi": filled triangle.
fn diode(x1, x2, y, hh, style) {
    let tri = S::poly([x1, y - hh, x2, y, x1, y + hh], true, if style == "ansi" { "solid" } else { "none" });
    let out = [tri];
    if style == "iec" { out.push(S::line(x1, y, x2, y)) }
    out
}

fn bar(x, y, hh) { S::line(x, y - hh, x, y + hh) }

// Short arrows (light) from (x, y) along (dx, dy); n arrows spaced by `gap` perpendicular-ish in x.
fn rays(x, y, dx, dy, n, gap, len) {
    let out = [];
    let len = len ?? 1.6;
    let l = math::sqrt(dx * dx + dy * dy);
    let dx = dx / l;
    let dy = dy / l;
    for i in 0..n {
        let sx = x + i * gap;
        out.push(S::line(sx, y, sx + dx * len, y + dy * len));
        out.push(S::head(sx + dx * len, y + dy * len, dx, dy, 0.7, 0.3));
    }
    out
}

// Diagonal "variable" arrow across a body centred at (cx, cy).
fn varArrow(cx, cy, hw, hh) {
    S::arrow(cx - hw, cy + hh, cx + hw, cy - hh, 0.9)
}

// Diagonal "preset / trimmer" line with a T end.
fn trimLine(cx, cy, hw, hh) {
    let x2 = cx + hw;
    let y2 = cy - hh;
    let dx = 2 * hw;
    let dy = -2 * hh;
    let l = math::sqrt(dx * dx + dy * dy);
    let px = -dy / l * 0.7;
    let py = dx / l * 0.7;
    [S::line(cx - hw, cy + hh, x2, y2), S::line(x2 - px, y2 - py, x2 + px, y2 + py)]
}

// Vertical coil (humps) at x from y1 to y2, n humps bulging right (or left).
fn vcoil(x, y1, y2, n, left) {
    let hgt = (y2 - y1) / n;
    let cmds = [["M", x, y1]];
    for i in 1..=n { cmds.push(["A", hgt / 2, false, !truthy(left), x, y1 + i * hgt]) }
    #{ d: S::pathd(cmds) }
}

// Ground symbols with the connection point at (x, y) (top), drawn downwards.
fn groundIEC(x, y) {
    [S::line(x, y, x, y + 1.6), S::line(x - 1.6, y + 1.6, x + 1.6, y + 1.6), S::line(x - 1.0, y + 2.3, x + 1.0, y + 2.3),
        S::line(x - 0.4, y + 3.0, x + 0.4, y + 3.0)]
}
fn groundANSI(x, y) {
    [S::line(x, y, x, y + 1.6), S::poly([x - 1.6, y + 1.6, x + 1.6, y + 1.6, x, y + 3.2], true)]
}

// Switch contact (blade) from (x1, y) hinged, open towards (x2, y); `nc` = normally closed.
fn blade(x1, x2, y, nc) {
    if truthy(nc) {
        return [S::line(x1, y, x2 + 0.4, y + 1.0), S::line(x2, y, x2, y + 1.3)];
    }
    [S::line(x1, y, x2 - 0.3, y - 1.4)]
}

// Overline above stroke text of `n` characters centred at (x, y) with cap height h.
fn overline(text, x, y, h, align) {
    let unit = h / 6;
    let w = ((text.len() - 1) * 5.6 + 4) * unit;
    let x0 = x - w / 2;
    if align == "l" { x0 = x } else if align == "r" { x0 = x - w }
    S::line(x0, y - h / 2 - 0.35, x0 + w, y - h / 2 - 0.35)
}

// Rectangle block with centred caption (RF / power blocks).
fn block(x, y, w, h, caption, ch) {
    let out = [S::rect(x, y, w, h, "bg")];
    if caption != () && caption != "" { out.push(S::text(caption, x + w / 2, y + h / 2, ch ?? 1.6)) }
    out
}
