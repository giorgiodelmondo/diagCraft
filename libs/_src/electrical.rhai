// electrical.rhai — built-in electrical / power distribution library (single-line diagrams, control
// circuits, industrial). Switchgear is drawn vertically: pin 1 on top, pin 2 at the bottom.

import "common" as C;

// Adds a symbol to a category (CAT.add(sym)); returns it.
fn add(sym) {
    this.symbols.push(sym);
    sym
}

let W = 4 * G;
let H = 6 * G;
let X = 2 * G;

// vertical two-terminal symbol; body between y = 2G and 4G by default
// (called on a category: CAT.v2(t))
fn v2(t) {
    t.prefix = t.prefix ?? "Q";
    t.lead = t.lead ?? [2 * G, 4 * G];
    this.add(C::vtwo(t))
}
// open contact blade from the lower fixed point (X, 4G) towards the upper contact (X, 2G)
fn blade() {
    let X = 2 * G;
    S::line(X, 4 * G, X - 1.25 * G, 2.2 * G)
}

// =================================================================================================
let SG = C::category("switchgear", "Switchgear");
SG.v2(#{ id: "breaker", name: "Circuit Breaker", value: "CB", keywords: "circuit breaker cb mccb acb protection",
    styles: #{
        iec: [blade(), S::line(X - 0.6, 2 * G - 0.6, X + 0.6, 2 * G + 0.6), S::line(X + 0.6, 2 * G - 0.6, X - 0.6, 2 * G + 0.6)],
        ansi: [S::rect(X - 0.8 * G, 2 * G, 1.6 * G, 2 * G, "bg")],
    } });
SG.v2(#{ id: "breaker_drawout", name: "Draw-out Circuit Breaker", value: "CB", keywords: "draw out withdrawable breaker racked",
    styles: #{
        iec: [blade(), S::line(X - 0.6, 2 * G - 0.6, X + 0.6, 2 * G + 0.6), S::line(X + 0.6, 2 * G - 0.6, X - 0.6, 2 * G + 0.6),
            S::poly([X - 0.7, 0.9 * G, X, 1.3 * G, X + 0.7, 0.9 * G]), S::poly([X - 0.7, 5.1 * G, X, 4.7 * G, X + 0.7, 5.1 * G])],
        ansi: [S::rect(X - 0.8 * G, 2 * G, 1.6 * G, 2 * G, "bg"), S::poly([X - 0.7, 1.1 * G, X, 1.5 * G, X + 0.7, 1.1 * G]),
            S::poly([X - 0.7, 4.9 * G, X, 4.5 * G, X + 0.7, 4.9 * G])],
    } });
SG.v2(#{ id: "mcb", name: "Miniature Circuit Breaker", value: "B16", prefix: "F", keywords: "mcb miniature breaker thermal magnetic",
    styles: #{
        iec: [blade(), S::line(X - 0.6, 2 * G - 0.6, X + 0.6, 2 * G + 0.6), S::line(X + 0.6, 2 * G - 0.6, X - 0.6, 2 * G + 0.6),
            S::rect(X + 0.6 * G, 2.7 * G, 0.8 * G, 0.6 * G, "none"), S::line(X - 0.6 * G, 3.0 * G, X + 0.6 * G, 3.0 * G)],
        ansi: [S::rect(X - 0.8 * G, 2 * G, 1.6 * G, 2 * G, "bg"), S::text("MCB", X, 3 * G, 0.8)],
    } });
