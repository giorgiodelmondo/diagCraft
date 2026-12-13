// electronics.rhai — built-in electronics library (passives, semiconductors, ICs, logic, connectors,
// switches, sources, power symbols). Pins on the 2.54 mm grid; line weight comes from the shape.

import "common" as C;

// Adds a symbol to a category (CAT.add(sym)); returns it.
fn add(sym) {
    this.symbols.push(sym);
    sym
}

// =================================================================================================
// Passives
let P = C::category("passives", "Passives");

let W = 4 * G; // two-terminal box
let H = 2 * G;
let Y = G;
fn rbody(style) { // resistor body (between G and 3G)
    let Y = G;
    if style == "iec" { return [S::rect(G, Y - 0.9, 2 * G, 1.8, "bg")] }
    [S::zigzag(G, 3 * G, Y, 3, 0.9)]
}
// (called on a category: CAT.resistorLike(t, extra); extra = |style| items or ())
fn resistorLike(t, extra) {
    t.prefix = t.prefix ?? "R";
    t.styles = #{ iec: S::join(rbody("iec"), if extra != () { extra.call("iec") } else { [] }),
        ansi: S::join(rbody("ansi"), if extra != () { extra.call("ansi") } else { [] }) };
    this.add(C::two(t))
}

P.resistorLike(#{ id: "resistor", name: "Resistor", value: "10k", keywords: "res ohm resistance" }, ());
P.resistorLike(#{ id: "resistor_variable", name: "Variable Resistor", value: "10k", keywords: "rheostat adjustable" },
    |style| C::varArrow(2 * G, Y, 1.5 * G * 0.8, 0.9 * G));
P.resistorLike(#{ id: "resistor_trimmer", name: "Trimmer Resistor", value: "10k", keywords: "preset trim pot" },
    |style| C::trimLine(2 * G, Y, 1.1 * G, 0.85 * G));
P.resistorLike(#{ id: "thermistor_ntc", name: "Thermistor NTC", value: "10k", prefix: "TH", keywords: "ntc temperature sensor" },
    |style| [S::poly([G - 0.4, Y + 1.9, G + 0.6, Y + 1.9, 3 * G - 0.4, Y - 1.9]), S::text("-t", 3 * G + 0.9, 0.55, 0.9)]);
P.resistorLike(#{ id: "thermistor_ptc", name: "Thermistor PTC", value: "PTC", prefix: "TH", keywords: "ptc temperature posistor" },
    |style| [S::poly([G - 0.4, Y + 1.9, G + 0.6, Y + 1.9, 3 * G - 0.4, Y - 1.9]), S::text("+t", 3 * G + 0.9, 0.55, 0.9)]);
P.resistorLike(#{ id: "varistor", name: "Varistor (VDR)", value: "S14K275", prefix: "RV", keywords: "mov vdr surge" },
    |style| [S::poly([G - 0.4, Y + 1.9, G + 0.6, Y + 1.9, 3 * G - 0.4, Y - 1.9]), S::text("U", 3 * G + 0.8, 0.55, 0.9)]);
P.resistorLike(#{ id: "photoresistor", name: "Photoresistor (LDR)", value: "LDR", keywords: "ldr light dependent cds" },
    |style| S::join(C::rays(G - 0.6, 0.1, 1, 1, 2, 0.9, 1.0)));
P.resistorLike(#{ id: "resistor_shunt", name: "Current Shunt", value: "10m", keywords: "sense resistor shunt" },
    |style| [S::line(1.5 * G, Y - 0.9, 1.5 * G, 0), S::line(2.5 * G, Y - 0.9, 2.5 * G, 0)]);

// potentiometer: wiper pin 3 on top
fn pot(style) {
    let Y = G;
    let g = rbody(style);
    g.push(S::line(2 * G, 0, 2 * G, Y - 1.1 - 0.7));
    g.push(S::head(2 * G, Y - 1.05, 0, 1, 0.8, 0.35));
    g
}
{
    let p = C::two(#{ id: "potentiometer", name: "Potentiometer", value: "10k", prefix: "RV", keywords: "pot wiper variable" });
    p.styles = #{ iec: pot("iec"), ansi: pot("ansi") };
    p.pins.push(S::pin(3, "W", 2 * G, 0, "up"));
    P.add(p);
}

// capacitors
fn plates(x1, x2) { // two straight plates around the centre
    let Y = G;
    [C::bar(x1, Y, 1.6), C::bar(x2, Y, 1.6)]
}
let cx = 2 * G;
P.add(C::two(#{ id: "capacitor", name: "Capacitor", prefix: "C", value: "100n", keywords: "cap ceramic film",
    lead: [cx - 0.5, cx + 0.5], graphics: plates(cx - 0.5, cx + 0.5) }));
P.add(C::two(#{ id: "capacitor_polarized", name: "Capacitor Polarized", prefix: "C", value: "10u",
    keywords: "electrolytic elko tantalum polarised", lead: [cx - 0.5, cx + 0.5],
    graphics: [C::bar(cx - 0.5, Y, 1.6), S::text("+", cx - 1.6, Y - 1.5, 1.0)],
    styles: #{
        iec: [S::rect(cx + 0.3, Y - 1.6, 0.6, 3.2, "solid")],
        ansi: [S::path((), ["M", cx + 1.0, Y - 1.6], ["Q", cx + 0.25, Y, cx + 1.0, Y + 1.6])],
    } }));
P.add(C::two(#{ id: "capacitor_variable", name: "Variable Capacitor", prefix: "C", value: "5-30p",
    keywords: "trimmer tuning varicap", lead: [cx - 0.5, cx + 0.5],
    graphics: S::join(plates(cx - 0.5, cx + 0.5), C::varArrow(cx, Y, 1.7, 1.6)) }));
P.add(C::two(#{ id: "capacitor_trimmer", name: "Trimmer Capacitor", prefix: "C", value: "2-10p",
    keywords: "preset trim", lead: [cx - 0.5, cx + 0.5],
    graphics: S::join(plates(cx - 0.5, cx + 0.5), C::trimLine(cx, Y, 1.5, 1.5)) }));
P.add(C::two(#{ id: "capacitor_feedthrough", name: "Feedthrough Capacitor", prefix: "C", value: "1n",
    keywords: "emi filter feed through", h: 3 * G, y: G, noLeads: true,
    graphics: [S::line(0, G, 4 * G, G), S::line(G, G + 0.7, 3 * G, G + 0.7), S::line(G, G + 1.4, 3 * G, G + 1.4),
        S::line(2 * G, G + 1.4, 2 * G, 3 * G)] }));
{ // feedthrough: ground pin
    P.symbols[-1].pins.push(S::pin(3, "GND", 2 * G, 3 * G, "down"));
}

// inductors
fn coil(style, x1, x2) {
    let Y = G;
    if style == "iec" { return S::humps(x1, x2, Y, 4) }
    S::loops(x1, x2, Y, 4, 1.3)
}
// (called on a category: CAT.inductorLike(t, extra))
fn inductorLike(t, extra) {
    t.prefix = t.prefix ?? "L";
    t.styles = #{ iec: S::join(coil("iec", G, 3 * G), if extra != () { extra.call("iec") } else { [] }),
        ansi: S::join(coil("ansi", G, 3 * G), if extra != () { extra.call("ansi") } else { [] }) };
    this.add(C::two(t))
}
P.inductorLike(#{ id: "inductor", name: "Inductor", value: "10u", keywords: "coil choke ind" }, ());
P.inductorLike(#{ id: "inductor_core", name: "Inductor Iron Core", value: "1m", keywords: "coil choke laminated core" },
    |style| [S::line(G, 0.35, 3 * G, 0.35), S::line(G, 0.85, 3 * G, 0.85)]);
P.inductorLike(#{ id: "inductor_ferrite", name: "Inductor Ferrite Core", value: "100u", keywords: "coil choke ferrite core" },
    |style| {
        let g = [];
        for i in 0..=4 { g.push(S::line(G + i * 1.1, 0.5, G + i * 1.1 + 0.6, 0.5)) }
        g
    });
P.inductorLike(#{ id: "inductor_variable", name: "Variable Inductor", value: "10u", keywords: "adjustable coil" },
    |style| C::varArrow(2 * G, Y - 0.2, 1.8, 1.6));
{
    P.inductorLike(#{ id: "inductor_tapped", name: "Tapped Inductor", value: "10u", keywords: "center tap coil autotransformer", h: 3 * G, y: G },
        |style| [S::line(2 * G, G, 2 * G, 3 * G)]);
    P.symbols[-1].pins.push(S::pin(3, "T", 2 * G, 3 * G, "down"));
}
P.add(C::two(#{ id: "ferrite_bead", name: "Ferrite Bead", prefix: "FB", value: "600R@100MHz", keywords: "emi bead ferrite",
    noLeads: true,
    graphics: [S::line(0, Y, 4 * G, Y), S::poly([2 * G - 1.9, Y + 0.6, 2 * G - 0.6, Y + 1.9, 2 * G + 1.9, Y - 0.6, 2 * G + 0.6, Y - 1.9], true, "bg")] }));
P.add(C::two(#{ id: "crystal", name: "Crystal", prefix: "Y", value: "16MHz", keywords: "xtal quartz resonator",
    lead: [cx - 1.2, cx + 1.2],
    graphics: [C::bar(cx - 1.2, Y, 1.6), C::bar(cx + 1.2, Y, 1.6), S::rect(cx - 0.6, Y - 1.25, 1.2, 2.5, "bg")] }));
{
    P.add(C::two(#{ id: "resonator", name: "Ceramic Resonator", prefix: "Y", value: "8MHz",
        keywords: "resonator ceramic 3 pin", h: 3 * G, y: G, lead: [cx - 1.2, cx + 1.2],
        graphics: [C::bar(cx - 1.2, G, 1.4), C::bar(cx + 1.2, G, 1.4), S::rect(cx - 0.6, G - 1.1, 1.2, 2.2, "bg"),
            S::line(cx, G + 1.1, cx, 3 * G)] }));
    P.symbols[-1].pins.push(S::pin(3, "GND", 2 * G, 3 * G, "down"));
}

// fuses
P.add(C::two(#{ id: "fuse", name: "Fuse", prefix: "F", value: "1A", keywords: "fuse protection",
    styles: #{
        iec: [S::rect(G, Y - 0.8, 2 * G, 1.6, "bg"), S::line(G, Y, 3 * G, Y)],
        ansi: [S::sine(G, 3 * G, Y, 0.9, 1)],
    } }));
P.add(C::two(#{ id: "fuse_resettable", name: "Resettable Fuse (PPTC)", prefix: "F", value: "500mA",
    keywords: "polyfuse pptc ptc resettable",
    styles: #{
        iec: [S::rect(G, Y - 0.8, 2 * G, 1.6, "bg"), S::line(G, Y, 3 * G, Y), S::poly([G - 0.4, Y + 1.8, G + 0.5, Y + 1.8, 3 * G - 0.3, Y - 1.8])],
        ansi: [S::sine(G, 3 * G, Y, 0.9, 1), S::poly([G - 0.4, Y + 1.8, G + 0.5, Y + 1.8, 3 * G - 0.3, Y - 1.8])],
    } }));
P.add(C::two(#{ id: "spark_gap", name: "Spark Gap", prefix: "E", value: "GDT", keywords: "gas discharge tube gdt arrester",
    lead: [2 * G - 0.5, 2 * G + 0.5],
    graphics: [S::head(2 * G - 0.4, Y, 1, 0, 1.2, 0.7), S::head(2 * G + 0.4, Y, -1, 0, 1.2, 0.7)] }));
P.add(C::two(#{ id: "memristor", name: "Memristor", prefix: "M", value: "", keywords: "memristive",
    graphics: [S::rect(G, Y - 0.9, 2 * G, 1.8, "bg"), S::rect(3 * G - 0.7, Y - 0.9, 0.7, 1.8, "solid"),
        S::poly([G, Y, G + 0.8, Y, G + 0.8, Y - 0.5, G + 1.6, Y - 0.5, G + 1.6, Y + 0.5, G + 2.4, Y + 0.5, G + 2.4, Y, G + 3.3, Y])] }));

