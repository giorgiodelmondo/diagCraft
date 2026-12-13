// Parametric symbol generators of the network equipment library.
// Ports are connection points on the edges of the symbol box (2.54 mm grid), numbered by port name.
// Shape data (Hostname, IP, MAC, Model, VLAN, Speed) comes from the library entry; Ports is set here.

private fn int(v, d, lo, hi) {
    let n = math::floor(tonumber(v) ?? d);
    if lo != () && n < lo { n = lo }
    if hi != () && n > hi { n = hi }
    n
}
private fn bool(v) { v == true || v == 1 || v == "1" || v == "true" || v == "yes" }

// rect of size a (along the edge) x d (into the body), touching the edge at (x, y)
private fn edgeRect(x, y, horiz, inward, a, d, inset, fill) {
    let inset = inset ?? 0;
    if horiz {
        let y0 = if inward > 0 { y + inset } else { y - inset - d };
        return S::rect(x - a / 2, y0, a, d, fill);
    }
    let x0 = if inward > 0 { x + inset } else { x - inset - d };
    S::rect(x0, y - a / 2, d, a, fill)
}

// Connector glyph whose outer edge sits at (x, y); side = "t" | "b" | "l" | "r" (edge of the box).
private fn glyph(kind, x, y, side) {
    let inward = if side == "t" || side == "l" { 1 } else { -1 };
    let horiz = side == "t" || side == "b";
    if kind == "rj" {
        return [edgeRect(x, y, horiz, inward, 1.5, 1.2, 0, "bg"), edgeRect(x, y, horiz, inward, 0.6, 0.35, 0.85, "solid")];
    } else if kind == "sfp" {
        return [edgeRect(x, y, horiz, inward, 1.9, 0.9, 0, "bg"), edgeRect(x, y, horiz, inward, 1.3, 0.35, 0.25, ())];
    } else if kind == "qsfp" {
        return [edgeRect(x, y, horiz, inward, 2.2, 1.1, 0, "bg"), edgeRect(x, y, horiz, inward, 1.6, 0.45, 0.3, ())];
    } else if kind == "lc" {
        let cx = x;
        let cy = y;
        if horiz { cy = y + inward * 0.7 } else { cx = x + inward * 0.7 }
        let dx = if horiz { 0.45 } else { 0 };
        let dy = if horiz { 0 } else { 0.45 };
        return [edgeRect(x, y, horiz, inward, 2.0, 1.4, 0, "bg"), S::circle(cx - dx, cy - dy, 0.3), S::circle(cx + dx, cy + dy, 0.3)];
    } else if kind == "pwr" {
        let cx = x;
        let cy = y;
        if horiz { cy = y + inward * 0.8 } else { cx = x + inward * 0.8 }
        let dx = if horiz { 0.4 } else { 0 };
        let dy = if horiz { 0 } else { 0.4 };
        return [edgeRect(x, y, horiz, inward, 1.6, 1.6, 0, "bg"), S::dot(cx - dx, cy - dy, 0.18), S::dot(cx + dx, cy + dy, 0.18)];
    } else if kind == "con" {
        if horiz {
            return [S::poly([x - 0.9, y, x + 0.9, y, x + 0.65, y + inward * 0.9, x - 0.65, y + inward * 0.9], true, "bg")];
        }
        return [S::poly([x, y - 0.9, x, y + 0.9, x + inward * 0.9, y + 0.65, x + inward * 0.9, y - 0.65], true, "bg")];
    }
    []
}