SG.v2(#{ id: "rcd", name: "Residual Current Device", value: "30mA", prefix: "F", keywords: "rcd rccb gfci elcb residual current earth leakage",
    graphics: [S::circle(X, 4.6 * G, 0.5 * G), S::line(X + 0.5 * G, 4.6 * G, X + 1.3 * G, 4.6 * G), S::line(X + 1.3 * G, 4.6 * G, X + 1.3 * G, 3.0 * G),
        S::line(X + 1.3 * G, 3.0 * G, X - 0.3 * G, 3.0 * G)],
    lead: [2 * G, 4 * G],
    styles: #{ iec: [blade()], ansi: [blade(), S::circle(X, 4 * G, 0.3, "bg"), S::circle(X, 2 * G, 0.3, "bg")] } });
SG.v2(#{ id: "disconnector", name: "Disconnector", value: "DS", keywords: "disconnector isolator disconnect switch",
    styles: #{ iec: [blade(), S::line(X - 0.6, 2 * G, X + 0.6, 2 * G)], ansi: [blade(), S::circle(X, 4 * G, 0.35, "bg"), S::circle(X, 2 * G, 0.35, "bg")] } });
SG.v2(#{ id: "load_break_switch", name: "Load-Break Switch", value: "LBS", keywords: "load break switch switch disconnector",
    styles: #{ iec: [blade(), S::circle(X, 2 * G + 0.4, 0.4)], ansi: [blade(), S::circle(X, 4 * G, 0.35, "bg"), S::circle(X, 2 * G, 0.35, "bg"), S::text("LB", X + 1.2 * G, 3 * G, 0.9)] } });
SG.v2(#{ id: "fuse_power", name: "Fuse (power)", value: "100A", prefix: "F", keywords: "fuse hrc power",
    styles: #{ iec: [S::rect(X - 0.45 * G, 2 * G, 0.9 * G, 2 * G, "bg"), S::line(X, 2 * G, X, 4 * G)], ansi: [S::path((), ["M", X, 4 * G], ["C", X - 1.6, 3.4 * G, X + 1.6, 2.6 * G, X, 2 * G])] } });
SG.v2(#{ id: "fuse_switch", name: "Fuse Switch Disconnector", value: "FSD", prefix: "Q", keywords: "fuse switch disconnector switch fuse",
    styles: #{
        iec: [blade(), S::line(X - 0.6, 2 * G, X + 0.6, 2 * G), S::poly([X - 0.25 * G, 3.85 * G, X - 1.05 * G, 2.65 * G, X - 1.45 * G, 2.9 * G, X - 0.65 * G, 4.1 * G], true)],
        ansi: [blade(), S::circle(X, 4 * G, 0.35, "bg"), S::circle(X, 2 * G, 0.35, "bg"), S::poly([X - 0.25 * G, 3.85 * G, X - 1.05 * G, 2.65 * G, X - 1.45 * G, 2.9 * G, X - 0.65 * G, 4.1 * G], true)],
    } });
{
    SG.v2(#{ id: "earthing_switch", name: "Earthing Switch", value: "ES", keywords: "earthing switch grounding switch",
        graphics: S::join([blade(), S::line(X - 0.6, 2 * G, X + 0.6, 2 * G)], C::groundIEC(X, 0)), lead: [2 * G, 4 * G], noLeads: true });
    let s = SG.symbols[-1];
    s.graphics = S::join([S::line(X, 6 * G, X, 4 * G), blade(), S::line(X, 2 * G, X, 1.6 * G)], [S::line(X - 1.6, 1.6 * G, X + 1.6, 1.6 * G), S::line(X - 1.0, 1.6 * G - 0.7, X + 1.0, 1.6 * G - 0.7),
        S::line(X - 0.4, 1.6 * G - 1.4, X + 0.4, 1.6 * G - 1.4)]);
    s.pins = [S::pin(1, "1", X, 6 * G, "down")];
    SG.symbols[-1] = s;
}
SG.v2(#{ id: "contactor_no", name: "Contactor Main Contact (NO)", prefix: "K", value: "KM", keywords: "contactor main contact normally open",
    styles: #{ iec: [blade(), S::path((), ["M", X - 0.5, 2 * G], ["A", 0.5, false, true, X + 0.5, 2 * G])],
        ansi: [S::line(X - 1.0 * G, 2.85 * G, X + 1.0 * G, 2.85 * G), S::line(X - 1.0 * G, 3.15 * G, X + 1.0 * G, 3.15 * G), S::line(X, 2 * G, X, 2.85 * G), S::line(X, 3.15 * G, X, 4 * G)] } });
SG.v2(#{ id: "contact_no", name: "Auxiliary Contact (NO)", prefix: "K", value: "13-14", keywords: "contact auxiliary normally open no",
    styles: #{ iec: [blade()], ansi: [S::line(X - 1.0 * G, 2.85 * G, X + 1.0 * G, 2.85 * G), S::line(X - 1.0 * G, 3.15 * G, X + 1.0 * G, 3.15 * G), S::line(X, 2 * G, X, 2.85 * G), S::line(X, 3.15 * G, X, 4 * G)] } });
SG.v2(#{ id: "contact_nc", name: "Auxiliary Contact (NC)", prefix: "K", value: "21-22", keywords: "contact auxiliary normally closed nc",
    styles: #{ iec: [S::line(X, 4 * G, X + 0.9 * G, 2.0 * G - 0.4), S::line(X, 2 * G, X + 0.7 * G, 2 * G)],
        ansi: [S::line(X - 1.0 * G, 2.85 * G, X + 1.0 * G, 2.85 * G), S::line(X - 1.0 * G, 3.15 * G, X + 1.0 * G, 3.15 * G), S::line(X, 2 * G, X, 2.85 * G), S::line(X, 3.15 * G, X, 4 * G),
            S::line(X - 0.9 * G, 3.6 * G, X + 0.9 * G, 2.4 * G)] } });
