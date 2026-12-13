// rf.rhai — built-in RF / microwave library. Two-port blocks share a 4G x 4G box with the ports at
// (0, 2G) and (4G, 2G), so a chain of blocks lines up. Blocks carry RF cascade data (Prop.Gain,
// NF, IIP3/OIP3, P1dB, Frequency) read by scripts/lib/rf.lua; filters add Response/Fc/BW, mixers LO/Side,
// multipliers FreqMult (frequency plan of the RF link budget).

import "common" as C;

// Adds a symbol to a category (CAT.add(sym)); returns it.
fn add(sym) {
    this.symbols.push(sym);
    sym
}

let W = 4 * G;
let Y = 2 * G;

// t: id, name, value, prefix, keywords, data, graphics (body), lead = [x1, x2]
// (called on a category: CAT.rf2(t))
fn rf2(t) {
    let W = 4 * G;
    let Y = 2 * G;
    let x1 = 0.5 * G;
    let x2 = 3.5 * G;
    if C::truthy(t.lead) {
        x1 = t.lead[0];
        x2 = t.lead[1];
    }
    let g = S::join(if C::truthy(t.noLeads) { [] } else { [S::line(0, Y, x1, Y), S::line(x2, Y, W, Y)] }, t.graphics ?? []);
    this.add(#{ id: t.id, name: t.name, prefix: t.prefix ?? "U", value: t.value, keywords: t.keywords, data: t.data,
        description: t.description, size: [W, 4 * G], graphics: g, styles: t.styles, label: t.label ?? "below",
        pins: [S::pin(1, t.pins?[0] ?? "IN", 0, Y, "left", "input"), S::pin(2, t.pins?[1] ?? "OUT", W, Y, "right", "output")] })
}
fn sq(caption, ch) { C::block(0.5 * G, 0.5 * G, 3 * G, 3 * G, caption, ch) }