// =================================================================================================
// Diodes (anode = pin 1 left, cathode = pin 2 right)
let D = C::category("diodes", "Diodes");
let x1 = 1.5 * G;
let x2 = 2.5 * G;
let hh = 1.27;
fn diodeBody(style, y, barFn, extra) {
    let x1 = 1.5 * G;
    let x2 = 2.5 * G;
    let hh = 1.27;
    let g = C::diode(x1, x2, y, hh, style);
    g += barFn.call(y);
    if extra != () { g += extra.call(y) }
    g
}
// (called on a category: CAT.diodeSym(t, barFn, extra, h))
fn diodeSym(t, barFn, extra, h) {
    let x1 = 1.5 * G;
    let x2 = 2.5 * G;
    let h = h ?? 2 * G;
    let y = h - G;
    t.prefix = t.prefix ?? "D";
    t.h = h;
    t.y = y;
    t.lead = t.lead ?? [x1, x2];
    t.pins = ["A", "K"];
    t.styles = #{ iec: diodeBody("iec", y, barFn, extra), ansi: diodeBody("ansi", y, barFn, extra) };
    this.add(C::two(t))
}
let plainBar = |y| [C::bar(x2, y, hh)];
D.diodeSym(#{ id: "diode", name: "Diode", value: "1N4148", keywords: "rectifier signal" }, plainBar, (), ());
D.diodeSym(#{ id: "diode_rectifier", name: "Rectifier Diode", value: "1N4007", keywords: "power rectifier" }, plainBar, (), ());
D.diodeSym(#{ id: "zener", name: "Zener Diode", value: "5V1", keywords: "zener reference regulator" },
    |y| [S::poly([x2 - 0.6, y - hh - 0.4, x2, y - hh, x2, y + hh, x2 + 0.6, y + hh + 0.4])], (), ());
D.diodeSym(#{ id: "schottky", name: "Schottky Diode", value: "BAT54", keywords: "schottky barrier" },
    |y| [S::poly([x2 - 0.6, y - hh + 0.5, x2 - 0.6, y - hh, x2, y - hh, x2, y + hh, x2 + 0.6, y + hh, x2 + 0.6, y + hh - 0.5])], (), ());
D.diodeSym(#{ id: "tvs", name: "TVS Diode", value: "SMBJ5.0A", keywords: "tvs transient suppressor esd protection unidirectional" },
    |y| [S::poly([x2 - 0.6, y - hh - 0.4, x2, y - hh, x2, y + hh, x2 + 0.6, y + hh + 0.4])], (), ());
// bidirectional TVS: two triangles tip to tip
fn tvsBody(style) {
    let hh = 1.27;
    let y = G;
    S::join(C::diode(G, 2 * G, y, hh, style), C::diode(3 * G, 2 * G, y, hh, style),
        [S::poly([2 * G - 0.6, y - hh - 0.4, 2 * G, y - hh, 2 * G, y + hh, 2 * G + 0.6, y + hh + 0.4])])
}
D.add(C::two(#{ id: "tvs_bidirectional", name: "TVS Diode Bidirectional", prefix: "D", value: "SMBJ5.0CA",
    keywords: "tvs transient esd bidirectional", pins: ["A1", "A2"], styles: #{ iec: tvsBody("iec"), ansi: tvsBody("ansi") } }));
D.diodeSym(#{ id: "led", name: "LED", value: "red", keywords: "light emitting diode indicator" }, plainBar,
    |y| C::rays(2 * G - 0.4, y - hh - 0.3, 1, -1, 2, 1.0, 1.4), 3 * G);
D.diodeSym(#{ id: "photodiode", name: "Photodiode", value: "BPW34", keywords: "photo diode light sensor" }, plainBar,
    |y| [S::line(1.0 * G, 0.3, 1.5 * G, y - hh - 0.6), S::head(1.5 * G, y - hh - 0.6, 0.5 * G, y - hh - 0.9, 0.7, 0.3),
            S::line(1.4 * G, 0.3, 1.9 * G, y - hh - 0.6), S::head(1.9 * G, y - hh - 0.6, 0.5 * G, y - hh - 0.9, 0.7, 0.3)], 3 * G);
D.diodeSym(#{ id: "laser_diode", name: "Laser Diode", value: "LD", keywords: "laser diode optical" }, plainBar,
    |y| [S::line(2 * G - 1.0, y - hh - 0.6, 2 * G + 1.6, y - hh - 0.6), S::head(2 * G + 1.6, y - hh - 0.6, 1, 0, 0.7, 0.3),
        S::line(2 * G - 1.0, y - hh - 1.4, 2 * G + 1.6, y - hh - 1.4), S::head(2 * G + 1.6, y - hh - 1.4, 1, 0, 0.7, 0.3)], 3 * G);
D.diodeSym(#{ id: "varactor", name: "Varactor Diode", value: "BB910", keywords: "varicap tuning diode capacitance" },
    |y| [C::bar(x2, y, hh), C::bar(x2 + 0.6, y, hh)], (), ());
D.symbols[-1].graphics[1] = S::line(x2 + 0.6, G, 4 * G, G);
D.diodeSym(#{ id: "tunnel_diode", name: "Tunnel Diode", value: "", keywords: "esaki tunnel" },
    |y| [S::poly([x2 - 0.6, y - hh, x2, y - hh, x2, y + hh, x2 - 0.6, y + hh])], (), ());
D.diodeSym(#{ id: "diode_current_regulator", name: "Current Regulator Diode", value: "CRD", keywords: "constant current diode crd" },
    |y| [S::poly([x2, y - hh, x2, y + hh]), S::circle(2 * G, y, 1.9)], (), ());
// DIAC
fn diacBody(style) {
    let y = G;
    S::join([C::bar(1.6 * G, y, 1.6), C::bar(2.4 * G, y, 1.6)],
        C::diode(1.6 * G, 2.4 * G, y - 0.8, 0.75, style), C::diode(2.4 * G, 1.6 * G, y + 0.8, 0.75, style))
}
D.add(C::two(#{ id: "diac", name: "DIAC", prefix: "D", value: "DB3", keywords: "diac trigger", lead: [1.6 * G, 2.4 * G],
    styles: #{ iec: diacBody("iec"), ansi: diacBody("ansi") } }));
// bridge rectifier: diamond with four diodes, AC left/right, + top, - bottom
// diode glyph along the edge (xa, ya) -> (xb, yb), appended to g (called as g.bridgeOn(...))
fn bridgeOn(xa, ya, xb, yb, style) {
    let mx = (xa + xb) / 2;
    let my = (ya + yb) / 2;
    let dx = xb - xa;
    let dy = yb - ya;
    let l = math::sqrt(dx * dx + dy * dy);
    dx = dx / l;
    dy = dy / l;
    let px = -dy;
    let py = dx;
    let s = 0.8;
    this.push(S::poly([mx - dx * s + px * s, my - dy * s + py * s, mx + dx * s, my + dy * s,
        mx - dx * s - px * s, my - dy * s - py * s], true, if style == "ansi" { "solid" } else { "none" }));
    this.push(S::line(mx + dx * s + px * s, my + dy * s + py * s, mx + dx * s - px * s, my + dy * s - py * s));
}
fn bridgeBody(style) {
    let c = 3 * G;
    let r = 2 * G;
    let g = [S::poly([c, c - r, c + r, c, c, c + r, c - r, c], true)];
    // diode glyphs along the edges (pointing towards +, i.e. upwards-right on the left edges)
    g.bridgeOn(c - r, c, c, c - r, style); // AC1 -> +
    g.bridgeOn(c, c + r, c - r, c, style); // - -> AC1
    g.bridgeOn(c + r, c, c, c - r, style); // AC2 -> +
    g.bridgeOn(c, c + r, c + r, c, style); // - -> AC2
    g
}
D.add(#{ id: "bridge_rectifier", name: "Bridge Rectifier", prefix: "D", value: "GBU4J",
    keywords: "bridge rectifier graetz full wave", label: "right", size: [6 * G, 6 * G],
    graphics: [S::line(0, 3 * G, G, 3 * G), S::line(5 * G, 3 * G, 6 * G, 3 * G), S::line(3 * G, 0, 3 * G, G), S::line(3 * G, 5 * G, 3 * G, 6 * G),
        S::text("~", 1.2 * G, 2.3 * G, 1.2), S::text("~", 4.8 * G, 2.3 * G, 1.2), S::text("+", 3.7 * G, 0.5 * G, 1.2), S::text("-", 3.7 * G, 5.5 * G, 1.2)],
    styles: #{ iec: bridgeBody("iec"), ansi: bridgeBody("ansi") },
    pins: [S::pin(1, "AC1", 0, 3 * G, "left"), S::pin(2, "+", 3 * G, 0, "up"), S::pin(3, "AC2", 6 * G, 3 * G, "right"),
        S::pin(4, "-", 3 * G, 6 * G, "down")] });
// dual diode, common cathode (3 pins)
fn dualBody(style) {
    S::join(C::diode(G, 2 * G - 0.2, G, 1.0, style), C::diode(3 * G, 2 * G + 0.2, G, 1.0, style),
        [C::bar(2 * G - 0.2, G, 1.0), C::bar(2 * G + 0.2, G, 1.0), S::line(2 * G - 0.2, G + 1.0, 2 * G + 0.2, G + 1.0),
            S::line(2 * G, G + 1.0, 2 * G, 3 * G), S::line(0, G, G, G), S::line(3 * G, G, 4 * G, G)])
}
D.add(#{ id: "diode_dual_cc", name: "Dual Diode Common Cathode", prefix: "D", value: "BAV70",
    keywords: "dual diode common cathode", size: [4 * G, 3 * G], styles: #{ iec: dualBody("iec"), ansi: dualBody("ansi") },
    pins: [S::pin(1, "A1", 0, G, "left"), S::pin(2, "A2", 4 * G, G, "right"), S::pin(3, "K", 2 * G, 3 * G, "down")] });

// =================================================================================================
// Transistors
let T = C::category("transistors", "Transistors");
// (called on a category: CAT.bjt(id, name, pnp, extra))
fn bjt(id, name, pnp, extra) {
    let bx = 1.6 * G;
    let cy = 2 * G;
    let g = [
        S::line(0, cy, bx, cy), S::line(bx, cy - 1.6, bx, cy + 1.6),
        S::line(bx, cy - 0.6, 3 * G, cy - 1.9), S::line(3 * G, cy - 1.9, 3 * G, 0),
        S::line(bx, cy + 0.6, 3 * G, cy + 1.9), S::line(3 * G, cy + 1.9, 3 * G, 4 * G),
        S::circle(2.2 * G, cy, 1.35 * G),
    ];
    let ex = 3 * G;
    let ey = cy + 1.9;
    let dx = ex - bx;
    let dy = ey - (cy + 0.6);
    if pnp {
        g.push(S::head(bx + dx * 0.3, cy + 0.6 + dy * 0.3, -dx, -dy, 1.0, 0.45));
    } else {
        g.push(S::head(bx + dx * 0.85, cy + 0.6 + dy * 0.85, dx, dy, 1.0, 0.45));
    }
    g += extra ?? [];
    this.add(#{ id: id, name: name, prefix: "Q", value: if pnp { "BC557" } else { "BC547" }, label: "right",
        keywords: (if pnp { "pnp" } else { "npn" }) + " bjt bipolar transistor", size: [4 * G, 4 * G], graphics: g,
        pins: [S::pin(1, "B", 0, 2 * G, "left", "input"), S::pin(2, "C", 3 * G, 0, "up"), S::pin(3, "E", 3 * G, 4 * G, "down")] })
}
T.bjt("npn", "NPN Transistor", false, ());
T.bjt("pnp", "PNP Transistor", true, ());
T.bjt("phototransistor", "NPN Phototransistor", false, C::rays(0.4 * G, 0.1, 1, 1, 2, 1.0, 1.2));
T.symbols[-1].value = "SFH309";
T.symbols[-1].keywords = "phototransistor light sensor";
{
    T.bjt("npn_darlington", "NPN Darlington", false, [S::line(2.6 * G, 2 * G - 1.2, 2.6 * G, 2 * G + 1.2)]);
    T.symbols[-1].value = "TIP120";
    T.symbols[-1].keywords = "darlington npn power";
}

// (called on a category: CAT.mos(id, name, pchan, depletion, opts))
fn mos(id, name, pchan, depletion, opts) {
    let opts = opts ?? #{};
    let gx = 1.2 * G;
    let chx = 1.55 * G;
    let cy = 2 * G;
    let g = [S::line(0, cy, gx, cy), S::line(gx, cy - 1.3, gx, cy + 1.3)];
    if depletion {
        g.push(S::line(chx, cy - 1.6, chx, cy + 1.6));
    } else {
        g.push(S::line(chx, cy - 1.6, chx, cy - 0.9));
        g.push(S::line(chx, cy - 0.35, chx, cy + 0.35));
        g.push(S::line(chx, cy + 0.9, chx, cy + 1.6));
    }
    g.push(S::poly([chx, cy - 1.25, 3 * G, cy - 1.25, 3 * G, 0]));
    g.push(S::poly([chx, cy + 1.25, 3 * G, cy + 1.25, 3 * G, 4 * G]));
    g.push(S::poly([chx, cy, 3 * G, cy, 3 * G, cy + 1.25]));
    if pchan {
        g.push(S::head(2.5 * G, cy, 1, 0, 1.0, 0.45));
    } else {
        g.push(S::head(chx + 0.1, cy, -1, 0, 1.0, 0.45));
    }
    if C::truthy(opts.bodyDiode) {
        let dx = 3.7 * G;
        g.push(S::poly([3 * G, cy - 1.25 - 0.6, dx, cy - 1.25 - 0.6, dx, cy + 1.25 + 0.6, 3 * G, cy + 1.25 + 0.6]));
        let up = !pchan; // N-channel: anode at source (bottom), cathode at drain (top)
        if up {
            g.push(S::poly([dx - 0.6, cy + 0.5, dx + 0.6, cy + 0.5, dx, cy - 0.5], true));
            g.push(S::line(dx - 0.6, cy - 0.5, dx + 0.6, cy - 0.5));
        } else {
            g.push(S::poly([dx - 0.6, cy - 0.5, dx + 0.6, cy - 0.5, dx, cy + 0.5], true));
            g.push(S::line(dx - 0.6, cy + 0.5, dx + 0.6, cy + 0.5));
        }
    }
    this.add(#{ id: id, name: name, prefix: "Q", value: opts.value ?? (if pchan { "IRF9540" } else { "IRF540N" }), label: "right",
        keywords: (if pchan { "p-channel pmos" } else { "n-channel nmos" }) + " mosfet fet transistor " + (if depletion { "depletion" } else { "enhancement" }),
        size: [4 * G, 4 * G], graphics: g,
        pins: [S::pin(1, "G", 0, 2 * G, "left", "input"), S::pin(2, "D", 3 * G, 0, "up"), S::pin(3, "S", 3 * G, 4 * G, "down")] })
}
T.mos("nmos", "N-MOSFET Enhancement", false, false, ());
T.mos("pmos", "P-MOSFET Enhancement", true, false, ());
T.mos("nmos_depletion", "N-MOSFET Depletion", false, true, #{ value: "BSS139" });
T.mos("pmos_depletion", "P-MOSFET Depletion", true, true, #{ value: "" });
T.mos("nmos_diode", "N-MOSFET with Body Diode", false, false, #{ bodyDiode: true, value: "IRLZ44N" });
T.mos("pmos_diode", "P-MOSFET with Body Diode", true, false, #{ bodyDiode: true, value: "IRF4905" });

// (called on a category: CAT.jfet(id, name, pchan))
fn jfet(id, name, pchan) {
    let chx = 1.5 * G;
    let cy = 2 * G;
    let g = [S::line(0, cy, chx, cy), S::line(chx, cy - 1.6, chx, cy + 1.6),
        S::poly([chx, cy - 1.25, 3 * G, cy - 1.25, 3 * G, 0]), S::poly([chx, cy + 1.25, 3 * G, cy + 1.25, 3 * G, 4 * G])];
    if pchan { g.push(S::head(0.7 * G, cy, -1, 0, 1.0, 0.45)) } else { g.push(S::head(chx - 0.05, cy, 1, 0, 1.0, 0.45)) }
    this.add(#{ id: id, name: name, prefix: "Q", value: if pchan { "J175" } else { "J310" }, label: "right",
        keywords: (if pchan { "p-channel" } else { "n-channel" }) + " jfet junction fet transistor", size: [4 * G, 4 * G], graphics: g,
        pins: [S::pin(1, "G", 0, 2 * G, "left", "input"), S::pin(2, "D", 3 * G, 0, "up"), S::pin(3, "S", 3 * G, 4 * G, "down")] })
}
T.jfet("njfet", "N-JFET", false);
T.jfet("pjfet", "P-JFET", true);

{ // IGBT
    let gx = 1.2 * G;
    let bx = 1.55 * G;
    let cy = 2 * G;
    let g = [S::line(0, cy, gx, cy), S::line(gx, cy - 1.3, gx, cy + 1.3), S::line(bx, cy - 1.6, bx, cy + 1.6),
        S::line(bx, cy - 0.7, 3 * G, cy - 1.9), S::line(3 * G, cy - 1.9, 3 * G, 0),
        S::line(bx, cy + 0.7, 3 * G, cy + 1.9), S::line(3 * G, cy + 1.9, 3 * G, 4 * G)];
    g.push(S::head(bx + (3 * G - bx) * 0.85, cy + 0.7 + 1.2 * 0.85, 3 * G - bx, 1.2, 1.0, 0.45));
    T.add(#{ id: "igbt", name: "IGBT N-Channel", prefix: "Q", value: "IRG4BC30", label: "right",
        keywords: "igbt insulated gate bipolar transistor power", size: [4 * G, 4 * G], graphics: g,
        pins: [S::pin(1, "G", 0, 2 * G, "left", "input"), S::pin(2, "C", 3 * G, 0, "up"), S::pin(3, "E", 3 * G, 4 * G, "down")] });
}

// SCR and TRIAC: anode left, cathode right, gate down
fn scr(style) {
    S::join(C::diode(1.5 * G, 2.5 * G, G, 1.27, style), [C::bar(2.5 * G, G, 1.27), S::line(2.5 * G, G + 0.5, 3 * G, G + 1.3), S::line(3 * G, G + 1.3, 3 * G, 3 * G)])
}
fn triac(style) {
    S::join([C::bar(1.6 * G, G, 1.6), C::bar(2.4 * G, G, 1.6)],
        C::diode(1.6 * G, 2.4 * G, G - 0.8, 0.75, style), C::diode(2.4 * G, 1.6 * G, G + 0.8, 0.75, style),
        [S::line(2.4 * G, G + 1.2, 3 * G, G + 2.0), S::line(3 * G, G + 2.0, 3 * G, 3 * G)])
}
{
    T.add(C::two(#{ id: "scr", name: "Thyristor (SCR)", prefix: "Q", value: "BT151", keywords: "scr thyristor",
        h: 3 * G, y: G, lead: [1.5 * G, 2.5 * G], pins: ["A", "K"], styles: #{ iec: scr("iec"), ansi: scr("ansi") } }));
    T.symbols[-1].pins.push(S::pin(3, "G", 3 * G, 3 * G, "down", "input"));
    T.add(C::two(#{ id: "triac", name: "TRIAC", prefix: "Q", value: "BT136", keywords: "triac ac switch",
        h: 3 * G, y: G, lead: [1.6 * G, 2.4 * G], pins: ["MT1", "MT2"], styles: #{ iec: triac("iec"), ansi: triac("ansi") } }));
    T.symbols[-1].pins.push(S::pin(3, "G", 3 * G, 3 * G, "down", "input"));
}

{ // UJT
    let g = [S::line(0, 3 * G, 1.4 * G, 2.4 * G), S::head(1.4 * G, 2.4 * G, 1.4 * G, -0.6 * G, 0.9, 0.4), S::line(1.5 * G, 0.6 * G, 1.5 * G, 3.4 * G),
        S::poly([1.5 * G, 1.1 * G, 3 * G, 1.1 * G, 3 * G, 0]), S::poly([1.5 * G, 2.9 * G, 3 * G, 2.9 * G, 3 * G, 4 * G])];
    T.add(#{ id: "ujt", name: "Unijunction Transistor", prefix: "Q", value: "2N2646", label: "right", keywords: "ujt unijunction",
        size: [4 * G, 4 * G], graphics: g,
        pins: [S::pin(1, "E", 0, 3 * G, "left"), S::pin(2, "B2", 3 * G, 0, "up"), S::pin(3, "B1", 3 * G, 4 * G, "down")] });
}

// optocouplers: LED (vertical, anode top) + receiver
fn vdiode(x, y1, y2, style) { // diode pointing down between y1 (anode) and y2 (cathode)
    [S::poly([x - 1.0, y1, x + 1.0, y1, x, y2], true, if style == "ansi" { "solid" } else { "none" }), S::line(x - 1.0, y2, x + 1.0, y2)]
}
fn optoBody(style, receiver) {
    let g = [S::rect(0.5 * G, 0.3 * G, 7 * G, 5.4 * G, "bg"),
        S::poly([0, G, 2 * G, G, 2 * G, 2.5 * G]), S::poly([0, 5 * G, 2 * G, 5 * G, 2 * G, 3.3 * G])];
    g += vdiode(2 * G, 2.5 * G, 3.3 * G, style);
    g += C::rays(2.6 * G, 2.6 * G, 1, 0, 1, 0, 1.3);
    g += C::rays(2.6 * G, 3.2 * G, 1, 0, 1, 0, 1.3);
    g += receiver.call(style);
    g
}
// (called on a category: CAT.opto(id, name, receiver, value); receiver = |style| items)
fn opto(id, name, receiver, value) {
    this.add(#{ id: id, name: name, prefix: "U", value: value, label: "below",
        keywords: "optocoupler optoisolator opto isolation", size: [8 * G, 6 * G], styles: #{ iec: optoBody("iec", receiver), ansi: optoBody("ansi", receiver) },
        pins: [S::pin(1, "A", 0, G, "left"), S::pin(2, "K", 0, 5 * G, "left"), S::pin(3, "E", 8 * G, 5 * G, "right"), S::pin(4, "C", 8 * G, G, "right")] })
}
T.opto("opto_transistor", "Optocoupler Transistor", |style| {
    let bx = 5 * G;
    [S::line(bx, 2 * G, bx, 4 * G), S::line(bx, 2.6 * G, 6 * G, 1.9 * G), S::poly([6 * G, 1.9 * G, 6 * G, G, 8 * G, G]),
        S::line(bx, 3.4 * G, 6 * G, 4.1 * G), S::poly([6 * G, 4.1 * G, 6 * G, 5 * G, 8 * G, 5 * G]), S::head(5.85 * G, 4.0 * G, G, 0.7 * G, 0.9, 0.4)]
}, "PC817");
T.opto("opto_darlington", "Optocoupler Darlington", |style| {
    let bx = 5 * G;
    [S::line(bx, 2 * G, bx, 4 * G), S::line(bx, 2.6 * G, 6 * G, 1.9 * G), S::poly([6 * G, 1.9 * G, 6 * G, G, 8 * G, G]),
        S::line(bx, 3.4 * G, 6 * G, 4.1 * G), S::poly([6 * G, 4.1 * G, 6 * G, 5 * G, 8 * G, 5 * G]), S::head(5.85 * G, 4.0 * G, G, 0.7 * G, 0.9, 0.4),
        S::line(4.6 * G, 2.3 * G, 4.6 * G, 3.7 * G)]
}, "4N33");
{
    T.opto("opto_triac", "Optocoupler TRIAC", |style| {
        S::join([S::line(5.2 * G, 2 * G, 6.8 * G, 2 * G), S::line(5.2 * G, 4 * G, 6.8 * G, 4 * G)],
            C::diode(5.4 * G, 6.6 * G, 2.6 * G, 0.6, style), C::diode(6.6 * G, 5.4 * G, 3.4 * G, 0.6, style),
            [S::poly([6 * G, 2 * G, 6 * G, G, 8 * G, G]), S::poly([6 * G, 4 * G, 6 * G, 5 * G, 8 * G, 5 * G])])
    }, "MOC3021");
    T.symbols[-1].pins[2].name = "MT1";
    T.symbols[-1].pins[3].name = "MT2";
}

// =================================================================================================
// Analog ICs
let A = C::category("analog", "Analog ICs");
fn opampBody(style, top, h) {
    let top = top ?? 0;
    let h = h ?? 4 * G;
    if style == "iec" {
        return [S::rect(G, top, 4 * G, h, "bg"), S::poly([2.6 * G, top + 0.45 * G, 3.2 * G, top + 0.75 * G, 2.6 * G, top + 1.05 * G]),
            S::text("∞", 3.8 * G, top + 0.75 * G, 1.5)];
    }
    [S::poly([G, top, 5 * G, top + h / 2, G, top + h], true, "bg")]
}
fn opampStyle(t, style, top, h) {
    let g = opampBody(style, top, h);
    g.push(S::text("-", G + 0.9, top + G, 1.4));
    g.push(S::text("+", G + 0.9, top + 3 * G, 1.4));
    g += if t.extra != () { t.extra.call(style, top) } else { [] };
    g
}
// (called on a category: CAT.opamp(t))
fn opamp(t) {
    let supply = C::truthy(t.supply);
    let top = if supply { G } else { 0 };
    let h = 4 * G;
    let pins = [S::pin(1, "OUT", 6 * G, top + 2 * G, "right", t.outType ?? "output"), S::pin(2, "-", 0, top + G, "left", "input"),
        S::pin(3, "+", 0, top + 3 * G, "left", "input")];
    let g = [S::line(0, top + G, G, top + G), S::line(0, top + 3 * G, G, top + 3 * G), S::line(5 * G, top + 2 * G, 6 * G, top + 2 * G)];
    if supply {
        pins.push(S::pin(4, "V-", 3 * G, 6 * G, "down", "power_in"));
        pins.push(S::pin(5, "V+", 3 * G, 0, "up", "power_in"));
    }
    let s = #{ id: t.id, name: t.name, prefix: "U", value: t.value, keywords: t.keywords, label: t.label ?? "below",
        size: [6 * G, if supply { 6 * G } else { 4 * G }], graphics: g, pins: pins,
        styles: #{ iec: opampStyle(t, "iec", top, h), ansi: opampStyle(t, "ansi", top, h) } };
    if supply {
        // supply leads end on the triangle edge (ANSI) / box edge (IEC)
        s.styles.ansi.push(S::line(3 * G, 0, 3 * G, top + G));
        s.styles.ansi.push(S::line(3 * G, 6 * G, 3 * G, top + 3 * G));
        s.styles.iec.push(S::line(3 * G, 0, 3 * G, top));
        s.styles.iec.push(S::line(3 * G, 6 * G, 3 * G, top + h));
    }
    this.add(s)
}
A.opamp(#{ id: "opamp", name: "Op-Amp", value: "TL071", keywords: "operational amplifier opamp" });
A.opamp(#{ id: "opamp_supply", name: "Op-Amp with Supply Pins", value: "LM358", supply: true, keywords: "operational amplifier opamp power" });
A.opamp(#{ id: "comparator", name: "Comparator", value: "LM393", outType: "open_collector", keywords: "comparator threshold",
    extra: |style, top| {
        let x = if style == "iec" { 3.6 * G } else { 2.4 * G };
        let y = top + 2 * G;
        [S::poly([x - 0.9, y + 0.5, x, y + 0.5, x, y - 0.5, x + 0.9, y - 0.5])]
    } });
A.opamp(#{ id: "comparator_supply", name: "Comparator with Supply Pins", value: "LM339", supply: true, outType: "open_collector",
    keywords: "comparator threshold power",
    extra: |style, top| {
        let x = if style == "iec" { 3.6 * G } else { 2.4 * G };
        let y = top + 2 * G;
        [S::poly([x - 0.9, y + 0.5, x, y + 0.5, x, y - 0.5, x + 0.9, y - 0.5])]
    } });
// instrumentation amplifier
fn inampBody(style) {
    let g = opampBody(style, 0, 6 * G);
    g.push(S::text("-", G + 0.9, G, 1.4));
    g.push(S::text("+", G + 0.9, 5 * G, 1.4));
    g.push(S::text("RG", G + 1.6, 3 * G, 1.0));
    g
}
A.add(#{ id: "inamp", name: "Instrumentation Amplifier", prefix: "U", value: "INA128", keywords: "instrumentation amplifier inamp",
    size: [6 * G, 6 * G], styles: #{ iec: inampBody("iec"), ansi: inampBody("ansi") },
    graphics: [S::line(0, G, G, G), S::line(0, 5 * G, G, 5 * G), S::line(0, 2 * G, G, 2 * G), S::line(0, 4 * G, G, 4 * G), S::line(5 * G, 3 * G, 6 * G, 3 * G)],
    pins: [S::pin(1, "-", 0, G, "left", "input"), S::pin(2, "RG1", 0, 2 * G, "left"), S::pin(3, "RG2", 0, 4 * G, "left"),
        S::pin(4, "+", 0, 5 * G, "left", "input"), S::pin(5, "OUT", 6 * G, 3 * G, "right", "output")] });
// (called on a category: CAT.regulator(id, name, value, third, kw))
fn regulator(id, name, value, third, kw) {
    let g = [S::rect(G, 0.2 * G, 4 * G, 2.6 * G, "bg"), S::line(0, G, G, G), S::line(5 * G, G, 6 * G, G), S::line(3 * G, 2.8 * G, 3 * G, 4 * G),
        S::text("IN", G + 0.5, G, 1.1, "l"), S::text("OUT", 5 * G - 0.5, G, 1.1, "r"), S::text(third, 3 * G, 2.3 * G, 1.1)];
    this.add(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, label: "above", size: [6 * G, 4 * G], graphics: g,
        pins: [S::pin(1, "IN", 0, G, "left", "power_in"), S::pin(2, third, 3 * G, 4 * G, "down", if third == "GND" { "power_in" } else { "input" }),
            S::pin(3, "OUT", 6 * G, G, "right", "power_out")] })
}
A.regulator("regulator", "Voltage Regulator", "7805", "GND", "linear regulator ldo fixed");
A.regulator("regulator_adj", "Adjustable Regulator", "LM317", "ADJ", "linear regulator adjustable");
A.regulator("regulator_ldo", "LDO Regulator", "AMS1117-3.3", "GND", "ldo low dropout regulator 3.3");
{
    A.add(C::two(#{ id: "vref", name: "Voltage Reference (shunt)", prefix: "U", value: "TL431", keywords: "shunt reference tl431",
        h: 3 * G, y: G, lead: [x1, x2], pins: ["K", "A"],
        graphics: S::join(C::diode(x2, x1, G, hh, "iec"), [S::poly([x1 - 0.6, G - hh - 0.4, x1, G - hh, x1, G + hh, x1 + 0.6, G + hh + 0.4]),
            S::line(2 * G, G + 0.6, 3 * G, G + 1.5), S::line(3 * G, G + 1.5, 3 * G, 3 * G)]) }));
    A.symbols[-1].pins.push(S::pin(3, "REF", 3 * G, 3 * G, "down", "input"));
}
A.add(C::with_(S::icbox(#{ left: [[2, "TRIG", "input"], [4, "R", "input"], [5, "CV", "input"]],
    right: [[7, "DIS", "open_collector"], [6, "THR", "input"], [3, "Q", "output"]],
    top: [[8, "VCC", "power_in"]], bottom: [[1, "GND", "power_in"]] }),
    #{ id: "timer_555", name: "555 Timer", prefix: "U", value: "NE555", label: "above", keywords: "555 timer oscillator monostable astable" }));
A.add(C::with_(S::icbox(#{ left: [[1, "IN+", "input"], [2, "IN-", "input"]], right: [[4, "OUT", "output"]],
    top: [[5, "VDD", "power_in"]], bottom: [[3, "GND", "power_in"]] }),
    #{ id: "adc_generic", name: "ADC (generic)", prefix: "U", value: "ADC", label: "above", keywords: "adc analog digital converter" }));

// =================================================================================================
// Logic gates (IEC rectangular / ANSI distinctive shapes)
let L = C::category("logic", "Logic Gates");
// Back curve of OR-type gates at x0 for a gate of height h: x where an input at y meets it.
fn orBack(x0, y, h) {
    let t = y / h;
    x0 + 2 * G * t * (1 - t)
}
fn gateInputs(t, style, h) {
    let g = [];
    for y in t.ys {
        let xe = G;
        if style == "ansi" && (t.kind == "or" || t.kind == "xor") { xe = orBack(G, y, h) }
        if style == "ansi" && (t.kind == "not" || t.kind == "buf") { xe = G }
        g.push(S::line(0, y, xe, y));
    }
    g
}
fn gateAnsi(t, h) {
    let bubble = C::truthy(t.negate);
    let tipX = if bubble { 5 * G - 1.0 } else { 5 * G };
    let my = h / 2;
    let g = [];
    if t.kind == "and" {
        g = [S::path("bg", ["M", G, 0], ["L", tipX - my, 0], ["A", my, false, true, tipX - my, h], ["L", G, h], ["Z"])];
    } else if t.kind == "or" {
        g = [S::path("bg", ["M", G, 0], ["Q", G + 0.65 * (tipX - G), 0, tipX, my], ["Q", G + 0.65 * (tipX - G), h, G, h],
            ["Q", 2 * G, my, G, 0], ["Z"])];
    } else if t.kind == "xor" {
        let x0 = G + 0.45 * G;
        g = [S::path("bg", ["M", x0, 0], ["Q", x0 + 0.65 * (tipX - x0), 0, tipX, my], ["Q", x0 + 0.65 * (tipX - x0), h, x0, h],
            ["Q", x0 + G, my, x0, 0], ["Z"]), S::path((), ["M", G, 0], ["Q", 2 * G, my, G, h])];
    } else { // not / buf
        let tx = if bubble { 4.6 * G - 1.0 } else { 4.6 * G };
        g = [S::poly([G, my - 1.5 * G, tx, my, G, my + 1.5 * G], true, "bg")];
        tipX = tx;
    }
    if bubble { g.push(S::circle(tipX + 0.5, my, 0.5, "bg")) }
    let xo = if bubble { tipX + 1.0 } else { tipX };
    g.push(S::line(xo, my, 6 * G, my));
    g += gateInputs(t, "ansi", h);
    g += t.ansiExtra ?? [];
    g
}
fn gateIec(t, h) {
    let bubble = C::truthy(t.negate);
    let my = h / 2;
    let g = [S::rect(G, 0, 4 * G, h, "bg"), S::text(t.qual, 3 * G, 0.75 * G, 1.6)];
    if bubble {
        g.push(S::circle(5 * G + 0.5, my, 0.5, "bg"));
        g.push(S::line(5 * G + 1.0, my, 6 * G, my));
    } else {
        g.push(S::line(5 * G, my, 6 * G, my));
    }
    g += gateInputs(t, "iec", h);
    g += t.iecExtra ?? [];
    g
}
// (called on a category: CAT.gate(t))
fn gate(t) {
    let n = t.inputs;
    let h = t.h ?? 4 * G;
    let ys = t.ys;
    let my = h / 2;
    let pins = [];
    for (y, i) in ys {
        pins.push(S::pin(i + 1, if n == 1 { "A" } else { "ABCDEFGHIJKLMNOPQRSTUVWXYZ".sub_string(i, 1) }, 0, y, "left", "input"));
    }
    pins.push(S::pin(ys.len() + 1, "Y", 6 * G, my, "right", "output"));
    if C::truthy(t.enable) {
        pins.push(S::pin(ys.len() + 2, "EN", 3 * G, h, "down", "input"));
    }
    let s = #{ id: t.id, name: t.name, prefix: "U", value: t.value, keywords: t.keywords, size: [6 * G, h],
        styles: #{ iec: gateIec(t, h), ansi: gateAnsi(t, h) }, pins: pins };
    this.add(s)
}
// Lua val:gsub(suffix .. "$", rep): replaces a trailing `suffix`.
fn subEnd(s, suffix, rep) {
    if s.ends_with(suffix) { s.sub_string(0, s.len() - suffix.len()) + rep } else { s }
}
let GE = "≥";
let gates = [
    ["and", "AND", "&", false, "74HC08"], ["or", "OR", GE + "1", false, "74HC32"], ["xor", "XOR", "=1", false, "74HC86"],
    ["and", "NAND", "&", true, "74HC00"], ["or", "NOR", GE + "1", true, "74HC02"], ["xor", "XNOR", "=1", true, "74HC7266"],
];
for gd in gates {
    let kind = gd[0];
    let nm = gd[1];
    let q = gd[2];
    let neg = gd[3];
    let val = gd[4];
    let lower = nm.to_lower();
    L.gate(#{ id: lower + "2", name: nm + " Gate (2 inputs)", kind: kind, qual: q, negate: neg, inputs: 2, ys: [G, 3 * G], value: val,
        keywords: lower + " gate logic boolean 2-input" });
    if kind != "xor" {
        L.gate(#{ id: lower + "3", name: nm + " Gate (3 inputs)", kind: kind, qual: q, negate: neg, inputs: 3, ys: [G, 2 * G, 3 * G],
            value: subEnd(subEnd(subEnd(subEnd(val, "08", "11"), "32", "4075"), "00", "10"), "02", "27"), keywords: lower + " gate logic boolean 3-input" });
        L.gate(#{ id: lower + "4", name: nm + " Gate (4 inputs)", kind: kind, qual: q, negate: neg, inputs: 4, h: 6 * G,
            ys: [G, 2 * G, 4 * G, 5 * G], value: subEnd(subEnd(subEnd(subEnd(val, "08", "21"), "32", "4072"), "00", "20"), "02", "4002"),
            keywords: lower + " gate logic boolean 4-input" });
    }
}
L.gate(#{ id: "not", name: "NOT Gate (Inverter)", kind: "not", qual: "1", negate: true, inputs: 1, ys: [2 * G], value: "74HC04",
    keywords: "not inverter logic gate" });
L.gate(#{ id: "buffer", name: "Buffer", kind: "buf", qual: "1", negate: false, inputs: 1, ys: [2 * G], value: "74HC07",
    keywords: "buffer driver logic gate" });