private fn DIRS() { #{ t: "up", b: "down", l: "left", r: "right" } }

// Adds a port at box-edge point (x, y) on `side`; the glyph is drawn at the body edge (bx, by).
// Called on the symbol under construction (#{ g, pins }): sym.port(...).
private fn port(num, name, kind, side, x, y, bx, by, ptype) {
    let bx = bx ?? x;
    let by = by ?? y;
    if math::abs(bx - x) > 1e-6 || math::abs(by - y) > 1e-6 { this.g.push(S::line(x, y, bx, by)) }
    this.g += glyph(kind, bx, by, side);
    this.pins.push(S::pin(num, name, x, y, DIRS()[side], ptype ?? (if kind == "pwr" { "power_in" } else { "bidirectional" })));
}

private fn arrows(cx, cy, s) {
    let out = [];
    let hw = s * 0.42;
    for i in 0..=3 {
        let y = cy - s * 0.36 + i * s * 0.24;
        let x1 = cx - hw;
        let x2 = cx + hw;
        if i % 2 == 1 {
            let t = x1;
            x1 = x2;
            x2 = t;
        }
        out.push(S::line(x1, y, x2, y));
        let d = if x2 > x1 { 1 } else { -1 };
        let l = s * 0.16;
        let w = s * 0.065;
        out.push(S::poly([x2, y, x2 - d * l, y - w, x2 - d * l, y + w], true, "solid"));
    }
    out
}

private fn bolt(cx, cy, s) {
    let u = s / 10;
    S::poly([cx + 1 * u, cy - 5 * u, cx - 2.5 * u, cy + 0.6 * u, cx - 0.2 * u, cy + 0.6 * u, cx - 1 * u, cy + 5 * u, cx + 2.5 * u, cy - 0.8 * u,
        cx + 0.2 * u, cy - 0.8 * u], true, "solid")
}

// Places `count` ports in columns starting at x0 (pitch G): odd ports on the top edge, even ports on the
// bottom edge (like a real switch front panel); the column positions are appended to sym.xs.
// Returns the x after the last column. Called on the symbol under construction: sym.portColumns(...).
private fn portColumns(count, x0, h, prefix, kind, first) {
    let cols = math::ceil(count / 2.0);
    for c in 0..cols { this.xs.push(x0 + c * G) }
    for k in 1..=count {
        let col = math::floor((k - 1) / 2.0);
        let x = x0 + col * G;
        let top = k % 2 == 1;
        let idx = (first ?? 1) + k - 1;
        let num = prefix + idx;
        let name = num;
        if top { this.port(num, name, kind, "t", x, 0, (), (), ()) } else { this.port(num, name, kind, "b", x, h, (), (), ()) }
    }
    x0 + cols * G
}

// Ethernet switch. params: n (copper ports), sfp (SFP uplinks), qsfp (QSFP uplinks), poe (0/1), layer (0/2/3)
// (`switch` is a Rhai keyword: the trailing underscore makes this generator "switch")
fn switch_(p) {
    let n = int(p.n, 24, 0, 96);
    let sfp = int(p.sfp, 4, 0, 64);
    let qsfp = int(p.qsfp, 0, 0, 36);
    let poe = bool(p.poe);
    let layer = int(p.layer, 2, 0, 3);
    if n + sfp + qsfp == 0 { n = 1 }
    let h = 4 * G;
    let x0 = 6 * G;
    let cols = math::ceil(n / 2.0) + math::ceil(sfp / 2.0) + math::ceil(qsfp / 2.0);
    let groups = (if n > 0 { 1 } else { 0 }) + (if sfp > 0 { 1 } else { 0 }) + (if qsfp > 0 { 1 } else { 0 });
    let w = x0 + (cols + groups) * G;
    let s = #{ g: [S::rect(0, 0, w, h, "bg"), S::rect(1.0 * G, 0.7 * G, 2.6 * G, 2.6 * G)], pins: [], xs: [] };
    s.g += arrows(2.3 * G, 2 * G, 2.2 * G);
    if layer == 3 { s.g.push(S::text("L3", 4.8 * G, 1.4 * G, 1.1)) }
    else if layer == 2 { s.g.push(S::text("L2", 4.8 * G, 1.4 * G, 1.1)) }
    if poe {
        s.g.push(bolt(4.8 * G, 2.75 * G, 1.6 * G));
    }
    s.port("console", "console", "con", "l", 0, 1 * G, (), (), ());
    if layer > 0 { s.port("mgmt", "mgmt", "rj", "l", 0, 2 * G, (), (), ()) }
    s.port("power", "power", "pwr", "l", 0, 3 * G, (), (), ());
    let x = x0 + G;
    if n > 0 {
        x = s.portColumns(n, x, h, "eth", "rj", 1);
        if sfp + qsfp > 0 { s.g.push(S::line(x, 0.9 * G, x, h - 0.9 * G)) }
        x += G;
    }
    if sfp > 0 {
        x = s.portColumns(sfp, x, h, "sfp", "sfp", 1);
        if qsfp > 0 { s.g.push(S::line(x, 0.9 * G, x, h - 0.9 * G)) }
        x += G;
    }
    if qsfp > 0 { x = s.portColumns(qsfp, x, h, "qsfp", "qsfp", 1) }
    // status LEDs between the port rows
    for lx in s.xs { s.g.push(S::circle(lx, 2 * G, 0.18)) }
    #{ size: [w, h], graphics: s.g, pins: s.pins, data: #{ Ports: n + sfp + qsfp } }
}

// 19" rack with u units (1 unit = one grid step). Connection points U1..Un (U1 at the bottom) on the
// right edge mark the positions; PDU feeds A/B on top. params: u
fn rack(p) {
    let u = int(p.u, 42, 4, 60);
    let w = 10 * G;
    let h = (u + 2) * G;
    let g = [S::rect(0, 0, w, h, "bg"), S::rect(0.6 * G, 0.5 * G, w - 1.2 * G, (u + 1) * G), S::line(1.8 * G, 0.5 * G, 1.8 * G, (u + 1.5) * G),
        S::line(w - 1.8 * G, 0.5 * G, w - 1.8 * G, (u + 1.5) * G), S::rect(0.8 * G, h - 0.5 * G, 1.2 * G, 0.5 * G, "bg"),
        S::rect(w - 2 * G, h - 0.5 * G, 1.2 * G, 0.5 * G, "bg")];
    let pins = [];
    for k in 1..=u {
        let y = (u + 1 - k) * G; // unit k centre (U1 at the bottom)
        // unit boundaries as short rail ticks, unit number on the left rail
        g.push(S::line(1.8 * G, y + 0.5 * G, 2.2 * G, y + 0.5 * G));
        g.push(S::line(w - 2.2 * G, y + 0.5 * G, w - 1.8 * G, y + 0.5 * G));
        g.push(S::text(tostring(k), 1.2 * G, y, 0.75));
        pins.push(S::pin("U" + k, "U" + k, w, y, "right", "passive"));
    }
    g.push(S::line(2.2 * G, (u + 0.5 + 0.5) * G, w - 2.2 * G, (u + 0.5 + 0.5) * G));
    pins.push(S::pin("pdu_a", "PDU A", 3 * G, 0, "up", "power_in"));
    pins.push(S::pin("pdu_b", "PDU B", 7 * G, 0, "up", "power_in"));
    #{ size: [w, h], graphics: g, pins: pins, data: #{ Ports: 0 }, label: "below" }
}

private fn panel(p, kind, prefix, title) {
    let n = int(p.n, 24, 2, 96);
    if n % 2 == 1 { n += 1 }
    let h = 3 * G;
    let x0 = 3 * G;
    let cols = n / 2;
    let w = x0 + (cols + 2) * G;
    let s = #{ g: [S::rect(0, 0, w, h, "bg"), S::line(0.9 * G, 0, 0.9 * G, h), S::line(w - 0.9 * G, 0, w - 0.9 * G, h),
        S::circle(0.45 * G, 1.5 * G, 0.22), S::circle(w - 0.45 * G, 1.5 * G, 0.22), S::text(title, 2 * G, 1.5 * G, 0.75)], pins: [], xs: [] };
    s.portColumns(n, x0 + G, h, prefix, kind, 1);
    for c in range(6, cols, 6) {
        let x = x0 + G + (c - 0.5) * G;
        s.g.push(S::line(x, 1.1 * G, x, 1.9 * G));
    }
    #{ size: [w, h], graphics: s.g, pins: s.pins, data: #{ Ports: n } }
}

