// demo_testbench.rhai — LNA gain/NF test bench built from the Test & Measurement library.

fn I(id, x, y) {
    I(id, x, y, #{})
}

fn I(id, x, y, opts) {
    opts.x = x;
    opts.y = y;
    app.page.place_symbol("instruments:" + id, opts)
}

/// A wire from pin `pa` of `a` to pin `pb` of `b` (`()` = the nearest free pin), coloured.
fn wire(a, pa, b, pb, color) {
    let page = app.page;
    let o = #{ mode: "dynamic", end_arrow: 0, from_pin: pa, to_pin: pb };
    let c = ();
    try {
        c = page.connect(a, b, o);
    } catch {
        c = page.connect(a, b, #{ mode: "dynamic", end_arrow: 0 });
    }
    if color != () {
        try {
            c.line = color;
        } catch {}
    }
    c
}

ld.transaction("Demo test bench", || {
    let page = app.page;
    page.name = "LNA test bench";
    page.add_text(150, 12, "2.4 GHz LNA — gain / P1dB test bench", #{ w: 180, h: 10, text_size: 12 });
    let rb = I("rubidium_standard", 150, 40, #{ data: #{ Model: "Rb 10 MHz", AssetTag: "LAB-0042" } });
    let sg = I("rf_signal_generator", 50, 95, #{ data: #{ FrequencyRange: "9 kHz – 6 GHz" } });
    let sa = I("spectrum_analyzer", 250, 95, #{ data: #{ FrequencyRange: "2 Hz – 26.5 GHz" } });
    let at1 = I("attenuator_fixed", 95, 150);
    let dut = page.place_symbol("rf:lna", #{ x: 150, y: 150, data: #{ Gain: 18, NF: 1.2 } });
    let at2 = I("attenuator_fixed", 205, 150);
    let bt = I("bias_tee", 150, 185);
    let psu = I("psu_single", 60, 190);
    wire(rb, "OUT_10M_1", sg, "REF_IN", "#7c3aed");
    wire(rb, "OUT_10M_2", sa, "REF_IN", "#7c3aed");
    wire(sg, "RF_OUT", at1, "PORT1", "#dc2626");
    wire(at1, "PORT2", dut, (), "#dc2626");
    wire(dut, (), at2, "PORT1", "#dc2626");
    wire(at2, "PORT2", sa, "RF_IN", "#dc2626");
    wire(psu, (), bt, "DC", "#2563eb");
    wire(bt, "RF_DC", dut, (), "#2563eb");
});
selection.clear();
try {
    app.actions.trigger("view.fitPage");
} catch {}
