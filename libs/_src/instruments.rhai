// instruments.rhai — built-in test & measurement instruments library.
//
// Front-panel style line art: a screen with a characteristic trace, knobs/keys, connectors.
// Conventions (all pins on the 2.54 mm grid, numbered by port name):
//   * front-panel measurement ports on the BOTTOM edge (CH1..CH4, RF_IN, RF_OUT, PORT1.., HI/LO, +/-),
//     each with its connector glyph and a caption;
//   * rear-panel I/O on the TOP edge, inside a thin "rear panel" strip (REF_IN / REF_OUT = 10 MHz
//     reference, TRIG_IN / TRIG_OUT, LAN, USB, GPIB);
//   * inline accessories (attenuators, DC blocks, bias tees, probes, ...) have their ports left/right.
// Parametric instruments (oscilloscope channel count / MSO, VNA port count, PSU channels) are drawn by
// libs/instruments/generators.rhai.
// Every instrument carries shape data: Manufacturer, Model, Serial, CalDue, AssetTag and its range
// (FrequencyRange or Bandwidth, ...).

import "common" as C;
import "gear" as K;

// Adds a symbol to a category (CAT.add(sym)); returns it.
fn add(sym) {
    this.symbols.push(sym);
    sym
}

fn tedata(extra) {
    C::with_(#{ Manufacturer: "", Model: "", Serial: "", CalDue: "", AssetTag: "" }, extra)
}

// Rear-panel port set helpers: [num, xG, kind, name, #{ type }]
fn REF_IN(x) { ["REF_IN", x, "bnc", "10 MHz REF IN", #{ type: "input" }] }
fn REF_OUT(x) { ["REF_OUT", x, "bnc", "10 MHz REF OUT", #{ type: "output" }] }
fn TRIG_IN(x) { ["TRIG_IN", x, "bnc", "TRIG IN", #{ type: "input" }] }
fn TRIG_OUT(x) { ["TRIG_OUT", x, "bnc", "TRIG OUT", #{ type: "output" }] }
fn LAN(x) { ["LAN", x, "rj", "LAN"] }
fn USB(x) { ["USB", x, "usb", "USB"] }
fn GPIB(x) { ["GPIB", x, "gpib", "GPIB"] }
fn stdRear(x0, ref) {
    let r = [];
    let x = x0;
    if ref != false {
        r.push(REF_IN(x));
        x = x + 1;
        r.push(REF_OUT(x));
        x = x + 1;
    }
    r.push(LAN(x + 1));
    r.push(USB(x + 2));
    r.push(GPIB(x + 3.5 - 0.5));
    r
}

// Concatenates two lists (port specs are not drawing items, so S::join cannot be used).
fn cat2(a, b) {
    a + b
}

// --- screen contents (x, y, w, h = screen rectangle) -----------------------------------------------
fn scr_scope(x, y, w, h, n) {
    let n = n ?? 2;
    let out = [S::line(x + w / 2, y + 0.3, x + w / 2, y + h - 0.3), S::line(x + 0.3, y + h / 2, x + w - 0.3, y + h / 2)];
    // CH1: square wave, CH2: sine (more channels add a ramp and a pulse)
    let y1 = y + h * 0.3;
    let a = h * 0.12;
    let pts = [];
    let per = w / 3;
    for i in 0..=2 {
        let x0 = x + 0.4 + i * per;
        pts += [x0, y1 + a];
        pts += [x0, y1 - a];
        pts += [x0 + per / 2, y1 - a];
        pts += [x0 + per / 2, y1 + a];
    }
    pts += [x + w - 0.4, y1 + a];
    out.push(S::poly(pts));
    out.push(S::sine(x + 0.4, x + w - 0.4, y + h * 0.7, h * 0.12, 2));
    if n >= 3 {
        out.push(S::poly([x + 0.4, y + h * 0.88, x + w * 0.45, y + h * 0.78, x + w * 0.45, y + h * 0.88, x + w - 0.4, y + h * 0.78]));
    }
    out
}
fn scr_spectrum(x, y, w, h, limit) {
    let base = y + h * 0.82;
    let pts = [];
    let steps = 22;
    for i in 0..=steps {
        let xx = x + 0.3 + (w - 0.6) * i / steps;
        let yy = base - (if i % 2 == 0 { 0 } else { h * 0.06 });
        if i == 11 { yy = y + h * 0.15 }
        if i == 10 || i == 12 { yy = base - h * 0.25 }
        if i == 5 || i == 17 { yy = base - h * 0.32 }
        pts.push(xx);
        pts.push(yy);
    }
    let out = [S::poly(pts)];
    if C::truthy(limit) {
        out.push(S::poly([x + 0.3, y + h * 0.4, x + w * 0.5, y + h * 0.4, x + w * 0.5, y + h * 0.3, x + w - 0.3, y + h * 0.3]));
    }
    out
}
fn scr_smith(x, y, w, h) {
    let r = math::min(w, h) * 0.42;
    let cx = x + w * 0.32;
    let cy = y + h / 2;
    let out = [S::circle(cx, cy, r), S::circle(cx + r / 2, cy, r / 2), S::line(cx - r, cy, cx + r, cy),
        S::arc(cx + r, cy, r, false, false, cx, cy - r), S::arc(cx + r, cy, r, false, true, cx, cy + r)];
    // S21 bandpass on the right half
    let x0 = x + w * 0.62;
    let x1 = x + w - 0.3;
    let b = y + h * 0.85;
    out.push(S::path((), ["M", x0, b], ["C", x0 + (x1 - x0) * 0.35, b, x0 + (x1 - x0) * 0.3, y + h * 0.2, x0 + (x1 - x0) * 0.5, y + h * 0.2],
        ["C", x0 + (x1 - x0) * 0.7, y + h * 0.2, x0 + (x1 - x0) * 0.65, b, x1, b]));
    out
}
fn scr_digits(x, y, w, h, text, ch, unit) {
    let out = [S::text(text, x + w / 2, y + h * (if C::truthy(unit) { 0.42 } else { 0.5 }), ch ?? 1.6)];
    if C::truthy(unit) { out.push(S::text(unit, x + w / 2, y + h * 0.8, (ch ?? 1.6) * 0.55)) }
    out
}
fn scr_sinegen(x, y, w, h) {
    [S::text("1.000 GHz", x + w / 2, y + h * 0.3, 0.9), S::sine(x + 0.6, x + w - 0.6, y + h * 0.7, h * 0.16, 2)]
}
fn scr_arb(x, y, w, h) {
    let b = y + h * 0.75;
    let t = y + h * 0.25;
    [S::poly([x + 0.4, b, x + w * 0.2, t, x + w * 0.2, b, x + w * 0.35, b, x + w * 0.45, t + h * 0.15, x + w * 0.55, b - h * 0.1,
        x + w * 0.62, t, x + w * 0.7, b, x + w - 0.4, b])]
}
fn scr_constellation(x, y, w, h) {
    let out = [];
    let cx = x + w / 2;
    let cy = y + h / 2;
    let s = math::min(w, h) * 0.2;
    out.push(S::line(cx - 2.2 * s, cy, cx + 2.2 * s, cy));
    out.push(S::line(cx, cy - 2.2 * s, cx, cy + 2.2 * s));
    for i in [-1.5, -0.5, 0.5, 1.5] {
        for j in [-1.5, -0.5, 0.5, 1.5] { out.push(S::dot(cx + i * s, cy + j * s, 0.18)) }
    }
    out
}
fn scr_eye(x, y, w, h) {
    let t = y + h * 0.22;
    let b = y + h * 0.78;
    let m = (t + b) / 2;
    let x0 = x + 0.3;
    let x1 = x + w / 2;
    let x2 = x + w - 0.3;
    let q = (x1 - x0) / 2;
    [S::path((), ["M", x0, t], ["C", x0 + q, t, x1 - q, b, x1, b], ["C", x1 + q, b, x2 - q, t, x2, t]),
        S::path((), ["M", x0, b], ["C", x0 + q, b, x1 - q, t, x1, t], ["C", x1 + q, t, x2 - q, b, x2, b]),
        S::line(x0, t, x2, t), S::line(x0, b, x2, b), S::line(x0 + 0.2, m, x0 + 0.6, m), S::line(x2 - 0.6, m, x2 - 0.2, m)]
}
fn scr_lanes(x, y, w, h, n) {
    let n = n ?? 4;
    let out = [];
    let lh = h / n;
    for k in 0..n {
        let yb = y + (k + 0.8) * lh;
        let yt = y + (k + 0.25) * lh;
        let pts = [x + 0.3, yb];
        let edges = [0.15, 0.3, 0.42, 0.6, 0.7, 0.85];
        let hi = false;
        for (e, i) in edges {
            let xx = x + 0.3 + (w - 0.6) * ((e + 0.05 * k) % 1.0);
            if i > 0 && xx < pts[pts.len() - 2] { break }
            pts.push(xx);
            pts.push(if hi { yt } else { yb });
            hi = !hi;
            pts.push(xx);
            pts.push(if hi { yt } else { yb });
        }
        pts.push(x + w - 0.3);
        pts.push(pts[pts.len() - 2]);
        out.push(S::poly(pts));
    }
    out
}
fn scr_packets(x, y, w, h) {
    let out = [];
    for k in 0..=3 {
        let yy = y + 0.4 + k * (h - 0.8) / 4;
        let rh = (h - 0.8) / 4 - 0.3;
        out.push(S::rect(x + 0.4, yy, w * 0.25, rh));
        out.push(S::rect(x + 0.4 + w * 0.27, yy, w * (0.25 + 0.08 * (k % 3)), rh));
    }
    out
}
fn scr_decay(x, y, w, h) { // phase noise L(f): decreasing curve with a flat floor
    [S::path((), ["M", x + 0.4, y + h * 0.15], ["C", x + w * 0.3, y + h * 0.45, x + w * 0.45, y + h * 0.75, x + w - 0.4, y + h * 0.8]),
        S::line(x + 0.4, y + h - 0.4, x + w - 0.4, y + h - 0.4)]
}
fn scr_nf(x, y, w, h) {
    [S::path((), ["M", x + 0.4, y + h * 0.35], ["C", x + w * 0.3, y + h * 0.75, x + w * 0.7, y + h * 0.75, x + w - 0.4, y + h * 0.3]),
        S::path((), ["M", x + 0.4, y + h * 0.2], ["C", x + w * 0.4, y + h * 0.25, x + w * 0.6, y + h * 0.25, x + w - 0.4, y + h * 0.18])]
}
fn scr_otdr(x, y, w, h) {
    [S::poly([x + 0.4, y + h * 0.15, x + w * 0.15, y + h * 0.35, x + w * 0.4, y + h * 0.45, x + w * 0.4, y + h * 0.55, x + w * 0.7, y + h * 0.65,
        x + w * 0.72, y + h * 0.4, x + w * 0.74, y + h * 0.85, x + w - 0.4, y + h * 0.88])]
}
fn scr_power(x, y, w, h) { // V/I readouts of a supply
    [S::text("12.00V", x + w / 2, y + h * 0.3, 1.0), S::text("1.500A", x + w / 2, y + h * 0.7, 1.0)]
}

// --- control areas -------------------------------------------------------------------------------
fn ctrl_knob(x, y, w, h) { // big knob + a 2x3 key block
    let out = [];
    for r in 0..=1 {
        for c in 0..=2 { out.push(S::rect(x + 0.2 + c * w / 3, y + 0.2 + r * 0.55 * G, w / 3 - 0.6, 0.35 * G)) }
    }
    let r = math::min(w, h) * 0.24;
    let cx = x + w / 2;
    let cy = y + h - r - 0.3;
    out.push(S::circle(cx, cy, r));
    out.push(S::circle(cx, cy, r * 0.65));
    out.push(S::dot(cx + r * 0.42, cy - r * 0.42, 0.18));
    out
}
fn ctrl_knobs(x, y, w, h) { // column of small knobs (scope vertical/horizontal)
    let out = [];
    let r = math::min(w / 6, 0.8);
    for row in 0..=2 {
        for col in 0..=1 {
            let cx = x + w * (0.27 + col * 0.46);
            let cy = y + h * (0.18 + row * 0.32);
            out.push(S::circle(cx, cy, r));
            out.push(S::line(cx, cy, cx, cy - r));
        }
    }
    out
}
fn ctrl_keypad(x, y, w, h) {
    let out = [];
    for r in 0..=3 {
        for c in 0..=2 { out.push(S::rect(x + 0.2 + c * w / 3, y + 0.2 + r * h / 4, w / 3 - 0.5, h / 4 - 0.5)) }
    }
    out
}
// CTRL[kind](x, y, w, h)
fn ctrl_area(kind, x, y, w, h) {
    switch kind {
        "knob" => ctrl_knob(x, y, w, h),
        "knobs" => ctrl_knobs(x, y, w, h),
        "keypad" => ctrl_keypad(x, y, w, h),
        _ => throw `unknown control area ${kind}`,
    }
}

// Bench instrument (called on a category: CAT.bench(t)).
// t: id, name, value, prefix, keywords, w, h (grid units), screen (|x, y, w, h| ... or false), sw (screen width, G),
//    ctrl ("knob" | "knobs" | "keypad" | "none"), front = list of [num, xG, kind, label, #{ name, type }],
//    rear = list of [num, xG, kind, name, #{ type }], data, art (extra items)
fn bench(t) {
    let w = (t.w ?? 12) * G;
    let h = (t.h ?? 8) * G;
    let rear = t.rear ?? [];
    let band = if rear.len() > 0 { 0.9 * G } else { 0 };
    let art = [K::rrect(0, 0, w, h, 0.6, "bg")];
    if band > 0 {
        art.push(S::line(0.3, band, w - 0.3, band));
        if w > 6 * G { art.push(S::text("REAR", w - 0.5, band / 2, 0.6, "r")) }
    }
    // screen
    let sx = 0.6 * G;
    let sy = band + 0.5 * G;
    let sw = (t.sw ?? 6.4) * G;
    let sh = if t.sh != () { t.sh * G } else { h - sy - (if (t.front ?? []).len() > 0 { 1.9 * G } else { 0.6 * G }) };
    if t.screen != false {
        art.push(K::rrect(sx - 0.25, sy - 0.25, sw + 0.5, sh + 0.5, 0.35, ()));
        art.push(S::rect(sx, sy, sw, sh));
        art += S::join(if t.screen != () { t.screen.call(sx, sy, sw, sh) } else { [] });
    }
    let cx0 = sx + sw + 0.6 * G;
    let cw = w - cx0 - 0.5 * G;
    let ctrl = t.ctrl ?? "knob";
    if ctrl != "none" && cw > 1 {
        art += S::join(ctrl_area(ctrl, cx0, sy, cw, sh));
    }
    // power switch (bottom-left)
    art.push(S::rect(0.35 * G, h - 1.0 * G, 0.5 * G, 0.5 * G));
    art += S::join(t.art ?? []);
    let ports = [];
    for p in t.front ?? [] {
        ports.push([p[0], "b", p[1] * G, K::pos(p, 2), #{ name: K::opt(p, "name") ?? K::pos(p, 3) ?? p[0], type: K::opt(p, "type"), label: K::pos(p, 3), ldist: 2.6, lh: 0.7 }]);
    }
    for p in rear {
        ports.push([p[0], "t", p[1] * G, K::pos(p, 2), #{ name: K::pos(p, 3) ?? p[0], type: K::opt(p, "type") }]);
    }
    let sym = K::device(#{ id: t.id, name: t.name, prefix: t.prefix ?? "TE", value: t.value, keywords: t.keywords + " instrument test equipment",
        w: w, h: h, frame: false, art: art, ports: ports, data: tedata(t.data), label: t.label ?? "below" });
    this.add(sym)
}

// Inline accessory (two coax ports left/right on the centre line), called on a category: CAT.inline(t).
// body drawn by `art`.
fn inline(t) {
    let w = (t.w ?? 6) * G;
    let h = (t.h ?? 4) * G;
    let y = (t.y ?? (t.h ?? 4) / 2.0) * G;
    let ports = [[t.p1 ?? "PORT1", "l", y, t.k1 ?? "none", #{ name: t.n1 ?? t.p1 ?? "PORT1", type: t.t1, edge: t.e1 }],
        [t.p2 ?? "PORT2", "r", y, t.k2 ?? "none", #{ name: t.n2 ?? t.p2 ?? "PORT2", type: t.t2, edge: t.e2 }]];
    for p in t.extra ?? [] { ports.push(p) }
    this.add(K::device(#{ id: t.id, name: t.name, prefix: t.prefix ?? "TE", value: t.value, keywords: t.keywords + " test accessory",
        w: w, h: h, frame: false, body: t.body ?? [0, 0, w, h], art: t.art, ports: ports, data: tedata(t.data), label: t.label ?? "below" }))
}

// =================================================================================================
let OSC = C::category("oscilloscopes", "Oscilloscopes & Logic Analyzers");

for s in [["oscilloscope_2ch", "Oscilloscope 2-channel", 2, 0, "100 MHz"], ["oscilloscope_4ch", "Oscilloscope 4-channel", 4, 0, "1 GHz"],
    ["oscilloscope_8ch", "Oscilloscope 8-channel", 8, 0, "2 GHz"], ["mso_4ch", "Mixed-Signal Oscilloscope 4+16", 4, 16, "500 MHz"]] {
    OSC.add(#{ id: s[0], name: s[1], prefix: "TE", value: if s[3] > 0 { "MSO" } else { "DSO" }, generator: "scope", params: #{ ch: s[2], digital: s[3] },
        keywords: "oscilloscope scope dso dpo digital storage " + s[2] + " channel" + (if s[3] > 0 { " mso mixed signal logic" } else { "" }) + " instrument test equipment",
        data: tedata(#{ Bandwidth: s[4], SampleRate: "5 GSa/s" }), label: "below" });
}
OSC.bench(#{ id: "oscilloscope_handheld", name: "Handheld Oscilloscope", value: "Scope", w: 6, h: 10, sw: 4.8,
    sh: 4.2, keywords: "handheld oscilloscope scopemeter portable scope", screen: |x, y, w, h| scr_scope(x, y, w, h, 2),
    ctrl: "none", art: {
        let a = [];
        for r in 0..=1 {
            for cc in 0..=2 { a.push(S::rect(1.0 * G + cc * 1.4 * G, 5.5 * G + r * 0.8 * G, 1.0 * G, 0.5 * G)) }
        }
        a
    }, front: [["CH1", 2, "bnc", "A"], ["CH2", 4, "bnc", "B"]], data: #{ Bandwidth: "200 MHz" } });
OSC.bench(#{ id: "logic_analyzer", name: "Logic Analyzer", value: "LA", keywords: "logic analyzer la digital timing state pod",
    screen: |x, y, w, h| scr_lanes(x, y, w, h, 4), ctrl: "knob",
    front: [["POD1", 2, "con", "POD1", #{ name: "POD 1 (D0-D15)" }], ["POD2", 5, "con", "POD2", #{ name: "POD 2 (D16-D31)" }], ["CLK", 8, "bnc", "CLK", #{ type: "input" }],
        ["TRIG_OUT", 10, "bnc", "TRIG"]],
    rear: [LAN(3), USB(4)], data: #{ Channels: 32, SampleRate: "5 GSa/s" } });
OSC.bench(#{ id: "protocol_analyzer", name: "Protocol Analyzer", value: "PA", keywords: "protocol analyzer bus analyzer usb pcie can i2c spi uart ethernet decode sniffer",
    screen: |x, y, w, h| scr_packets(x, y, w, h), ctrl: "none", sw: 10.6,
    front: [["PORT_A", 3, "rj", "A", #{ name: "Port A" }], ["PORT_B", 6, "rj", "B", #{ name: "Port B" }], ["AUX", 9, "con", "AUX", #{ name: "Aux (serial / bus probe)" }]],
    rear: [LAN(3), USB(4)] });

// =================================================================================================
let SPA = C::category("spectrum", "Spectrum & Signal Analyzers");

SPA.bench(#{ id: "spectrum_analyzer", name: "Spectrum Analyzer", value: "SA", keywords: "spectrum analyzer sa swept spectrum rf analyser",
    screen: |x, y, w, h| scr_spectrum(x, y, w, h, ()), front: [["RF_IN", 2, "n", "RF IN", #{ type: "input" }], ["PROBE_PWR", 5, "probe", "PROBE"], ["TG_OUT", 9, "n", "TG OUT", #{ name: "Tracking generator out", type: "output" }]],
    rear: stdRear(2, ()), data: #{ FrequencyRange: "9 kHz - 26.5 GHz" } });
SPA.bench(#{ id: "signal_analyzer", name: "Signal Analyzer (vector)", value: "VSA", keywords: "signal analyzer vector signal analyzer vsa modulation evm iq",
    screen: |x, y, w, h| {
        S::join(scr_spectrum(x, y, w * 0.55, h, ()), [S::line(x + w * 0.56, y + 0.3, x + w * 0.56, y + h - 0.3)], scr_constellation(x + w * 0.56, y, w * 0.44, h))
    },
    front: [["RF_IN", 2, "n", "RF IN", #{ type: "input" }], ["I_IN", 5, "bnc", "I", #{ type: "input" }], ["Q_IN", 7, "bnc", "Q", #{ type: "input" }], ["IF_OUT", 10, "sma", "IF OUT", #{ type: "output" }]],
    rear: cat2(stdRear(2, ()), [TRIG_IN(1)]), data: #{ FrequencyRange: "2 Hz - 44 GHz", AnalysisBandwidth: "1 GHz" } });
SPA.bench(#{ id: "realtime_spectrum_analyzer", name: "Real-Time Spectrum Analyzer", value: "RTSA", keywords: "real time spectrum analyzer rtsa persistence spectrogram",
    screen: |x, y, w, h| {
        let a = scr_spectrum(x, y, w, h * 0.55, ());
        for i in 0..=3 { a.push(S::line(x + 0.3, y + h * (0.62 + i * 0.1), x + w - 0.3, y + h * (0.62 + i * 0.1))) }
        a.push(S::rect(x + w * 0.45, y + h * 0.6, w * 0.1, h * 0.35, "solid"));
        a
    }, front: [["RF_IN", 2, "n", "RF IN", #{ type: "input" }], ["TRIG_IN", 6, "bnc", "TRIG", #{ type: "input" }]], rear: stdRear(2, ()), data: #{ FrequencyRange: "9 kHz - 7.5 GHz" } });
SPA.bench(#{ id: "spectrum_analyzer_handheld", name: "Handheld Spectrum Analyzer", value: "SA", w: 6, h: 10, sw: 4.8, ctrl: "none",
    keywords: "handheld spectrum analyzer field portable interference hunting",
    sh: 4.2, screen: |x, y, w, h| scr_spectrum(x, y, w, h, ()),
    art: [S::circle(3 * G, 6.6 * G, 0.9 * G), S::circle(3 * G, 6.6 * G, 0.4 * G)],
    rear: [["RF_IN", 3, "n", "RF IN", #{ type: "input" }]], front: [["USB", 2, "usb", "USB"], ["LAN", 4, "rj", "LAN"]], data: #{ FrequencyRange: "9 kHz - 9 GHz" } });
SPA.bench(#{ id: "emi_receiver", name: "EMI Test Receiver", value: "EMI", keywords: "emi receiver emc test receiver cispr 16 quasi peak conducted radiated emissions",
    screen: |x, y, w, h| scr_spectrum(x, y, w, h, true),
    front: [["RF_IN1", 2, "n", "RF IN 1", #{ type: "input" }], ["RF_IN2", 4, "n", "RF IN 2", #{ type: "input" }], ["LISN_CTRL", 8, "con", "LISN", #{ name: "LISN control" }]],
    rear: stdRear(2, ()), data: #{ FrequencyRange: "2 Hz - 26.5 GHz", Standard: "CISPR 16-1-1" } });
SPA.bench(#{ id: "phase_noise_analyzer", name: "Phase Noise Analyzer", value: "PNA", keywords: "phase noise analyzer signal source analyzer jitter ssa l(f)",
    screen: |x, y, w, h| scr_decay(x, y, w, h), front: [["RF_IN", 2, "n", "RF IN", #{ type: "input" }], ["LO_OUT", 5, "sma", "LO OUT", #{ type: "output" }], ["TUNE", 8, "bnc", "TUNE", #{ name: "Tune voltage out", type: "output" }]],
    rear: stdRear(2, ()), data: #{ FrequencyRange: "1 MHz - 50 GHz" } });
SPA.bench(#{ id: "noise_figure_analyzer", name: "Noise Figure Analyzer", value: "NFA", keywords: "noise figure analyzer nfa nf meter y-factor gain",
    screen: |x, y, w, h| scr_nf(x, y, w, h), front: [["RF_IN", 2, "n", "RF IN", #{ type: "input" }], ["NS_DRIVE", 6, "bnc", "+28V", #{ name: "Noise source drive", type: "output" }],
        ["SNS", 9, "con", "SNS", #{ name: "Smart noise source" }]],
    rear: stdRear(2, ()), data: #{ FrequencyRange: "10 MHz - 26.5 GHz" } });
SPA.bench(#{ id: "power_meter", name: "RF Power Meter", value: "PM", w: 10, h: 6, sw: 5, keywords: "rf power meter dbm average peak power",
    screen: |x, y, w, h| scr_digits(x, y, w, h, "-10.00", 1.3, "dBm"), ctrl: "keypad",
    front: [["SENSOR_A", 2, "con", "A", #{ name: "Sensor A", type: "input" }], ["SENSOR_B", 4, "con", "B", #{ name: "Sensor B", type: "input" }], ["CAL", 7, "n", "CAL", #{ name: "Power ref 50 MHz", type: "output" }]],
    rear: [LAN(2), USB(3), GPIB(5)], data: #{ FrequencyRange: "per sensor" } });
SPA.inline(#{ id: "power_sensor", name: "RF Power Sensor", value: "Sensor", w: 8, h: 4, prefix: "TE",
    keywords: "rf power sensor head diode thermocouple usb power sensor",
    p1: "RF_IN", n1: "RF IN", k1: "n", t1: "input", p2: "CABLE", n2: "Sensor cable / USB", t2: "output", e1: 0.4 * G, e2: 7.5 * G,
    body: [0.4 * G, 0.8 * G, 7.1 * G, 2.4 * G],
    art: [K::rrect(1.6 * G, 0.8 * G, 4.8 * G, 2.4 * G, 0.8, "bg"), S::rect(0.4 * G, 1.3 * G, 1.2 * G, 1.4 * G, "bg"), S::line(0.8 * G, 1.3 * G, 0.8 * G, 2.7 * G),
        S::line(1.2 * G, 1.3 * G, 1.2 * G, 2.7 * G), S::path((), ["M", 6.4 * G, 2 * G], ["Q", 7 * G, 2 * G, 7.5 * G, 2 * G]), S::text("W", 4 * G, 2 * G, 1.2)],
    data: #{ FrequencyRange: "10 MHz - 18 GHz", PowerRange: "-60 to +20 dBm" } });
SPA.bench(#{ id: "frequency_counter", name: "Frequency Counter", value: "CNT", w: 10, h: 6, sw: 5.4, keywords: "frequency counter timer interval universal counter",
    screen: |x, y, w, h| scr_digits(x, y, w, h, "10.000000", 0.9, "MHz"), ctrl: "keypad",
    front: [["CH1", 2, "bnc", "CH1", #{ type: "input" }], ["CH2", 4, "bnc", "CH2", #{ type: "input" }], ["CH3", 7, "n", "CH3 RF", #{ type: "input" }]],
    rear: [REF_IN(2), REF_OUT(3), LAN(5), USB(6)], data: #{ FrequencyRange: "DC - 350 MHz / 6 GHz" } });

// =================================================================================================
let NA = C::category("network_analyzers", "Network & Impedance Analyzers");

NA.add(#{ id: "vna_2port", name: "Vector Network Analyzer 2-port", prefix: "TE", value: "VNA", generator: "vna", params: #{ ports: 2 },
    keywords: "vna vector network analyzer s-parameters 2 port instrument test equipment", data: tedata(#{ FrequencyRange: "10 MHz - 26.5 GHz" }), label: "below" });
NA.add(#{ id: "vna_4port", name: "Vector Network Analyzer 4-port", prefix: "TE", value: "VNA", generator: "vna", params: #{ ports: 4 },
    keywords: "vna vector network analyzer s-parameters 4 port differential instrument test equipment", data: tedata(#{ FrequencyRange: "10 MHz - 26.5 GHz" }), label: "below" });
NA.bench(#{ id: "cable_antenna_analyzer", name: "Cable & Antenna Analyzer", value: "CAA", w: 6, h: 10, sw: 4.8, ctrl: "none",
    keywords: "cable antenna analyzer handheld vna site master return loss vswr dtf distance to fault",
    sh: 4.2, screen: |x, y, w, h| [S::path((), ["M", x + 0.3, y + h * 0.2], ["Q", x + w * 0.5, y + h * 1.4, x + w - 0.3, y + h * 0.2])],
    art: [S::circle(3 * G, 6.6 * G, 0.9 * G), S::circle(3 * G, 6.6 * G, 0.4 * G)],
    rear: [["RF_OUT_IN", 2, "n", "RF OUT/REFL IN", #{ type: "bidirectional" }], ["RF_IN", 4, "n", "RF IN", #{ type: "input" }]], front: [["USB", 3, "usb", "USB"]],
    data: #{ FrequencyRange: "2 MHz - 6 GHz" } });
NA.bench(#{ id: "impedance_analyzer", name: "Impedance Analyzer", value: "IA", keywords: "impedance analyzer z theta frequency sweep material",
    screen: |x, y, w, h| { [S::path((), ["M", x + 0.3, y + h * 0.2], ["C", x + w * 0.4, y + h * 0.9, x + w * 0.5, y + h * 0.9, x + w * 0.55, y + h * 0.2],
        ["C", x + w * 0.6, y + h * 0.8, x + w * 0.8, y + h * 0.5, x + w - 0.3, y + h * 0.45])]},
    front: [["HCUR", 2, "bnc", "Hc", #{ name: "H CUR" }], ["HPOT", 4, "bnc", "Hp", #{ name: "H POT" }], ["LPOT", 6, "bnc", "Lp", #{ name: "L POT" }], ["LCUR", 8, "bnc", "Lc", #{ name: "L CUR" }]],
    rear: stdRear(2, ()), data: #{ FrequencyRange: "20 Hz - 120 MHz" } });

// =================================================================================================
let SRC = C::category("sources", "Signal Sources");

SRC.bench(#{ id: "rf_signal_generator", name: "RF Signal Generator", value: "SG", keywords: "rf signal generator sg siggen cw analog synthesizer source",
    screen: |x, y, w, h| scr_sinegen(x, y, w, h), front: [["RF_OUT", 2, "n", "RF OUT", #{ type: "output" }], ["MOD_IN", 5, "bnc", "MOD IN", #{ type: "input" }], ["LF_OUT", 8, "bnc", "LF OUT", #{ type: "output" }]],
    rear: cat2(stdRear(2, ()), [TRIG_IN(1)]), data: #{ FrequencyRange: "9 kHz - 6 GHz" } });
SRC.bench(#{ id: "vector_signal_generator", name: "Vector Signal Generator", value: "VSG", keywords: "vector signal generator vsg iq modulation arb source",
    screen: |x, y, w, h| scr_constellation(x, y, w, h),
    front: [["RF_OUT", 2, "n", "RF OUT", #{ type: "output" }], ["I_IN", 5, "bnc", "I", #{ type: "input" }], ["Q_IN", 7, "bnc", "Q", #{ type: "input" }], ["MKR", 10, "bnc", "MKR", #{ name: "Marker out", type: "output" }]],
    rear: cat2(stdRear(2, ()), [TRIG_IN(1)]), data: #{ FrequencyRange: "9 kHz - 44 GHz", ModulationBandwidth: "2 GHz" } });
SRC.bench(#{ id: "function_generator", name: "Function Generator 2-channel", value: "FG", keywords: "function generator waveform generator sine square ramp pulse dds",
    screen: |x, y, w, h| {
        let b = y + h * 0.75;
        let t = y + h * 0.3;
        [S::sine(x + 0.5, x + w * 0.5, y + h * 0.5, h * 0.2, 1),
            S::poly([x + w * 0.55, b, x + w * 0.55, t, x + w * 0.75, t, x + w * 0.75, b, x + w - 0.4, b])]
    },
    front: [["CH1", 3, "bnc", "CH1", #{ type: "output" }], ["CH2", 6, "bnc", "CH2", #{ type: "output" }], ["SYNC", 9, "bnc", "SYNC", #{ type: "output" }]],
    rear: [REF_IN(2), REF_OUT(3), TRIG_IN(4), LAN(6), USB(7)], data: #{ Bandwidth: "30 MHz" } });
SRC.bench(#{ id: "awg", name: "Arbitrary Waveform Generator", value: "AWG", keywords: "awg arbitrary waveform generator arb high speed dac",
    screen: |x, y, w, h| scr_arb(x, y, w, h), front: [["CH1", 2, "sma", "CH1", #{ type: "output" }], ["CH1N", 3, "sma", "", #{ name: "CH1 (inverted)", type: "output" }],
        ["CH2", 5, "sma", "CH2", #{ type: "output" }], ["CH2N", 6, "sma", "", #{ name: "CH2 (inverted)", type: "output" }], ["MKR1", 9, "sma", "MKR", #{ type: "output" }]],
    rear: cat2(stdRear(2, ()), [TRIG_IN(1)]), data: #{ Bandwidth: "5 GHz", SampleRate: "12 GSa/s" } });
SRC.bench(#{ id: "pulse_generator", name: "Pulse / Pattern Generator", value: "PG", keywords: "pulse generator pattern generator delay generator digital",
    screen: |x, y, w, h| {
        let b = y + h * 0.7;
        let t = y + h * 0.3;
        [S::poly([x + 0.3, b, x + w * 0.2, b, x + w * 0.2, t, x + w * 0.3, t, x + w * 0.3, b, x + w * 0.6, b, x + w * 0.6, t, x + w * 0.7, t, x + w * 0.7, b, x + w - 0.3, b])]
    },
    front: [["OUT1", 2, "bnc", "OUT1", #{ type: "output" }], ["OUT2", 4, "bnc", "OUT2", #{ type: "output" }], ["TRIG_IN_F", 7, "bnc", "TRIG", #{ name: "TRIG IN", type: "input" }], ["GATE", 9, "bnc", "GATE", #{ type: "input" }]],
    rear: [REF_IN(2), LAN(4), USB(5)], data: #{ Bandwidth: "3.5 GHz" } });
SRC.bench(#{ id: "noise_source", name: "Noise Source (calibrated)", value: "NS", w: 8, h: 4, sw: 0.0001, screen: false, ctrl: "none",
    keywords: "noise source calibrated enr 346 nf measurement diode",
    art: [S::text("ENR 15dB", 4 * G, 1.4 * G, 0.9), S::poly([1.2 * G, 2.4 * G, 1.6 * G, 1.9 * G, 2 * G, 2.8 * G, 2.4 * G, 2.0 * G, 2.8 * G, 2.6 * G, 3.2 * G, 2.1 * G])],
    front: [["RF_OUT", 6, "n", "", #{ name: "Noise out", type: "output" }]], rear: [["DRIVE", 2, "bnc", "+28V drive", #{ type: "input" }]],
    data: #{ FrequencyRange: "10 MHz - 18 GHz", ENR: "15 dB" } });
SRC.bench(#{ id: "sweep_generator", name: "Microwave Sweeper / Synthesizer", value: "SWP", keywords: "sweep generator sweeper synthesizer microwave source swept",
    screen: |x, y, w, h| [S::poly([x + 0.4, y + h * 0.8, x + w * 0.45, y + h * 0.2, x + w * 0.45, y + h * 0.8, x + w - 0.4, y + h * 0.2])],
    front: [["RF_OUT", 2, "n", "RF OUT", #{ type: "output" }], ["SWEEP_OUT", 5, "bnc", "SWEEP", #{ name: "Sweep ramp out", type: "output" }], ["FM_IN", 8, "bnc", "FM", #{ type: "input" }]],
    rear: cat2(stdRear(2, ()), [TRIG_IN(1)]), data: #{ FrequencyRange: "10 MHz - 40 GHz" } });

// =================================================================================================
let DC = C::category("dc_power", "Meters, Supplies & Loads");

DC.bench(#{ id: "dmm_bench", name: "Digital Multimeter (bench)", value: "DMM", w: 10, h: 6, sw: 5.4, keywords: "dmm digital multimeter bench 6.5 digit voltmeter ammeter ohmmeter",
    screen: |x, y, w, h| scr_digits(x, y, w, h, "1.234567", 1.0, "VDC"), ctrl: "keypad",
    front: [["HI", 2, "banana", "HI"], ["LO", 4, "banana", "LO"], ["SENSE_HI", 6, "banana", "S HI", #{ name: "Sense HI" }], ["SENSE_LO", 7, "banana", "", #{ name: "Sense LO" }], ["I", 9, "banana", "I", #{ name: "Current" }]],
    rear: [LAN(2), USB(3), GPIB(5), TRIG_IN(8)], data: #{ Range: "1000 V / 10 A", Digits: "6.5" } });
DC.add(K::device(#{ id: "dmm_handheld", name: "Digital Multimeter (handheld)", prefix: "TE", value: "DMM", w: 6 * G, h: 10 * G, frame: false,
    keywords: "dmm digital multimeter handheld portable voltmeter instrument test equipment",
    art: [K::rrect(0, 0, 6 * G, 10 * G, 1.0, "bg"), K::rrect(0.5 * G, 0.5 * G, 5 * G, 9 * G, 0.8, ()), S::rect(1 * G, 1 * G, 4 * G, 2.2 * G), S::text("12.34", 3 * G, 2.1 * G, 1.3),
        S::circle(3 * G, 5.4 * G, 1.5 * G), S::circle(3 * G, 5.4 * G, 1 * G), S::line(3 * G, 5.4 * G, 3 * G, 4.4 * G), S::text("V", 1.2 * G, 4.0 * G, 0.8),
        S::text("A", 4.8 * G, 4.0 * G, 0.8), S::text("OHM", 3 * G, 3.6 * G, 0.6), S::text("COM", 3 * G, 8.4 * G, 0.6)],
    ports: [["A", "b", 1 * G, "banana", #{ name: "10 A" }], ["COM", "b", 3 * G, "banana", #{ name: "COM" }], ["V", "b", 5 * G, "banana", #{ name: "V / Ohm" }]],
    data: tedata(#{ Range: "1000 V / 10 A" }) }));
DC.bench(#{ id: "lcr_meter", name: "LCR Meter", value: "LCR", w: 10, h: 6, sw: 5.4, keywords: "lcr meter inductance capacitance resistance esr q d kelvin",
    screen: |x, y, w, h| [S::text("Cp 10.03nF", x + w / 2, y + h * 0.35, 0.8), S::text("D 0.0012", x + w / 2, y + h * 0.7, 0.8)], ctrl: "keypad",
    front: [["HCUR", 2, "bnc", "Hc", #{ name: "H CUR" }], ["HPOT", 4, "bnc", "Hp", #{ name: "H POT" }], ["LPOT", 6, "bnc", "Lp", #{ name: "L POT" }], ["LCUR", 8, "bnc", "Lc", #{ name: "L CUR" }]],
    rear: [LAN(2), USB(3), GPIB(5)], data: #{ FrequencyRange: "20 Hz - 2 MHz" } });
DC.add(#{ id: "psu_single", name: "Bench Power Supply (single)", prefix: "TE", value: "PSU", generator: "psu", params: #{ ch: 1 },
    keywords: "psu bench power supply dc lab supply single output instrument test equipment", data: tedata(#{ Rating: "30 V / 5 A" }), label: "below" });
DC.add(#{ id: "psu_dual", name: "Bench Power Supply (dual)", prefix: "TE", value: "PSU", generator: "psu", params: #{ ch: 2 },
    keywords: "psu bench power supply dc lab supply dual output instrument test equipment", data: tedata(#{ Rating: "2 x 30 V / 3 A" }), label: "below" });
DC.add(#{ id: "psu_triple", name: "Bench Power Supply (triple)", prefix: "TE", value: "PSU", generator: "psu", params: #{ ch: 3 },
    keywords: "psu bench power supply dc lab supply triple output instrument test equipment", data: tedata(#{ Rating: "2 x 30 V / 3 A + 5 V / 3 A" }), label: "below" });
DC.bench(#{ id: "smu", name: "Source Measure Unit (2-ch)", value: "SMU", keywords: "smu source measure unit sourcemeter iv curve precision",
    screen: |x, y, w, h| [S::path((), ["M", x + 0.4, y + h * 0.85], ["L", x + w * 0.4, y + h * 0.83], ["C", x + w * 0.6, y + h * 0.8, x + w * 0.7, y + h * 0.5, x + w * 0.75, y + h * 0.15])],
    front: [["CH1_HI", 1, "banana", "1HI", #{ name: "CH1 FORCE HI" }], ["CH1_LO", 2, "banana", "", #{ name: "CH1 FORCE LO" }], ["CH1_SHI", 3, "banana", "S", #{ name: "CH1 SENSE HI" }],
        ["CH1_SLO", 4, "banana", "", #{ name: "CH1 SENSE LO" }], ["CH2_HI", 7, "banana", "2HI", #{ name: "CH2 FORCE HI" }], ["CH2_LO", 8, "banana", "", #{ name: "CH2 FORCE LO" }],
        ["CH2_SHI", 9, "banana", "S", #{ name: "CH2 SENSE HI" }], ["CH2_SLO", 10, "banana", "", #{ name: "CH2 SENSE LO" }]],
    rear: [LAN(2), USB(3), GPIB(5), TRIG_IN(8)], data: #{ Rating: "±200 V / ±1.5 A" } });
DC.bench(#{ id: "electronic_load", name: "DC Electronic Load", value: "LOAD", keywords: "electronic load dc load cc cv cr cp sink",
    screen: |x, y, w, h| [S::text("CC 2.000A", x + w / 2, y + h * 0.35, 0.85), S::text("12.01V", x + w / 2, y + h * 0.7, 0.85)],
    front: [["PLUS", 2, "banana", "+", #{ name: "+ (input)", type: "power_in" }], ["MINUS", 4, "banana", "-", #{ name: "- (input)", type: "power_in" }],
        ["SENSE_P", 7, "banana", "S+", #{ name: "Sense +" }], ["SENSE_N", 8, "banana", "S-", #{ name: "Sense -" }]],
    rear: [LAN(2), USB(3), GPIB(5), TRIG_IN(8)], data: #{ Rating: "150 V / 40 A / 600 W" } });
DC.bench(#{ id: "power_analyzer", name: "Power Analyzer", value: "PWA", keywords: "power analyzer wattmeter power quality efficiency harmonics",
    screen: |x, y, w, h| S::join([S::text("P 1.234kW", x + w / 2, y + h * 0.25, 0.75)], [S::sine(x + 0.4, x + w - 0.4, y + h * 0.65, h * 0.18, 2)]),
    front: [["V_HI", 2, "banana", "V", #{ name: "Voltage HI" }], ["V_LO", 3, "banana", "", #{ name: "Voltage LO" }], ["I_HI", 6, "banana", "A", #{ name: "Current HI" }], ["I_LO", 7, "banana", "", #{ name: "Current LO" }],
        ["EXT_SENSOR", 10, "bnc", "EXT", #{ name: "External current sensor" }]],
    rear: [LAN(2), USB(3), GPIB(5)], data: #{ Bandwidth: "DC - 2 MHz" } });

// =================================================================================================
let COM = C::category("comms_timing", "Comms, Optical & Timing");

COM.bench(#{ id: "bert", name: "Bit Error Rate Tester (BERT)", value: "BERT", keywords: "bert bit error rate tester pattern generator error detector eye diagram serdes jitter",
    screen: |x, y, w, h| scr_eye(x, y, w, h), front: [["DATA_OUT", 1, "sma", "DATA", #{ name: "Data out", type: "output" }], ["DATA_OUTN", 2, "sma", "", #{ name: "Data out (inv)", type: "output" }],
        ["CLK_OUT", 4, "sma", "CLK", #{ name: "Clock out", type: "output" }], ["DATA_IN", 7, "sma", "ED", #{ name: "Error detector in", type: "input" }],
        ["DATA_INN", 8, "sma", "", #{ name: "Error detector in (inv)", type: "input" }], ["CLK_IN", 10, "sma", "CLK", #{ name: "Clock in", type: "input" }]],
    rear: stdRear(2, ()), data: #{ DataRate: "32 Gb/s" } });
COM.bench(#{ id: "network_tester", name: "Ethernet / Network Tester", value: "NT", keywords: "network tester ethernet tester traffic generator rfc 2544 y.1564 throughput latency",
    screen: |x, y, w, h| scr_packets(x, y, w, h), front: [["PORT1", 2, "rj", "P1", #{ name: "Port 1" }], ["PORT2", 4, "rj", "P2", #{ name: "Port 2" }], ["SFP1", 7, "sfp", "SFP1"], ["SFP2", 9, "sfp", "SFP2"]],
    rear: [REF_IN(2), ["PPS", 3, "bnc", "1PPS IN", #{ type: "input" }], LAN(5), USB(6)], data: #{ Rate: "10/100/1000/10G" } });
COM.bench(#{ id: "radio_comm_tester", name: "Radio Communication Tester", value: "RCT", keywords: "radio communication tester wireless tester callbox base station simulator lte 5g wifi",
    screen: |x, y, w, h| scr_spectrum(x, y, w, h, ()), front: [["RF1_COM", 2, "n", "RF1", #{ name: "RF1 COM", type: "bidirectional" }], ["RF2_COM", 4, "n", "RF2", #{ name: "RF2 COM", type: "bidirectional" }],
        ["RF_OUT", 7, "n", "RF OUT", #{ type: "output" }]],
    rear: stdRear(2, ()), data: #{ FrequencyRange: "70 MHz - 6 GHz" } });
COM.bench(#{ id: "otdr", name: "OTDR", value: "OTDR", w: 10, h: 8, sw: 6, keywords: "otdr optical time domain reflectometer fiber tester trace",
    screen: |x, y, w, h| scr_otdr(x, y, w, h), ctrl: "keypad", front: [["OTDR", 2, "lc", "OTDR", #{ name: "OTDR port (SC/APC)" }], ["VFL", 5, "lc", "VFL", #{ name: "Visual fault locator" }], ["OPM", 8, "lc", "OPM", #{ name: "Power meter" }]],
    rear: [USB(2), LAN(4)], data: #{ Wavelength: "1310/1550 nm" } });
COM.bench(#{ id: "optical_power_meter", name: "Optical Power Meter", value: "OPM", w: 6, h: 8, sw: 4.8, ctrl: "none",
    keywords: "optical power meter opm fiber dbm light meter",
    sh: 3.6, screen: |x, y, w, h| scr_digits(x, y, w, h, "-3.20", 1.1, "dBm"),
    front: [["OPT_IN", 3, "lc", "IN", #{ name: "Optical in", type: "input" }]], data: #{ Wavelength: "850-1625 nm" } });
COM.bench(#{ id: "optical_source", name: "Optical Light Source", value: "OLS", w: 6, h: 8, sw: 4.8, ctrl: "none",
    keywords: "optical light source laser source fiber test",
    sh: 3.6, screen: |x, y, w, h| scr_digits(x, y, w, h, "1550", 1.1, "nm"),
    front: [["OPT_OUT", 3, "lc", "OUT", #{ name: "Optical out", type: "output" }]], data: #{ Wavelength: "1310/1550 nm" } });
// frequency references (1U style)
// (called on the category: COM.reference(...))
fn reference(id, name, value, kw, caption, front, rear, extra, data) {
    this.bench(#{ id: id, name: name, value: value, w: 12, h: 5, screen: false, ctrl: "none", keywords: kw,
        art: S::join([S::text(caption, 3.5 * G, 2.3 * G, 1.1), K::leds(7.5 * G, 2.0 * G, 3, 1.0, 0.25), S::text("LOCK", 8.5 * G, 2.75 * G, 0.6)], extra ?? []),
        front: front, rear: rear, data: data })
}
COM.reference("rubidium_standard", "Rubidium Frequency Standard", "Rb", "rubidium frequency standard atomic clock reference 10 mhz holdover", "Rb 10MHz",
    [["OUT_10M_1", 6, "bnc", "10M", #{ name: "10 MHz OUT 1", type: "output" }], ["OUT_10M_2", 7, "bnc", "", #{ name: "10 MHz OUT 2", type: "output" }],
        ["PPS_OUT", 9, "bnc", "1PPS", #{ name: "1PPS OUT", type: "output" }]],
    [["PPS_IN", 2, "bnc", "1PPS IN (discipline)", #{ type: "input" }], ["DC_IN", 10, "pwr", "24 V DC", #{ type: "power_in" }]], (),
    #{ Stability: "5e-11 / 1 s" });
COM.reference("gpsdo", "GPS-Disciplined Oscillator", "GPSDO", "gpsdo gps disciplined oscillator gnss reference 10 mhz 1pps ocxo", "GPSDO",
    [["OUT_10M_1", 6, "bnc", "10M", #{ name: "10 MHz OUT 1", type: "output" }], ["OUT_10M_2", 7, "bnc", "", #{ name: "10 MHz OUT 2", type: "output" }],
        ["PPS_OUT", 9, "bnc", "1PPS", #{ name: "1PPS OUT", type: "output" }]],
    [["ANT", 2, "n", "GNSS ANT", #{ type: "input" }], LAN(4), ["DC_IN", 10, "pwr", "AC / DC IN", #{ type: "power_in" }]], (),
    #{ Stability: "1e-12 / 1 day" });
COM.reference("distribution_amplifier", "Reference Distribution Amplifier", "DA", "distribution amplifier 10 mhz reference splitter clock distribution", "10M DIST",
    [["OUT1", 6, "bnc", "1", #{ type: "output" }], ["OUT2", 7, "bnc", "2", #{ type: "output" }], ["OUT3", 8, "bnc", "3", #{ type: "output" }], ["OUT4", 9, "bnc", "4", #{ type: "output" }],
        ["OUT5", 10, "bnc", "5", #{ type: "output" }]],
    [["IN", 2, "bnc", "REF IN", #{ type: "input" }]], (), #{ FrequencyRange: "1 - 100 MHz" });
// the reference symbols carry their LEDs on the right; front ports along the bottom.

// =================================================================================================
let PRB = C::category("probes", "Probes & RF Accessories");

// probes: tip on the left, BNC / connector on the right
// (called on the category: PRB.probe(...))
fn probe(id, name, value, kw, body, tipName, connName, connKind, extraPorts, data) {
    let w = 12 * G;
    let h = 4 * G;
    let art = S::join(body.call(w, h));
    this.add(K::device(#{ id: id, name: name, prefix: "PR", value: value, keywords: kw + " probe instrument accessory", w: w, h: h, frame: false,
        body: [0, 0, w, h], art: art,
        ports: cat2([["TIP", "l", 2 * G, "none", #{ name: tipName ?? "Tip", type: "input" }], ["OUT", "r", 2 * G, "none", #{ name: connName ?? "BNC out", type: "output" }]],
            extraPorts ?? []),
        data: tedata(data), label: "below" }))
}
fn pen(w, h, x0, x1, extra) {
    // slim probe body from x0 to x1 on the centre line, cable to the right connector
    let y = h / 2;
    let a = [S::line(0, y, 0.8 * G, y), S::poly([0.8 * G, y, 1.4 * G, y - 0.5, 1.4 * G, y + 0.5], true, "bg"),
        K::rrect(1.4 * G, y - 0.55 * G, x0 - 1.4 * G, 1.1 * G, 0.4, "bg"), S::line(x0, y - 0.8 * G, x0, y + 0.8 * G),
        K::rrect(x0 + 0.1 * G, y - 0.6 * G, x1 - x0 - 0.1 * G, 1.2 * G, 0.5, "bg"),
        S::path((), ["M", x1, y], ["C", x1 + 1.2 * G, y + 1.4 * G, w - 2.6 * G, y - 1.2 * G, w - 1.6 * G, y]),
        S::rect(w - 1.6 * G, y - 0.5 * G, 1.0 * G, 1.0 * G, "bg"), S::line(w - 0.6 * G, y, w, y)];
    a += S::join(extra ?? []);
    a
}
PRB.probe("passive_probe", "Passive Probe 10:1", "10:1", "passive probe 10x 10:1 scope probe oscilloscope",
    |w, h| pen(w, h, 4 * G, 6.6 * G, [S::text("10:1", 5.3 * G, h / 2, 0.7), S::path((), ["M", 2.6 * G, h / 2 + 0.55 * G], ["Q", 2.6 * G, h - 0.2, 1.2 * G, h - 0.2])]),
    "Tip", "BNC out", (), [["GND", "b", 1 * G, "none", #{ name: "Ground lead", edge: 3.9 * G }]], #{ Bandwidth: "500 MHz", Attenuation: "10:1" });
PRB.probe("active_probe", "Active Probe", "Active", "active probe fet probe high impedance low capacitance scope",
    |w, h| pen(w, h, 3.6 * G, 7.2 * G, [S::text("ACT", 5.4 * G, h / 2, 0.8), S::path((), ["M", 2.4 * G, h / 2 + 0.55 * G], ["Q", 2.4 * G, h - 0.2, 1.2 * G, h - 0.2])]),
    "Tip", "Probe interface", (), [["GND", "b", 1 * G, "none", #{ name: "Ground lead", edge: 3.9 * G }]], #{ Bandwidth: "4 GHz", Attenuation: "10:1" });
PRB.probe("differential_probe", "Differential Probe", "Diff", "differential probe high voltage isolated diff probe scope",
    |w, h| {
        let y = h / 2;
        [S::line(0, 1 * G, 1 * G, 1 * G), S::line(0, 3 * G, 1 * G, 3 * G), S::line(1 * G, 1 * G, 2 * G, y - 0.4 * G), S::line(1 * G, 3 * G, 2 * G, y + 0.4 * G),
            S::text("+", 0.6 * G, 0.6 * G, 0.7), S::text("-", 0.6 * G, 2.6 * G, 0.7),
            K::rrect(2 * G, y - 0.9 * G, 5.2 * G, 1.8 * G, 0.5, "bg"), S::text("DIFF", 4.6 * G, y, 0.8),
            S::path((), ["M", 7.2 * G, y], ["C", 8.4 * G, y + 1.4 * G, w - 2.6 * G, y - 1.2 * G, w - 1.6 * G, y]), S::rect(w - 1.6 * G, y - 0.5 * G, 1.0 * G, 1.0 * G, "bg"),
            S::line(w - 0.6 * G, y, w, y)]
    }, (), "BNC out", (), (), #{ Bandwidth: "100 MHz", Attenuation: "50:1 / 500:1" });
// the differential probe's tips: +IN / -IN instead of a single tip
{
    let s = PRB.symbols[-1];
    s.pins[0] = S::pin("IN_P", "+IN", 0, 1 * G, "left", "input");
    s.pins.insert(1, S::pin("IN_N", "-IN", 0, 3 * G, "left", "input"));
    // remove the auto lead/glyph-less tip lead drawn at (0, 2G): none was drawn (edge at the box)
    PRB.symbols[-1] = s;
}
PRB.probe("hv_probe", "High-Voltage Probe", "HV", "high voltage probe hv 1000:1 scope",
    |w, h| { pen(w, h, 5 * G, 7 * G, [S::text("HV", 3.2 * G, h / 2, 0.8), S::line(1.8 * G, h / 2 - 0.55 * G, 1.8 * G, h / 2 + 0.55 * G),
        S::line(2.2 * G, h / 2 - 0.55 * G, 2.2 * G, h / 2 + 0.55 * G), S::path((), ["M", 4.2 * G, h / 2 + 0.55 * G], ["Q", 4.2 * G, h - 0.2, 1.2 * G, h - 0.2])])},
    "Tip", "BNC out", (), [["GND", "b", 1 * G, "none", #{ name: "Ground lead", edge: 3.9 * G }]], #{ Bandwidth: "75 MHz", Attenuation: "1000:1" });
PRB.probe("current_probe", "Current Probe (clamp)", "I-probe", "current probe clamp ac dc hall current clamp scope",
    |w, h| {
        let cx = 2 * G;
        let cy = 2 * G;
        [S::path("bg", ["M", cx + 0.2 * G, cy - 1.6 * G], ["A", 1.6 * G, true, false, cx + 0.2 * G, cy + 1.6 * G], ["L", cx + 0.2 * G, cy + 1.0 * G],
            ["A", 1.0 * G, true, true, cx + 0.2 * G, cy - 1.0 * G], ["Z"]), S::rect(cx + 0.2 * G, cy - 1.6 * G, 3 * G, 3.2 * G, "bg"),
            S::text("A", cx + 1.7 * G, cy, 1.2), S::path((), ["M", cx + 3.2 * G, cy], ["C", 7 * G, cy + 1.4 * G, w - 2.6 * G, cy - 1.2 * G, w - 1.6 * G, cy]),
            S::rect(w - 1.6 * G, cy - 0.5 * G, 1.0 * G, 1.0 * G, "bg"), S::line(w - 0.6 * G, cy, w, cy)]
    }, "Conductor (jaw)", "BNC out", (), (), #{ Bandwidth: "50 MHz", Range: "30 A" });
PRB.probe("near_field_probe", "Near-Field Probe (H-field loop)", "H-probe", "near field probe h field loop e field emc sniffer emi",
    |w, h| {
        let y = h / 2;
        [S::circle(1.5 * G, y, 1.1 * G), S::line(2.6 * G, y, 7 * G, y), S::line(2.6 * G, y - 0.3 * G, 7 * G, y - 0.3 * G),
            S::rect(7 * G, y - 0.5 * G, 1.2 * G, 1.0 * G, "bg"), S::path((), ["M", 8.2 * G, y], ["Q", 9.5 * G, y + 1.0 * G, w - 1.6 * G, y]),
            S::rect(w - 1.6 * G, y - 0.5 * G, 1.0 * G, 1.0 * G, "bg"), S::line(w - 0.6 * G, y, w, y)]
    }, "Field (loop)", "SMA out", (), (), #{ FrequencyRange: "30 MHz - 3 GHz" });

{ // LISN (box with EUT / mains / RF out)
    PRB.add(K::device(#{ id: "lisn", name: "LISN", prefix: "TE", value: "LISN", w: 10 * G, h: 6 * G, frame: false,
        keywords: "lisn line impedance stabilization network artificial mains network amn emc conducted emissions instrument accessory",
        art: [K::rrect(0, 0, 10 * G, 6 * G, 0.6, "bg"), S::text("LISN", 5 * G, 1.4 * G, 1.3), S::text("50uH / 50 Ohm", 5 * G, 2.6 * G, 0.65),
            C::vcoil(4 * G, 3.4 * G, 4.8 * G, 3, ()), S::line(4 * G, 3.2 * G, 4 * G, 3.4 * G)],
        ports: [["MAINS_L", "l", 2 * G, "pwr", #{ name: "Mains L", type: "power_in" }], ["MAINS_N", "l", 4 * G, "pwr", #{ name: "Mains N", type: "power_in" }],
            ["EUT_L", "r", 2 * G, "pwr", #{ name: "EUT L", type: "power_out" }], ["EUT_N", "r", 4 * G, "pwr", #{ name: "EUT N", type: "power_out" }],
            ["RF_OUT", "b", 6 * G, "bnc", #{ name: "RF out (to receiver)", type: "output" }], ["CTRL", "b", 3 * G, "con", #{ name: "Line select" }], ["PE", "t", 5 * G, "banana", #{ name: "PE / ground" }]],
        data: tedata(#{ FrequencyRange: "9 kHz - 30 MHz", Standard: "CISPR 16-1-2" }) }));
}

// inline coax accessories (4G high, ports at mid height)
PRB.inline(#{ id: "attenuator_fixed", name: "Coaxial Attenuator (fixed)", value: "10 dB", w: 6, prefix: "AT",
    keywords: "coaxial attenuator fixed pad rf 10 db 20 db sma n", n1: "PORT1", n2: "PORT2",
    art: [S::line(0, 2 * G, 0.6 * G, 2 * G), S::line(5.4 * G, 2 * G, 6 * G, 2 * G), S::rect(0.6 * G, 1.4 * G, 0.8 * G, 1.2 * G, "bg"), S::rect(4.6 * G, 1.4 * G, 0.8 * G, 1.2 * G, "bg"),
        K::rrect(1.4 * G, 1.0 * G, 3.2 * G, 2 * G, 0.4, "bg"), S::text("10dB", 3 * G, 2 * G, 0.85)], data: #{ Attenuation: "10 dB", FrequencyRange: "DC - 18 GHz" } });
PRB.bench(#{ id: "step_attenuator", name: "Step Attenuator (manual / programmable)", value: "0-110 dB", w: 8, h: 5, prefix: "AT", screen: false, ctrl: "none",
    keywords: "step attenuator programmable manual attenuator rf 0-110 db",
    art: [S::circle(2.8 * G, 2.6 * G, 1.1 * G), S::circle(2.8 * G, 2.6 * G, 0.6 * G), S::line(2.8 * G, 2.6 * G, 2.8 * G, 1.5 * G), S::circle(5.6 * G, 2.6 * G, 0.8 * G),
        S::line(5.6 * G, 2.6 * G, 6.2 * G, 2.0 * G), S::text("x10", 2.8 * G, 4.1 * G, 0.6), S::text("x1", 5.6 * G, 4.1 * G, 0.6)],
    front: [], rear: [], data: #{ Attenuation: "0 - 110 dB", FrequencyRange: "DC - 26.5 GHz" } });
{ // the step attenuator's ports are left / right
    let s = PRB.symbols[-1];
    s.pins = [S::pin("PORT1", "PORT1", 0, 3 * G, "left"), S::pin("PORT2", "PORT2", 8 * G, 3 * G, "right")];
    s.graphics += S::join(K::glyph("n", 0, 3 * G, "l"), K::glyph("n", 8 * G, 3 * G, "r"));
    PRB.symbols[-1] = s;
}
PRB.inline(#{ id: "dc_block", name: "DC Block", value: "DC block", w: 6, prefix: "TE", keywords: "dc block blocking capacitor inner outer rf",
    art: [S::line(0, 2 * G, 0.6 * G, 2 * G), S::line(5.4 * G, 2 * G, 6 * G, 2 * G), K::rrect(0.6 * G, 1.2 * G, 4.8 * G, 1.6 * G, 0.4, "bg"),
        S::line(1.0 * G, 2 * G, 2.8 * G, 2 * G), S::line(3.2 * G, 2 * G, 5.0 * G, 2 * G), S::line(2.8 * G, 1.5 * G, 2.8 * G, 2.5 * G), S::line(3.2 * G, 1.5 * G, 3.2 * G, 2.5 * G)],
    data: #{ FrequencyRange: "10 MHz - 18 GHz", MaxVoltage: "50 V" } });
PRB.inline(#{ id: "bias_tee", name: "Bias Tee", value: "Bias tee", w: 6, h: 6, y: 2, prefix: "TE", keywords: "bias tee dc feed rf choke",
    p1: "RF", n1: "RF", p2: "RF_DC", n2: "RF+DC",
    art: [S::line(0, 2 * G, 0.6 * G, 2 * G), S::line(5.4 * G, 2 * G, 6 * G, 2 * G), K::rrect(0.6 * G, 0.8 * G, 4.8 * G, 3.6 * G, 0.4, "bg"),
        S::line(1.0 * G, 2 * G, 2.2 * G, 2 * G), S::line(2.2 * G, 1.5 * G, 2.2 * G, 2.5 * G), S::line(2.6 * G, 1.5 * G, 2.6 * G, 2.5 * G), S::line(2.6 * G, 2 * G, 5 * G, 2 * G),
        S::dot(3.8 * G, 2 * G, 0.3), C::vcoil(3.8 * G, 2 * G, 3.6 * G, 3, ()), S::line(3.8 * G, 3.6 * G, 3.8 * G, 4.4 * G),
        S::line(3 * G, 4.4 * G, 3 * G, 6 * G)],
    extra: [["DC", "b", 3 * G, "none", #{ name: "DC bias", type: "power_in", edge: 4.4 * G }]], data: #{ FrequencyRange: "10 MHz - 26.5 GHz", MaxCurrent: "500 mA" } });
{
    // tidy: the coil line joins the DC port through a short horizontal run
    PRB.symbols[-1].graphics.push(S::line(3 * G, 4.4 * G, 3.8 * G, 4.4 * G));
}
PRB.inline(#{ id: "directional_coupler", name: "Directional Coupler (test fixture)", value: "20 dB", w: 8, h: 6, y: 2, prefix: "TE",
    keywords: "directional coupler test fixture coupled port sampling reflectometer bridge", p1: "IN", n1: "IN", p2: "OUT", n2: "OUT",
    art: [S::line(0, 2 * G, 0.6 * G, 2 * G), S::line(7.4 * G, 2 * G, 8 * G, 2 * G), K::rrect(0.6 * G, 0.8 * G, 6.8 * G, 3.8 * G, 0.4, "bg"),
        S::line(0.6 * G, 2 * G, 7.4 * G, 2 * G), S::line(2 * G, 3 * G, 6 * G, 3 * G), S::head(5.6 * G, 3 * G, 1, 0, 0.8, 0.35), S::line(6 * G, 3 * G, 6 * G, 4.6 * G),
        S::line(2 * G, 3 * G, 2 * G, 4.6 * G), S::text("-20dB", 4 * G, 4 * G, 0.7)],
    extra: [["CPL", "b", 6 * G, "sma", #{ name: "Coupled (fwd)", type: "output", edge: 4.6 * G }], ["CPL_REV", "b", 2 * G, "sma", #{ name: "Coupled (rev) / ISO", type: "output", edge: 4.6 * G }]],
    data: #{ Coupling: "20 dB", Directivity: "35 dB", FrequencyRange: "1 - 18 GHz" } });
PRB.inline(#{ id: "termination", name: "Termination 50 Ohm", value: "50 Ohm", w: 4, h: 4, prefix: "TE", keywords: "termination load 50 ohm terminator dummy load matched",
    p1: "PORT", n1: "PORT", p2: "NC", n2: "(none)",
    art: [S::line(0, 2 * G, 0.6 * G, 2 * G), K::rrect(0.6 * G, 1.0 * G, 2.8 * G, 2 * G, 0.5, "bg"), S::text("50", 2 * G, 2 * G, 0.9)],
    data: #{ FrequencyRange: "DC - 18 GHz" } });
{ // termination is a one-port: drop the dummy second pin
    PRB.symbols[-1].pins.remove(1);
}
PRB.inline(#{ id: "rf_cable", name: "Test Cable (phase stable)", value: "Test cable", w: 12, h: 4, prefix: "W", keywords: "test cable phase stable coax cable assembly rf vna cable",
    art: [S::rect(0, 1.5 * G, 1.4 * G, 1 * G, "bg"), S::rect(10.6 * G, 1.5 * G, 1.4 * G, 1 * G, "bg"),
        S::path((), ["M", 1.4 * G, 2 * G], ["C", 4 * G, 0.2 * G, 8 * G, 3.8 * G, 10.6 * G, 2 * G])],
    data: #{ FrequencyRange: "DC - 26.5 GHz", Length: "1 m" } });
PRB.add(K::device(#{ id: "cal_kit", name: "Calibration Kit (SOLT)", prefix: "TE", value: "Cal kit", w: 12 * G, h: 6 * G, frame: false,
    keywords: "calibration kit cal kit solt short open load thru vna standards instrument accessory",
    art: {
        let a = [K::rrect(0, 0.6 * G, 12 * G, 5.4 * G, 0.6, "bg"), S::rect(4.5 * G, 0, 3 * G, 0.6 * G, "bg")];
        let labels = ["S", "O", "L", "T"];
        for i in 0..=3 {
            let x = 1.5 * G + i * 3 * G;
            a.push(S::circle(x, 2.6 * G, 0.9 * G));
            a.push(S::circle(x, 2.6 * G, 0.45 * G));
            a.push(S::text(labels[i], x, 4.5 * G, 1.0));
        }
        a
    },
    ports: [], data: tedata(#{ Connector: "3.5 mm", FrequencyRange: "DC - 26.5 GHz" }) }));
{ // cal kit: a single connection point (the case) so it can be tied to a VNA in a setup drawing
    PRB.symbols[-1].pins = [S::pin("KIT", "Kit", 6 * G, 6 * G, "down")];
}
PRB.bench(#{ id: "ecal_module", name: "Electronic Calibration Module", value: "ECal", w: 8, h: 4, screen: false, ctrl: "none",
    keywords: "ecal electronic calibration module automatic vna calibration",
    art: [S::text("ECAL", 4 * G, 1.6 * G, 1.0)],
    front: [["A", 2, "n", "A", #{ name: "Port A" }], ["B", 6, "n", "B", #{ name: "Port B" }]], rear: [USB(4)], data: #{ FrequencyRange: "300 kHz - 26.5 GHz" } });

// =================================================================================================
let ENV = C::category("chambers", "Chambers & Antenna Test");

// (called on the category: ENV.chamber(...))
fn chamber(id, name, value, kw, art, ports, data, w, h) {
    let w = (w ?? 12) * G;
    let h = (h ?? 10) * G;
    this.add(K::device(#{ id: id, name: name, prefix: "TE", value: value, keywords: kw + " instrument test equipment", w: w, h: h, frame: false,
        art: S::join([K::rrect(0, 0, w, h, 0.6, "bg")], art.call(w, h)), ports: ports, data: tedata(data) }))
}
ENV.chamber("climatic_chamber", "Climatic / Thermal Chamber", "Chamber", "climatic chamber thermal chamber temperature humidity environmental test oven",
    |w, h| {
        [S::rect(1 * G, 1 * G, 7 * G, 8 * G), K::rrect(2.5 * G, 2.5 * G, 4 * G, 4 * G, 0.5, ()), S::line(7.6 * G, 4 * G, 7.6 * G, 6 * G),
            S::rect(9 * G, 1 * G, 2.2 * G, 1.6 * G), S::text("-40C", 10.1 * G, 1.8 * G, 0.6), S::circle(10.1 * G, 4 * G, 0.6 * G), K::leds(9.4 * G, 5.6 * G, 3, 0.7, 0.2),
            S::text("+85C", 10.1 * G, 7 * G, 0.6)]
    },
    [["FEEDTHRU1", "l", 3 * G, "bnc", #{ name: "Feed-through 1" }], ["FEEDTHRU2", "l", 5 * G, "bnc", #{ name: "Feed-through 2" }], ["PORTHOLE", "t", 4 * G, "none", #{ name: "Cable port" }],
        ["LAN", "r", 9 * G, "rj", #{ name: "LAN" }], ["power", "b", 10 * G]],
    #{ TemperatureRange: "-40 to +180 C", Humidity: "10-98 %RH" }, (), ());
ENV.chamber("anechoic_chamber", "Anechoic Chamber", "Anechoic", "anechoic chamber emc ota antenna measurement absorber shielded room semi anechoic",
    |w, h| {
        let a = [];
        // absorber pyramids along the walls
        let n = 8;
        for i in 0..n {
            let x = 0.5 * G + i * (w - 1 * G) / n;
            let s = (w - 1 * G) / n;
            a.push(S::poly([x, 0.5 * G, x + s / 2, 1.5 * G, x + s, 0.5 * G]));
            a.push(S::poly([x, h - 0.5 * G, x + s / 2, h - 1.5 * G, x + s, h - 0.5 * G]));
        }
        for i in 0..=5 {
            let y = 1.5 * G + i * (h - 3 * G) / 6;
            let s = (h - 3 * G) / 6;
            a.push(S::poly([0.5 * G, y, 1.5 * G, y + s / 2, 0.5 * G, y + s]));
            a.push(S::poly([w - 0.5 * G, y, w - 1.5 * G, y + s / 2, w - 0.5 * G, y + s]));
        }
        a.push(S::rect(0.5 * G, 0.5 * G, w - 1 * G, h - 1 * G));
        // horn antenna (left) and DUT on a turntable (right)
        a.push(S::poly([2 * G, 4.5 * G, 3.6 * G, 3.6 * G, 3.6 * G, 6.4 * G, 2 * G, 5.5 * G], true, "bg"));
        a.push(S::line(2 * G, 5 * G, 2 * G, 7 * G));
        a.push(K::ellipse(8.6 * G, 7 * G, 1.6 * G, 0.5 * G, ()));
        a.push(S::rect(8 * G, 4.6 * G, 1.2 * G, 2.4 * G, "bg"));
        a.push(S::text("DUT", 8.6 * G, 5.8 * G, 0.6));
        a.push(K::radiate(3.6 * G, 5 * G, 1 * G, 0.6 * G, 2, "r"));
        a
    },
    [["ANT", "l", 5 * G, "n", #{ name: "Measurement antenna", type: "bidirectional" }], ["DUT", "r", 5 * G, "n", #{ name: "DUT feed-through", type: "bidirectional" }],
        ["POSITIONER", "b", 9 * G, "con", #{ name: "Positioner control" }], ["FILTER", "b", 3 * G, "pwr", #{ name: "Mains filter" }]],
    #{ FrequencyRange: "30 MHz - 40 GHz" }, (), ());
ENV.chamber("antenna_positioner", "Antenna Under Test / Positioner", "AUT", "antenna under test aut positioner turntable azimuth elevation ota",
    |w, h| {
        [S::poly([3.4 * G, 1.2 * G, 8.6 * G, 1.2 * G, 7.2 * G, 3.4 * G, 4.8 * G, 3.4 * G], true, "bg"), S::text("AUT", 6 * G, 2.2 * G, 1.0),
            S::line(6 * G, 3.4 * G, 6 * G, 5 * G), S::rect(4.6 * G, 5 * G, 2.8 * G, 1.6 * G, "bg"), S::text("EL", 6 * G, 5.8 * G, 0.7),
            S::line(6 * G, 6.6 * G, 6 * G, 7.4 * G), K::ellipse(6 * G, 7.9 * G, 3 * G, 0.6 * G, "bg"), S::text("AZ", 6 * G, 7.9 * G, 0.7),
            S::arc(9.2 * G, 6.6 * G, 1.2 * G, false, true, 9.2 * G, 9.0 * G)]
    },
    [["RF", "l", 2 * G, "sma", #{ name: "AUT RF", type: "bidirectional" }], ["CTRL", "r", 6 * G, "con", #{ name: "Positioner control" }]],
    #{ FrequencyRange: "0.7 - 40 GHz" }, 12, 10);
ENV.chamber("gtem_cell", "GTEM Cell", "GTEM", "gtem cell tem cell immunity emissions emc wedge",
    |w, h| {
        [S::poly([1 * G, 4 * G, 11 * G, 0.8 * G, 11 * G, 7.2 * G], true), S::line(1 * G, 4 * G, 11 * G, 4 * G), S::rect(6 * G, 4.4 * G, 1.4 * G, 1.2 * G, "bg"),
            S::text("EUT", 6.7 * G, 6.4 * G, 0.6)]
    },
    [["RF", "l", 4 * G, "n", #{ name: "RF input (apex)", type: "bidirectional" }], ["FEEDTHRU", "b", 7 * G, "bnc", #{ name: "EUT feed-through" }]],
    #{ FrequencyRange: "DC - 18 GHz" }, 12, 8);
ENV.chamber("shielded_box", "RF Shielded Test Box", "Shield box", "rf shielded box shield enclosure faraday cage isolation test box",
    |w, h| {
        [S::rect(1 * G, 1 * G, w - 2 * G, h - 2 * G), S::line(1 * G, 2 * G, w - 1 * G, 2 * G), S::rect(3.5 * G, 3.2 * G, 3 * G, 2 * G, "bg"), S::text("DUT", 5 * G, 4.2 * G, 0.8)]
    },
    [["RF1", "l", 3 * G, "sma", #{ name: "RF feed-through 1", type: "bidirectional" }], ["RF2", "l", 5 * G, "sma", #{ name: "RF feed-through 2", type: "bidirectional" }],
        ["USB", "r", 3 * G, "usb", #{ name: "USB filter" }], ["LAN", "r", 5 * G, "rj", #{ name: "LAN filter" }]],
    #{ Isolation: "> 80 dB" }, 10, 7);
ENV.chamber("reference_horn", "Reference Horn Antenna", "Horn", "reference horn antenna standard gain horn double ridged emc",
    |w, h| {
        [S::poly([2.4 * G, 2.6 * G, 7.4 * G, 0.6 * G, 7.4 * G, 5.4 * G, 2.4 * G, 3.4 * G], true, "bg"), S::line(2.4 * G, 3 * G, 7.4 * G, 2.6 * G),
            S::line(2.4 * G, 3 * G, 7.4 * G, 3.4 * G), S::rect(1.4 * G, 2.5 * G, 1 * G, 1 * G, "bg")]
    },
    [["RF", "l", 3 * G, "n", #{ name: "RF (N)", type: "bidirectional", edge: 1.4 * G }]], #{ FrequencyRange: "1 - 18 GHz", Gain: "15 dBi" }, 8, 6);
// reference horn: drop the rounded frame (free-standing antenna)
{
    ENV.symbols[-1].graphics.remove(0);
}

#{ id: "instruments", name: "Test & Measurement", order: 50, categories: [OSC, SPA, NA, SRC, DC, COM, PRB, ENV] }