L.gate(#{ id: "buffer_tristate", name: "Tri-State Buffer", kind: "buf", qual: "1", negate: false, inputs: 1, ys: [2 * G], value: "74HC125",
    enable: true, keywords: "tristate three state buffer enable",
    ansiExtra: [S::line(3 * G, 4 * G, 3 * G, 2 * G + 1.5 * G * (1 - (3 * G - G) / (3.6 * G)))],
    iecExtra: [S::text("EN", 3 * G, 3.4 * G, 1.0)] });
// schmitt inverter
fn hyst(x, y) {
    [S::poly([x - 1.0, y + 0.6, x + 0.4, y + 0.6, x + 0.4, y - 0.6, x + 1.0, y - 0.6]),
        S::poly([x - 1.0, y + 0.6, x - 0.4, y + 0.6, x - 0.4, y - 0.6, x + 1.0, y - 0.6])]
}
L.gate(#{ id: "not_schmitt", name: "Schmitt-Trigger Inverter", kind: "not", qual: "1", negate: true, inputs: 1, ys: [2 * G],
    value: "74HC14", keywords: "schmitt trigger inverter hysteresis", ansiExtra: hyst(2.2 * G, 2 * G), iecExtra: hyst(3 * G, 2.6 * G) });
L.gate(#{ id: "buffer_schmitt", name: "Schmitt-Trigger Buffer", kind: "buf", qual: "1", negate: false, inputs: 1, ys: [2 * G],
    value: "74HC7014", keywords: "schmitt trigger buffer hysteresis", ansiExtra: hyst(2.2 * G, 2 * G), iecExtra: hyst(3 * G, 2.6 * G) });

