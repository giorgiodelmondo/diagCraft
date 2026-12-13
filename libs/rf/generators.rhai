// Parametric symbol generators of the RF library.

private fn int(v, d, lo, hi) {
    let n = math::floor(tonumber(v) ?? d);
    if lo != () && n < lo { n = lo }
    if hi != () && n > hi { n = hi }
    n
}

// RF switch SPnT: common port left, n throws right. params: n
fn spnt(p) {
    let n = int(p.n, 2, 2, 16);
    let h = 2 * n * G;
    let cy = n * G;
    let g = [S::rect(0.5 * G, 0.5 * G, 3 * G, h - G, "bg"), S::line(0, cy, G, cy), S::circle(G, cy, 0.3, "bg")];
    let pins = [S::pin("C", "RFC", 0, cy, "left")];
    for k in 1..=n {
        let y = (2 * k - 1) * G;
        g.push(S::line(3 * G, y, 4 * G, y));
        g.push(S::circle(3 * G, y, 0.3, "bg"));
        pins.push(S::pin(k, "RF" + k, 4 * G, y, "right"));
    }
    g.push(S::line(G + 0.3, cy, 3 * G - 0.45, G + 0.25));
    #{ size: [4 * G, h], graphics: g, pins: pins }
}

// N-way power splitter / combiner. params: n
fn splitter(p) {
    let n = int(p.n, 4, 2, 32);
    let h = 2 * n * G;
    let cy = n * G;
    let g = [S::rect(0.5 * G, 0.5 * G, 3 * G, h - G, "bg"), S::line(0, cy, 1.4 * G, cy), S::dot(1.4 * G, cy, 0.3),
        S::text(`${n}:1`, 2 * G, 0.5 * G + 0.9, 0.9)];
    let pins = [S::pin("S", "S", 0, cy, "left")];
    for k in 1..=n {
        let y = (2 * k - 1) * G;
        g.push(S::line(1.4 * G, cy, 2.8 * G, y));
        g.push(S::line(2.8 * G, y, 4 * G, y));
        pins.push(S::pin(k, tostring(k), 4 * G, y, "right"));
    }
    #{ size: [4 * G, h], graphics: g, pins: pins }
}