SG.v2(#{ id: "contactor_coil", name: "Contactor Coil", prefix: "K", value: "KM", keywords: "contactor coil relay coil a1 a2",
    graphics: [S::rect(X - 0.9 * G, 2.4 * G, 1.8 * G, 1.2 * G, "bg")], lead: [2.4 * G, 3.6 * G], pins: ["A1", "A2"] });
SG.v2(#{ id: "overload_relay", name: "Thermal Overload Relay", prefix: "F", value: "OL", keywords: "thermal overload relay motor protection ol",
    graphics: [S::rect(X - 0.9 * G, 2.2 * G, 1.8 * G, 1.6 * G, "bg"), S::poly([X, 2.2 * G, X, 2.6 * G, X - 0.5 * G, 2.6 * G, X - 0.5 * G, 3.4 * G, X, 3.4 * G, X, 3.8 * G])],
    lead: [2.2 * G, 3.8 * G] });
SG.v2(#{ id: "surge_arrester", name: "Surge Arrester", prefix: "F", value: "SA", keywords: "surge arrester lightning spd mov",
    graphics: S::join([S::rect(X - 0.6 * G, 1.6 * G, 1.2 * G, 2.2 * G, "bg"), S::line(X, 1.9 * G, X, 3.2 * G), S::head(X, 3.5 * G, 0, 1, 0.8, 0.4)], C::groundIEC(X, 3.8 * G)),
    lead: [1.6 * G, 3.8 * G], noLeads: true });
SG.symbols[-1].graphics.push(S::line(X, 0, X, 1.6 * G));
SG.symbols[-1].pins = [S::pin(1, "1", X, 0, "up")];
SG.v2(#{ id: "recloser", name: "Recloser", value: "REC", keywords: "recloser auto reclosing",
    graphics: [S::rect(X - 0.8 * G, 2 * G, 1.6 * G, 2 * G, "bg"), S::text("R", X, 3 * G, 1.4)] });
SG.v2(#{ id: "sectionalizer", name: "Sectionalizer", value: "SEC", keywords: "sectionalizer sectionaliser",
    graphics: [S::rect(X - 0.8 * G, 2 * G, 1.6 * G, 2 * G, "bg"), S::text("S", X, 3 * G, 1.4)] });