// =================================================================================================
// Digital: flip-flops, latches, muxes, counters
let DG = C::category("digital", "Digital ICs");
// (called on a category: CAT.ff(id, name, value, left, right, top, bottom, clockRow, kw))
fn ff(id, name, value, left, right, top, bottom, clockRow, kw) {
    let g = [S::rect(G, G, 6 * G, 4 * G, "bg")];
    let pins = [];
    for p in left {
        pins.push(S::pin(p[0], p[1], 0, p[2], "left", "input", G));
        if p[2] == clockRow {
            g.push(S::poly([G, p[2] - 0.6, G + 0.9, p[2], G, p[2] + 0.6]));
            if p[1] != "CLK" { g.push(S::text(p[1], G + 1.6, p[2], 1.2, "l")) }
        } else {
            g.push(S::text(p[1], G + 0.6, p[2], 1.2, "l"));
        }
    }
    for p in right {
        let inv = p.get(3);
        if C::truthy(inv) {
            g.push(S::circle(7 * G + 0.5, p[2], 0.5, "bg"));
            g.push(S::line(7 * G + 1.0, p[2], 8 * G, p[2]));
            pins.push(S::pin(p[0], p[1], 8 * G, p[2], "right", "output"));
            g.push(S::text("Q", 7 * G - 0.6, p[2], 1.2, "r"));
            g.push(C::overline("Q", 7 * G - 0.6, p[2], 1.2, "r"));
        } else {
            pins.push(S::pin(p[0], p[1], 8 * G, p[2], "right", "output", G));
            g.push(S::text(p[1], 7 * G - 0.6, p[2], 1.2, "r"));
        }
    }
    for p in top ?? [] {
        pins.push(S::pin(p[0], p[1], 4 * G, 0, "up", "input", G));
        g.push(S::text(p[1], 4 * G, G + 0.9, 1.2));
    }
    for p in bottom ?? [] {
        pins.push(S::pin(p[0], p[1], 4 * G, 6 * G, "down", "input", G));
        g.push(S::text(p[1], 4 * G, 5 * G - 0.9, 1.2));
    }
    this.add(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, size: [8 * G, 6 * G], graphics: g, pins: pins })
}
DG.ff("dff", "D Flip-Flop", "74HC74", [[1, "D", 2 * G], [2, "CLK", 4 * G]], [[3, "Q", 2 * G], [4, "~Q", 4 * G, true]],
    [[5, "S"]], [[6, "R"]], 4 * G, "d flip flop register latch edge");
