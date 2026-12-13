// gear.rhai — shared building blocks for the equipment libraries (network, instruments).
// Imported by the library scripts (`import "gear" as K;`); S (symbol helpers) and G are available.
//
// Equipment symbols are drawn as monochrome line art. Connection points ("ports") sit on the edges of
// the symbol box, on the 2.54 mm grid; a small connector glyph is drawn where the port meets the body.
// When the body is smaller than the box, a short lead joins the body edge to the port.
// Port pins are numbered by their port name (eth0, sfp1, wan, CH1, RF_IN, ...), so connection points
// are addressable by name (P<number>).
//
// Port specs are arrays [num, side, pos, kind?, name?, type?] whose last element may be a map of
// named options (#{ name, type, edge, label, ldist, lh }); see `opt` / `pos`.

import "common" as C;

// Inward normal of body side `side` (b/t/l/r).
fn NORMAL(side) {
    switch side { "b" => [0, -1], "t" => [0, 1], "l" => [1, 0], "r" => [-1, 0], _ => () }
}
fn DIR(side) {
    switch side { "b" => "down", "t" => "up", "l" => "left", "r" => "right", _ => () }
}

// Positional element i (0-based) of a port spec, () when absent (or the options map).
fn pos(p, i) {
    let v = p.get(i);
    if type_of(v) == "map" { () } else { v }
}

// Named option `key` of a port spec (the trailing map), () when absent.
fn opt(p, key) {
    if p.len() > 0 && type_of(p[-1]) == "map" { p[-1][key] } else { () }
}

// rect of size a (along the edge) x d (into the body), touching the edge at (x, y) of side `side`
private fn edgeRect(x, y, side, a, d, inset, fill) {
    let n = NORMAL(side);
    let inset = inset ?? 0;
    if side == "b" || side == "t" {
        let y0 = if n[1] < 0 { y - inset - d } else { y + inset };
        return S::rect(x - a / 2, y0, a, d, fill);
    }
    let x0 = if n[0] < 0 { x - inset - d } else { x + inset };
    S::rect(x0, y - a / 2, d, a, fill)
}

