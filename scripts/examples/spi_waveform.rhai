// spi_waveform.rhai — an SPI mode 0 (CPOL = 0, CPHA = 0) transfer of one byte as a live waveform
// object.
//
// Waveform shapes keep their WaveDrom-compatible WaveJSON in the User cell "User.ldWaveJSON", so a
// script creates one with page.add_shape(#{ kind: "waveform", user: #{ ldWaveJSON: ... } }) (or
// page.add_waveform(json, opts)) and can read or rewrite it later with
// shape.cell("User.ldWaveJSON") / shape.set_cell(...). Double-click the result to edit it in place.
let byte = 0xA5;

/// `v` as two upper-case hex digits.
fn hex2(v) {
    let digits = "0123456789ABCDEF";
    digits[(v >> 4) & 15].to_string() + digits[v & 15].to_string()
}

// MSB first; data changes on the falling edge, is sampled on the rising edge in the middle of a bit.
let bits = [];
let mosi_labels = [];
for i in range(7, -1, -1) {
    let b = (byte >> i) & 1;
    bits.push(b);
    mosi_labels.push(`"${b}"`);
}
let labels = "";
for (l, i) in mosi_labels {
    if i > 0 {
        labels += ", ";
    }
    labels += l;
}

// 12 cycles: idle, CS# falls, 8 bit cells, CS# rises, idle.
// SCLK uses half-cycle resolution (period 0.5): low until the middle of bit 0, then 8 pulses.
let sclk = "0....";
let mosi = "x.";
for i in 0..8 {
    sclk += "10";
    mosi += "5";
}
sclk += "...";
mosi += "x.";
let h = hex2(byte);

let json = `{
  "signal": [
    { "name": "CS#", "wave": "10........1." },
    { "name": "SCLK", "wave": "${sclk}", "period": 0.5 },
    { "name": "MOSI", "wave": "${mosi}", "data": [${labels}], "node": "..a.......b." },
    { "name": "MISO", "wave": "z.........z." }
  ],
  "edge": ["a<->b 0x${h}, MSB first"],
  "head": { "text": "SPI mode 0 (CPOL=0, CPHA=0): 0x${h}", "tick": 0 }
}
`;

let page = app.page;
let wave = ();
ld.transaction("Insert SPI Waveform", || {
    wave = page.add_shape(#{
        kind: "waveform",
        x: page.width / 2, y: 60, w: 120, h: 48,
        text_size: 8,
        user: #{ ldWaveJSON: json },
    });
});
selection.clear();
selection.add(wave);
`SPI waveform for 0x${h} (${bits.len()} bits) on '${page.name}'`