DG.ff("jkff", "JK Flip-Flop", "74HC107", [[1, "J", 2 * G], [2, "CLK", 3 * G], [3, "K", 4 * G]], [[4, "Q", 2 * G], [5, "~Q", 4 * G, true]],
    [[6, "S"]], [[7, "R"]], 3 * G, "jk flip flop");
DG.ff("tff", "T Flip-Flop", "", [[1, "T", 2 * G], [2, "CLK", 4 * G]], [[3, "Q", 2 * G], [4, "~Q", 4 * G, true]],
    (), [[5, "R"]], 4 * G, "toggle flip flop divider");
DG.ff("srlatch", "SR Latch", "74HC279", [[1, "S", 2 * G], [2, "R", 4 * G]], [[3, "Q", 2 * G], [4, "~Q", 4 * G, true]],
    (), (), -1, "sr rs latch set reset");
DG.ff("dlatch", "D Latch", "74HC75", [[1, "D", 2 * G], [2, "EN", 4 * G]], [[3, "Q", 2 * G], [4, "~Q", 4 * G, true]],
    (), (), -1, "d latch transparent");
{ // 2:1 mux
    let g = [S::poly([2 * G, G, 4 * G, 2 * G, 4 * G, 4 * G, 2 * G, 5 * G], true, "bg"), S::line(0, 2 * G, 2 * G, 2 * G), S::line(0, 4 * G, 2 * G, 4 * G),
        S::line(4 * G, 3 * G, 6 * G, 3 * G), S::line(3 * G, 6 * G, 3 * G, 4.5 * G), S::text("0", 2 * G + 0.6, 2 * G, 1.1, "l"), S::text("1", 2 * G + 0.6, 4 * G, 1.1, "l")];
    DG.add(#{ id: "mux2", name: "Multiplexer 2:1", prefix: "U", value: "74HC157", keywords: "mux multiplexer selector 2:1", size: [6 * G, 6 * G],
        graphics: g, pins: [S::pin(1, "I0", 0, 2 * G, "left", "input"), S::pin(2, "I1", 0, 4 * G, "left", "input"), S::pin(3, "Y", 6 * G, 3 * G, "right", "output"),
            S::pin(4, "S", 3 * G, 6 * G, "down", "input")] });
    let g4 = [S::poly([2 * G, G, 4 * G, 2.5 * G, 4 * G, 5.5 * G, 2 * G, 7 * G], true, "bg"), S::line(4 * G, 4 * G, 6 * G, 4 * G),
        S::line(3 * G, 8 * G, 3 * G, 6.25 * G)];
    let pins4 = [];
    for i in 0..=3 {
        g4.push(S::line(0, (2 + i) * G, 2 * G, (2 + i) * G));
        g4.push(S::text(tostring(i), 2 * G + 0.6, (2 + i) * G, 1.1, "l"));
        pins4.push(S::pin(i + 1, "I" + i, 0, (2 + i) * G, "left", "input"));
    }
    pins4.push(S::pin(5, "Y", 6 * G, 4 * G, "right", "output"));
    pins4.push(S::pin(6, "S0", 3 * G, 8 * G, "down", "input"));
    g4.push(S::line(4 * G - 0.01, 8 * G, 4 * G - 0.01, 5.5 * G));
    pins4.push(S::pin(7, "S1", 4 * G, 8 * G, "down", "input"));
    g4[-1] = S::line(4 * G, 8 * G, 4 * G, 5.5 * G);
    DG.add(#{ id: "mux4", name: "Multiplexer 4:1", prefix: "U", value: "74HC153", keywords: "mux multiplexer selector 4:1", size: [6 * G, 8 * G],
        graphics: g4, pins: pins4 });
    let gd = [S::poly([2 * G, 2 * G, 4 * G, G, 4 * G, 5 * G, 2 * G, 4 * G], true, "bg"), S::line(0, 3 * G, 2 * G, 3 * G),
        S::line(4 * G, 2 * G, 6 * G, 2 * G), S::line(4 * G, 4 * G, 6 * G, 4 * G), S::line(3 * G, 6 * G, 3 * G, 4.5 * G),
        S::text("0", 4 * G - 0.6, 2 * G, 1.1, "r"), S::text("1", 4 * G - 0.6, 4 * G, 1.1, "r")];
    DG.add(#{ id: "demux2", name: "Demultiplexer 1:2", prefix: "U", value: "74HC139", keywords: "demux demultiplexer decoder", size: [6 * G, 6 * G],
        graphics: gd, pins: [S::pin(1, "I", 0, 3 * G, "left", "input"), S::pin(2, "Y0", 6 * G, 2 * G, "right", "output"),
            S::pin(3, "Y1", 6 * G, 4 * G, "right", "output"), S::pin(4, "S", 3 * G, 6 * G, "down", "input")] });
}
// (called on a category: CAT.icsym(id, name, value, spec, kw, label))
fn icsym(id, name, value, spec, kw, label) {
    this.add(C::with_(S::icbox(spec), #{ id: id, name: name, prefix: "U", value: value, keywords: kw, label: label ?? "above" }))
}
DG.icsym("decoder_3to8", "Decoder 3-to-8", "74HC138", #{ left: [[1, "A0", "input"], [2, "A1", "input"], [3, "A2", "input"], [4, "~E1", "input"], [5, "~E2", "input"], [6, "E3", "input"]],
    right: [[15, "~Y0", "output"], [14, "~Y1", "output"], [13, "~Y2", "output"], [12, "~Y3", "output"], [11, "~Y4", "output"], [10, "~Y5", "output"], [9, "~Y6", "output"], [7, "~Y7", "output"]] },
    "decoder demultiplexer 3:8 138", ());
DG.icsym("counter_4bit", "4-bit Binary Counter", "74HC161", #{ left: [[2, "CLK", "input"], [1, "~MR", "input"], [9, "~PE", "input"], [7, "CEP", "input"], [10, "CET", "input"],
    [3, "D0", "input"], [4, "D1", "input"], [5, "D2", "input"], [6, "D3", "input"]],
    right: [[14, "Q0", "output"], [13, "Q1", "output"], [12, "Q2", "output"], [11, "Q3", "output"], [15, "TC", "output"]] }, "counter binary synchronous 161", ());
DG.icsym("shift_register", "8-bit Shift Register", "74HC595", #{ left: [[14, "DS", "input"], [11, "SHCP", "input"], [12, "STCP", "input"], [10, "~MR", "input"], [13, "~OE", "input"]],
    right: [[15, "Q0", "tri_state"], [1, "Q1", "tri_state"], [2, "Q2", "tri_state"], [3, "Q3", "tri_state"], [4, "Q4", "tri_state"], [5, "Q5", "tri_state"],
        [6, "Q6", "tri_state"], [7, "Q7", "tri_state"], [9, "Q7S", "output"]] }, "shift register serial parallel 595 sipo", ());
DG.icsym("eeprom_i2c", "I2C EEPROM", "24LC256", #{ left: [[1, "A0", "input"], [2, "A1", "input"], [3, "A2", "input"], [7, "WP", "input"]],
    right: [[5, "SDA", "bidirectional"], [6, "SCL", "input"]], top: [[8, "VCC", "power_in"]], bottom: [[4, "GND", "power_in"]] }, "eeprom memory i2c", ());
DG.icsym("mcu_generic", "Microcontroller (generic)", "MCU", #{ left: [[1, "RESET", "input"], [2, "XTAL1", "input"], [3, "XTAL2", "output"], [4, "PA0", "bidirectional"],
    [5, "PA1", "bidirectional"], [6, "PA2", "bidirectional"], [7, "PA3", "bidirectional"]],
    right: [[8, "TX", "output"], [9, "RX", "input"], [10, "SCL", "bidirectional"], [11, "SDA", "bidirectional"], [12, "MOSI", "output"], [13, "MISO", "input"], [14, "SCK", "output"]],
    top: [[15, "VDD", "power_in"]], bottom: [[16, "GND", "power_in"]] }, "mcu microcontroller processor", ());

// parametric ICs (resolved by libs/electronics/generators.rhai)
let IC = C::category("ics", "Generic ICs");
for n in [8, 14, 16, 20, 28, 40] {
    IC.add(#{ id: "ic_dip" + n, name: "IC " + n + " pins", prefix: "U", value: "IC", generator: "ic_box", params: #{ pins: n },
        keywords: "ic chip dip soic integrated circuit generic box " + n + "-pin", label: "above" });
}
IC.add(#{ id: "ic_custom", name: "IC from Pin Table", prefix: "U", value: "IC", generator: "ic_box",
    params: #{ pins: 6, table: "1:VCC:power_in;2:IN:input;3:EN:input;4:OUT:output;5:FB:input;6:GND:power_in" },
    keywords: "ic custom pin table csv mcu fpga", label: "above" });