// =================================================================================================
let MC = C::category("machines", "Transformers & Machines");
MC.v2(#{ id: "transformer_power", name: "Power Transformer", prefix: "T", value: "11/0.4kV", keywords: "power transformer two winding distribution",
    lead: [1.15 * G, 4.85 * G],
    styles: #{
        iec: [S::circle(X, 2.25 * G, 1.1 * G, "bg"), S::circle(X, 3.75 * G, 1.1 * G, "none")],
        ansi: [S::humps(X - 1.2 * G, X + 1.2 * G, 1.15 * G + 0.75 * G, 3, true), S::humps(X - 1.2 * G, X + 1.2 * G, 4.85 * G - 0.75 * G, 3), S::line(X - 1.3 * G, 2.85 * G, X + 1.3 * G, 2.85 * G),
            S::line(X - 1.3 * G, 3.15 * G, X + 1.3 * G, 3.15 * G), S::line(X, 1.15 * G, X, 1.9 * G), S::line(X, 4.85 * G, X, 4.1 * G)],
    } });
{ // fix ANSI windings: leads to the coil ends
    MC.symbols[-1].styles.ansi = [S::humps(X - 1.2 * G, X + 1.2 * G, 2.4 * G, 3, true), S::humps(X - 1.2 * G, X + 1.2 * G, 3.6 * G, 3),
        S::line(X - 1.3 * G, 2.85 * G, X + 1.3 * G, 2.85 * G), S::line(X - 1.3 * G, 3.15 * G, X + 1.3 * G, 3.15 * G),
        S::poly([X, 1.15 * G, X, 1.6 * G, X - 1.2 * G, 1.6 * G, X - 1.2 * G, 2.4 * G]), S::poly([X, 4.85 * G, X, 4.4 * G, X - 1.2 * G, 4.4 * G, X - 1.2 * G, 3.6 * G]),
        S::poly([X + 1.2 * G, 2.4 * G, X + 1.2 * G, 1.6 * G, X + 0.4 * G, 1.6 * G]), S::poly([X + 1.2 * G, 3.6 * G, X + 1.2 * G, 4.4 * G, X + 0.4 * G, 4.4 * G])];
}
{
    MC.add(#{ id: "transformer_3w", name: "Three-Winding Transformer", prefix: "T", value: "132/33/11kV", keywords: "three winding transformer tertiary",
        size: [6 * G, 6 * G], label: "right",
        graphics: [S::line(3 * G, 0, 3 * G, 1.15 * G), S::circle(3 * G, 2.25 * G, 1.1 * G, "bg"), S::circle(2.35 * G, 3.4 * G, 1.1 * G), S::circle(3.65 * G, 3.4 * G, 1.1 * G),
            S::poly([2.35 * G, 4.5 * G, 2.35 * G, 5 * G, 2 * G, 5 * G, 2 * G, 6 * G]), S::poly([3.65 * G, 4.5 * G, 3.65 * G, 5 * G, 4 * G, 5 * G, 4 * G, 6 * G])],
        pins: [S::pin(1, "HV", 3 * G, 0, "up"), S::pin(2, "MV", 2 * G, 6 * G, "down"), S::pin(3, "LV", 4 * G, 6 * G, "down")] });
}
MC.v2(#{ id: "autotransformer_power", name: "Autotransformer (power)", prefix: "T", value: "400/220kV", keywords: "autotransformer power auto",
    graphics: [S::circle(X, 3 * G, 1.3 * G, "bg"), S::path((), ["M", X, 1.7 * G], ["A", 1.3 * G, false, true, X + 1.3 * G, 3 * G])], lead: [1.7 * G, 4.3 * G] });
{
    MC.v2(#{ id: "ct", name: "Current Transformer", prefix: "T", value: "600/5A", keywords: "ct current transformer instrument metering protection",
        graphics: [S::circle(X, 3 * G, 0.6 * G, "none"), S::line(X, 0, X, 6 * G), S::line(X + 0.6 * G, 3 * G, W, 3 * G)], noLeads: true });
    MC.symbols[-1].pins = [S::pin("P1", "P1", X, 0, "up"), S::pin("P2", "P2", X, 6 * G, "down"), S::pin("S1", "S1", W, 3 * G, "right")];
}
{
    MC.v2(#{ id: "vt", name: "Voltage Transformer", prefix: "T", value: "11kV/110V", keywords: "vt pt voltage potential transformer instrument",
        graphics: [S::line(X, 0, X, 1.6 * G), S::circle(X, 2.4 * G, 0.8 * G, "bg"), S::circle(X, 3.5 * G, 0.8 * G), S::line(X + 0.8 * G, 3.5 * G, W, 3.5 * G),
            S::line(X, 4.3 * G, X, 4.7 * G), S::line(X - 0.6 * G, 4.7 * G, X + 0.6 * G, 4.7 * G), S::line(X - 0.35 * G, 4.95 * G, X + 0.35 * G, 4.95 * G)], noLeads: true });
    let s = MC.symbols[-1];
    s.pins = [S::pin(1, "1", X, 0, "up"), S::pin(2, "S", W, 3.5 * G, "right")];
    s.pins[1].at = [W, 3 * G];
    MC.symbols[-1] = s;
    MC.symbols[-1].graphics[3] = S::poly([X + 0.8 * G, 3.5 * G, 1.5 * W / 2 + 0.3 * G, 3.5 * G, 1.5 * W / 2 + 0.3 * G, 3 * G, W, 3 * G]);
}
// (called on a category: CAT.machine(...))
fn machine(id, name, value, letter, sub, kw, prefix) {
    let X = 2 * G;
    this.v2(#{ id: id, name: name, prefix: prefix ?? "M", value: value, keywords: kw, lead: [1.5 * G, 4.5 * G],
        graphics: [S::circle(X, 3 * G, 1.5 * G, "bg"), S::text(letter, X, 2.75 * G, 2.0), S::text(sub, X, 3.65 * G, 1.1)] })
}
{
    MC.machine("generator", "Generator", "G", "G", "~", "generator alternator synchronous", "G");
    let g = MC.symbols[-1];
    g.pins.remove(1);
    g.graphics[1] = S::line(X, 4.5 * G, X, 4.5 * G + 0.001);
    g.graphics = [S::line(X, 0, X, 1.5 * G), S::circle(X, 3 * G, 1.5 * G, "bg"), S::text("G", X, 2.75 * G, 2.0), S::text("~", X, 3.65 * G, 1.1)];
    g.size = [W, 4.5 * G + 0.5 * G];
    g.size = [W, 5 * G];
    MC.symbols[-1] = g;
}
MC.machine("motor_3ph", "Motor 3-Phase", "M", "M", "3~", "motor induction three phase asynchronous", ());
MC.machine("motor_1ph", "Motor 1-Phase", "M", "M", "1~", "motor single phase", ());
MC.machine("motor_dc_power", "DC Motor", "M", "M", "=", "motor dc", ());
MC.machine("motor_sync", "Synchronous Motor", "MS", "MS", "3~", "synchronous motor", ());
MC.machine("generator_dc", "DC Generator", "G", "G", "=", "dc generator dynamo", "G");
{
    MC.add(#{ id: "wind_turbine", name: "Wind Turbine", prefix: "G", value: "WTG", keywords: "wind turbine generator renewable", size: [W, 6 * G], label: "right",
        graphics: [S::line(X, 6 * G, X, 2.2 * G), S::line(X, 2.2 * G, X, 0.3 * G), S::line(X, 2.2 * G, X + 1.6 * G, 3.1 * G), S::line(X, 2.2 * G, X - 1.6 * G, 3.1 * G), S::dot(X, 2.2 * G, 0.4)],
        pins: [S::pin(1, "1", X, 6 * G, "down")] });
    MC.add(#{ id: "pv_array", name: "PV Array", prefix: "G", value: "PV", keywords: "pv photovoltaic solar array panel", size: [6 * G, 4 * G], label: "right",
        graphics: S::join([S::rect(0.5 * G, 0.5 * G, 5 * G, 2.5 * G, "bg"), S::line(0.5 * G, 0.5 * G, 5.5 * G, 3 * G), S::line(2 * G, 3 * G, 2 * G, 4 * G), S::line(4 * G, 3 * G, 4 * G, 4 * G),
            S::text("+", 1.4 * G, 3.5 * G, 0.9), S::text("-", 4.6 * G, 3.5 * G, 0.9)]),
        pins: [S::pin(1, "+", 2 * G, 4 * G, "down"), S::pin(2, "-", 4 * G, 4 * G, "down")] });
}
// (called on a category: CAT.converter(...))
fn converter(id, name, value, a, b, kw) {
    let X = 2 * G;
    this.v2(#{ id: id, name: name, prefix: "U", value: value, keywords: kw, lead: [1.5 * G, 4.5 * G],
        graphics: [S::rect(X - 1.5 * G, 1.5 * G, 3 * G, 3 * G, "bg"), S::line(X - 1.5 * G, 4.5 * G, X + 1.5 * G, 1.5 * G), S::text(a, X - 0.75 * G, 2.2 * G, 1.3), S::text(b, X + 0.75 * G, 3.8 * G, 1.3)] })
}
MC.converter("inverter", "Inverter (DC/AC)", "INV", "=", "~", "inverter dc ac pv converter");
MC.converter("rectifier", "Rectifier (AC/DC)", "RECT", "~", "=", "rectifier ac dc charger converter");
MC.converter("dc_dc", "DC/DC Converter", "DCDC", "=", "=", "dc dc converter buck boost");
MC.converter("frequency_converter", "Frequency Converter / VFD", "VFD", "~", "~", "vfd variable frequency drive inverter motor");
MC.v2(#{ id: "ups", name: "UPS", prefix: "U", value: "UPS", keywords: "ups uninterruptible power supply", lead: [1.5 * G, 4.5 * G],
    graphics: C::block(X - 1.5 * G, 1.5 * G, 3 * G, 3 * G, "UPS", 1.2) });