// Connector glyph of `kind` whose outer edge sits at (x, y) on body side `side` (b/t/l/r).
// kinds: rj (RJ45), sfp (SFP cage), lc (duplex LC fiber), qsfp, pwr (IEC inlet), con (console / DB9),
// usb, bnc (coax BNC), n (N / SMA coax), sma, banana (4 mm jack), gpib, probe (probe socket), none.
fn glyph(kind, x, y, side) {
    let n = NORMAL(side);
    let nx = n[0];
    let ny = n[1];
    let horiz = side == "b" || side == "t"; // edge runs horizontally
    // point at distance t into the body: [x + nx * t, y + ny * t]
    if kind == "rj" {
        return [edgeRect(x, y, side, 1.5, 1.2, 0, "bg"), edgeRect(x, y, side, 0.6, 0.35, 1.2 - 0.35, "solid")];
    } else if kind == "sfp" {
        return [edgeRect(x, y, side, 1.9, 0.9, 0, "bg"), edgeRect(x, y, side, 1.3, 0.35, 0.25, ())];
    } else if kind == "qsfp" {
        return [edgeRect(x, y, side, 2.2, 1.1, 0, "bg"), edgeRect(x, y, side, 1.6, 0.45, 0.3, ())];
    } else if kind == "lc" {
        let cx = x + nx * 0.7;
        let cy = y + ny * 0.7;
        if horiz {
            return [edgeRect(x, y, side, 2.0, 1.4, 0, "bg"), S::circle(cx - 0.45, cy, 0.3), S::circle(cx + 0.45, cy, 0.3)];
        }
        return [edgeRect(x, y, side, 2.0, 1.4, 0, "bg"), S::circle(cx, cy - 0.45, 0.3), S::circle(cx, cy + 0.45, 0.3)];
    } else if kind == "pwr" {
        let cx = x + nx * 0.8;
        let cy = y + ny * 0.8;
        let dx = if horiz { 0.4 } else { 0 };
        let dy = if horiz { 0 } else { 0.4 };
        return [edgeRect(x, y, side, 1.6, 1.6, 0, "bg"), S::dot(cx - dx, cy - dy, 0.18), S::dot(cx + dx, cy + dy, 0.18)];
    } else if kind == "con" {
        if horiz {
            let s = if ny < 0 { -1 } else { 1 };
            return [S::poly([x - 0.9, y, x + 0.9, y, x + 0.65, y + s * 0.9, x - 0.65, y + s * 0.9], true, "bg")];
        }
        let s = if nx < 0 { -1 } else { 1 };
        return [S::poly([x, y - 0.9, x, y + 0.9, x + s * 0.9, y + 0.65, x + s * 0.9, y - 0.65], true, "bg")];
    } else if kind == "usb" {
        return [edgeRect(x, y, side, 1.3, 0.6, 0, "bg"), edgeRect(x, y, side, 0.8, 0.2, 0.1, "solid")];
    } else if kind == "gpib" {
        if horiz {
            let s = if ny < 0 { -1 } else { 1 };
            return [S::poly([x - 1.1, y, x + 1.1, y, x + 0.8, y + s * 0.8, x - 0.8, y + s * 0.8], true, "bg"),
                S::line(x - 0.6, y + s * 0.4, x + 0.6, y + s * 0.4)];
        }
        let s = if nx < 0 { -1 } else { 1 };
        return [S::poly([x, y - 1.1, x, y + 1.1, x + s * 0.8, y + 0.8, x + s * 0.8, y - 0.8], true, "bg")];
    } else if kind == "bnc" {
        let cx = x + nx * 0.85;
        let cy = y + ny * 0.85;
        return [S::circle(cx, cy, 0.75, "bg"), S::circle(cx, cy, 0.4), S::dot(cx, cy, 0.12)];
    } else if kind == "n" {
        let cx = x + nx * 0.95;
        let cy = y + ny * 0.95;
        return [S::circle(cx, cy, 0.85, "bg"), S::circle(cx, cy, 0.55), S::circle(cx, cy, 0.22)];
    } else if kind == "sma" {
        let cx = x + nx * 0.7;
        let cy = y + ny * 0.7;
        let r = 0.65;
        let pts = [];
        for i in 0..=5 {
            pts.push(cx + r * math::cos(math::pi / 6 + i * math::pi / 3));
            pts.push(cy + r * math::sin(math::pi / 6 + i * math::pi / 3));
        }
        return [S::poly(pts, true, "bg"), S::circle(cx, cy, 0.3), S::dot(cx, cy, 0.1)];
    } else if kind == "banana" {
        let cx = x + nx * 0.75;
        let cy = y + ny * 0.75;
        return [S::circle(cx, cy, 0.6, "bg"), S::dot(cx, cy, 0.28)];
    } else if kind == "probe" {
        let cx = x + nx * 0.85;
        let cy = y + ny * 0.85;
        return [S::circle(cx, cy, 0.75, "bg"), S::circle(cx, cy, 0.45), S::line(cx - 0.45, cy, cx + 0.45, cy)];
    }
    []
}

// Default glyph for a port name.
fn kindFor(num) {
    let n = tostring(num).to_lower();
    if n.starts_with("sfp") || n.starts_with("xfp") || n.starts_with("uplink") { return "sfp" }
    if n.starts_with("qsfp") { return "qsfp" }
    if n.starts_with("fib") || n.starts_with("lc") || n.starts_with("pon") || n.starts_with("opt") { return "lc" }
    if n.starts_with("power") || n.starts_with("pwr") || n.starts_with("ac") || n.starts_with("dc") { return "pwr" }
    if n.starts_with("console") || n.starts_with("serial") || n.starts_with("com") || n.starts_with("rs") { return "con" }
    if n.starts_with("usb") { return "usb" }
    if n.starts_with("gpib") { return "gpib" }
    if n.starts_with("wlan") || n.starts_with("ant") || n.starts_with("air") { return "none" }
    "rj"
}

// Port pin. p = [num, side ("b"/"t"/"l"/"r"), pos (mm along the edge), kind?, #{ name?, type? }]
// Returns [pin, x, y]: the pin and the point where it sits on the box edge.
fn portPin(p, w, h) {
    let side = p[1];
    let along = p[2];
    let x = w;
    let y = along;
    if side == "b" {
        x = along;
        y = h;
    } else if side == "t" {
        x = along;
        y = 0;
    } else if side == "l" {
        x = 0;
        y = along;
    }
    let ptype = opt(p, "type");
    if !C::truthy(ptype) {
        let k = pos(p, 3) ?? kindFor(p[0]);
        ptype = if k == "pwr" { "power_in" } else { "bidirectional" };
    }
    [S::pin(p[0], opt(p, "name") ?? p[0], x, y, DIR(side), ptype), x, y]
}