IC.add(#{ id: "resistor_network4", name: "Resistor Network (4)", prefix: "RN", value: "4x10k", generator: "resnet", params: #{ n: 4 },
    keywords: "resistor array network sip bussed", label: "above" });
IC.add(#{ id: "resistor_network8", name: "Resistor Network (8)", prefix: "RN", value: "8x10k", generator: "resnet", params: #{ n: 8 },
    keywords: "resistor array network sip bussed", label: "above" });

// =================================================================================================
// Connectors
let CN = C::category("connectors", "Connectors");
// string.format("%02d", n)
fn two_digits(n) { if n < 10 { "0" + n } else { "" + n } }
for n in 2..=10 {
    CN.add(#{ id: "header_1x" + two_digits(n), name: "Pin Header 1x" + n, prefix: "J", value: "Conn_01x" + two_digits(n),
        generator: "header", params: #{ rows: 1, pins: n }, keywords: "header connector pin strip male " + n + "-pin", label: "right" });
}
for n in [3, 4, 5, 8, 10, 20] {
    CN.add(#{ id: "header_2x" + two_digits(n), name: "Pin Header 2x" + n, prefix: "J", value: "Conn_02x" + two_digits(n),
        generator: "header", params: #{ rows: 2, pins: 2 * n }, keywords: "header connector dual row idc box " + (2 * n) + "-pin", label: "right" });
}
for n in [2, 3, 4] {
    CN.add(#{ id: "screw_terminal_" + n, name: "Screw Terminal " + n + "-pole", prefix: "J", value: "Screw_" + n, generator: "terminal",
        params: #{ pins: n }, keywords: "screw terminal block wire connector", label: "right" });
}
// (called on a category: CAT.conn(id, name, value, pins, kw))
fn conn(id, name, value, pins, kw) {
    let left = [];
    for (p, i) in pins { left.push([i + 1, p[0], p[1]]) }
    this.add(C::with_(S::icbox(#{ left: left }), #{ id: id, name: name, prefix: "J", value: value, keywords: kw, label: "above" }))
}
CN.conn("usb_b", "USB-B Connector", "USB_B", [["VBUS", "power_out"], ["D-", "bidirectional"], ["D+", "bidirectional"], ["GND", "power_out"], ["SHIELD", "passive"]], "usb connector type b");
CN.conn("usb_micro", "USB Micro-B Connector", "USB_Micro", [["VBUS", "power_out"], ["D-", "bidirectional"], ["D+", "bidirectional"], ["ID", "passive"], ["GND", "power_out"]], "usb micro connector");
CN.conn("usb_c", "USB-C Connector (USB 2.0)", "USB_C", [["VBUS", "power_out"], ["CC1", "bidirectional"], ["CC2", "bidirectional"], ["D+", "bidirectional"], ["D-", "bidirectional"],
    ["SBU1", "passive"], ["SBU2", "passive"], ["GND", "power_out"]], "usb type c connector receptacle");
CN.conn("rj45", "RJ45 Connector", "RJ45", [["TD+", "passive"], ["TD-", "passive"], ["RD+", "passive"], ["NC1", "passive"], ["NC2", "passive"], ["RD-", "passive"], ["NC3", "passive"], ["NC4", "passive"]],
    "rj45 ethernet 8p8c modular jack");
CN.conn("dsub9", "D-Sub 9 Connector", "DB9", [["1", "passive"], ["2", "passive"], ["3", "passive"], ["4", "passive"], ["5", "passive"], ["6", "passive"], ["7", "passive"], ["8", "passive"], ["9", "passive"]],
    "dsub db9 de9 serial rs232 connector");
CN.conn("jtag_10", "JTAG / SWD Connector", "SWD_10", [["VREF", "power_in"], ["SWDIO", "bidirectional"], ["SWCLK", "output"], ["SWO", "input"], ["NRST", "output"], ["GND", "power_in"]],
    "jtag swd debug cortex connector");
CN.add(#{ id: "barrel_jack", name: "DC Barrel Jack", prefix: "J", value: "Barrel_Jack", keywords: "dc power jack barrel", size: [6 * G, 4 * G], label: "above",
    graphics: [S::rect(0.6 * G, 0.6 * G, 2.6 * G, 1.4 * G, "bg"), S::line(3.2 * G, G, 6 * G, G), S::poly([6 * G, 3 * G, 4 * G, 3 * G, 3.6 * G, 2.4 * G, 3.2 * G, 3 * G]),
        S::line(3.2 * G, 3 * G, 1.0 * G, 3 * G), S::line(1.0 * G, 3 * G, 1.0 * G, 2.0 * G)],
    pins: [S::pin(1, "+", 6 * G, G, "right", "power_out"), S::pin(2, "-", 6 * G, 3 * G, "right", "power_out")] });
CN.add(#{ id: "coax_connector", name: "Coaxial Connector", prefix: "J", value: "BNC", keywords: "coax bnc sma rf connector", size: [4 * G, 4 * G], label: "right",
    graphics: [S::circle(2 * G, 2 * G, 1.2 * G), S::line(0, 2 * G, 1.4 * G, 2 * G), S::dot(2 * G, 2 * G, 0.5), S::path((), ["M", 2 * G, 3.2 * G], ["L", 2 * G, 4 * G])],
    pins: [S::pin(1, "In", 0, 2 * G, "left"), S::pin(2, "Ext", 2 * G, 4 * G, "down")] });
CN.add(#{ id: "test_point", name: "Test Point", prefix: "TP", value: "TP", keywords: "test point probe measurement", size: [2 * G, 3 * G], label: "right",
    graphics: [S::circle(G, 0.8 * G, 0.5 * G), S::line(G, 1.3 * G, G, 3 * G)], pins: [S::pin(1, "1", G, 3 * G, "down")] });
CN.add(#{ id: "jumper2", name: "Jumper 2-pin", prefix: "JP", value: "Jumper", keywords: "jumper link bridge", size: [4 * G, 2 * G],
    graphics: [S::line(0, G, 1.2 * G, G), S::line(2.8 * G, G, 4 * G, G), S::circle(1.4 * G, G, 0.25 * G), S::circle(2.6 * G, G, 0.25 * G), S::path((), ["M", 1.2 * G, 0.5 * G], ["Q", 2 * G, -0.1 * G, 2.8 * G, 0.5 * G])],
    pins: [S::pin(1, "1", 0, G, "left"), S::pin(2, "2", 4 * G, G, "right")] });
CN.add(#{ id: "solder_jumper", name: "Solder Jumper", prefix: "JP", value: "SolderJumper", keywords: "solder bridge jumper pad", size: [4 * G, 2 * G],
    graphics: [S::line(0, G, 1.3 * G, G), S::line(2.7 * G, G, 4 * G, G), S::path("bg", ["M", 1.9 * G, 0.4 * G], ["L", 1.9 * G, 1.6 * G], ["A", 0.6 * G, false, true, 1.9 * G, 0.4 * G], ["Z"]),
        S::path("bg", ["M", 2.1 * G, 0.4 * G], ["L", 2.1 * G, 1.6 * G], ["A", 0.6 * G, false, false, 2.1 * G, 0.4 * G], ["Z"])],
    pins: [S::pin(1, "1", 0, G, "left"), S::pin(2, "2", 4 * G, G, "right")] });

// =================================================================================================
// Switches & relays
let SW = C::category("switches", "Switches & Relays");
fn contactDots(xa, xb, y) {
    [S::circle(xa, y, 0.35, "bg"), S::circle(xb, y, 0.35, "bg")]
}
SW.add(C::two(#{ id: "switch_spst", name: "Switch SPST", prefix: "SW", value: "SPST", keywords: "switch toggle on off spst",
    styles: #{ iec: [S::line(G, G, 3 * G - 0.3, G - 1.5)], ansi: S::join([S::line(G + 0.35, G - 0.15, 3 * G - 0.3, G - 1.6)], contactDots(G, 3 * G, G)) } }));
SW.add(C::two(#{ id: "switch_spst_nc", name: "Switch SPST (NC)", prefix: "SW", value: "SPST-NC", keywords: "switch normally closed nc",
    styles: #{ iec: [S::line(G, G, 3 * G + 0.5, G + 1.0), S::line(3 * G, G, 3 * G, G + 1.3)],
        ansi: S::join([S::line(G + 0.35, G + 0.15, 3 * G + 0.3, G + 0.8), S::line(3 * G, G + 0.35, 3 * G, G + 1.2)], contactDots(G, 3 * G, G)) } }));
fn spdt(style) {
    let g = [S::line(0, 2 * G, G, 2 * G), S::line(3 * G, G, 4 * G, G), S::line(3 * G, 3 * G, 4 * G, 3 * G)];
    if style == "iec" {
        g.push(S::line(G, 2 * G, 3 * G - 0.2, G + 0.25));
    } else {
        g.push(S::line(G + 0.35, 2 * G - 0.1, 3 * G - 0.4, G + 0.25));
        g += [S::circle(G, 2 * G, 0.35, "bg"), S::circle(3 * G, G, 0.35, "bg"), S::circle(3 * G, 3 * G, 0.35, "bg")];
    }
    g
}
fn dp(style) {
    let g = [];
    for oy in [0, 4 * G] {
        g.push(S::line(0, oy + 2 * G, G, oy + 2 * G));
        g.push(S::line(3 * G, oy + G, 4 * G, oy + G));
        g.push(S::line(3 * G, oy + 3 * G, 4 * G, oy + 3 * G));
        g.push(S::line(G, oy + 2 * G, 3 * G - 0.2, oy + G + 0.25));
        if style == "ansi" {
            g.push(S::circle(G, oy + 2 * G, 0.35, "bg"));
            g.push(S::circle(3 * G, oy + G, 0.35, "bg"));
            g.push(S::circle(3 * G, oy + 3 * G, 0.35, "bg"));
        }
    }
    let dash = [];
    for i in 0..=5 { dash.push(S::line(2 * G, 1.7 * G + i * 0.75 * G, 2 * G, 1.7 * G + i * 0.75 * G + 0.4 * G)) }
    g += dash;
    g
}
{
    SW.add(#{ id: "switch_spdt", name: "Switch SPDT", prefix: "SW", value: "SPDT", keywords: "switch changeover toggle spdt",
        size: [4 * G, 4 * G], styles: #{ iec: spdt("iec"), ansi: spdt("ansi") },
        pins: [S::pin(1, "C", 0, 2 * G, "left"), S::pin(2, "1", 4 * G, G, "right"), S::pin(3, "2", 4 * G, 3 * G, "right")] });
    SW.add(#{ id: "switch_dpdt", name: "Switch DPDT", prefix: "SW", value: "DPDT", keywords: "switch double pole changeover dpdt",
        size: [4 * G, 8 * G], styles: #{ iec: dp("iec"), ansi: dp("ansi") },
        pins: [S::pin(1, "C1", 0, 2 * G, "left"), S::pin(2, "1A", 4 * G, G, "right"), S::pin(3, "1B", 4 * G, 3 * G, "right"),
            S::pin(4, "C2", 0, 6 * G, "left"), S::pin(5, "2A", 4 * G, 5 * G, "right"), S::pin(6, "2B", 4 * G, 7 * G, "right")] });
}
SW.add(C::two(#{ id: "pushbutton_no", name: "Push Button (NO)", prefix: "SW", value: "Push", keywords: "push button tactile momentary normally open",
    h: 3 * G, y: 2 * G,
    styles: #{
        iec: [S::line(G, 2 * G - 0.9, 3 * G, 2 * G - 0.9), S::line(G, 2 * G - 0.9, G, 2 * G), S::line(3 * G, 2 * G - 0.9, 3 * G, 2 * G),
            S::line(2 * G, 2 * G - 0.9, 2 * G, 0.3 * G), S::line(1.5 * G, 0.3 * G, 2.5 * G, 0.3 * G)],
        ansi: S::join([S::line(G - 0.2, 2 * G - 0.9, 3 * G + 0.2, 2 * G - 0.9), S::line(2 * G, 2 * G - 0.9, 2 * G, 0.3 * G), S::line(1.5 * G, 0.3 * G, 2.5 * G, 0.3 * G)],
            contactDots(G, 3 * G, 2 * G)),
    } }));
SW.add(C::two(#{ id: "pushbutton_nc", name: "Push Button (NC)", prefix: "SW", value: "Push NC", keywords: "push button momentary normally closed",
    h: 3 * G, y: 2 * G,
    styles: #{
        iec: [S::line(G - 0.3, 2 * G + 0.4, 3 * G + 0.3, 2 * G + 0.4), S::line(2 * G, 2 * G + 0.4, 2 * G, 0.3 * G), S::line(1.5 * G, 0.3 * G, 2.5 * G, 0.3 * G)],
        ansi: S::join([S::line(G - 0.2, 2 * G + 0.5, 3 * G + 0.2, 2 * G + 0.5), S::line(2 * G, 2 * G + 0.5, 2 * G, 0.3 * G), S::line(1.5 * G, 0.3 * G, 2.5 * G, 0.3 * G)],
            contactDots(G, 3 * G, 2 * G)),
    } }));