MC.v2(#{ id: "battery_bank", name: "Battery Bank", prefix: "G", value: "BAT", keywords: "battery bank storage bess", lead: [2.3 * G, 3.7 * G],
    graphics: [S::line(X - 1.2 * G, 2.3 * G, X + 1.2 * G, 2.3 * G), S::rect(X - 0.6 * G, 2.55 * G, 1.2 * G, 0.25 * G, "solid"), S::line(X - 1.2 * G, 3.2 * G, X + 1.2 * G, 3.2 * G),
        S::rect(X - 0.6 * G, 3.45 * G, 1.2 * G, 0.25 * G, "solid"), S::text("+", X + 1.5 * G, 1.8 * G, 1.0)] });
MC.v2(#{ id: "capacitor_bank", name: "Capacitor Bank", prefix: "C", value: "kvar", keywords: "capacitor bank power factor correction", lead: [2.8 * G, 3.2 * G],
    graphics: [S::line(X - 1.2 * G, 2.8 * G, X + 1.2 * G, 2.8 * G), S::line(X - 1.2 * G, 3.2 * G, X + 1.2 * G, 3.2 * G)] });
MC.v2(#{ id: "reactor", name: "Reactor", prefix: "L", value: "Mvar", keywords: "reactor shunt series inductor choke", lead: [1.8 * G, 4.2 * G],
    graphics: [S::path((), ["M", X, 1.8 * G], ["L", X, 3 * G], ["A", 1.2 * G, true, false, X - 1.2 * G, 1.8 * G * 0 + 3 * G])] });