// Builds an equipment symbol.
// t: id, name, prefix, value, keywords, description, data, label, w, h (mm),
//    body = [x, y, w, h] (mm; default: the full box), frame = false (no body rectangle),
//    art = list of items drawn after the frame, ports = list of port specs (see portPin),
//    after = items drawn on top of the glyphs
fn device(t) {
    let w = t.w;
    let h = t.h;
    let b = t.body ?? [0, 0, w, h];
    let g = [];
    if t.frame != false { g.push(S::rect(b[0], b[1], b[2], b[3], "bg")) }
    g += S::join(t.art ?? []);
    let pins = [];
    for p in t.ports ?? [] {
        let r = portPin(p, w, h);
        pins.push(r[0]);
        let x = r[1];
        let y = r[2];
        // body edge point along the inward normal
        let side = p[1];
        let ex = x;
        let ey = y;
        if side == "b" { ey = b[1] + b[3] }
        else if side == "t" { ey = b[1] }
        else if side == "l" { ex = b[0] }
        else { ex = b[0] + b[2] }
        let edge = opt(p, "edge");
        if C::truthy(edge) { // explicit body edge for irregular bodies
            if side == "b" || side == "t" { ey = edge } else { ex = edge }
        }
        if math::abs(ex - x) > 1e-6 || math::abs(ey - y) > 1e-6 { g.push(S::line(x, y, ex, ey)) }
        let kind = pos(p, 3) ?? kindFor(p[0]);
        g += glyph(kind, ex, ey, side);
        let label = opt(p, "label");
        if C::truthy(label) {
            let d = opt(p, "ldist") ?? 2.4;
            let n = NORMAL(side);
            g.push(S::text(label, ex + n[0] * d, ey + n[1] * d, opt(p, "lh") ?? 0.8));
        }
    }
    g += S::join(t.after ?? []);
    #{ id: t.id, name: t.name, prefix: t.prefix, value: t.value, keywords: t.keywords, description: t.description,
        data: t.data, label: t.label ?? "below", size: [w, h], graphics: g, pins: pins }
}

// Evenly spreads n ports on the grid along [a, b] (mm, inclusive range), centred. Returns positions.
fn spread(n, a, b, step) {
    let step = step ?? G;
    let span = (n - 1) * step;
    let mid = (a + b) / 2.0;
    let start = math::floor((mid - span / 2) / G + 0.5) * G;
    let out = [];
    for i in 0..n { out.push(start + i * step) }
    out
}

// --- art primitives --------------------------------------------------------------------------------

// Rounded rectangle (corner radius r).
fn rrect(x, y, w, h, r, fill) {
    S::path(fill, ["M", x + r, y], ["L", x + w - r, y], ["A", r, false, true, x + w, y + r], ["L", x + w, y + h - r],
        ["A", r, false, true, x + w - r, y + h], ["L", x + r, y + h], ["A", r, false, true, x, y + h - r], ["L", x, y + r],
        ["A", r, false, true, x + r, y], ["Z"])
}

// Ellipse centred at (cx, cy) with radii rx, ry.
fn ellipse(cx, cy, rx, ry, fill) {
    S::path(fill, ["M", cx - rx, cy], ["A", [rx, ry], false, true, cx + rx, cy], ["A", [rx, ry], false, true, cx - rx, cy], ["Z"])
}

// Cloud outline inside (x, y, w, h).
fn cloud(x, y, w, h, fill) {
    // P(u, v) = [x + u * w, y + v * h]
    let x0 = x + 0.16 * w;
    let y0 = y + 0.86 * h;
    let x1 = x + 0.10 * w;
    let y1 = y + 0.50 * h;
    let x2 = x + 0.30 * w;
    let y2 = y + 0.24 * h;
    let x3 = x + 0.62 * w;
    let y3 = y + 0.14 * h;
    let x4 = x + 0.88 * w;
    let y4 = y + 0.40 * h;
    let x5 = x + 0.86 * w;
    let y5 = y + 0.86 * h;
    let r1 = 0.19 * h;
    let r2 = 0.2 * h;
    let r3 = 0.27 * h;
    let r4 = 0.24 * h;
    let r5 = 0.25 * h;
    S::path(fill, ["M", x0, y0], ["A", r1 * 1.05, false, true, x1, y1], ["A", r2 * 1.1, false, true, x2, y2],
        ["A", r3 * 1.2, false, true, x3, y3], ["A", r4 * 1.15, false, true, x4, y4], ["A", r5 * 1.0, false, true, x5, y5], ["Z"])
}