SW.add(C::two(#{ id: "reed_switch", name: "Reed Switch", prefix: "SW", value: "Reed", keywords: "reed magnetic switch",
    graphics: [S::line(G, G, 2.9 * G, G - 0.7), S::rect(0.6 * G, G - 1.6, 2.8 * G, 3.2, "none")] }));
SW.add(C::two(#{ id: "switch_thermal", name: "Thermal Switch", prefix: "SW", value: "Thermostat", keywords: "thermostat bimetal temperature switch",
    graphics: [S::line(G, G, 3 * G - 0.3, G - 1.5), S::text("t°", 2.2 * G, G + 1.4, 1.0)] }));
SW.add(#{ id: "switch_rotary4", name: "Rotary Switch SP4T", prefix: "SW", value: "SP4T", generator: "spnt", params: #{ n: 4 },
    keywords: "rotary selector switch sp4t", label: "right" });
SW.add(#{ id: "switch_rotary6", name: "Rotary Switch SP6T", prefix: "SW", value: "SP6T", generator: "spnt", params: #{ n: 6 },
    keywords: "rotary selector switch sp6t", label: "right" });
SW.add(#{ id: "dip_switch4", name: "DIP Switch 4", prefix: "SW", value: "DIP4", generator: "dipswitch", params: #{ n: 4 },
    keywords: "dip switch config", label: "right" });
SW.add(#{ id: "dip_switch8", name: "DIP Switch 8", prefix: "SW", value: "DIP8", generator: "dipswitch", params: #{ n: 8 },
    keywords: "dip switch config", label: "right" });
// relays: coil on the left (A1 top, A2 bottom), contacts on the right
fn relayBody(style, contact) {
    let g = [S::line(G, 0, G, 2 * G), S::line(G, 4 * G, G, 6 * G), S::rect(0.4 * G, 2 * G, 1.2 * G, 2 * G, "bg")];
    if style == "iec" { g.push(S::line(0.4 * G, 2.6 * G, 1.6 * G, 3.4 * G)) }
    for i in 0..=3 { g.push(S::line(1.8 * G + i * 0.55 * G, 3 * G, 1.8 * G + i * 0.55 * G + 0.3 * G, 3 * G)) }
    g += contact.call(style);
    g
}
// (called on a category: CAT.relay(id, name, value, contact, kw); contact = |style| items)
fn relay(id, name, value, contact, kw) {
    let pins = [S::pin("A1", "A1", G, 0, "up"), S::pin("A2", "A2", G, 6 * G, "down")];
    this.add(#{ id: id, name: name, prefix: "K", value: value, keywords: kw, size: [6 * G, 6 * G], label: "right",
        styles: #{ iec: relayBody("iec", contact), ansi: relayBody("ansi", contact) }, pins: pins })
}
{
    SW.relay("relay_spst", "Relay SPST-NO", "G5LE", |style| {
        let g = [S::line(4 * G, 6 * G, 4 * G, 4 * G), S::line(4 * G, 0, 4 * G, 2 * G), S::line(4 * G, 4 * G, 3.3 * G, 2.2 * G)];
        if style == "ansi" {
            g.push(S::circle(4 * G, 4 * G, 0.35, "bg"));
            g.push(S::circle(4 * G, 2 * G, 0.35, "bg"));
        }
        g
    }, "relay spst normally open coil");
    SW.symbols[-1].pins.push(S::pin(14, "14", 4 * G, 0, "up"));
    SW.symbols[-1].pins.push(S::pin(11, "11", 4 * G, 6 * G, "down"));
    SW.relay("relay_spdt", "Relay SPDT", "G5LE-1", |style| {
        let g = [S::line(4 * G, 6 * G, 4 * G, 4 * G), S::line(3 * G, 0, 3 * G, 2 * G), S::line(5 * G, 0, 5 * G, 2 * G), S::line(4 * G, 4 * G, 4.95 * G, 2.15 * G)];
        if style == "ansi" {
            g.push(S::circle(4 * G, 4 * G, 0.35, "bg"));
            g.push(S::circle(3 * G, 2 * G, 0.35, "bg"));
            g.push(S::circle(5 * G, 2 * G, 0.35, "bg"));
        }
        g
    }, "relay spdt changeover coil");
    SW.symbols[-1].pins.push(S::pin(14, "NO", 3 * G, 0, "up"));
    SW.symbols[-1].pins.push(S::pin(12, "NC", 5 * G, 0, "up"));
    SW.symbols[-1].pins.push(S::pin(11, "COM", 4 * G, 6 * G, "down"));
}
SW.add(C::vtwo(#{ id: "relay_coil", name: "Relay Coil", prefix: "K", value: "Coil", keywords: "relay coil solenoid", lead: [2 * G, 4 * G],
    styles: #{ iec: [S::rect(1.4 * G, 2 * G, 1.2 * G, 2 * G, "bg"), S::line(1.4 * G, 2.6 * G, 2.6 * G, 3.4 * G)], ansi: [S::rect(1.4 * G, 2 * G, 1.2 * G, 2 * G, "bg")] },
    pins: ["A1", "A2"] }));
SW.add(C::vtwo(#{ id: "solenoid", name: "Solenoid", prefix: "L", value: "Solenoid", keywords: "solenoid actuator valve", lead: [1.5 * G, 4.5 * G],
    graphics: [C::vcoil(2 * G, 1.5 * G, 4.5 * G, 4, ()), S::line(2.9 * G, 1.6 * G, 2.9 * G, 4.4 * G)] }));

// =================================================================================================
// Transformers
let TR = C::category("transformers", "Transformers");
// (called on a category: CAT.xfmr(id, name, value, opts))
fn xfmr(id, name, value, opts) {
    let g = [S::line(0, G, 2 * G, G), S::line(0, 5 * G, 2 * G, 5 * G), C::vcoil(2 * G, G, 5 * G, 4, false), C::vcoil(4 * G, G, 5 * G, 4, true),
        S::line(4 * G, G, 6 * G, G), S::line(4 * G, 5 * G, 6 * G, 5 * G)];
    if C::truthy(opts.core) {
        g.push(S::line(2.85 * G, 0.8 * G, 2.85 * G, 5.2 * G));
        g.push(S::line(3.15 * G, 0.8 * G, 3.15 * G, 5.2 * G));
    }
    if C::truthy(opts.dots) {
        g.push(S::dot(1.6 * G, 0.6 * G, 0.3));
        g.push(S::dot(4.4 * G, 0.6 * G, 0.3));
    }
    let pins = [S::pin(1, "1", 0, G, "left"), S::pin(2, "2", 0, 5 * G, "left"), S::pin(3, "3", 6 * G, G, "right"), S::pin(4, "4", 6 * G, 5 * G, "right")];
    if C::truthy(opts.ct) {
        g.push(S::line(4 * G, 3 * G, 6 * G, 3 * G));
        pins.push(S::pin(5, "CT", 6 * G, 3 * G, "right"));
    }
    this.add(#{ id: id, name: name, prefix: "T", value: value, keywords: opts.kw, size: [6 * G, 6 * G], label: "below", graphics: g, pins: pins })
}
TR.xfmr("transformer", "Transformer", "1:1", #{ kw: "transformer coupled inductor", dots: true });
TR.xfmr("transformer_core", "Transformer Iron Core", "230V/12V", #{ kw: "transformer mains iron core laminated", core: true, dots: true });
TR.xfmr("transformer_ct", "Transformer Center Tap", "2x12V", #{ kw: "transformer center tap", core: true, ct: true });
TR.xfmr("transformer_pulse", "Pulse Transformer", "1:1", #{ kw: "pulse gate drive transformer", dots: true });
TR.add(#{ id: "autotransformer", name: "Autotransformer", prefix: "T", value: "Variac", keywords: "autotransformer variac", size: [4 * G, 6 * G], label: "right",
    graphics: [C::vcoil(2 * G, G, 5 * G, 4, true), S::line(0, G, 2 * G, G), S::line(0, 5 * G, 2 * G, 5 * G), S::line(2 * G, 3 * G, 4 * G, 3 * G),
        S::head(1.6 * G, 3 * G, -1, 0, 0.8, 0.35)],
    pins: [S::pin(1, "1", 0, G, "left"), S::pin(2, "2", 0, 5 * G, "left"), S::pin(3, "W", 4 * G, 3 * G, "right")] });
TR.add(#{ id: "common_mode_choke", name: "Common Mode Choke", prefix: "L", value: "CMC", keywords: "common mode choke emi filter", size: [6 * G, 4 * G],
    graphics: [S::line(0, G, G, G), S::line(5 * G, G, 6 * G, G), S::line(0, 3 * G, G, 3 * G), S::line(5 * G, 3 * G, 6 * G, 3 * G), S::humps(G, 5 * G, G, 4, true),
        S::humps(G, 5 * G, 3 * G, 4), S::line(G, 1.85 * G, 5 * G, 1.85 * G), S::line(G, 2.15 * G, 5 * G, 2.15 * G), S::dot(0.6 * G, 0.5 * G, 0.3), S::dot(0.6 * G, 2.5 * G, 0.3)],
    pins: [S::pin(1, "1", 0, G, "left"), S::pin(2, "2", 6 * G, G, "right"), S::pin(3, "3", 0, 3 * G, "left"), S::pin(4, "4", 6 * G, 3 * G, "right")] });

// =================================================================================================
// Sources (vertical, pin 1 = + on top)
let SR = C::category("sources", "Sources");
// (called on a category: CAT.source(t))
fn source(t) {
    t.prefix = t.prefix ?? "V";
    t.lead = [1.5 * G, 4.5 * G];
    t.pins = t.pins ?? ["+", "-"];
    let s = C::vtwo(t);
    this.add(s)
}
let cxs = 2 * G;
let cys = 3 * G;
let rs = 1.5 * G;
SR.source(#{ id: "vsource_dc", name: "Voltage Source DC", value: "5V", keywords: "voltage source dc supply",
    styles: #{
        iec: [S::circle(cxs, cys, rs, "bg"), S::line(cxs, cys - rs, cxs, cys + rs)],
        ansi: [S::circle(cxs, cys, rs, "bg"), S::text("+", cxs, cys - 1.6, 1.4), S::text("-", cxs, cys + 1.6, 1.4)],
    } });
SR.source(#{ id: "isource_dc", name: "Current Source DC", prefix: "I", value: "1mA", keywords: "current source",
    styles: #{
        iec: [S::circle(cxs, cys, rs, "bg"), S::line(cxs - rs, cys, cxs + rs, cys)],
        ansi: S::join([S::circle(cxs, cys, rs, "bg")], S::arrow(cxs, cys + 2.2, cxs, cys - 2.2, 1.0)),
    } });
SR.source(#{ id: "vsource_ac", name: "Voltage Source AC", value: "1V 1kHz", keywords: "ac source sine signal generator",
    graphics: [S::circle(cxs, cys, rs, "bg"), S::sine(cxs - 2.0, cxs + 2.0, cys, 1.0)] });
SR.source(#{ id: "vsource_pulse", name: "Pulse Source", value: "PULSE", keywords: "pulse square clock source",
    graphics: [S::circle(cxs, cys, rs, "bg"), S::poly([cxs - 2.2, cys + 1.0, cxs - 1.0, cys + 1.0, cxs - 1.0, cys - 1.0, cxs + 1.0, cys - 1.0, cxs + 1.0, cys + 1.0, cxs + 2.2, cys + 1.0])] });
SR.source(#{ id: "vsource_controlled", name: "Controlled Voltage Source", prefix: "E", value: "VCVS", keywords: "vcvs ccvs dependent controlled source",
    graphics: [S::poly([cxs, cys - rs, cxs + rs, cys, cxs, cys + rs, cxs - rs, cys], true, "bg"), S::text("+", cxs, cys - 1.4, 1.2), S::text("-", cxs, cys + 1.4, 1.2)] });
SR.source(#{ id: "isource_controlled", name: "Controlled Current Source", prefix: "G", value: "VCCS", keywords: "vccs cccs dependent controlled source",
    graphics: S::join([S::poly([cxs, cys - rs, cxs + rs, cys, cxs, cys + rs, cxs - rs, cys], true, "bg")], S::arrow(cxs, cys + 2.0, cxs, cys - 2.0, 0.9)) });
