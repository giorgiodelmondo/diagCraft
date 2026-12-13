// Parametric symbol generators of the electronics library (PLAN.md §7.1).
// Each public function receives the parameter map (values may be strings from the UI) and returns a
// symbol map in the library JSON format; S provides the drawing helpers, G is the pin grid.

private fn int(v, d, lo, hi) {
    let n = math::floor(tonumber(v) ?? d);
    if lo != () && n < lo { n = lo }
    if hi != () && n > hi { n = hi }
    n
}

// One "num:name:type" entry of a pin table, or () (Lua: entry:match("^%s*([^:]+):?([^:]*):?([^:]*)%s*$");
// the greedy captures keep trailing whitespace).
private fn table_entry(entry) {
    let ws = " \t\r\n\x0C\x0B";
    let k = 0;
    while k < entry.len() && ws.contains(entry[k]) { k += 1 }
    // the first capture needs one character: give back one blank if nothing else is left
    if k > 0 && (k == entry.len() || entry[k] == ':') { k -= 1 }
    let parts = entry.sub_string(k).split(":");
    if parts.len() > 3 || parts[0] == "" { return () }
    while parts.len() < 3 { parts.push("") }
    let num = parts[0];
    let name = parts[1];
    let typ = parts[2];
    [num, if name != "" { name } else { num }, if typ != "" { typ } else { "passive" }]
}