// Globe (circle, equator, latitude lines, meridian ellipse).
fn globe(cx, cy, r) {
    [S::circle(cx, cy, r, "bg"), S::line(cx - r, cy, cx + r, cy), ellipse(cx, cy, r * 0.45, r, ()),
        S::line(cx, cy - r, cx, cy + r), S::line(cx - r * 0.87, cy - r * 0.5, cx + r * 0.87, cy - r * 0.5),
        S::line(cx - r * 0.87, cy + r * 0.5, cx + r * 0.87, cy + r * 0.5)]
}

// Switch icon: 4 horizontal arrows, alternating directions, centred at (cx, cy), size s.
fn switchArrows(cx, cy, s) {
    let out = [];
    let hw = s * 0.42;
    for i in 0..=3 {
        let y = cy - s * 0.36 + i * s * 0.24;
        if i % 2 == 0 {
            out.push(S::arrow(cx - hw, y, cx + hw, y, s * 0.16));
        } else {
            out.push(S::arrow(cx + hw, y, cx - hw, y, s * 0.16));
        }
    }
    out
}

// Router icon: 4 diagonal arrows (two inwards, two outwards) centred at (cx, cy), size s.
fn routerArrows(cx, cy, s) {
    let a = s * 0.12;
    let b = s * 0.45;
    let hl = s * 0.17;
    [S::arrow(cx - b, cy - b, cx - a, cy - a, hl), S::arrow(cx + b, cy + b, cx + a, cy + a, hl),
        S::arrow(cx + a, cy - a, cx + b, cy - b, hl), S::arrow(cx - a, cy + a, cx - b, cy + b, hl)]
}

// Brick wall inside (x, y, w, h) with `rows` courses.
fn bricks(x, y, w, h, rows, cols) {
    let rows = rows ?? 4;
    let cols = cols ?? 3;
    let out = [S::rect(x, y, w, h, "bg")];
    let rh = h / rows;
    let bw = w / cols;
    for r in 1..rows { out.push(S::line(x, y + r * rh, x + w, y + r * rh)) }
    for r in 0..rows {
        let off = if r % 2 == 1 { bw / 2 } else { 0 };
        for c in 0..=cols {
            let xx = x + off + c * bw;
            if xx > x + 0.05 && xx < x + w - 0.05 { out.push(S::line(xx, y + r * rh, xx, y + (r + 1) * rh)) }
        }
    }
    out
}

// Wi-Fi waves: n arcs opening upwards above (cx, cy), base radius r0, pitch dr; plus a dot.
fn wifi(cx, cy, r0, dr, n, span) {
    let span = span ?? 45;
    let out = [S::dot(cx, cy, r0 * 0.35)];
    let a = math::rad(span);
    for i in 1..=n {
        let r = r0 + (i - 1) * dr + r0 * 0.4;
        out.push(S::arc(cx - r * math::sin(a), cy - r * math::cos(a), r, false, true, cx + r * math::sin(a), cy - r * math::cos(a)));
    }
    out
}

// Radio waves to the left and right of (cx, cy) (broadcast from a mast).
fn radiate(cx, cy, r0, dr, n, side) {
    let out = [];
    let a = math::rad(40);
    for i in 1..=n {
        let r = r0 + (i - 1) * dr;
        out.push(S::arc(cx + r * math::cos(a), cy - r * math::sin(a), r, false, true, cx + r * math::cos(a), cy + r * math::sin(a)));
        if side != "r" {
            out.push(S::arc(cx - r * math::cos(a), cy + r * math::sin(a), r, false, true, cx - r * math::cos(a), cy - r * math::sin(a)));
        }
    }
    out
}