fn cellPlates(y, n) {
    let cxs = 2 * G;
    let g = [];
    for i in 0..n {
        let yy = y + i * 1.6;
        g.push(S::line(cxs - 1.9, yy, cxs + 1.9, yy));
        g.push(S::rect(cxs - 0.95, yy + 0.55, 1.9, 0.35, "solid"));
    }
    g
}
SR.add(C::vtwo(#{ id: "battery_cell", name: "Battery Cell", prefix: "BT", value: "1.5V", keywords: "battery cell primary", lead: [2.6 * G, 2.6 * G + 0.9],
    graphics: S::join(cellPlates(2.6 * G, 1), [S::text("+", cxs + 2.2, 2.2 * G, 1.2)]), pins: ["+", "-"] }));
SR.add(C::vtwo(#{ id: "battery", name: "Battery (multi-cell)", prefix: "BT", value: "9V", keywords: "battery pack multi cell", lead: [2.2 * G, 2.2 * G + 3.2 + 0.9],
    graphics: S::join(cellPlates(2.2 * G, 3), [S::text("+", cxs + 2.2, 1.8 * G, 1.2)]), pins: ["+", "-"] }));
SR.add(C::vtwo(#{ id: "solar_cell", name: "Solar Cell", prefix: "SC", value: "PV", keywords: "solar photovoltaic pv cell", lead: [2.6 * G, 2.6 * G + 0.9],
    graphics: S::join(cellPlates(2.6 * G, 1), C::rays(0.2 * G, 1.4 * G, 1, 1, 2, 0.9, 1.1)), pins: ["+", "-"] }));
SR.add(C::vtwo(#{ id: "voltmeter", name: "Voltmeter", prefix: "M", value: "V", keywords: "voltmeter meter measurement",
    graphics: [S::circle(cxs, cys, rs, "bg"), S::text("V", cxs, cys, 2.0)] }));
SR.add(C::vtwo(#{ id: "ammeter", name: "Ammeter", prefix: "M", value: "A", keywords: "ammeter current meter measurement",
    graphics: [S::circle(cxs, cys, rs, "bg"), S::text("A", cxs, cys, 2.0)] }));

// =================================================================================================
// Power symbols (connection point at the stem end)
let PW = C::category("power", "Power & Ground");
// (called on a category: CAT.pwr(id, name, value, graphics, pinAtTop, kw, label))
fn pwr(id, name, value, graphics, pinAtTop, kw, label) {
    let h = 2 * G;
    this.add(#{ id: id, name: name, prefix: "", value: value, keywords: kw, size: [2 * G, h], label: label ?? "none",
        graphics: graphics, pins: [S::pin(1, if value != "" { value } else { "1" }, G, if pinAtTop { 0 } else { h }, if pinAtTop { "up" } else { "down" }, "power_in")] })
}
{
    PW.add(#{ id: "ground", name: "Ground", prefix: "", value: "GND", keywords: "ground gnd 0v reference earth signal", size: [2 * G, 2 * G],
        label: "none", styles: #{ iec: C::groundIEC(G, 0), ansi: C::groundANSI(G, 0) }, pins: [S::pin(1, "GND", G, 0, "up", "power_in")] });
}
PW.pwr("ground_chassis", "Chassis Ground", "GNDCHASSIS", [S::line(G, 0, G, 1.6), S::line(G - 1.6, 1.6, G + 1.6, 1.6), S::line(G - 1.6, 1.6, G - 2.2, 2.8),
    S::line(G, 1.6, G - 0.6, 2.8), S::line(G + 1.6, 1.6, G + 1.0, 2.8)], true, "chassis frame ground", ());
PW.pwr("ground_earth", "Protective Earth", "PE", S::join(C::groundIEC(G, 0.6), [S::circle(G, 2.9, 2.2), S::line(G, 0, G, 0.7)]), true, "protective earth pe safety ground", ());
PW.pwr("ground_analog", "Analog Ground", "AGND", S::join(C::groundANSI(G, 0), [S::text("A", G, 4.3, 1.0)]), true, "analog ground agnd", ());
PW.pwr("ground_digital", "Digital Ground", "DGND", S::join(C::groundANSI(G, 0), [S::text("D", G, 4.3, 1.0)]), true, "digital ground dgnd", ());
for v in [["vcc", "VCC", "VCC"], ["vdd", "VDD", "VDD"], ["p5v", "+5V", "+5V"], ["p3v3", "+3.3V", "+3V3"], ["p12v", "+12V", "+12V"],
    ["p24v", "+24V", "+24V"], ["m12v", "-12V", "-12V"], ["vbat", "VBAT", "VBAT"]] {
    PW.pwr(v[0], "Power " + v[1], v[2], [S::line(G, 2 * G, G, 0.6 * G), S::line(0.3 * G, 0.6 * G, 1.7 * G, 0.6 * G)], false,
        "power supply rail " + v[1], "above");
}
PW.pwr("vee", "Power VEE", "VEE", [S::line(G, 0, G, 1.4 * G), S::line(0.3 * G, 1.4 * G, 1.7 * G, 1.4 * G)], true, "negative supply rail vee vss", "below");
PW.pwr("power_arrow", "Power Arrow", "V+", S::join([S::line(G, 2 * G, G, 0.9 * G)], [S::head(G, 0.2 * G, 0, -1, 0.7 * G, 0.4 * G)]), false, "power arrow supply", "above");
PW.add(#{ id: "no_connect", name: "No Connect", prefix: "", value: "", keywords: "no connect nc unconnected flag", size: [2 * G, 2 * G], label: "none",
    graphics: [S::line(0.5 * G, 0.5 * G, 1.5 * G, 1.5 * G), S::line(1.5 * G, 0.5 * G, 0.5 * G, 1.5 * G)], pins: [S::pin(1, "NC", G, G, "left", "no_connect")] });
PW.add(#{ id: "net_label", name: "Net Label", prefix: "", value: "NET", keywords: "net label name flag port", size: [6 * G, 2 * G], label: "inside",
    graphics: [S::poly([0, G, 0.8 * G, 0.3 * G, 6 * G, 0.3 * G, 6 * G, 1.7 * G, 0.8 * G, 1.7 * G], true, "bg")], pins: [S::pin(1, "1", 0, G, "left")] });
PW.add(#{ id: "power_flag", name: "Power Flag", prefix: "", value: "PWR_FLAG", keywords: "power flag erc driver", size: [2 * G, 3 * G], label: "above",
    graphics: [S::line(G, 3 * G, G, 1.6 * G), S::poly([G, 1.6 * G, 1.6 * G, 0.9 * G, G, 0.2 * G, 0.4 * G, 0.9 * G], true)], pins: [S::pin(1, "pwr", G, 3 * G, "down", "power_out")] });
PW.add(#{ id: "junction", name: "Junction Dot", prefix: "", value: "", keywords: "junction dot node connection", size: [2 * G, 2 * G], label: "none",
    graphics: [S::dot(G, G, 0.5)], pins: [S::pin(1, "1", G, G, "left")] });
// Bus entry: pin 1 sits on the bus (left), pin 2 takes the member wire (right). The member net is named
// by a net label on its wire ("D3"); the bus by a net label on the bus ("D[0..7]").
PW.add(#{ id: "bus_entry", name: "Bus Entry", prefix: "", value: "", keywords: "bus entry tap member wire", size: [G, G], label: "none",
    graphics: [S::line(0, 0, G, G)], pins: [S::pin(1, "BUS", 0, 0, "left"), S::pin(2, "NET", G, G, "right")] });

// =================================================================================================
// Misc: indicators, electromechanical, sensors
let MS = C::category("misc", "Indicators & Electromechanical");
MS.add(C::vtwo(#{ id: "lamp", name: "Lamp", prefix: "LA", value: "12V", keywords: "lamp bulb indicator light",
    graphics: [S::circle(cxs, cys, rs, "bg"), S::line(cxs - 2.7, cys - 2.7, cxs + 2.7, cys + 2.7), S::line(cxs + 2.7, cys - 2.7, cxs - 2.7, cys + 2.7)] }));
MS.add(#{ id: "buzzer", name: "Buzzer", prefix: "BZ", value: "Buzzer", keywords: "buzzer beeper piezo sounder", size: [4 * G, 6 * G], label: "right",
    graphics: [S::line(G, 0, G, 2 * G), S::line(3 * G, 6 * G, 3 * G, 2 * G + 1.118 * G),
        S::path("bg", ["M", 0.5 * G, 2 * G], ["A", 1.5 * G, false, false, 3.5 * G, 2 * G], ["Z"])],
    pins: [S::pin(1, "+", G, 0, "up"), S::pin(2, "-", 3 * G, 6 * G, "down")] });
MS.add(#{ id: "speaker", name: "Loudspeaker", prefix: "LS", value: "8R", keywords: "speaker loudspeaker audio", size: [4 * G, 6 * G], label: "right",
    graphics: [S::rect(0.6 * G, 2 * G, 0.9 * G, 2 * G, "bg"), S::poly([1.5 * G, 2 * G, 3 * G, 0.8 * G, 3 * G, 5.2 * G, 1.5 * G, 4 * G], true, "bg"),
        S::poly([G, 0, G, 2 * G]), S::poly([G, 6 * G, G, 4 * G])],
    pins: [S::pin(1, "1", G, 0, "up"), S::pin(2, "2", G, 6 * G, "down")] });
MS.add(#{ id: "microphone", name: "Microphone", prefix: "MK", value: "Mic", keywords: "microphone electret audio", size: [4 * G, 6 * G], label: "right",
    graphics: [S::circle(2 * G, 3 * G, 1.3 * G, "bg"), S::line(0.7 * G, 1.7 * G, 0.7 * G, 4.3 * G), S::line(3 * G, 0, 3 * G, 2 * G), S::line(3 * G, 4 * G, 3 * G, 6 * G)],
    pins: [S::pin(1, "+", 3 * G, 0, "up"), S::pin(2, "-", 3 * G, 6 * G, "down")] });
MS.add(C::vtwo(#{ id: "motor_dc", name: "DC Motor", prefix: "M", value: "M", keywords: "motor dc brushed",
    graphics: [S::circle(cxs, cys, rs, "bg"), S::text("M", cxs, cys - 0.3, 2.0), S::line(cxs - 1.2, cys + 1.9, cxs + 1.2, cys + 1.9)] }));
MS.add(C::vtwo(#{ id: "heater", name: "Heater", prefix: "R", value: "Heater", keywords: "heater heating element", lead: [1.5 * G, 4.5 * G],
    graphics: [S::rect(1.4 * G, 1.5 * G, 1.2 * G, 3 * G, "bg"), S::line(1.4 * G, 2.25 * G, 2.6 * G, 2.25 * G), S::line(1.4 * G, 3 * G, 2.6 * G, 3 * G), S::line(1.4 * G, 3.75 * G, 2.6 * G, 3.75 * G)] }));
MS.add(C::vtwo(#{ id: "antenna_generic", name: "Antenna", prefix: "AE", value: "ANT", keywords: "antenna aerial radio", h: 4 * G, lead: [1.5 * G, 4 * G], noLeads: true,
    graphics: [S::line(2 * G, 4 * G, 2 * G, 0.3 * G), S::poly([0.8 * G, 0.3 * G, 2 * G, 1.6 * G, 3.2 * G, 0.3 * G])] }));
MS.symbols[-1].pins = [S::pin(1, "1", 2 * G, 4 * G, "down")];
MS.add(C::vtwo(#{ id: "thermocouple", name: "Thermocouple", prefix: "TC", value: "K", keywords: "thermocouple temperature sensor", lead: [1.5 * G, 4.5 * G], noLeads: true,
    graphics: [S::line(1.4 * G, 0, 1.4 * G, 4 * G), S::line(2.6 * G, 6 * G, 2.6 * G, 4.4 * G), S::line(1.4 * G, 4 * G, 2.6 * G, 4.4 * G)] }));
MS.symbols[-1].graphics = [S::line(G, 0, G, 4 * G), S::line(3 * G, 6 * G, 3 * G, 4.4 * G), S::line(G, 4 * G, 2 * G, 4.6 * G), S::line(3 * G, 4.4 * G, 2 * G, 4.6 * G), S::dot(2 * G, 4.6 * G, 0.35)];
MS.symbols[-1].pins = [S::pin(1, "+", G, 0, "up"), S::pin(2, "-", 3 * G, 6 * G, "down")];
{
    let hall = S::icbox(#{ left: [[1, "VCC", "power_in"], [3, "GND", "power_in"]], right: [[2, "OUT", "output"]] });
    MS.add(#{ id: "hall_sensor", name: "Hall Sensor", prefix: "U", value: "A1302", keywords: "hall effect magnetic sensor", label: "above",
        size: hall.size, graphics: hall.graphics, pins: hall.pins });
}

#{ id: "electronics", name: "Electronics", order: 10, categories: [P, D, T, A, L, DG, IC, CN, SW, TR, SR, PW, MS] }
