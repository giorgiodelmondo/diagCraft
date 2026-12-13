// Parametric symbol generators of the test & measurement library.
// Same conventions as libs/_src/instruments.rhai: front-panel ports on the bottom edge, rear-panel I/O
// (10 MHz reference, trigger, LAN, USB, GPIB) on the top edge inside a "rear" strip, 2.54 mm grid.

private fn int(v, d, lo, hi) {
    let n = math::floor(tonumber(v) ?? d);
    if lo != () && n < lo { n = lo }
    if hi != () && n > hi { n = hi }
    n
}

private fn rrect(x, y, w, h, r, fill) {
    S::path(fill, ["M", x + r, y], ["L", x + w - r, y], ["A", r, false, true, x + w, y + r], ["L", x + w, y + h - r],
        ["A", r, false, true, x + w - r, y + h], ["L", x + r, y + h], ["A", r, false, true, x, y + h - r], ["L", x, y + r],
        ["A", r, false, true, x + r, y], ["Z"])
}

// Connector glyph with its outer edge at (x, y) on the top ("t") or bottom ("b") edge.
private fn glyph(kind, x, y, side) {
    let s = if side == "t" { 1 } else { -1 };
    if kind == "bnc" {
        let cy = y + s * 0.85;
        return [S::circle(x, cy, 0.75, "bg"), S::circle(x, cy, 0.4), S::dot(x, cy, 0.12)];
    } else if kind == "n" {
        let cy = y + s * 0.95;
        return [S::circle(x, cy, 0.85, "bg"), S::circle(x, cy, 0.55), S::circle(x, cy, 0.22)];
    } else if kind == "banana" {
        let cy = y + s * 0.75;
        return [S::circle(x, cy, 0.6, "bg"), S::dot(x, cy, 0.28)];
    } else if kind == "rj" {
        let y0 = if s > 0 { y } else { y - 1.2 };
        return [S::rect(x - 0.75, y0, 1.5, 1.2, "bg")];
    } else if kind == "usb" {
        let y0 = if s > 0 { y } else { y - 0.6 };
        return [S::rect(x - 0.65, y0, 1.3, 0.6, "bg")];
    } else if kind == "gpib" {
        return [S::poly([x - 1.1, y, x + 1.1, y, x + 0.8, y + s * 0.8, x - 0.8, y + s * 0.8], true, "bg")];
    } else if kind == "con" {
        return [S::poly([x - 1.0, y, x + 1.0, y, x + 0.75, y + s * 0.9, x - 0.75, y + s * 0.9], true, "bg")];
    }
    []
}

// Common bench frame: returns graphics, pins and the screen rectangle.
// front = [[num, xG, kind, label, name, type]], rear = same (no label: ())
// Returns [graphics, pins, band].
private fn frame(w, h, front, rear) {
    let g = [rrect(0, 0, w, h, 0.6, "bg")];
    let pins = [];
    let band = 0.9 * G;
    g.push(S::line(0.3, band, w - 0.3, band));
    g.push(S::text("REAR", w - 0.5, band / 2, 0.6, "r"));
    for p in rear {
        let x = p[1] * G;
        g += glyph(p[2], x, 0, "t");
        pins.push(S::pin(p[0], p.get(4) ?? p[0], x, 0, "up", p.get(5) ?? "bidirectional"));
    }
    for p in front {
        let x = p[1] * G;
        g += glyph(p[2], x, h, "b");
        if p[3] != () && p[3] != "" { g.push(S::text(p[3], x, h - 2.6, 0.7)) }
        pins.push(S::pin(p[0], p.get(4) ?? p[0], x, h, "down", p.get(5) ?? "bidirectional"));
    }
    g.push(S::rect(0.35 * G, h - 1.0 * G, 0.5 * G, 0.5 * G)); // power switch
    [g, pins, band]
}

// Appends the screen bezel and screen of (x, y, w, h) to g (called as g.screen(...)).
private fn screen(x, y, w, h) {
    this.push(rrect(x - 0.25, y - 0.25, w + 0.5, h + 0.5, 0.35, ()));
    this.push(S::rect(x, y, w, h));
}