// Padlock centred at (cx, cy), body width s.
fn lock(cx, cy, s) {
    let bw = s;
    let bh = s * 0.75;
    let r = s * 0.3;
    [S::path((), ["M", cx - r, cy], ["L", cx - r, cy - r * 0.6], ["A", r, false, true, cx + r, cy - r * 0.6], ["L", cx + r, cy]),
        S::rect(cx - bw / 2, cy, bw, bh, "bg"), S::dot(cx, cy + bh * 0.42, s * 0.1), S::line(cx, cy + bh * 0.42, cx, cy + bh * 0.72)]
}

// Clock face.
fn clock(cx, cy, r, fill) {
    let out = [S::circle(cx, cy, r, fill ?? "bg"), S::line(cx, cy, cx, cy - r * 0.7), S::line(cx, cy, cx + r * 0.5, cy + r * 0.2), S::dot(cx, cy, r * 0.08)];
    for i in 0..=11 {
        let a = i * math::pi / 6;
        let r1 = if i % 3 == 0 { r * 0.78 } else { r * 0.86 };
        out.push(S::line(cx + r1 * math::sin(a), cy - r1 * math::cos(a), cx + r * 0.95 * math::sin(a), cy - r * 0.95 * math::cos(a)));
    }
    out
}

// Lightning bolt centred at (cx, cy), height s.
fn bolt(cx, cy, s, fill) {
    let u = s / 10;
    S::poly([cx + 1 * u, cy - 5 * u, cx - 2.5 * u, cy + 0.6 * u, cx - 0.2 * u, cy + 0.6 * u, cx - 1 * u, cy + 5 * u, cx + 2.5 * u, cy - 0.8 * u,
        cx + 0.2 * u, cy - 0.8 * u], true, fill ?? "solid")
}

// Disk cylinder (database / storage) inside (x, y, w, h).
fn cylinder(x, y, w, h, fill) {
    let ry = math::min(h * 0.15, w * 0.22);
    let rx = w / 2;
    [S::path(fill ?? "bg", ["M", x, y + ry], ["A", [rx, ry], false, true, x + w, y + ry], ["L", x + w, y + h - ry],
        ["A", [rx, ry], false, true, x, y + h - ry], ["Z"]),
        S::path((), ["M", x, y + ry], ["A", [rx, ry], false, false, x + w, y + ry])]
}

// Monitor (screen + stand) inside (x, y, w, h).
fn monitor(x, y, w, h) {
    let sh = h * 0.78;
    [rrect(x, y, w, sh, 0.4, "bg"), S::rect(x + 0.5, y + 0.5, w - 1.0, sh - 1.3),
        S::poly([x + w / 2 - w * 0.08, y + sh, x + w / 2 - w * 0.12, y + h - 0.35, x + w / 2 + w * 0.12, y + h - 0.35, x + w / 2 + w * 0.08, y + sh]),
        S::line(x + w / 2 - w * 0.22, y + h, x + w / 2 + w * 0.22, y + h), S::line(x + w / 2 - w * 0.22, y + h - 0.35, x + w / 2 + w * 0.22, y + h - 0.35)]
}

// Rack-mount front panel (ears with screw holes) at (x, y, w, h).
fn rackPanel(x, y, w, h, ear) {
    let ear = ear ?? 1.0;
    let out = [S::rect(x, y, w, h, "bg"), S::line(x + ear, y, x + ear, y + h), S::line(x + w - ear, y, x + w - ear, y + h)];
    out.push(S::circle(x + ear / 2, y + h / 2, 0.22));
    out.push(S::circle(x + w - ear / 2, y + h / 2, 0.22));
    out
}

// Row of status LEDs from (x, y) spaced by `gap`.
fn leds(x, y, n, gap, r) {
    let out = [];
    for i in 0..n { out.push(S::circle(x + i * (gap ?? 0.8), y, r ?? 0.2)) }
    out
}

// Vent slots: n short vertical lines in (x, y, w, h).
fn vents(x, y, w, h, n) {
    let out = [];
    for i in 0..n {
        let xx = x + (i + 0.5) * w / n;
        out.push(S::line(xx, y, xx, y + h));
    }
    out
}

// Antenna (whip with a ball) from (x, y) upwards with length l.
fn whip(x, y, l) {
    [S::line(x, y, x, y - l), S::dot(x, y - l, 0.3)]
}