MC.symbols[-1].graphics = [S::line(X, 0, X, 1.8 * G), S::line(X, 4.2 * G, X, 6 * G), S::path((), ["M", X, 1.8 * G], ["L", X, 3 * G], ["L", X + 1.2 * G, 3 * G]), S::path((), ["M", X + 1.2 * G, 3 * G], ["A", 1.2 * G, true, false, X, 4.2 * G])];

// =================================================================================================
let DS = C::category("distribution", "Distribution & Protection");
for n in ([2, 3, 4, 6, 8]) {
    DS.add(#{ id: "busbar_" + n, name: "Busbar (" + n + " feeders)", prefix: "BB", value: "BUS", generator: "busbar", params: #{ n: n },
        keywords: "busbar bus bar switchboard feeder " + n });
}
let relays = [
    ["21", "Distance"], ["25", "Synchronism Check"], ["27", "Undervoltage"], ["32", "Directional Power"], ["46", "Negative Sequence"],
    ["49", "Thermal"], ["50", "Instantaneous Overcurrent"], ["51", "Time Overcurrent"], ["50/51", "Overcurrent"], ["50N", "Earth Fault (inst.)"],
    ["51N", "Earth Fault (time)"], ["59", "Overvoltage"], ["67", "Directional Overcurrent"], ["79", "Auto-Reclose"], ["81", "Frequency"],
    ["86", "Lockout"], ["87", "Differential"], ["87T", "Transformer Differential"], ["87B", "Bus Differential"], ["50BF", "Breaker Failure"],
];
for r in relays {
    let code = r[0];
    let nm = r[1];
    let cid = code;
    cid.replace("/", "_");
    DS.add(#{ id: "relay_" + cid, name: "Protection Relay " + code + " (" + nm + ")", prefix: "R", value: code, generator: "ansi_relay",
        params: #{ code: code }, keywords: "protection relay ansi device number ieee c37.2 " + code + " " + nm.to_lower(), label: "right" });
}
DS.add(#{ id: "meter_kwh", name: "Energy Meter", prefix: "P", value: "kWh", keywords: "energy meter kwh revenue metering", size: [W, 4 * G], label: "right",
    graphics: [S::circle(X, 2 * G, 1.4 * G, "bg"), S::text("kWh", X, 2 * G, 1.0), S::line(0, 2 * G, 0.6 * G, 2 * G), S::line(3.4 * G, 2 * G, W, 2 * G)],
    pins: [S::pin(1, "1", 0, 2 * G, "left"), S::pin(2, "2", W, 2 * G, "right")] });
for m in ([["meter_v", "Voltmeter", "V"], ["meter_a", "Ammeter", "A"], ["meter_w", "Wattmeter", "W"], ["meter_hz", "Frequency Meter", "Hz"],
    ["meter_pf", "Power Factor Meter", "cos\u03C6"]]) {
    DS.add(#{ id: m[0], name: m[1], prefix: "P", value: m[2], keywords: "meter panel instrument " + m[1].to_lower(), size: [W, 4 * G], label: "right",
        graphics: [S::circle(X, 2 * G, 1.4 * G, "bg"), S::text(m[2], X, 2 * G, 1.2), S::line(0, 2 * G, 0.6 * G, 2 * G), S::line(3.4 * G, 2 * G, W, 2 * G)],
        pins: [S::pin(1, "1", 0, 2 * G, "left"), S::pin(2, "2", W, 2 * G, "right")] });
}
DS.add(#{ id: "cable_termination", name: "Cable Termination", prefix: "W", value: "TERM", keywords: "cable termination sealing end pothead", size: [W, 4 * G], label: "right",
    graphics: [S::line(X, 0, X, 1.5 * G), S::poly([X - G, 1.5 * G, X + G, 1.5 * G, X, 3 * G], true, "bg"), S::line(X, 3 * G, X, 4 * G)],
    pins: [S::pin(1, "1", X, 0, "up"), S::pin(2, "2", X, 4 * G, "down")] });