// Appends a knob to g (called as g.knob(...)).
private fn knob(cx, cy, r) {
    this.push(S::circle(cx, cy, r));
    this.push(S::line(cx, cy, cx, cy - r));
}

private fn rearStd(x0) {
    [["REF_IN", x0, "bnc", (), "10 MHz REF IN", "input"], ["REF_OUT", x0 + 1, "bnc", (), "10 MHz REF OUT", "output"],
        ["LAN", x0 + 3, "rj", (), "LAN"], ["USB", x0 + 4, "usb", (), "USB"], ["GPIB", x0 + 5, "gpib", (), "GPIB"]]
}

// Oscilloscope. params: ch (analog channels 1..8), digital (logic channels, 0 = DSO)
fn scope(p) {
    let ch = int(p.ch, 4, 1, 8);
    let dig = int(p.digital, 0, 0, 32);
    let pitch = 2;
    let nports = ch + 1 + (if dig > 0 { 1 } else { 0 }); // + EXT TRIG (+ digital pod)
    let w = math::max(12, 2 + nports * pitch + 1) * G;
    let h = 8 * G;
    let front = [];
    for k in 1..=ch { front.push(["CH" + k, 1 + k * pitch - 1, "bnc", "CH" + k, "CH" + k, "input"]) }
    let x = 1 + ch * pitch + 1;
    front.push(["EXT_TRIG", x, "bnc", "EXT", "EXT TRIG IN", "input"]);
    if dig > 0 { front.push(["DIGITAL", x + pitch, "con", "D0-" + (dig - 1), "Digital D0-D" + (dig - 1), "input"]) }
    let rear = [["REF_IN", 2, "bnc", (), "10 MHz REF IN", "input"], ["TRIG_OUT", 3, "bnc", (), "TRIG OUT", "output"],
        ["LAN", 5, "rj", (), "LAN"], ["USB", 6, "usb", (), "USB"]];
    let f = frame(w, h, front, rear);
    let g = f[0];
    let pins = f[1];
    let band = f[2];
    let sx = 0.6 * G;
    let sy = band + 0.5 * G;
    let sw = w - 5.6 * G;
    let sh = h - band - 2.4 * G;
    g.screen(sx, sy, sw, sh);
    // graticule centre lines + traces (one per channel, up to 4 drawn)
    g.push(S::line(sx + sw / 2, sy + 0.3, sx + sw / 2, sy + sh - 0.3));
    g.push(S::line(sx + 0.3, sy + sh / 2, sx + sw - 0.3, sy + sh / 2));
    let shown = math::min(ch, 4);
    for k in 1..=shown {
        let yc = sy + sh * (k - 0.5) / shown;
        let a = sh / shown * 0.28;
        if k % 2 == 1 {
            let pts = [];
            let per = sw / 3;
            for i in 0..=2 {
                let x0 = sx + 0.4 + i * per;
                pts += [x0, yc + a];
                pts += [x0, yc - a];
                pts += [x0 + per / 2, yc - a];
                pts += [x0 + per / 2, yc + a];
            }
            pts += [sx + sw - 0.4, yc + a];
            g.push(S::poly(pts));
        } else {
            g.push(S::sine(sx + 0.4, sx + sw - 0.4, yc, a, 3));
        }
    }
    // controls: per-channel vertical knobs + horizontal / trigger knobs
    let cx0 = sx + sw + 0.8 * G;
    for r in 0..=2 {
        g.knob(cx0 + 0.9 * G, sy + 0.8 * G + r * 1.3 * G, 0.75);
        g.knob(cx0 + 2.9 * G, sy + 0.8 * G + r * 1.3 * G, 0.75);
    }
    g.push(S::text(if dig > 0 { "MSO" } else { "DSO" }, cx0 + 1.9 * G, sy + sh - 0.2 * G, 0.8));
    #{ size: [w, h], graphics: g, pins: pins }
}