// =================================================================================================
let AMP = C::category("amplifiers", "Amplifiers");
// (called on a category: CAT.amp(...))
fn amp(id, name, value, caption, data, kw, extra) {
    let Y = 2 * G;
    let g = [S::poly([0.5 * G, 0.25 * G, 3.5 * G, Y, 0.5 * G, 3.75 * G], true, "bg")];
    if C::truthy(caption) && caption != "" { g.push(S::text(caption, 1.45 * G, Y, 1.1)) }
    for it in extra ?? [] { g.push(it) }
    this.rf2(#{ id: id, name: name, value: value, keywords: kw, data: data, graphics: g })
}
AMP.amp("amplifier", "Amplifier", "AMP", "", #{ Gain: 15, NF: 3, OIP3: 30, P1dB: 18, Frequency: "2.4 GHz" }, "amplifier gain block rf", ());
AMP.amp("lna", "Low Noise Amplifier", "LNA", "LNA", #{ Gain: 18, NF: 1.2, OIP3: 30, P1dB: 16, Frequency: "2.4 GHz" }, "lna low noise amplifier receiver", ());
AMP.amp("pa", "Power Amplifier", "PA", "PA", #{ Gain: 25, NF: 6, OIP3: 45, P1dB: 33, Frequency: "2.4 GHz" }, "pa power amplifier transmitter hpa", ());
AMP.amp("driver_amp", "Driver Amplifier", "DRV", "DRV", #{ Gain: 15, NF: 4, OIP3: 38, P1dB: 24, Frequency: "2.4 GHz" }, "driver amplifier pre-amplifier", ());
AMP.amp("vga", "Variable Gain Amplifier", "VGA", "", #{ Gain: 20, NF: 5, OIP3: 28, P1dB: 15, Frequency: "2.4 GHz" }, "vga variable gain amplifier agc",
    S::arrow(0.6 * G, 3.4 * G, 2.9 * G, 0.6 * G, 0.9));
AMP.amp("limiting_amp", "Limiting Amplifier", "LIM", "LIM", #{ Gain: 30, NF: 6, P1dB: 5, Frequency: "70 MHz" }, "limiting amplifier limiter if", ());
AMP.amp("log_amp", "Logarithmic Amplifier", "LOG", "LOG", #{ Gain: 0, NF: 8 }, "log logarithmic amplifier detector", ());
AMP.amp("buffer_amp", "Buffer Amplifier", "BUF", "x1", #{ Gain: 0, NF: 6, OIP3: 35, P1dB: 18 }, "buffer isolation amplifier", ());
{
    AMP.amp("amp_diff", "Differential Amplifier", "DIFF", "", #{ Gain: 12, NF: 6, OIP3: 32, P1dB: 16 }, "differential amplifier balanced", ());
    let s = AMP.symbols[-1];
    s.graphics[0] = S::line(0, G, 0.5 * G, G);
    s.graphics[1] = S::line(3.5 * G, Y, W, Y);
    s.graphics.push(S::line(0, 3 * G, 0.5 * G, 3 * G));
    s.graphics.push(S::text("+", 0.95 * G, G, 1.0));
    s.graphics.push(S::text("-", 0.95 * G, 3 * G, 1.0));
    s.pins = [S::pin(1, "IN+", 0, G, "left", "input"), S::pin(3, "IN-", 0, 3 * G, "left", "input"), S::pin(2, "OUT", W, Y, "right", "output")];
    AMP.symbols[-1] = s;
}
AMP.amp("amp_doherty", "Doherty Amplifier", "DOH", "DOH", #{ Gain: 14, NF: 7, OIP3: 50, P1dB: 46 }, "doherty power amplifier efficient", ());

// =================================================================================================
let MIX = C::category("mixers", "Mixers & Modulators");
fn mixerGlyph(cx, cy, r) {
    let d = r * 0.7071;
    [S::circle(cx, cy, r, "bg"), S::line(cx - d, cy - d, cx + d, cy + d), S::line(cx + d, cy - d, cx - d, cy + d)]
}
// (called on a category: CAT.mixer(...))
fn mixer(id, name, value, data, kw, caption) {
    let W = 4 * G;
    let Y = 2 * G;
    let g = S::join([S::line(0, Y, 0.5 * G, Y), S::line(3.5 * G, Y, W, Y), S::line(2 * G, 3.5 * G, 2 * G, 4 * G)], mixerGlyph(2 * G, Y, 1.5 * G));
    if C::truthy(caption) { g.push(S::text(caption, 2 * G, 0.2 * G, 0.9)) }
    this.add(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, data: data, size: [W, 4 * G], graphics: g,
        pins: [S::pin("RF", "RF", 0, Y, "left", "input"), S::pin("IF", "IF", W, Y, "right", "output"), S::pin("LO", "LO", 2 * G, 4 * G, "down", "input")] })
}
MIX.mixer("mixer", "Mixer (double balanced)", "DBM", #{ Gain: -7, NF: 7, IIP3: 15, IP1dB: 5, LO: "2.33 GHz", Side: "low", Frequency: "0.5-3 GHz" }, "mixer dbm double balanced downconverter upconverter", ());
MIX.mixer("mixer_single", "Mixer (single balanced)", "SBM", #{ Gain: -6, NF: 6.5, IIP3: 8, IP1dB: -2, LO: "2.33 GHz", Side: "low" }, "mixer single balanced", ());
MIX.mixer("mixer_active", "Active Mixer", "MIX", #{ Gain: 8, NF: 10, IIP3: 12, IP1dB: 2, LO: "2.33 GHz", Side: "low" }, "active mixer gilbert cell", ());
MIX.mixer("mixer_harmonic", "Harmonic Mixer", "HM", #{ Gain: -12, NF: 12, IIP3: 10, IP1dB: 0, LO: "1.165 GHz", LOMult: 2, Side: "low" }, "harmonic mixer subharmonic", "2x");
// (called on a category: CAT.iq(...))
fn iq(id, name, value, isMod, kw, data) {
    let g = [S::rect(G, 0.5 * G, 4 * G, 5 * G, "bg")];
    g += mixerGlyph(2.4 * G, 1.7 * G, 0.6 * G);
    g += mixerGlyph(2.4 * G, 4.3 * G, 0.6 * G);
    g.push(S::text("90°", 3.8 * G, 3 * G, 0.9));
    g.push(S::line(0, 3 * G, G, 3 * G));
    g.push(S::line(5 * G, 2 * G, 6 * G, 2 * G));
    g.push(S::line(5 * G, 4 * G, 6 * G, 4 * G));
    g.push(S::line(3 * G, 5.5 * G, 3 * G, 6 * G));
    g.push(S::text("I", 4.6 * G, 2 * G, 1.0));
    g.push(S::text("Q", 4.6 * G, 4 * G, 1.0));
    let pins = if isMod {
        [S::pin("I", "I", 6 * G, 2 * G, "right", "input"), S::pin("Q", "Q", 6 * G, 4 * G, "right", "input"), S::pin("RF", "RF", 0, 3 * G, "left", "output"),
            S::pin("LO", "LO", 3 * G, 6 * G, "down", "input")]
    } else {
        [S::pin("RF", "RF", 0, 3 * G, "left", "input"), S::pin("I", "I", 6 * G, 2 * G, "right", "output"), S::pin("Q", "Q", 6 * G, 4 * G, "right", "output"),
            S::pin("LO", "LO", 3 * G, 6 * G, "down", "input")]
    };
    this.add(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, data: data, size: [6 * G, 6 * G], graphics: g, pins: pins })
}
MIX.iq("mixer_iq", "IQ Demodulator", "IQ DEMOD", false, "iq mixer demodulator quadrature downconverter zero-if", #{ Gain: 4, NF: 12, IIP3: 20, IP1dB: 10, LO: "2.4 GHz" });
MIX.iq("modulator_iq", "IQ Modulator", "IQ MOD", true, "iq modulator quadrature upconverter", ());
MIX.iq("mixer_ir", "Image Reject Mixer", "IRM", false, "image reject mixer hartley weaver", #{ Gain: -8, NF: 9, IIP3: 18, IP1dB: 8, LO: "2.33 GHz", Side: "low", ImageRej: 30 });
MIX.add(#{ id: "summer", name: "Summer / Adder", prefix: "U", value: "SUM", keywords: "summer adder combiner sigma",
    size: [W, 4 * G], graphics: [S::circle(2 * G, Y, 1.2 * G, "bg"), S::line(0, Y, 0.8 * G, Y), S::line(3.2 * G, Y, W, Y), S::line(2 * G, 3.2 * G, 2 * G, 4 * G),
        S::line(1.4 * G, Y, 2.6 * G, Y), S::line(2 * G, 1.4 * G, 2 * G, 2.6 * G)],
    pins: [S::pin(1, "A", 0, Y, "left", "input"), S::pin(2, "OUT", W, Y, "right", "output"), S::pin(3, "B", 2 * G, 4 * G, "down", "input")] });

// =================================================================================================
let SRC = C::category("sources", "Oscillators & Synthesizers");
// (called on a category: CAT.osc(...))
fn osc(id, name, value, extra, pins, kw, data) {
    let W = 4 * G;
    let Y = 2 * G;
    let g = S::join([S::circle(2 * G, Y, 1.5 * G, "bg"), S::line(3.5 * G, Y, W, Y)], extra ?? []);
    let p = [S::pin(1, "OUT", W, Y, "right", "output")];
    for x in pins ?? [] { p.push(x) }
    this.add(#{ id: id, name: name, prefix: "G", value: value, keywords: kw, data: data, size: [W, 4 * G], graphics: g, pins: p })
}
let sine = S::sine(2 * G - 1.9, 2 * G + 1.9, Y, 1.0);
SRC.osc("oscillator", "Oscillator", "OSC", [sine], (), "oscillator lo local oscillator sine", #{ Frequency: "10 MHz" });
SRC.osc("lo", "Local Oscillator", "LO", [sine, S::text("LO", 2 * G, 3.0 * G, 0.9)], (), "local oscillator lo", #{ Frequency: "2.33 GHz" });
SRC.osc("vco", "VCO", "VCO", [sine, S::arrow(1.1 * G, 3.1 * G, 2.9 * G, 0.9 * G, 0.8), S::line(2 * G, 3.5 * G, 2 * G, 4 * G)],
    [S::pin(2, "VTUNE", 2 * G, 4 * G, "down", "input")], "vco voltage controlled oscillator tuning", #{ Frequency: "2.2-2.5 GHz" });
SRC.osc("xo", "Crystal Oscillator", "XO", [S::rect(1.6 * G, Y - 0.9, 0.8 * G, 1.8, "bg"), S::line(1.35 * G, Y - 1.2, 1.35 * G, Y + 1.2), S::line(2.65 * G, Y - 1.2, 2.65 * G, Y + 1.2)],
    (), "xo crystal oscillator clock reference", #{ Frequency: "10 MHz" });
SRC.osc("tcxo", "TCXO", "TCXO", [S::text("TCXO", 2 * G, Y, 1.0)], (), "tcxo temperature compensated crystal oscillator reference", #{ Frequency: "26 MHz" });
SRC.osc("ocxo", "OCXO", "OCXO", [S::text("OCXO", 2 * G, Y, 1.0)], (), "ocxo oven controlled crystal oscillator reference", #{ Frequency: "10 MHz" });
SRC.osc("noise_source", "Noise Source", "NS", [S::poly([1.0 * G, Y, 1.3 * G, Y - 1.0, 1.6 * G, Y + 0.8, 1.9 * G, Y - 1.2, 2.2 * G, Y + 1.1, 2.5 * G, Y - 0.7, 2.8 * G, Y + 0.6, 3.0 * G, Y])],
    (), "noise source diode enr", ());
// (called on a category: CAT.synth(...))
fn synth(id, name, value, caption, inputs, kw, data) {
    let W = 4 * G;
    let Y = 2 * G;
    let g = S::join(C::block(0.5 * G, 0.5 * G, 3 * G, 3 * G, caption, 1.2), [S::line(3.5 * G, Y, W, Y)]);
    let pins = [S::pin(1, "OUT", W, Y, "right", "output")];
    for (inp, i) in inputs {
        g.push(S::line(0, inp[1], 0.5 * G, inp[1]));
        pins.push(S::pin(i + 2, inp[0], 0, inp[1], "left", "input"));
    }
    this.add(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, data: data, size: [W, 4 * G], graphics: g, pins: pins })
}
SRC.synth("pll", "PLL Synthesizer", "PLL", "PLL", [["REF", Y]], "pll phase locked loop synthesizer frequency", #{ Frequency: "2.4 GHz" });
SRC.synth("dds", "DDS", "DDS", "DDS", [["CLK", Y]], "dds direct digital synthesis nco", #{ Frequency: "0-400 MHz" });
SRC.synth("pfd", "Phase Frequency Detector", "PFD", "PFD", [["REF", G], ["FB", 3 * G]], "pfd phase detector comparator charge pump", ());
SRC.synth("loop_filter", "Loop Filter", "LF", "F(s)", [["IN", Y]], "loop filter pll integrator", ());
// (called on a category: CAT.ratio(...))
fn ratio(id, name, value, caption, kw, gain, mult) {
    this.rf2(#{ id: id, name: name, value: value, keywords: kw, graphics: sq(caption, 1.4), data: #{ Gain: gain ?? -3, FreqMult: mult } })
}
SRC.ratio("multiplier_x2", "Frequency Doubler", "x2", "x2", "frequency multiplier doubler", -12, 2);
SRC.ratio("multiplier_x3", "Frequency Tripler", "x3", "x3", "frequency multiplier tripler", -15, 3);
SRC.ratio("multiplier_xn", "Frequency Multiplier", "xN", "xN", "frequency multiplier", -15, ());
SRC.ratio("divider_2", "Frequency Divider /2", "/2", "÷2", "frequency divider prescaler", 0, 0.5);
SRC.ratio("divider_n", "Frequency Divider /N", "/N", "÷N", "frequency divider prescaler counter", 0, ());

// =================================================================================================
let FLT = C::category("filters", "Filters");
fn waves(strike) {
    let g = [S::rect(0.5 * G, 0.5 * G, 3 * G, 3 * G, "bg")];
    let ys = [1.25 * G, 2 * G, 2.75 * G];
    for (y, i) in ys {
        g.push(S::sine(1.2 * G, 2.8 * G, y, 0.45));
        if C::truthy(strike[i]) { g.push(S::line(1.65 * G, y + 0.75, 2.35 * G, y - 0.75)) }
    }
    g
}
fn filterData(response, fc, bw) {
    #{ Gain: -1.5, NF: 1.5, Response: response, Fc: fc, BW: bw }
}
FLT.rf2(#{ id: "filter_lp", name: "Low-Pass Filter", value: "LPF", prefix: "FL", keywords: "lpf low pass filter lowpass", graphics: waves([true, false, false]), data: filterData("LP", "2.7 GHz", ()), pins: ["1", "2"] });
FLT.rf2(#{ id: "filter_hp", name: "High-Pass Filter", value: "HPF", prefix: "FL", keywords: "hpf high pass filter highpass", graphics: waves([false, false, true]), data: filterData("HP", "2 GHz", ()), pins: ["1", "2"] });
FLT.rf2(#{ id: "filter_bp", name: "Band-Pass Filter", value: "BPF", prefix: "FL", keywords: "bpf band pass filter bandpass preselector", graphics: waves([true, false, true]), data: filterData("BP", "2.44 GHz", "100 MHz"), pins: ["1", "2"] });
FLT.rf2(#{ id: "filter_bs", name: "Band-Stop Filter", value: "BSF", prefix: "FL", keywords: "bsf band stop notch filter bandstop", graphics: waves([false, true, false]), data: filterData("BS", "2.44 GHz", "100 MHz"), pins: ["1", "2"] });
FLT.rf2(#{ id: "filter_tunable", name: "Tunable Band-Pass Filter", value: "TBPF", prefix: "FL", keywords: "tunable filter yig varactor bpf band pass bandpass",
    graphics: S::join(waves([true, false, true]), S::arrow(0.7 * G, 3.3 * G, 3.3 * G, 0.7 * G, 0.8)), data: #{ Gain: -3, NF: 3, Response: "BP", Fc: "2.44 GHz", BW: "50 MHz" }, pins: ["1", "2"] });
// (called on a category: CAT.capFilter(...))
fn capFilter(id, name, value, caption, kw, data) {
    this.rf2(#{ id: id, name: name, value: value, prefix: "FL", keywords: kw, graphics: sq(caption, 1.1), data: data, pins: ["1", "2"] })
}
FLT.capFilter("filter_saw", "SAW Filter", "SAW", "SAW", "saw surface acoustic wave filter bpf band pass bandpass", #{ Gain: -3, NF: 3, Response: "BP", Fc: "70 MHz", BW: "20 MHz" });
FLT.capFilter("filter_baw", "BAW Filter", "BAW", "BAW", "baw fbar bulk acoustic wave filter bpf band pass bandpass", #{ Gain: -2, NF: 2, Response: "BP", Fc: "2.44 GHz", BW: "100 MHz" });
FLT.capFilter("filter_cavity", "Cavity Filter", "CAV", "CAV", "cavity filter combline high power bpf band pass bandpass", #{ Gain: -0.8, NF: 0.8, Response: "BP", Fc: "2.44 GHz", BW: "60 MHz" });
FLT.capFilter("filter_ceramic", "Ceramic Filter", "CER", "CER", "ceramic filter dielectric resonator bpf band pass bandpass", #{ Gain: -2, NF: 2, Response: "BP", Fc: "2.44 GHz", BW: "120 MHz" });
FLT.capFilter("filter_crystal", "Crystal Filter", "XTAL", "XTAL", "crystal filter if narrowband bpf band pass bandpass", #{ Gain: -4, NF: 4, Response: "BP", Fc: "10.7 MHz", BW: "15 kHz" });
FLT.capFilter("filter_waveguide", "Waveguide Filter", "WG", "WG", "waveguide filter iris bpf band pass bandpass", #{ Gain: -0.5, NF: 0.5, Response: "BP", Fc: "10 GHz", BW: "500 MHz" });
FLT.capFilter("equalizer", "Gain Equalizer", "EQ", "EQ", "equalizer slope gain tilt", #{ Gain: -3, NF: 3 });
FLT.symbols[-1].graphics[-1] = S::text("EQ", 2 * G, 1.4 * G, 1.0);
FLT.symbols[-1].graphics.push(S::line(1.0 * G, 3.0 * G, 3.0 * G, 2.0 * G));
// (called on a category: CAT.multiplexer(...))
fn multiplexer(id, name, value, outs, kw) {
    let h = 2 * outs.len() * G;
    let g = [S::rect(G, 0.5 * G, 4 * G, h - G, "bg"), S::line(0, outs.len() * G, G, outs.len() * G)];
    let pins = [S::pin("COM", "COM", 0, outs.len() * G, "left")];
    for (o, i) in outs {
        let y = (2 * (i + 1) - 1) * G;
        g.push(S::line(5 * G, y, 6 * G, y));
        g.push(S::text(o, 4.2 * G, y, 1.0));
        g.push(S::sine(1.6 * G, 3 * G, y, 0.35));
        pins.push(S::pin(o, o, 6 * G, y, "right"));
    }
    this.add(#{ id: id, name: name, prefix: "FL", value: value, keywords: kw, size: [6 * G, h], graphics: g, pins: pins, data: #{ Gain: -1, NF: 1 } })
}
FLT.multiplexer("diplexer", "Diplexer", "DIPLEXER", ["H", "L"], "diplexer frequency splitter high low lpf hpf low pass high pass");
FLT.multiplexer("duplexer", "Duplexer", "DUPLEXER", ["TX", "RX"], "duplexer tx rx antenna sharing");
FLT.multiplexer("triplexer", "Triplexer", "TRIPLEXER", ["H", "M", "L"], "triplexer multiplexer");

// =================================================================================================
let PAS = C::category("passive", "Attenuators, Couplers & Dividers");
PAS.rf2(#{ id: "attenuator", name: "Attenuator (fixed)", value: "10dB", prefix: "AT", keywords: "attenuator pad fixed",
    graphics: S::join(sq((), ()), [S::zigzag(1.0 * G, 3.0 * G, Y, 3, 0.6), S::text("dB", 2 * G, 3.0 * G, 0.9)]), data: #{ Gain: -10, NF: 10 }, pins: ["1", "2"] });
PAS.rf2(#{ id: "attenuator_variable", name: "Variable Attenuator", value: "0-30dB", prefix: "AT", keywords: "variable attenuator voltage controlled vva",
    graphics: S::join(sq((), ()), [S::zigzag(1.0 * G, 3.0 * G, Y, 3, 0.6)], S::arrow(0.8 * G, 3.2 * G, 3.2 * G, 0.8 * G, 0.8)), data: #{ Gain: -6, NF: 6 }, pins: ["1", "2"] });
PAS.rf2(#{ id: "attenuator_step", name: "Step Attenuator", value: "0-31.5dB", prefix: "AT", keywords: "step attenuator digital dsa",
    graphics: S::join(sq((), ()), [S::zigzag(1.0 * G, 3.0 * G, 1.6 * G, 3, 0.5), S::poly([1.1 * G, 3.1 * G, 1.6 * G, 3.1 * G, 1.6 * G, 2.75 * G, 2.1 * G, 2.75 * G, 2.1 * G, 2.4 * G, 2.6 * G, 2.4 * G])]),
    data: #{ Gain: -4, NF: 4 }, pins: ["1", "2"] });
// (called on a category: CAT.coupler(...))
fn coupler(id, name, value, dual, kw) {
    let Y = 2 * G;
    let g = [S::rect(0.5 * G, 0.5 * G, 5 * G, 3 * G, "bg"), S::line(0, Y, 6 * G, Y), S::line(1.5 * G, 2.9 * G, 4.5 * G, 2.9 * G),
        S::line(4.5 * G, 2.9 * G, 4 * G, 4 * G), S::head(4.3 * G, 2.9 * G, 1, 0, 0.8, 0.35)];
    let pins = [S::pin("IN", "IN", 0, Y, "left", "input"), S::pin("OUT", "OUT", 6 * G, Y, "right", "output"), S::pin("CPL", "CPL", 4 * G, 4 * G, "down", "output")];
    g.push(S::line(1.5 * G, 2.9 * G, 2 * G, 4 * G));
    if dual {
        g.push(S::head(1.7 * G, 2.9 * G, -1, 0, 0.8, 0.35));
        pins.push(S::pin("REV", "REV", 2 * G, 4 * G, "down", "output"));
    } else {
        g.push(S::rect(1.75 * G, 3.6 * G, 0.5 * G, 0.4 * G, "solid"));
        pins.push(S::pin("ISO", "ISO", 2 * G, 4 * G, "down"));
    }
    this.add(#{ id: id, name: name, prefix: "DC", value: value, keywords: kw, size: [6 * G, 4 * G], graphics: g, pins: pins,
        data: #{ Gain: -0.3, NF: 0.3, Coupling: -20 } })
}
PAS.coupler("coupler_directional", "Directional Coupler", "20dB", false, "directional coupler sampling");
PAS.coupler("coupler_dual", "Dual-Directional Coupler", "20dB", true, "dual directional coupler bidirectional forward reverse");
// (called on a category: CAT.hybrid(...))
fn hybrid(id, name, value, caption, kw) {
    let W = 4 * G;
    let Y = 2 * G;
    let g = [S::rect(0.5 * G, 0.5 * G, 3 * G, 3 * G, "bg"), S::line(0, G, 0.5 * G, G), S::line(0, 3 * G, 0.5 * G, 3 * G), S::line(3.5 * G, G, W, G), S::line(3.5 * G, 3 * G, W, 3 * G),
        S::text(caption, 2 * G, Y, 1.2)];
    this.add(#{ id: id, name: name, prefix: "HY", value: value, keywords: kw, size: [W, 4 * G], graphics: g, data: #{ Gain: -3.2, NF: 3.2 },
        pins: [S::pin(1, "1", 0, G, "left"), S::pin(2, "2", 0, 3 * G, "left"), S::pin(3, "3", W, G, "right"), S::pin(4, "4", W, 3 * G, "right")] })
}
PAS.hybrid("hybrid_90", "90° Hybrid Coupler", "90deg", "90°", "90 degree hybrid quadrature coupler branchline lange");
PAS.hybrid("hybrid_180", "180° Hybrid (Rat-Race)", "180deg", "180°", "180 degree hybrid rat race magic tee");
{ // 2-way splitter (static) + N-way presets
    let g = [S::rect(0.5 * G, 0.5 * G, 3 * G, 3 * G, "bg"), S::line(0, Y, 1.6 * G, Y), S::line(1.6 * G, Y, 2.8 * G, G), S::line(1.6 * G, Y, 2.8 * G, 3 * G),
        S::line(2.8 * G, G, W, G), S::line(2.8 * G, 3 * G, W, 3 * G), S::dot(1.6 * G, Y, 0.3), S::rect(2.6 * G, 1.6 * G, 0.4 * G, 0.8 * G, "bg")];
    PAS.add(#{ id: "splitter_wilkinson", name: "Wilkinson Splitter 2-way", prefix: "PS", value: "2W", size: [W, 4 * G], graphics: g,
        keywords: "wilkinson power divider splitter combiner 2 way", data: #{ Gain: -3.5, NF: 3.5 },
        pins: [S::pin("S", "S", 0, Y, "left"), S::pin(1, "1", W, G, "right"), S::pin(2, "2", W, 3 * G, "right")] });
}
for n in [3, 4, 8] {
    PAS.add(#{ id: "splitter_" + n + "way", name: "Power Splitter " + n + "-way", prefix: "PS", value: n + "W", generator: "splitter", params: #{ n: n },
        keywords: "splitter divider combiner n-way wilkinson " + n + " way", data: #{ Gain: -10 * math::log(n, 10) - 0.5 } });
}
PAS.add(#{ id: "balun", name: "Balun", prefix: "T", value: "1:1", keywords: "balun balanced unbalanced transformer", size: [W, 4 * G],
    graphics: [S::rect(0.5 * G, 0.5 * G, 3 * G, 3 * G, "bg"), S::line(0, Y, 0.5 * G, Y), S::line(3.5 * G, G, W, G), S::line(3.5 * G, 3 * G, W, 3 * G),
        C::vcoil(1.4 * G, G, 3 * G, 3, false), C::vcoil(2.6 * G, G, 3 * G, 3, true), S::line(0.5 * G, Y, 1.0 * G, Y), S::line(1.0 * G, Y, 1.0 * G, G), S::line(1.0 * G, G, 1.4 * G, G),
        S::line(2.6 * G, G, 3.5 * G, G), S::line(2.6 * G, 3 * G, 3.5 * G, 3 * G)],
    data: #{ Gain: -0.8, NF: 0.8 },
    pins: [S::pin("U", "UNBAL", 0, Y, "left"), S::pin("B+", "BAL+", W, G, "right"), S::pin("B-", "BAL-", W, 3 * G, "right")] });
// (called on a category: CAT.ferrite(...))
fn ferrite(id, name, value, iso, kw) {
    let W = 4 * G;
    let Y = 2 * G;
    let g = [S::circle(2 * G, Y, 1.4 * G, "bg"), S::line(0, Y, 0.6 * G, Y), S::line(3.4 * G, Y, W, Y),
        S::path((), ["M", 1.3 * G, 1.4 * G], ["A", 0.85 * G, true, true, 1.3 * G, 2.6 * G]), S::head(1.32 * G, 2.6 * G, -0.6, -0.4, 0.7, 0.3)];
    let pins = [S::pin(1, "1", 0, Y, "left"), S::pin(2, "2", W, Y, "right")];
    if !iso {
        g.push(S::line(2 * G, 3.4 * G, 2 * G, 4 * G));
        pins.push(S::pin(3, "3", 2 * G, 4 * G, "down"));
    } else {
        g.push(S::line(2 * G, 3.4 * G, 2 * G, 3.9 * G));
        g.push(S::line(1.6 * G, 3.9 * G, 2.4 * G, 3.9 * G));
    }
    this.add(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, size: [W, 4 * G], graphics: g, pins: pins, data: #{ Gain: -0.4, NF: 0.4 } })
}
PAS.ferrite("circulator", "Circulator", "CIRC", false, "circulator ferrite 3 port");
PAS.ferrite("isolator", "Isolator", "ISO", true, "isolator ferrite one way");
PAS.add(#{ id: "bias_tee", name: "Bias Tee", prefix: "U", value: "BIAS-T", keywords: "bias tee dc feed injector", size: [6 * G, 4 * G],
    graphics: [S::rect(0.5 * G, 0.5 * G, 5 * G, 3 * G, "bg"), S::line(0, Y, 2.6 * G, Y), C::bar(2.6 * G, Y, 1.2), C::bar(3.0 * G, Y, 1.2), S::line(3.0 * G, Y, 6 * G, Y),
        S::line(4.2 * G, Y, 4.2 * G, 2.2 * G), C::vcoil(4.2 * G, 2.2 * G, 3.6 * G, 3, false), S::line(4.2 * G, 3.6 * G, 3 * G, 3.6 * G), S::line(3 * G, 3.6 * G, 3 * G, 4 * G),
        S::text("DC", 1.6 * G, 3.0 * G, 0.9)],
    data: #{ Gain: -0.3, NF: 0.3 },
    pins: [S::pin("RF", "RF", 0, Y, "left"), S::pin("RFDC", "RF+DC", 6 * G, Y, "right"), S::pin("DC", "DC", 3 * G, 4 * G, "down")] });
PAS.rf2(#{ id: "dc_block", name: "DC Block", value: "DCB", prefix: "C", keywords: "dc block capacitor inner outer", lead: [1.75 * G, 2.25 * G],
    graphics: [S::rect(0.5 * G, 0.5 * G, 3 * G, 3 * G, "none"), C::bar(1.75 * G, Y, 1.4), C::bar(2.25 * G, Y, 1.4)], data: #{ Gain: -0.2, NF: 0.2 }, pins: ["1", "2"] });
{
    PAS.rf2(#{ id: "termination", name: "Termination 50Ω", value: "50R", prefix: "R", keywords: "termination load dummy 50 ohm",
        lead: [0.5 * G, 3.5 * G], noLeads: true,
        graphics: [S::line(0, Y, 1.5 * G, Y), S::rect(1.5 * G, Y - 0.7, 1.5 * G, 1.4, "bg"), S::line(3 * G, Y, 3.3 * G, Y), S::line(3.3 * G, Y - 1.4, 3.3 * G, Y + 1.4),
            S::line(3.55 * G, Y - 0.9, 3.55 * G, Y + 0.9), S::line(3.8 * G, Y - 0.4, 3.8 * G, Y + 0.4)] });
    PAS.symbols[-1].pins = [S::pin(1, "1", 0, Y, "left")];
    PAS.symbols[-1].data = ();
    PAS.rf2(#{ id: "short", name: "Short Circuit", value: "SHORT", prefix: "E", keywords: "short circuit ground reflect", noLeads: true,
        graphics: [S::line(0, Y, 2 * G, Y), S::line(2 * G, Y - 1.6, 2 * G, Y + 1.6), S::line(2.3 * G, Y - 1.0, 2.3 * G, Y + 1.0), S::line(2.6 * G, Y - 0.4, 2.6 * G, Y + 0.4)] });
    PAS.symbols[-1].pins = [S::pin(1, "1", 0, Y, "left")];
}
PAS.rf2(#{ id: "limiter", name: "Limiter", value: "LIM", prefix: "U", keywords: "limiter pin diode protection receiver",
    graphics: S::join(sq((), ()), [S::line(0.5 * G, Y, 3.5 * G, Y), S::line(2 * G, Y, 2 * G, 2.4 * G)], C::diode(2 * G - 0.7, 2 * G + 0.7, 2.8 * G, 0.5, "iec"),
        [S::line(2 * G, 3.2 * G, 2 * G, 3.2 * G)]),
    data: #{ Gain: -0.5, NF: 0.5 } });
PAS.symbols[-1].graphics = S::join([S::line(0, Y, 0.5 * G, Y), S::line(3.5 * G, Y, W, Y)], sq((), ()), [S::line(0.5 * G, Y, 3.5 * G, Y), S::line(2 * G, Y, 2 * G, 2.35 * G),
    S::poly([1.6 * G, 2.35 * G, 2.4 * G, 2.35 * G, 2 * G, 2.85 * G], true), S::line(1.6 * G, 2.85 * G, 2.4 * G, 2.85 * G), S::line(2 * G, 2.85 * G, 2 * G, 3.2 * G),
    S::line(1.6 * G, 3.2 * G, 2.4 * G, 3.2 * G)]);
// (called on a category: CAT.detector(...))
fn detector(id, name, value, caption, kw) {
    this.rf2(#{ id: id, name: name, value: value, prefix: "U", keywords: kw,
        graphics: S::join(sq((), ()), C::diode(1.5 * G, 2.3 * G, 1.6 * G, 0.6, "ansi"), [C::bar(2.3 * G, 1.6 * G, 0.6), S::line(0.9 * G, 1.6 * G, 3.1 * G, 1.6 * G), S::text(caption, 2 * G, 2.75 * G, 0.9)]) })
}
PAS.detector("detector", "Diode Detector", "DET", "DET", "detector diode envelope power");
PAS.detector("detector_log", "Log Detector", "LOGDET", "LOG", "log detector rssi logarithmic");
PAS.detector("detector_rms", "RMS Detector", "RMSDET", "RMS", "rms power detector true rms");
PAS.rf2(#{ id: "phase_shifter", name: "Phase Shifter", value: "PS", prefix: "U", keywords: "phase shifter delay",
    graphics: S::join(sq((), ()), [S::text("φ", 2 * G, Y, 1.8)]), data: #{ Gain: -4, NF: 4 } });
PAS.rf2(#{ id: "phase_shifter_variable", name: "Variable Phase Shifter", value: "VPS", prefix: "U", keywords: "variable phase shifter digital beam steering",
    graphics: S::join(sq((), ()), [S::text("φ", 2 * G, Y, 1.8)], S::arrow(0.7 * G, 3.3 * G, 3.3 * G, 0.7 * G, 0.8)), data: #{ Gain: -5, NF: 5 } });
PAS.rf2(#{ id: "delay_line", name: "Delay Line", value: "DLY", prefix: "U", keywords: "delay line time delay", graphics: S::join(sq((), ()), [S::text("Δt", 2 * G, Y, 1.4)]),
    data: #{ Gain: -2, NF: 2 } });

// =================================================================================================
let SWC = C::category("switches", "RF Switches");
SWC.rf2(#{ id: "switch_spst", name: "RF Switch SPST", value: "SPST", prefix: "SW", keywords: "rf switch spst on off", lead: [G, 3 * G],
    graphics: [S::line(G, Y, 2.9 * G, Y - 1.5), S::circle(G, Y, 0.3, "bg"), S::circle(3 * G, Y, 0.3, "bg")], data: #{ Gain: -0.8, NF: 0.8 } });
SWC.add(#{ id: "switch_spdt", name: "RF Switch SPDT", prefix: "SW", value: "SPDT", generator: "spnt", params: #{ n: 2, rf: 1 }, keywords: "rf switch spdt transfer", data: #{ Gain: -0.8, NF: 0.8 } });
for n in [3, 4, 6, 8] {
    SWC.add(#{ id: "switch_sp" + n + "t", name: "RF Switch SP" + n + "T", prefix: "SW", value: "SP" + n + "T", generator: "spnt", params: #{ n: n, rf: 1 },
        keywords: "rf switch sp" + n + "t selector", data: #{ Gain: -1.0, NF: 1.0 } });
}
SWC.add(#{ id: "switch_transfer", name: "Transfer Switch (DPDT)", prefix: "SW", value: "XFER", keywords: "transfer switch dpdt baypass", size: [W, 4 * G],
    graphics: [S::circle(2 * G, Y, 1.5 * G, "bg"), S::line(0, G, 0.9 * G, G), S::line(0, 3 * G, 0.9 * G, 3 * G), S::line(3.1 * G, G, W, G), S::line(3.1 * G, 3 * G, W, 3 * G),
        S::path((), ["M", 0.9 * G, G], ["Q", 2 * G, 1.8 * G, 3.1 * G, G]), S::path((), ["M", 0.9 * G, 3 * G], ["Q", 2 * G, 2.2 * G, 3.1 * G, 3 * G])],
    pins: [S::pin(1, "1", 0, G, "left"), S::pin(2, "2", 0, 3 * G, "left"), S::pin(3, "3", W, G, "right"), S::pin(4, "4", W, 3 * G, "right")] });

// =================================================================================================
let ANT = C::category("antennas", "Antennas");
// (called on a category: CAT.antenna(...))
fn antenna(id, name, value, g, kw, data, w) {
    let w = w ?? 4 * G;
    this.add(#{ id: id, name: name, prefix: "ANT", value: value, keywords: kw + " antenna aerial", data: data, label: "right",
        size: [w, 4 * G], graphics: g, pins: [S::pin(1, "1", w / 2, 4 * G, "down")] })
}
ANT.antenna("antenna", "Antenna (generic)", "ANT", [S::line(2 * G, 4 * G, 2 * G, 0.3 * G), S::poly([0.8 * G, 0.3 * G, 2 * G, 1.6 * G, 3.2 * G, 0.3 * G])], "generic", #{ Gain: 2, Frequency: "2.4 GHz" }, ());
ANT.antenna("antenna_monopole", "Monopole / Whip", "WHIP", [S::line(2 * G, 4 * G, 2 * G, 0.2 * G), S::line(0.8 * G, 3.3 * G, 3.2 * G, 3.3 * G), S::line(1.1 * G, 3.6 * G, 2.9 * G, 3.6 * G)],
    "monopole whip ground plane", #{ Gain: 2, Frequency: "900 MHz" }, ());
ANT.antenna("antenna_patch", "Patch Antenna", "PATCH", [S::rect(0.7 * G, 0.5 * G, 2.6 * G, 1.6 * G, "bg"), S::line(2 * G, 2.1 * G, 2 * G, 4 * G), S::line(0.3 * G, 2.6 * G, 3.7 * G, 2.6 * G)],
    "patch microstrip planar", #{ Gain: 6, Frequency: "2.4 GHz" }, ());
ANT.antenna("antenna_horn", "Horn Antenna", "HORN", [S::poly([1.5 * G, 4 * G, 1.5 * G, 2.8 * G, 0.3 * G, 0.3 * G, 3.7 * G, 0.3 * G, 2.5 * G, 2.8 * G, 2.5 * G, 4 * G])],
    "horn waveguide standard gain", #{ Gain: 15, Frequency: "10 GHz" }, ());
// (Lua: graphics[2] = ... on a one-item list appends)
ANT.symbols[-1].graphics.push(S::line(2 * G, 4 * G, 2 * G, 3.4 * G));
ANT.antenna("antenna_dish", "Parabolic Dish", "DISH", [S::path((), ["M", 0.3 * G, 0.4 * G], ["Q", 2 * G, 3.6 * G, 3.7 * G, 0.4 * G]), S::line(2 * G, 2 * G, 2 * G, 4 * G),
    S::line(2 * G, 2 * G, 2 * G, 0.9 * G), S::dot(2 * G, 0.9 * G, 0.35)], "parabolic dish reflector satellite", #{ Gain: 30, Frequency: "12 GHz" }, ());
ANT.antenna("antenna_yagi", "Yagi-Uda Antenna", "YAGI", [S::line(2 * G, 4 * G, 2 * G, 0.3 * G), S::line(0.8 * G, 0.5 * G, 3.2 * G, 0.5 * G), S::line(0.6 * G, 1.3 * G, 3.4 * G, 1.3 * G),
    S::line(0.4 * G, 2.1 * G, 3.6 * G, 2.1 * G), S::line(0.2 * G, 2.9 * G, 3.8 * G, 2.9 * G)], "yagi uda directional beam", #{ Gain: 10, Frequency: "433 MHz" }, ());
ANT.antenna("antenna_loop", "Loop Antenna", "LOOP", [S::circle(2 * G, 1.5 * G, 1.2 * G), S::line(1.7 * G, 2.66 * G, 1.7 * G, 3.2 * G), S::line(2.3 * G, 2.66 * G, 2.3 * G, 3.2 * G),
    S::line(1.7 * G, 3.2 * G, 2.3 * G, 3.2 * G), S::line(2 * G, 3.2 * G, 2 * G, 4 * G)], "loop magnetic small loop", #{ Gain: -2, Frequency: "10 MHz" }, ());
ANT.antenna("antenna_helical", "Helical Antenna", "HELIX", [S::line(2 * G, 4 * G, 2 * G, 3.4 * G), S::line(0.6 * G, 3.4 * G, 3.4 * G, 3.4 * G),
    S::poly([2 * G, 3.4 * G, 1.2 * G, 3.0 * G, 2.8 * G, 2.6 * G, 1.2 * G, 2.2 * G, 2.8 * G, 1.8 * G, 1.2 * G, 1.4 * G, 2.8 * G, 1.0 * G, 1.2 * G, 0.6 * G, 2.8 * G, 0.2 * G])],
    "helical helix circular polarised", #{ Gain: 12, Frequency: "1.575 GHz" }, ());
ANT.antenna("antenna_array", "Antenna Array", "ARRAY", [S::line(0.5 * G, 2.8 * G, 3.5 * G, 2.8 * G), S::line(2 * G, 2.8 * G, 2 * G, 4 * G),
    S::line(0.5 * G, 2.8 * G, 0.5 * G, 1.2 * G), S::line(1.5 * G, 2.8 * G, 1.5 * G, 1.2 * G), S::line(2.5 * G, 2.8 * G, 2.5 * G, 1.2 * G), S::line(3.5 * G, 2.8 * G, 3.5 * G, 1.2 * G),
    S::poly([0.2 * G, 0.4 * G, 0.5 * G, 1.2 * G, 0.8 * G, 0.4 * G]), S::poly([1.2 * G, 0.4 * G, 1.5 * G, 1.2 * G, 1.8 * G, 0.4 * G]),
    S::poly([2.2 * G, 0.4 * G, 2.5 * G, 1.2 * G, 2.8 * G, 0.4 * G]), S::poly([3.2 * G, 0.4 * G, 3.5 * G, 1.2 * G, 3.8 * G, 0.4 * G])],
    "phased array beamforming elements", #{ Gain: 12, Frequency: "10 GHz" }, ());
ANT.add(#{ id: "antenna_dipole", name: "Dipole Antenna", prefix: "ANT", value: "DIPOLE", keywords: "dipole half wave balanced antenna aerial", label: "right",
    size: [6 * G, 4 * G], data: #{ Gain: 2.15, Frequency: "2.4 GHz" },
    graphics: [S::line(2 * G, 4 * G, 2 * G, 1.5 * G), S::line(4 * G, 4 * G, 4 * G, 1.5 * G), S::line(2 * G, 1.5 * G, 0.2 * G, 1.5 * G), S::line(4 * G, 1.5 * G, 5.8 * G, 1.5 * G)],
    pins: [S::pin(1, "1", 2 * G, 4 * G, "down"), S::pin(2, "2", 4 * G, 4 * G, "down")] });

// =================================================================================================
let TL = C::category("lines", "Transmission Lines & Connectors");
TL.rf2(#{ id: "coax", name: "Coaxial Cable", value: "RG58", prefix: "W", keywords: "coax coaxial cable line", lead: [0.6 * G, 3.4 * G], noLeads: true,
    graphics: [S::line(0, Y, W, Y), S::line(0.6 * G, Y - 1.0, 3.4 * G, Y - 1.0), S::line(0.6 * G, Y + 1.0, 3.4 * G, Y + 1.0),
        S::path((), ["M", 0.6 * G, Y - 1.0], ["A", [0.5, 1.0], false, false, 0.6 * G, Y + 1.0]), S::path((), ["M", 3.4 * G, Y - 1.0], ["A", [0.5, 1.0], false, true, 3.4 * G, Y + 1.0]),
        S::path((), ["M", 3.4 * G, Y - 1.0], ["A", [0.5, 1.0], false, false, 3.4 * G, Y + 1.0])],
    data: #{ Gain: -0.5, NF: 0.5 }, pins: ["1", "2"] });
TL.rf2(#{ id: "microstrip", name: "Microstrip Line", value: "MLIN", prefix: "TL", keywords: "microstrip transmission line trace", lead: [0.5 * G, 3.5 * G],
    graphics: [S::rect(0.5 * G, Y - 0.6, 3 * G, 1.2, "bg"), S::line(0.3 * G, Y + 1.6, 3.7 * G, Y + 1.6), S::line(0.6 * G, Y + 1.6, 0.4 * G, Y + 2.1), S::line(1.4 * G, Y + 1.6, 1.2 * G, Y + 2.1),
        S::line(2.2 * G, Y + 1.6, 2.0 * G, Y + 2.1), S::line(3.0 * G, Y + 1.6, 2.8 * G, Y + 2.1)], data: #{ Gain: -0.2, NF: 0.2 }, pins: ["1", "2"] });
TL.rf2(#{ id: "stripline", name: "Stripline", value: "SLIN", prefix: "TL", keywords: "stripline transmission line", lead: [0.5 * G, 3.5 * G],
    graphics: [S::rect(0.5 * G, Y - 0.5, 3 * G, 1.0, "bg"), S::line(0.3 * G, Y - 1.6, 3.7 * G, Y - 1.6), S::line(0.3 * G, Y + 1.6, 3.7 * G, Y + 1.6)], data: #{ Gain: -0.3, NF: 0.3 }, pins: ["1", "2"] });
TL.rf2(#{ id: "cpw", name: "Coplanar Waveguide", value: "CPW", prefix: "TL", keywords: "cpw coplanar waveguide line", lead: [0.5 * G, 3.5 * G],
    graphics: [S::rect(0.5 * G, Y - 0.5, 3 * G, 1.0, "bg"), S::rect(0.5 * G, Y - 2.0, 3 * G, 0.8, "none"), S::rect(0.5 * G, Y + 1.2, 3 * G, 0.8, "none")], data: #{ Gain: -0.3, NF: 0.3 }, pins: ["1", "2"] });
TL.rf2(#{ id: "waveguide", name: "Waveguide (rectangular)", value: "WR90", prefix: "WG", keywords: "waveguide rectangular wr", lead: [0.5 * G, 3.5 * G],
    graphics: [S::rect(0.5 * G, Y - 1.2, 3 * G, 2.4, "bg"), S::rect(0.5 * G + 0.4, Y - 0.8, 3 * G - 0.8, 1.6, "none")], data: #{ Gain: -0.1, NF: 0.1 }, pins: ["1", "2"] });
TL.rf2(#{ id: "line_quarter_wave", name: "Quarter-Wave Line", value: "L/4", prefix: "TL", keywords: "quarter wave transformer stub line", lead: [0.5 * G, 3.5 * G],
    graphics: [S::rect(0.5 * G, Y - 0.6, 3 * G, 1.2, "bg"), S::text("L/4", 2 * G, Y + 1.5, 0.9)], pins: ["1", "2"] });
TL.rf2(#{ id: "rotary_joint", name: "Rotary Joint", value: "RJ", prefix: "U", keywords: "rotary joint slip ring", lead: [1.4 * G, 2.6 * G],
    graphics: [S::circle(2 * G, Y, 0.6 * G, "bg"), S::circle(2 * G, Y, 0.25 * G, "bg")], data: #{ Gain: -0.3, NF: 0.3 }, pins: ["1", "2"] });
// (called on a category: CAT.rfconn(...))
fn rfconn(id, name, value, kw, ring) {
    let W = 4 * G;
    let Y = 2 * G;
    let g = [S::line(0, Y, G, Y), S::circle(2 * G, Y, 1.0 * G, "bg"), S::dot(2 * G, Y, 0.35), S::line(2 * G, 3 * G, 2 * G, 4 * G)];
    if C::truthy(ring) { g.push(S::circle(2 * G, Y, 1.35 * G)) }
    this.add(#{ id: id, name: name, prefix: "J", value: value, keywords: kw + " rf connector coax", label: "right", size: [W, 4 * G], graphics: g,
        pins: [S::pin(1, "In", 0, Y, "left"), S::pin(2, "Ext", 2 * G, 4 * G, "down")] })
}
TL.rfconn("conn_sma", "SMA Connector", "SMA", "sma subminiature", ());
TL.rfconn("conn_n", "N Connector", "N", "n type", true);
TL.rfconn("conn_bnc", "BNC Connector", "BNC", "bnc bayonet", ());
TL.rfconn("conn_292", "2.92 mm Connector", "2.92mm", "2.92 k connector millimeter", ());
TL.rfconn("conn_tnc", "TNC Connector", "TNC", "tnc threaded", true);

// =================================================================================================
let SYS = C::category("system", "Converters, Transceivers & Instruments");
// (called on a category: CAT.conv(...))
fn conv(id, name, value, caption, inName, outName, kw, data) {
    let W = 4 * G;
    let Y = 2 * G;
    let g = [S::poly([0.5 * G, 0.5 * G, 2.8 * G, 0.5 * G, 3.5 * G, Y, 2.8 * G, 3.5 * G, 0.5 * G, 3.5 * G], true, "bg"), S::text(caption, 1.75 * G, Y, 1.1),
        S::line(0, Y, 0.5 * G, Y), S::line(3.5 * G, Y, W, Y)];
    this.add(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, data: data, size: [W, 4 * G], graphics: g,
        pins: [S::pin(1, inName, 0, Y, "left", "input"), S::pin(2, outName, W, Y, "right", "output")] })
}
SYS.conv("adc", "ADC", "ADC", "A/D", "AIN", "DOUT", "adc analog digital converter sampler", ());
SYS.conv("dac", "DAC", "DAC", "D/A", "DIN", "AOUT", "dac digital analog converter", ());
// (called on a category: CAT.sysblock(...))
fn sysblock(id, name, value, caption, w, h, pins, kw, data) {
    let g = C::block(0.5 * G, 0.5 * G, w - G, h - G, caption, 1.4);
    for p in pins {
        let x = p.at[0];
        let y = p.at[1];
        if p.dir == "left" { g.push(S::line(x, y, 0.5 * G, y)) }
        else if p.dir == "right" { g.push(S::line(w - 0.5 * G, y, x, y)) }
        else if p.dir == "down" { g.push(S::line(x, h - 0.5 * G, x, y)) }
        else { g.push(S::line(x, 0.5 * G, x, y)) }
    }
    this.add(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, data: data, size: [w, h], graphics: g, pins: pins })
}
SYS.sysblock("transceiver", "Transceiver", "TRX", "TRX", 6 * G, 6 * G, [S::pin("ANT", "ANT", 0, 3 * G, "left"), S::pin("TX", "TX", 6 * G, 2 * G, "right", "input"),
    S::pin("RX", "RX", 6 * G, 4 * G, "right", "output")], "transceiver trx radio sdr", ());
SYS.sysblock("tr_module", "T/R Module", "T/R", "T/R", 6 * G, 4 * G, [S::pin("ANT", "ANT", 0, 2 * G, "left"), S::pin("COM", "COM", 6 * G, 2 * G, "right"),
    S::pin("CTRL", "CTRL", 3 * G, 4 * G, "down", "input")], "t/r module transmit receive phased array", ());
SYS.sysblock("sdr", "SDR", "SDR", "SDR", 6 * G, 4 * G, [S::pin("RF", "RF", 0, 2 * G, "left"), S::pin("DATA", "DATA", 6 * G, 2 * G, "right", "bidirectional")], "sdr software defined radio", ());
SYS.sysblock("dsp", "DSP / FPGA", "DSP", "DSP", 6 * G, 4 * G, [S::pin("IN", "IN", 0, 2 * G, "left", "input"), S::pin("OUT", "OUT", 6 * G, 2 * G, "right", "output")], "dsp fpga baseband processor", ());
// Returns [graphics, w, h].
fn instrument(id, name, value, caption, pins, kw) {
    let w = 8 * G;
    let h = 6 * G;
    let g = [S::rect(0.5 * G, 0.5 * G, 7 * G, 5 * G, "bg"), S::rect(G, G, 3.6 * G, 2.6 * G, "none"), S::text(caption, 6.0 * G, 1.6 * G, 1.3)];
    g.push(S::circle(5.4 * G, 3.0 * G, 0.35 * G));
    g.push(S::circle(6.6 * G, 3.0 * G, 0.35 * G));
    for p in pins {
        let x = p.at[0];
        let y = p.at[1];
        if p.dir == "left" { g.push(S::line(x, y, 0.5 * G, y)) }
        else if p.dir == "right" { g.push(S::line(7.5 * G, y, x, y)) }
        else { g.push(S::line(x, 5.5 * G, x, y)) }
    }
    [g, w, h]
}
// (called on a category: CAT.addInstrument(...))
fn addInstrument(id, name, value, caption, screen, pins, kw) {
    let r = instrument(id, name, value, caption, pins, kw);
    let g = r[0];
    for it in screen { g.push(it) }
    this.add(#{ id: id, name: name, prefix: "TE", value: value, keywords: kw + " instrument test equipment", size: [r[1], r[2]], graphics: g, pins: pins, label: "below" })
}
SYS.addInstrument("vna", "Vector Network Analyzer", "VNA", "VNA", [S::path((), ["M", 1.2 * G, 2.6 * G], ["Q", 2 * G, 1.0 * G, 2.8 * G, 2.6 * G], ["Q", 3.6 * G, 3.4 * G, 4.4 * G, 1.4 * G])],
    [S::pin("P1", "PORT1", 2 * G, 6 * G, "down"), S::pin("P2", "PORT2", 6 * G, 6 * G, "down")], "vna network analyzer s-parameters");
SYS.addInstrument("spectrum_analyzer", "Spectrum Analyzer", "SA", "SA", [S::poly([1.2 * G, 3.3 * G, 2.2 * G, 3.2 * G, 2.6 * G, 1.3 * G, 3.0 * G, 3.2 * G, 4.4 * G, 3.3 * G])],
    [S::pin("RF", "RF IN", 0, 4 * G, "left", "input")], "spectrum analyzer sa signal analyzer");
SYS.addInstrument("signal_generator", "Signal Generator", "SG", "GEN", [S::sine(1.4 * G, 4.2 * G, 2.3 * G, 0.6 * G, 2)],
    [S::pin("RF", "RF OUT", 8 * G, 4 * G, "right", "output")], "signal generator siggen source synthesizer");
SYS.addInstrument("power_meter", "Power Meter", "PM", "PWR", [S::text("-10.0", 2.8 * G, 2.3 * G, 1.3)], [S::pin("S", "SENSOR", 0, 4 * G, "left", "input")], "power meter sensor dbm");
SYS.addInstrument("oscilloscope", "Oscilloscope", "SCOPE", "OSC", [S::poly([1.2 * G, 2.8 * G, 2.0 * G, 2.8 * G, 2.0 * G, 1.6 * G, 3.0 * G, 1.6 * G, 3.0 * G, 2.8 * G, 4.4 * G, 2.8 * G])],
    [S::pin("CH1", "CH1", 2 * G, 6 * G, "down", "input"), S::pin("CH2", "CH2", 4 * G, 6 * G, "down", "input")], "oscilloscope scope dso");
SYS.addInstrument("noise_figure_meter", "Noise Figure Analyzer", "NFA", "NFA", [S::text("1.2dB", 2.8 * G, 2.3 * G, 1.2)],
    [S::pin("IN", "RF IN", 0, 4 * G, "left", "input"), S::pin("NS", "NOISE SRC", 8 * G, 4 * G, "right", "output")], "noise figure analyzer meter");
SYS.addInstrument("frequency_counter", "Frequency Counter", "CNT", "CNT", [S::text("2.400", 2.8 * G, 2.3 * G, 1.2)],
    [S::pin("IN", "IN", 0, 4 * G, "left", "input")], "frequency counter timer");

#{ id: "rf", name: "RF & Microwave", order: 30, categories: [AMP, MIX, SRC, FLT, PAS, SWC, ANT, TL, SYS] }
