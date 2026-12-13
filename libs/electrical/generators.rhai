// Parametric symbol generators of the electrical library.
// Each public function receives the parameter map (values may be strings from the UI) and returns a
// symbol map in the library JSON format; S provides the drawing helpers, G is the pin grid.

private fn int(v, d, lo, hi) {
    let n = math::floor(tonumber(v) ?? d);
    if lo != () && n < lo { n = lo }
    if hi != () && n > hi { n = hi }
    n
}

// Busbar with an incomer on top and n outgoing feeders. params: n
fn busbar(p) {
    let n = int(p.n, 4, 1, 32);
    let w = 2 * n * G;
    let h = 3 * G;
    let g = [S::rect(0.3 * G, G - 0.45, w - 0.6 * G, 0.9, "solid")];
    let xin = n * G; // centre of the bar (on the grid)
    if n % 2 == 1 { xin = n * G }
    let pins = [S::pin("IN", "IN", xin, 0, "up")];
    g.push(S::line(xin, 0, xin, G));
    for k in 1..=n {
        let x = (2 * k - 1) * G;
        g.push(S::line(x, G, x, h));
        pins.push(S::pin(k, "F" + k, x, h, "down"));
    }
    #{ size: [w, h], graphics: g, pins: pins }
}

// Protection relay with an IEEE C37.2 / ANSI device number. params: code
fn ansi_relay(p) {
    let code = tostring(p.code ?? "51");
    let hgt = math::min(1.5, 3.4 / (code.len() * 0.95));
    let g = [S::circle(2 * G, 2 * G, 1.5 * G, "bg"), S::text(code, 2 * G, 2 * G, hgt), S::line(0, 2 * G, 0.5 * G, 2 * G), S::line(3.5 * G, 2 * G, 4 * G, 2 * G)];
    #{ size: [4 * G, 4 * G], graphics: g, value: code,
        pins: [S::pin("IN", "IN", 0, 2 * G, "left", "input"), S::pin("TRIP", "TRIP", 4 * G, 2 * G, "right", "output")] }
}

// Terminal block with n feed-through terminals. params: n
fn terminal_block(p) {
    let n = int(p.n, 4, 1, 64);
    let g = [S::rect(G, 0.5 * G, 2 * G, n * G, "bg")];
    let pins = [];
    for i in 1..=n {
        let y = i * G;
        g.push(S::line(0, y, 1.6 * G, y));
        g.push(S::line(2.4 * G, y, 4 * G, y));
        g.push(S::circle(2 * G, y, 0.4 * G, "bg"));
        if i < n { g.push(S::line(G, y + 0.5 * G, 3 * G, y + 0.5 * G)) }
        pins.push(S::pin(`${i}_1`, tostring(i), 0, y, "left"));
        pins.push(S::pin(`${i}_2`, tostring(i), 4 * G, y, "right"));
    }
    #{ size: [4 * G, (n + 1) * G], graphics: g, pins: pins }
}

// PLC I/O module. params: kind = DI | DO | AI | AO, n = channel count
fn plc_io(p) {
    let kind = tostring(p.kind ?? "DI").to_upper();
    let n = int(p.n, 8, 1, 64);
    let chans = [];
    for i in 0..n {
        let name = if kind == "DI" { `I${i / 8}.${i % 8}` }
            else if kind == "DO" { `Q${i / 8}.${i % 8}` }
            else if kind == "AI" { "AI" + i }
            else { "AO" + i };
        let t = if kind == "DI" || kind == "AI" { "input" } else { "output" };
        chans.push([i + 1, name, t]);
    }
    let spec = #{ top: [[n + 1, "L+", "power_in"]], bottom: [[n + 2, "M", "power_in"]], width: 8 * G };
    if kind == "DI" || kind == "AI" { spec.left = chans } else { spec.right = chans }
    let sym = S::icbox(spec);
    sym.graphics.push(S::text(kind, sym.size[0] / 2, sym.size[1] / 2, 2.0));
    sym
}