// Vector network analyzer. params: ports (1..8)
fn vna(p) {
    let n = int(p.ports, 2, 1, 8);
    let pitch = 3;
    let w = math::max(12, 1 + n * pitch + 1) * G;
    let h = 8 * G;
    let front = [];
    for k in 1..=n { front.push(["PORT" + k, 2 + (k - 1) * pitch, "n", "PORT " + k, "PORT" + k, "bidirectional"]) }
    let rear = rearStd(2);
    rear.push(["TRIG_IN", 1, "bnc", (), "TRIG IN", "input"]);
    let f = frame(w, h, front, rear);
    let g = f[0];
    let pins = f[1];
    let band = f[2];
    let sx = 0.6 * G;
    let sy = band + 0.5 * G;
    let sw = w - 5.6 * G;
    let sh = h - band - 2.4 * G;
    g.screen(sx, sy, sw, sh);
    // Smith chart (left) + S21 (right)
    let r = math::min(sw * 0.45, sh) * 0.42;
    let cx = sx + r + 0.5;
    let cy = sy + sh / 2;
    g.push(S::circle(cx, cy, r));
    g.push(S::circle(cx + r / 2, cy, r / 2));
    g.push(S::line(cx - r, cy, cx + r, cy));
    g.push(S::arc(cx + r, cy, r, false, false, cx, cy - r));
    g.push(S::arc(cx + r, cy, r, false, true, cx, cy + r));
    let x0 = cx + r + 0.6;
    let x1 = sx + sw - 0.3;
    let b = sy + sh * 0.85;
    let t = sy + sh * 0.2;
    g.push(S::path((), ["M", x0, b], ["C", x0 + (x1 - x0) * 0.35, b, x0 + (x1 - x0) * 0.3, t, x0 + (x1 - x0) * 0.5, t],
        ["C", x0 + (x1 - x0) * 0.7, t, x0 + (x1 - x0) * 0.65, b, x1, b]));
    let cx0 = sx + sw + 0.6 * G;
    for rr in 0..=1 {
        for c in 0..=2 { g.push(S::rect(cx0 + 0.2 + c * 1.35 * G, sy + 0.2 + rr * 0.55 * G, 1.35 * G - 0.6, 0.35 * G)) }
    }
    g.knob(cx0 + 2 * G, sy + sh - 1.2 * G, 1.0 * G);
    g.push(S::text("VNA", cx0 + 2 * G, sy + 1.6 * G, 0.8));
    #{ size: [w, h], graphics: g, pins: pins }
}

// Bench DC power supply. params: ch (1..4 outputs, each + / - binding posts)
fn psu(p) {
    let n = int(p.ch, 1, 1, 4);
    let w = math::max(10, 1 + n * 3 + 1) * G;
    let h = 8 * G;
    let front = [];
    for k in 1..=n {
        let x = 2 + (k - 1) * 3;
        let lbl = if n == 1 { "" } else { tostring(k) };
        front.push(["CH" + k + "_P", x, "banana", "+" + lbl, "CH" + k + " +", "power_out"]);
        front.push(["CH" + k + "_N", x + 1, "banana", "-", "CH" + k + " -", "power_out"]);
    }
    front.push(["GND", 1 + n * 3, "banana", "GND", "Chassis GND", "passive"]);
    let rear = [["LAN", 2, "rj", (), "LAN"], ["USB", 3, "usb", (), "USB"], ["GPIB", 5, "gpib", (), "GPIB"]];
    let f = frame(w, h, front, rear);
    let g = f[0];
    let pins = f[1];
    let band = f[2];
    // one V / A readout per channel
    let sy = band + 0.5 * G;
    let sh = h - band - 2.4 * G;
    let dw = (w - 1.2 * G) / n;
    for k in 1..=n {
        let x = 0.6 * G + (k - 1) * dw;
        let sw = dw - 0.6 * G;
        g.screen(x + 0.3, sy, sw, sh * 0.55);
        g.push(S::text("12.00V", x + 0.3 + sw / 2, sy + sh * 0.18, 0.75));
        g.push(S::text("1.500A", x + 0.3 + sw / 2, sy + sh * 0.4, 0.75));
        g.knob(x + 0.3 + sw * 0.3, sy + sh * 0.8, 0.7);
        g.knob(x + 0.3 + sw * 0.7, sy + sh * 0.8, 0.7);
    }
    #{ size: [w, h], graphics: g, pins: pins }
}