// Copper patch panel. params: n (ports; odd ports on top, even ports on the bottom edge)
fn patch_panel(p) { panel(p, "rj", "port", "PP") }
// Fiber patch panel with duplex LC adapters. params: n
fn fiber_panel(p) { panel(p, "lc", "fiber", "LC") }

// Rack PDU: inlet on the left, n outlets along the bottom, network management on top. params: n
fn pdu(p) {
    let n = int(p.n, 8, 1, 48);
    let h = 3 * G;
    let w = (n + 6) * G;
    let s = #{ g: [S::rect(0, 0, w, h, "bg"), S::rect(1.4 * G, 0.7 * G, 2.6 * G, 1.2 * G), S::text("PDU", 2.7 * G, 1.3 * G, 0.8)], pins: [] };
    s.port("ac_in", "AC IN", "pwr", "l", 0, 2 * G, (), (), "power_in");
    s.port("mgmt", "mgmt", "rj", "t", 2 * G, 0, (), (), ());
    for k in 1..=n { s.port("out" + k, "OUT " + k, "pwr", "b", (4 + k) * G, h, (), (), "power_out") }
    #{ size: [w, h], graphics: s.g, pins: s.pins, data: #{ Ports: 1 } }
}

// DIN-rail industrial Ethernet switch: copper ports along the bottom, SFP and power on top.
// params: n (copper ports), sfp
fn din_switch(p) {
    let n = int(p.n, 8, 1, 24);
    let sfp = int(p.sfp, 0, 0, 4);
    let w = math::max(6, n + 2, sfp + 4) * G;
    let h = 8 * G;
    let s = #{ g: [S::rect(0.4 * G, 0, w - 0.4 * G, h, "bg"), S::rect(0, 2 * G, 0.4 * G, 4 * G, "bg"), S::rect(1.2 * G, 1.4 * G, 2.4 * G, 2.4 * G)], pins: [] };
    s.g += arrows(2.4 * G, 2.6 * G, 2 * G);
    s.g.push(S::text("IND", (w + 3.6 * G) / 2, 2.6 * G, 0.9));
    let off = math::floor((w / G - n - 1) / 2 + 0.5);
    for i in 1..=n { s.g.push(S::circle((off + i) * G, h - 1.9 * G, 0.18)) }
    for i in 0..=2 { s.g.push(S::line(1.2 * G, (4.4 + i * 0.5) * G, w - 1 * G, (4.4 + i * 0.5) * G)) }
    for k in 1..=n { s.port("eth" + k, "eth" + k, "rj", "b", (off + k) * G, h, (), (), ()) }
    s.port("power", "power (24 V DC)", "pwr", "t", 1 * G, 0, (), (), ());
    for k in 1..=sfp { s.port("sfp" + k, "sfp" + k, "sfp", "t", (2 + k) * G, 0, (), (), ()) }
    #{ size: [w, h], graphics: s.g, pins: s.pins, data: #{ Ports: n + sfp }, label: "right" }
}
