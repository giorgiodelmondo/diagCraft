// demo_network.rhai — small office / lab network built from the Network Equipment library.

fn P(id, x, y) {
    P(id, x, y, #{})
}

fn P(id, x, y, opts) {
    opts.x = x;
    opts.y = y;
    app.page.place_symbol("network:" + id, opts)
}

fn wire(a, b) {
    app.page.connect(a, b, #{ mode: "dynamic", end_arrow: 0 })
}

ld.transaction("Demo network", || {
    let page = app.page;
    page.name = "Office network";
    page.add_text(150, 12, "Lab network — 10.0.0.0/16", #{ w: 160, h: 10, text_size: 12 });
    let inet = P("internet", 150, 35);
    let fw = P("ngfw", 150, 70, #{ data: #{ Hostname: "fw01", IP: "10.0.0.1" } });
    let core = P("switch_core", 150, 105, #{ data: #{ Hostname: "core01", IP: "10.0.0.2" } });
    let sw1 = P("switch_poe_24", 70, 145, #{ data: #{ Hostname: "acc01", VLAN: "10" } });
    let sw2 = P("switch_24", 230, 145, #{ data: #{ Hostname: "acc02", VLAN: "20" } });
    let srv = P("server_2u", 150, 145, #{ data: #{ Hostname: "srv01", IP: "10.0.20.10" } });
    wire(inet, fw);
    wire(fw, core);
    wire(core, sw1);
    wire(core, sw2);
    wire(core, srv);
    let ap = P("access_point", 30, 190);
    let ph = P("ip_phone", 65, 190);
    let cam = P("ip_camera", 100, 190);
    for s in [ap, ph, cam] {
        wire(sw1, s);
    }
    let pc = P("pc", 200, 190);
    let prn = P("printer", 235, 190);
    let nas = P("nas", 270, 190);
    for s in [pc, prn, nas] {
        wire(sw2, s);
    }
    P("subnet_label", 70, 125, #{ value: "10.0.10.0/24" });
    P("subnet_label", 230, 125, #{ value: "10.0.20.0/24" });
});