DS.add(#{ id: "ground_power", name: "Earth (power)", prefix: "", value: "PE", keywords: "earth ground grounding electrode", size: [W, 2 * G], label: "none",
    styles: #{ iec: C::groundIEC(X, 0), ansi: C::groundANSI(X, 0) }, pins: [S::pin(1, "PE", X, 0, "up")] });
DS.add(#{ id: "junction_box", name: "Junction Box", prefix: "X", value: "JB", keywords: "junction box enclosure distribution", size: [W, 4 * G], label: "right",
    graphics: [S::rect(0.6 * G, 0.6 * G, 2.8 * G, 2.8 * G, "bg"), S::dot(X, 2 * G, 0.5), S::line(0, 2 * G, 0.6 * G, 2 * G), S::line(3.4 * G, 2 * G, W, 2 * G), S::line(X, 3.4 * G, X, 4 * G)],
    pins: [S::pin(1, "1", 0, 2 * G, "left"), S::pin(2, "2", W, 2 * G, "right"), S::pin(3, "3", X, 4 * G, "down")] });

// =================================================================================================
let CT = C::category("control", "Control & Industrial");
for n in ([2, 4, 6, 8, 12]) {
    CT.add(#{ id: "terminal_block_" + n, name: "Terminal Block (" + n + ")", prefix: "X", value: "X" + n, generator: "terminal_block", params: #{ n: n },
        keywords: "terminal block strip din rail " + n, label: "above" });
}
CT.add(#{ id: "terminal", name: "Terminal", prefix: "X", value: "1", keywords: "terminal connection point", size: [2 * G, 2 * G], label: "right",
    graphics: [S::circle(G, G, 0.45 * G, "bg"), S::line(0, G, 0.55 * G, G), S::line(1.45 * G, G, 2 * G, G)],
    pins: [S::pin(1, "1", 0, G, "left"), S::pin(2, "2", 2 * G, G, "right")] });
for io in ([["plc_di8", "PLC Digital Inputs 8", "DI", 8], ["plc_di16", "PLC Digital Inputs 16", "DI", 16], ["plc_do8", "PLC Digital Outputs 8", "DO", 8],
    ["plc_do16", "PLC Digital Outputs 16", "DO", 16], ["plc_ai4", "PLC Analog Inputs 4", "AI", 4], ["plc_ao4", "PLC Analog Outputs 4", "AO", 4]]) {
    CT.add(#{ id: io[0], name: io[1], prefix: "A", value: io[2] + io[3], generator: "plc_io", params: #{ kind: io[2], n: io[3] },
        keywords: "plc i/o module programmable logic controller iec 61131 " + io[2].to_lower(), label: "above" });
}
CT.add(#{ id: "plc_cpu", name: "PLC CPU", prefix: "A", value: "CPU", keywords: "plc cpu controller", size: [8 * G, 6 * G], label: "above",
    graphics: S::join(C::block(0.5 * G, 0.5 * G, 7 * G, 5 * G, "CPU", 1.8), [S::line(0, 2 * G, 0.5 * G, 2 * G), S::line(0, 4 * G, 0.5 * G, 4 * G), S::line(7.5 * G, 3 * G, 8 * G, 3 * G),
        S::text("L+", 1.2 * G, 2 * G, 1.0), S::text("M", 1.2 * G, 4 * G, 1.0), S::text("BUS", 6.6 * G, 3 * G, 1.0)]),
    pins: [S::pin("L+", "L+", 0, 2 * G, "left", "power_in"), S::pin("M", "M", 0, 4 * G, "left", "power_in"), S::pin("BUS", "BUS", 8 * G, 3 * G, "right", "bidirectional")] });
CT.v2(#{ id: "lamp_indicator", name: "Indicator Lamp", prefix: "H", value: "H1", keywords: "pilot light indicator lamp signal", lead: [1.8 * G, 4.2 * G],
    graphics: [S::circle(X, 3 * G, 1.2 * G, "bg"), S::line(X - 0.85 * G, 2.15 * G, X + 0.85 * G, 3.85 * G), S::line(X + 0.85 * G, 2.15 * G, X - 0.85 * G, 3.85 * G)] });
CT.v2(#{ id: "pushbutton_start", name: "Push Button NO (start)", prefix: "S", value: "START", keywords: "push button start normally open momentary",
    graphics: [blade(), S::line(X - 0.6 * G, 3.1 * G, X - 1.6 * G, 3.1 * G), S::poly([X - 1.6 * G, 2.8 * G, X - 1.6 * G, 3.4 * G])] });
CT.v2(#{ id: "pushbutton_stop", name: "Push Button NC (stop)", prefix: "S", value: "STOP", keywords: "push button stop normally closed",
    graphics: [S::line(X, 4 * G, X + 0.9 * G, 2 * G - 0.4), S::line(X, 2 * G, X + 0.7 * G, 2 * G), S::line(X + 0.45 * G, 3.1 * G, X - 1.0 * G, 3.1 * G), S::poly([X - 1.0 * G, 2.8 * G, X - 1.0 * G, 3.4 * G])] });