// Generic IC box. params: pins = n (DIP numbering: 1..n/2 down the left, n/2+1..n up the right),
// table = "1:VCC:power_in;2:IN:input;..." (optional pin table: first half left, second half right,
// both read top to bottom).
fn ic_box(p) {
    let tbl = if p.table != () { tostring(p.table) } else { "" };
    if tbl != "" {
        let entries = [];
        for line in tbl.split("\n") {
            for entry in line.split(";") {
                if entry == "" { continue }
                let e = table_entry(entry);
                if e != () { entries.push(e) }
            }
        }
        let left = [];
        let right = [];
        let half = math::ceil(entries.len() / 2.0);
        for (e, i) in entries {
            if i + 1 <= half { left.push(e) } else { right.push(e) }
        }
        return S::icbox(#{ left: left, right: right });
    }
    let n = int(p.pins, 8, 2, 200);
    if n % 2 == 1 { n += 1 }
    let left = [];
    let right = [];
    for i in 1..=n / 2 { left.push([i, "", "passive"]) }
    for i in range(n, n / 2, -1) { right.push([i, "", "passive"]) }
    let sym = S::icbox(#{ left: left, right: right });
    // pin numbers above the pin lines, a notch marking pin 1
    for pin in sym.pins {
        let x = pin.at[0];
        let y = pin.at[1];
        if pin.dir == "left" {
            sym.graphics.push(S::text(pin.number, 0.5 * G, y - 0.8, 1.0));
        } else {
            sym.graphics.push(S::text(pin.number, x - 0.5 * G, y - 0.8, 1.0));
        }
    }
    let w = sym.size[0];
    sym.graphics.push(S::arc(w / 2 - 0.9, 0, 0.9, false, false, w / 2 + 0.9, 0));
    sym
}

// Pin header / connector. params: rows = 1|2, pins = total count
fn header(p) {
    let rows = int(p.rows, 1, 1, 2);
    let n = int(p.pins, 4, 1, 100);
    let per = if rows == 2 { math::ceil(n / 2.0) } else { n };
    let h = (per + 1) * G;
    let g = [];
    let pins = [];
    if rows == 1 {
        g.push(S::rect(G, 0.5 * G, 1.2 * G, per * G, "bg"));
        for i in 1..=per {
            let y = i * G;
            g.push(S::line(0, y, G, y));
            g.push(S::rect(1.2 * G, y - 0.2 * G, 0.6 * G, 0.4 * G, "solid"));
            pins.push(S::pin(i, "Pin_" + i, 0, y, "left"));
        }
        return #{ size: [3 * G, h], graphics: g, pins: pins };
    }
    g.push(S::rect(G, 0.5 * G, 2 * G, per * G, "bg"));
    for i in 1..=per {
        let y = i * G;
        g.push(S::line(0, y, G, y));
        g.push(S::line(3 * G, y, 4 * G, y));
        g.push(S::rect(1.2 * G, y - 0.2 * G, 0.6 * G, 0.4 * G, "solid"));
        g.push(S::rect(2.2 * G, y - 0.2 * G, 0.6 * G, 0.4 * G, "solid"));
        pins.push(S::pin(2 * i - 1, "Pin_" + (2 * i - 1), 0, y, "left"));
        if 2 * i <= n { pins.push(S::pin(2 * i, "Pin_" + (2 * i), 4 * G, y, "right")) }
    }
    #{ size: [4 * G, h], graphics: g, pins: pins }
}

// Screw terminal. params: pins
fn terminal(p) {
    let n = int(p.pins, 2, 1, 48);
    let g = [S::rect(G, 0.5 * G, 1.6 * G, n * G, "bg")];
    let pins = [];
    for i in 1..=n {
        let y = i * G;
        g.push(S::line(0, y, 1.4 * G, y));
        g.push(S::circle(1.8 * G, y, 0.4 * G));
        g.push(S::line(1.5 * G, y + 0.3 * G, 2.1 * G, y - 0.3 * G));
        pins.push(S::pin(i, "Pin_" + i, 0, y, "left"));
    }
    #{ size: [3 * G, (n + 1) * G], graphics: g, pins: pins }
}

// Rotary / multi-way switch SPnT. params: n
fn spnt(p) {
    let n = int(p.n, 4, 2, 16);
    let h = 2 * n * G;
    let cy = n * G;
    let g = [S::line(0, cy, G, cy), S::circle(G, cy, 0.3, "bg")];
    let pins = [S::pin("C", "C", 0, cy, "left")];
    for k in 1..=n {
        let y = (2 * k - 1) * G;
        g.push(S::line(3 * G, y, 4 * G, y));
        g.push(S::circle(3 * G, y, 0.3, "bg"));
        pins.push(S::pin(k, tostring(k), 4 * G, y, "right"));
    }
    g.push(S::line(G + 0.3, cy, 3 * G - 0.4, G + 0.2));
    #{ size: [4 * G, h], graphics: g, pins: pins }
}

// DIP switch. params: n
fn dipswitch(p) {
    let n = int(p.n, 4, 1, 16);
    let g = [S::rect(G, 0.5 * G, 4 * G, n * G, "bg")];
    let pins = [];
    for i in 1..=n {
        let y = i * G;
        g.push(S::line(0, y, 1.7 * G, y));
        g.push(S::line(4.3 * G, y, 6 * G, y));
        g.push(S::line(1.8 * G, y - 0.05 * G, 4.1 * G, y - 0.35 * G));
        g.push(S::circle(1.7 * G, y, 0.25, "bg"));
        g.push(S::circle(4.3 * G, y, 0.25, "bg"));
        pins.push(S::pin(i, tostring(i), 0, y, "left"));
        pins.push(S::pin(2 * n + 1 - i, tostring(2 * n + 1 - i), 6 * G, y, "right"));
    }
    #{ size: [6 * G, (n + 1) * G], graphics: g, pins: pins }
}

// Bussed resistor network (SIP): pin 1 common. params: n
fn resnet(p) {
    let n = int(p.n, 4, 1, 16);
    let w = (2 * n + 2) * G;
    let h = 5 * G;
    let g = [];
    let iec = [];
    let ansi = [];
    let pins = [S::pin(1, "COM", G, h, "down")];
    g.push(S::line(G, G, (1 + 2 * n) * G, G));
    g.push(S::line(G, G, G, h));
    for k in 1..=n {
        let x = (1 + 2 * k) * G;
        g.push(S::line(x, G, x, 1.5 * G));
        g.push(S::line(x, 3.5 * G, x, h));
        if k < n { g.push(S::dot(x, G, 0.35)) }
        iec.push(S::rect(x - 0.35 * G, 1.5 * G, 0.7 * G, 2 * G, "bg"));
        ansi.push(S::map([S::zigzag(1.5 * G, 3.5 * G, x, 3, 0.35 * G)], |a, b| [b, a], true)[0]);
        pins.push(S::pin(k + 1, "R" + k, x, h, "down"));
    }
    #{ size: [w, h], graphics: g, styles: #{ iec: iec, ansi: ansi }, pins: pins }
}