CT.v2(#{ id: "emergency_stop", name: "Emergency Stop", prefix: "S", value: "E-STOP", keywords: "emergency stop estop mushroom",
    graphics: [S::line(X, 4 * G, X + 0.9 * G, 2 * G - 0.4), S::line(X, 2 * G, X + 0.7 * G, 2 * G), S::line(X + 0.45 * G, 3.1 * G, X - 1.0 * G, 3.1 * G),
        S::path((), ["M", X - 1.0 * G, 2.6 * G], ["A", 0.5 * G, false, false, X - 1.0 * G, 3.6 * G])] });
CT.v2(#{ id: "selector_switch", name: "Selector Switch", prefix: "S", value: "SEL", keywords: "selector switch rotary manual",
    graphics: [blade(), S::line(X - 0.6 * G, 3.1 * G, X - 1.6 * G, 3.1 * G), S::poly([X - 1.3 * G, 2.8 * G, X - 1.6 * G, 2.8 * G, X - 1.6 * G, 3.4 * G, X - 1.9 * G, 3.4 * G])] });
CT.v2(#{ id: "limit_switch", name: "Limit Switch", prefix: "S", value: "LS", keywords: "limit switch position mechanical",
    graphics: [blade(), S::poly([X - 1.25 * G, 2.2 * G, X - 1.6 * G, 2.6 * G, X - 1.25 * G, 3.0 * G])] });
CT.v2(#{ id: "pressure_switch", name: "Pressure Switch", prefix: "S", value: "PS", keywords: "pressure switch process",
    graphics: [blade(), S::line(X - 0.6 * G, 3.1 * G, X - 1.4 * G, 3.1 * G), S::path((), ["M", X - 1.4 * G, 2.7 * G], ["L", X - 1.4 * G, 3.5 * G], ["L", X - 1.8 * G, 3.5 * G],
        ["L", X - 1.8 * G, 2.7 * G], ["Z"])] });
CT.v2(#{ id: "timer_relay", name: "Timer Relay Coil", prefix: "K", value: "KT", keywords: "timer relay delay on off",
    graphics: [S::rect(X - 0.9 * G, 2.4 * G, 1.8 * G, 1.2 * G, "bg"), S::rect(X - 0.9 * G, 2.4 * G, 0.5 * G, 1.2 * G, "solid")], lead: [2.4 * G, 3.6 * G], pins: ["A1", "A2"] });
CT.v2(#{ id: "horn", name: "Horn / Siren", prefix: "H", value: "HORN", keywords: "horn siren alarm audible", lead: [2.4 * G, 3.6 * G],
    graphics: [S::rect(X - 0.4 * G, 2.4 * G, 0.8 * G, 1.2 * G, "bg"), S::poly([X + 0.4 * G, 2.4 * G, X + 1.4 * G, 1.8 * G, X + 1.4 * G, 4.2 * G, X + 0.4 * G, 3.6 * G], true)] });
CT.v2(#{ id: "valve_solenoid", name: "Solenoid Valve", prefix: "Y", value: "YV", keywords: "solenoid valve actuator", lead: [2.4 * G, 3.6 * G],
    graphics: [S::rect(X - 0.9 * G, 2.4 * G, 1.8 * G, 1.2 * G, "bg"), S::line(X - 0.9 * G, 3.6 * G, X + 0.9 * G, 2.4 * G)] });
CT.add(#{ id: "sensor_proximity", name: "Proximity Sensor", prefix: "B", value: "PNP", keywords: "proximity sensor inductive capacitive 3-wire pnp npn", size: [6 * G, 4 * G], label: "above",
    graphics: [S::rect(0.5 * G, 0.5 * G, 3 * G, 3 * G, "bg"), S::poly([3.5 * G, 1.1 * G, 4.4 * G, 2 * G, 3.5 * G, 2.9 * G], true), S::line(0, G, 0.5 * G, G), S::line(0, 2 * G, 0.5 * G, 2 * G),
        S::line(0, 3 * G, 0.5 * G, 3 * G), S::text("+", 1 * G, G, 0.9), S::text("Q", 1 * G, 2 * G, 0.9), S::text("-", 1 * G, 3 * G, 0.9)],
    pins: [S::pin("BN", "+", 0, G, "left", "power_in"), S::pin("BK", "Q", 0, 2 * G, "left", "output"), S::pin("BU", "-", 0, 3 * G, "left", "power_in")] });

#{ id: "electrical", name: "Electrical & Power", order: 20, categories: [SG, MC, DS, CT] };
