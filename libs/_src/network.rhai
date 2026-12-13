// network.rhai — built-in network equipment library (IT / OT network diagrams).
//
// Clean monochrome line art in the spirit of the classic network stencils (original drawings).
// Devices are ~20-30 mm; every port is a connection point on an edge of the symbol box, on the
// 2.54 mm grid, numbered by its port name (eth0..ethN, lan1.., wan, sfp1.., console, power, ...).
// Multi-port devices (switches, patch panels, racks, PDUs, DIN-rail switches) are parametric and are
// drawn by libs/network/generators.rhai.
// Every device carries shape data: Hostname, IP, MAC, Model, VLAN, Ports, Speed.

import "common" as C;
import "gear" as K;

// Adds a symbol to a category (CAT.add(sym)); returns it.
fn add(sym) {
    this.symbols.push(sym);
    sym
}

// Shape data of a network device. `ports` = number of network ports (computed when nil).
fn netdata(extra) {
    C::with_(#{ Hostname: "", IP: "", MAC: "", Model: "", VLAN: "", Speed: "1G" }, extra)
}
fn countPorts(ports) {
    let n = 0;
    for p in ports ?? [] {
        let k = K::pos(p, 3) ?? K::kindFor(p[0]);
        if k != "pwr" && k != "con" && k != "usb" { n = n + 1 }
    }
    n
}
// Adds a device symbol to the category (CAT.dev(t), see K::device); fills in the network shape data.
fn dev(t) {
    let d = netdata(t.data);
    if d.Ports == () { d.Ports = countPorts(t.ports) }
    t.data = d;
    if C::truthy(t.keywords) { t.keywords = t.keywords + " network" }
    this.add(K::device(t))
}
// Parametric device (drawn by libs/network/generators.rhai; CAT.pdev(t)).
fn pdev(t) {
    t.data = netdata(t.data);
    t.keywords = t.keywords + " network";
    this.add(t)
}

// =================================================================================================
let EP = C::category("endpoints", "Endpoints");

{ // desktop PC: monitor + tower
    let w = 10 * G;
    let h = 8 * G;
    EP.dev(#{ id: "pc", name: "Desktop PC", prefix: "PC", value: "PC", w: w, h: h, frame: false,
        keywords: "pc desktop computer client host workstation tower",
        art: [K::monitor(0.3, 1.2 * G, 6.4 * G, 6.8 * G - 0.01), S::rect(7 * G, 1.2 * G, 2.6 * G, 6.8 * G, "bg"),
            S::line(7.3 * G, 2.2 * G, 9.3 * G, 2.2 * G), S::line(7.3 * G, 2.8 * G, 9.3 * G, 2.8 * G), S::circle(8.3 * G, 4.0 * G, 0.5),
            K::vents(7.4 * G, 5.6 * G, 1.8 * G, 1.4 * G, 5)],
        body: [7 * G, 1.2 * G, 2.6 * G, 6.8 * G],
        ports: [["eth0", "b", 8 * G], ["wlan0", "t", 8 * G, "none", #{ edge: 0 }]],
        after: K::wifi(8.3 * G, 0.95 * G, 0.4, 0.55, 2, 40) });
}

{ // laptop
    let w = 10 * G;
    let h = 7 * G;
    let lid = [1.6 * G, 0.8 * G, 6.8 * G, 4.4 * G];
    EP.dev(#{ id: "laptop", name: "Laptop", prefix: "PC", value: "Laptop", w: w, h: h, frame: false,
        keywords: "laptop notebook computer client mobile",
        art: [K::rrect(lid[0], lid[1], lid[2], lid[3], 0.5, "bg"), S::rect(lid[0] + 0.6, lid[1] + 0.6, lid[2] - 1.2, lid[3] - 1.2),
            S::poly([1.6 * G, 5.2 * G, 8.4 * G, 5.2 * G, 9.6 * G, 6.6 * G, 0.4 * G, 6.6 * G], true, "bg"),
            S::line(1.4 * G, 5.6 * G, 8.6 * G, 5.6 * G), S::line(1.2 * G, 5.95 * G, 8.8 * G, 5.95 * G), S::rect(4.2 * G, 6.1 * G, 1.6 * G, 0.35 * G)],
        body: [0.4 * G, 0.8 * G, 9.2 * G, 5.8 * G],
        ports: [["eth0", "r", 6 * G, #{ edge: 9.3 * G }], ["wlan0", "t", 5 * G, "none", #{ edge: 0.8 * G }]] });
}

{ // workstation: dual monitors + tower
    let w = 12 * G;
    let h = 8 * G;
    EP.dev(#{ id: "workstation", name: "Workstation", prefix: "WS", value: "Workstation", w: w, h: h, frame: false,
        keywords: "workstation cad engineering dual monitor computer",
        art: [K::monitor(0.3, 1.5 * G, 4.4 * G, 6.5 * G), K::monitor(4.7 * G, 1.5 * G, 4.4 * G, 6.5 * G), S::rect(9.4 * G, 1 * G, 2.4 * G, 7 * G, "bg"),
            S::line(9.7 * G, 2 * G, 11.5 * G, 2 * G), S::line(9.7 * G, 2.6 * G, 11.5 * G, 2.6 * G), S::circle(10.6 * G, 3.8 * G, 0.5),
            K::vents(9.7 * G, 5.6 * G, 1.8 * G, 1.6 * G, 5)],
        body: [9.4 * G, 1 * G, 2.4 * G, 7 * G],
        ports: [["eth0", "b", 10 * G], ["eth1", "b", 11 * G], ["power", "r", 7 * G, #{ edge: 11.8 * G }]] });
}

{ // thin client
    let w = 8 * G;
    let h = 7 * G;
    EP.dev(#{ id: "thin_client", name: "Thin Client", prefix: "PC", value: "Thin client", w: w, h: h, frame: false,
        keywords: "thin client vdi zero client terminal",
        art: [K::monitor(0.3, 1 * G, 5.4 * G, 6 * G), K::rrect(6.2 * G, 1.5 * G, 1.3 * G, 5.5 * G, 0.4, "bg"), S::circle(6.85 * G, 2.3 * G, 0.35)],
        body: [6.2 * G, 1.5 * G, 1.3 * G, 5.5 * G],
        ports: [["eth0", "b", 7 * G]] });
}

{ // tablet & smartphone
    EP.dev(#{ id: "tablet", name: "Tablet", prefix: "MD", value: "Tablet", w: 6 * G, h: 8 * G, frame: false,
        keywords: "tablet ipad mobile device wireless client",
        art: [K::rrect(0.5 * G, 0.6 * G, 5 * G, 7 * G, 0.8, "bg"), S::rect(0.9 * G, 1.2 * G, 4.2 * G, 5.6 * G), S::circle(3 * G, 7.1 * G, 0.4)],
        body: [0.5 * G, 0.6 * G, 5 * G, 7 * G], ports: [["wlan0", "t", 3 * G, "none"]] });
    EP.dev(#{ id: "smartphone", name: "Smartphone", prefix: "MD", value: "Phone", w: 4 * G, h: 8 * G, frame: false,
        keywords: "smartphone mobile phone cell ue handset wireless client",
        art: [K::rrect(0.5 * G, 0.5 * G, 3 * G, 7 * G, 0.8, "bg"), S::rect(0.8 * G, 1.3 * G, 2.4 * G, 5.2 * G), S::line(1.6 * G, 0.9 * G, 2.4 * G, 0.9 * G),
            S::circle(2 * G, 7.0 * G, 0.35)],
        body: [0.5 * G, 0.5 * G, 3 * G, 7 * G], ports: [["wlan0", "t", 2 * G, "none"]] });
}

{ // tower server
    let w = 6 * G;
    let h = 10 * G;
    let art = [S::line(0.6 * G, 1.2 * G, 5.4 * G, 1.2 * G), S::line(0.6 * G, 1.9 * G, 5.4 * G, 1.9 * G), S::line(0.6 * G, 2.6 * G, 5.4 * G, 2.6 * G),
        S::rect(0.6 * G, 3.4 * G, 4.8 * G, 2.6 * G)];
    for i in 0..=3 { art.push(S::line(0.9 * G + i * 1.2 * G, 3.6 * G, 0.9 * G + i * 1.2 * G, 5.8 * G)) }
    art.push(K::leds(1 * G, 0.7 * G, 4, 1.0, 0.22));
    art.push(K::vents(0.8 * G, 6.6 * G, 4.4 * G, 1.6 * G, 10));
    art.push(S::circle(4.6 * G, 0.7 * G, 0.45));
    EP.dev(#{ id: "server", name: "Server (tower)", prefix: "SRV", value: "Server", w: w, h: h,
        keywords: "server tower host application file server", art: art,
        ports: [["eth0", "b", 1 * G], ["eth1", "b", 2 * G], ["ipmi", "b", 3 * G, #{ name: "IPMI / BMC" }], ["power", "b", 5 * G]] });
}

// rack servers 1U / 2U
fn rackServer(id, name, u, kw, ports) {
        let w = 12 * G;
        let h = if u == 1 { 3 * G } else { 4 * G };
        let art = [K::rackPanel(0, 0, w, h, 0.9)];
        let bays = if u == 1 { 4 } else { 8 };
        let rows = if u == 1 { 1 } else { 2 };
        for r in 0..=rows - 1 {
            for i in 0..=bays / rows - 1 {
                art.push(S::rect(1.6 * G + i * 1.55 * G, 0.6 * G + r * 1.4 * G, 1.4 * G, 1.1 * G));
                art.push(S::dot(1.6 * G + i * 1.55 * G + 1.1 * G, 0.6 * G + r * 1.4 * G + 0.55 * G, 0.15));
            }
        }
        art.push(K::vents(8.0 * G, 0.6 * G, 2.6 * G, h - 1.2 * G, 9));
        art.push(K::leds(10.95 * G, 0.8 * G, 1, 0, 0.25));
        art.push(S::circle(10.95 * G, h - 0.9 * G, 0.4));
        return this.dev(#{ id: id, name: name, prefix: "SRV", value: `${u}U server`, w: w, h: h, keywords: kw, art: art, ports: ports });
}
{
    EP.rackServer("server_1u", "Rack Server 1U", 1, "rack server 1u pizza box host compute",
        [["eth0", "b", 2 * G], ["eth1", "b", 3 * G], ["ipmi", "b", 5 * G, #{ name: "IPMI / BMC" }], ["sfp1", "t", 8 * G], ["sfp2", "t", 9 * G],
            ["power", "r", 1 * G], ["power2", "r", 2 * G, "pwr"]]);
    EP.rackServer("server_2u", "Rack Server 2U", 2, "rack server 2u storage server host compute",
        [["eth0", "b", 2 * G], ["eth1", "b", 3 * G], ["eth2", "b", 4 * G], ["eth3", "b", 5 * G], ["ipmi", "b", 7 * G, #{ name: "IPMI / BMC" }],
            ["sfp1", "t", 8 * G], ["sfp2", "t", 9 * G], ["power", "r", 1 * G], ["power2", "r", 3 * G, "pwr"]]);
}

{ // blade chassis
    let w = 12 * G;
    let h = 8 * G;
    let art = [K::rackPanel(0, 0, w, h, 0.9)];
    for i in 0..=7 {
        let x = 1.4 * G + i * 1.15 * G;
        art.push(S::rect(x, 0.8 * G, 1.0 * G, 5.2 * G));
        art.push(S::dot(x + 0.5 * G, 1.3 * G, 0.18));
        art.push(S::line(x + 0.2 * G, 5.4 * G, x + 0.8 * G, 5.4 * G));
    }
    art.push(S::rect(1.4 * G, 6.4 * G, 9.2 * G, 1.0 * G));
    EP.dev(#{ id: "blade_chassis", name: "Blade Chassis", prefix: "SRV", value: "Blade", w: w, h: h,
        keywords: "blade server chassis enclosure compute hyperconverged hci", art: art,
        ports: [["sfp1", "b", 3 * G], ["sfp2", "b", 4 * G], ["sfp3", "b", 8 * G], ["sfp4", "b", 9 * G], ["mgmt", "b", 6 * G],
            ["power", "r", 2 * G], ["power2", "r", 4 * G, "pwr"]] });
}

{ // mainframe / hypervisor host shown as stacked VMs
    let w = 8 * G;
    let h = 8 * G;
    let art = [];
    for i in 0..=2 { art.push(S::rect(1 * G + i * 0.5 * G, 0.6 * G + i * 0.6 * G, 5 * G, 3 * G, "bg")) }
    art.push(S::text("VM", 4 * G, 3.3 * G, 1.4));
    art.push(S::rect(0.6 * G, 5.2 * G, 6.8 * G, 2.2 * G, "bg"));
    art.push(S::text("HYPERVISOR", 4 * G, 6.3 * G, 0.9));
    EP.dev(#{ id: "virtual_machine", name: "Virtualization Host", prefix: "SRV", value: "VM host", w: w, h: h, frame: false,
        body: [0.6 * G, 5.2 * G, 6.8 * G, 2.2 * G],
        keywords: "virtual machine vm hypervisor esxi kvm hyper-v virtualization host", art: art,
        ports: [["eth0", "b", 3 * G], ["eth1", "b", 5 * G]] });
}

{ // IP phone
    let w = 8 * G;
    let h = 7 * G;
    let art = [S::poly([0.8 * G, 6.6 * G, 1.4 * G, 1.6 * G, 7.2 * G, 1.6 * G, 7.6 * G, 6.6 * G], true, "bg"),
        S::path("bg", ["M", 0.6 * G, 1.4 * G], ["Q", 0.2 * G, 4 * G, 0.6 * G, 6.4 * G], ["L", 1.6 * G, 6.4 * G], ["Q", 1.2 * G, 4 * G, 1.6 * G, 1.4 * G], ["Z"]),
        S::rect(2.4 * G, 2.2 * G, 3.8 * G, 1.4 * G)];
    for r in 0..=2 {
        for c in 0..=2 { art.push(S::rect(2.8 * G + c * 1.1 * G, 4.0 * G + r * 0.8 * G, 0.7 * G, 0.5 * G)) }
    }
    EP.dev(#{ id: "ip_phone", name: "IP Phone", prefix: "TEL", value: "IP phone", w: w, h: h, frame: false,
        body: [0.8 * G, 1.6 * G, 6.8 * G, 5.0 * G],
        keywords: "ip phone voip sip telephone handset desk phone", art: art,
        ports: [["lan", "b", 3 * G, #{ name: "LAN (PoE)" }], ["pc", "b", 5 * G, #{ name: "PC" }]] });
}

{ // printer
    let w = 10 * G;
    let h = 8 * G;
    let art = [S::rect(2.4 * G, 0.4 * G, 5.2 * G, 2.2 * G, "bg"), S::rect(0.6 * G, 2.6 * G, 8.8 * G, 3.6 * G, "bg"),
        S::rect(2.0 * G, 6.2 * G, 6 * G, 1.4 * G, "bg"), S::line(2.6 * G, 6.8 * G, 7.4 * G, 6.8 * G), S::line(1.4 * G, 4.6 * G, 8.6 * G, 4.6 * G),
        S::rect(6.8 * G, 3.1 * G, 1.8 * G, 0.8 * G), S::circle(1.5 * G, 3.5 * G, 0.4)];
    EP.dev(#{ id: "printer", name: "Network Printer", prefix: "PRN", value: "Printer", w: w, h: h, frame: false,
        body: [0.6 * G, 2.6 * G, 8.8 * G, 3.6 * G],
        keywords: "printer mfp multifunction copier print server", art: art,
        ports: [["eth0", "r", 4 * G], ["usb", "l", 4 * G], ["wlan0", "t", 9 * G, "none", #{ edge: 2.6 * G }]] });
}

{ // IP cameras
    let w = 10 * G;
    let h = 6 * G;
    let art = [S::poly([1.4 * G, 1 * G, 7.8 * G, 1 * G, 8.8 * G, 1.8 * G, 8.8 * G, 3.4 * G, 1.4 * G, 3.4 * G], true, "bg"),
        S::rect(0.4 * G, 1.5 * G, 1.0 * G, 1.4 * G, "bg"), S::circle(0.9 * G, 2.2 * G, 0.4),
        S::line(5 * G, 3.4 * G, 5 * G, 4.6 * G), S::rect(3.8 * G, 4.6 * G, 2.4 * G, 0.8 * G, "bg"), S::line(5.6 * G, 1.6 * G, 7.4 * G, 1.6 * G),
        S::dot(7.9 * G, 2.6 * G, 0.25)];
    EP.dev(#{ id: "ip_camera", name: "IP Camera", prefix: "CAM", value: "Camera", w: w, h: h, frame: false,
        body: [3.8 * G, 4.6 * G, 2.4 * G, 0.8 * G],
        keywords: "ip camera cctv surveillance video bullet camera nvr", art: art, ports: [["eth0", "b", 5 * G, #{ name: "ETH (PoE)" }]] });
    let art2 = [S::rect(1 * G, 0.4 * G, 6 * G, 1.2 * G, "bg"), S::path("bg", ["M", 1.4 * G, 1.6 * G], ["A", 2.6 * G, false, false, 6.6 * G, 1.6 * G], ["Z"]),
        S::circle(4 * G, 3.0 * G, 1.0), S::dot(4 * G, 3.0 * G, 0.4)];
    EP.dev(#{ id: "ptz_camera", name: "PTZ / Dome Camera", prefix: "CAM", value: "Dome cam", w: 8 * G, h: 6 * G, frame: false,
        body: [1 * G, 0.4 * G, 6 * G, 1.2 * G],
        keywords: "ptz dome camera cctv surveillance pan tilt zoom", art: art2, ports: [["eth0", "t", 4 * G, #{ name: "ETH (PoE)" }]] });
}

{ // IoT device / sensor
    let w = 6 * G;
    let h = 7 * G;
    let art = [K::rrect(0.8 * G, 3 * G, 4.4 * G, 3.6 * G, 0.6, "bg"), S::rect(2 * G, 3.9 * G, 2 * G, 1.8 * G)];
    for i in 0..=2 {
        art.push(S::line(2.3 * G + i * 0.7 * G, 3.6 * G, 2.3 * G + i * 0.7 * G, 3.9 * G));
        art.push(S::line(2.3 * G + i * 0.7 * G, 5.7 * G, 2.3 * G + i * 0.7 * G, 6.0 * G));
    }
    art.push(K::wifi(3 * G, 2.6 * G, 0.5, 0.7, 3, 42));
    EP.dev(#{ id: "iot_device", name: "IoT Device / Sensor", prefix: "IOT", value: "IoT", w: w, h: h, frame: false,
        body: [0.8 * G, 3 * G, 4.4 * G, 3.6 * G],
        keywords: "iot device sensor node thing smart edge wireless zigbee lora", art: art,
        ports: [["eth0", "b", 3 * G], ["power", "l", 5 * G, #{ edge: 0.8 * G }]] });
}

{ // PLC (rack of modules)
    let w = 10 * G;
    let h = 6 * G;
    let art = [S::line(0, 0.8 * G, w, 0.8 * G), S::line(0, 5.2 * G, w, 5.2 * G)];
    let xs = [0.4, 2.2, 3.8, 5.4, 7.0, 8.6];
    art.push(S::rect(0.4 * G, 0.4 * G, 1.8 * G, 5.2 * G, "bg"));
    art.push(S::text("CPU", 1.3 * G, 1.4 * G, 0.8));
    art.push(K::leds(0.9 * G, 2.4 * G, 2, 1.2, 0.25));
    for i in 2..=6 {
        let x = xs[i - 1] * G;
        art.push(S::rect(x, 0.4 * G, 1.6 * G, 5.2 * G, "bg"));
        for r in 0..=4 { art.push(S::rect(x + 0.3 * G, 1.2 * G + r * 0.75 * G, 1.0 * G, 0.45 * G)) }
    }
    EP.dev(#{ id: "plc", name: "PLC", prefix: "PLC", value: "PLC", w: w, h: h, frame: false,
        body: [0.4 * G, 0.4 * G, 9.6 * G, 5.2 * G],
        keywords: "plc programmable logic controller automation ot industrial controller", art: art,
        ports: [["eth0", "b", 1 * G], ["eth1", "b", 2 * G], ["rs485", "t", 1 * G, "con", #{ name: "RS-485" }], ["power", "l", 3 * G]] });
}

{ // embedded board / SBC
    let w = 10 * G;
    let h = 6 * G;
    let art = [S::circle(0.9 * G, 0.9 * G, 0.4), S::circle(9.1 * G, 0.9 * G, 0.4), S::circle(0.9 * G, 5.1 * G, 0.4), S::circle(9.1 * G, 5.1 * G, 0.4),
        S::rect(3.6 * G, 1.8 * G, 2.6 * G, 2.6 * G), S::text("SoC", 4.9 * G, 3.1 * G, 0.9), S::rect(1.6 * G, 0.3 * G, 6.8 * G, 0.6 * G)];
    for i in 0..=12 { art.push(S::dot(1.9 * G + i * 0.52 * G, 0.6 * G, 0.12)) }
    EP.dev(#{ id: "sbc", name: "Embedded Board / SBC", prefix: "U", value: "SBC", w: w, h: h,
        keywords: "embedded board sbc single board computer raspberry pi microcontroller dev board", art: art,
        ports: [["eth0", "r", 2 * G], ["usb", "r", 4 * G], ["power", "l", 4 * G], ["console", "l", 2 * G, "con", #{ name: "UART" }]] });
}

{ // digital signage / display
    EP.dev(#{ id: "display", name: "Display / Signage", prefix: "DS", value: "Display", w: 10 * G, h: 8 * G, frame: false,
        body: [0.4 * G, 0.4 * G, 9.2 * G, 6 * G],
        keywords: "display digital signage tv screen monitor projector",
        art: [S::rect(0.4 * G, 0.4 * G, 9.2 * G, 6 * G, "bg"), S::rect(0.9 * G, 0.9 * G, 8.2 * G, 5 * G), S::line(5 * G, 6.4 * G, 5 * G, 7.4 * G),
            S::line(3.4 * G, 7.4 * G, 6.6 * G, 7.4 * G)],
        ports: [["eth0", "r", 3 * G], ["hdmi", "l", 3 * G, "usb", #{ name: "HDMI" }]] });
}

// =================================================================================================
let SR = C::category("switching", "Switching & Routing");

// parametric switches (generator "switch": n copper ports, sfp uplinks, poe, layer)
let switches = [
    ["switch_unmanaged_5", "Unmanaged Switch 5-port", 5, 0, false, 0, "unmanaged switch desktop dumb switch soho"],
    ["switch_8", "Switch 8-port", 8, 2, false, 2, "switch l2 layer 2 access managed"],
    ["switch_24", "Switch 24-port", 24, 4, false, 2, "switch l2 layer 2 access managed edge"],
    ["switch_48", "Switch 48-port", 48, 4, false, 2, "switch l2 layer 2 access managed edge"],
    ["switch_poe_8", "PoE Switch 8-port", 8, 2, true, 2, "poe switch power over ethernet 802.3at 802.3bt access"],
    ["switch_poe_24", "PoE Switch 24-port", 24, 4, true, 2, "poe switch power over ethernet access"],
    ["switch_poe_48", "PoE Switch 48-port", 48, 4, true, 2, "poe switch power over ethernet access"],
    ["switch_l3_24", "Layer 3 Switch 24-port", 24, 4, false, 3, "l3 layer 3 switch multilayer routing switch distribution"],
    ["switch_l3_48", "Layer 3 Switch 48-port", 48, 4, false, 3, "l3 layer 3 switch multilayer routing switch distribution"],
    ["switch_tor_48", "Top-of-Rack Switch 48+6", 0, 0, false, 3, "tor top of rack switch leaf data center 25g 100g spine"],
    ["switch_core", "Core / Spine Switch", 0, 0, false, 3, "core switch spine chassis backbone 100g 400g data center"],
];
for s in switches {
    let params = #{ n: s[2], sfp: s[3], poe: if s[4] { 1 } else { 0 }, layer: s[5] };
    let speed = "1G";
    if s[0] == "switch_tor_48" { params = #{ n: 0, sfp: 48, qsfp: 6, layer: 3 }; speed = "25G/100G" }
    if s[0] == "switch_core" { params = #{ n: 0, sfp: 0, qsfp: 16, layer: 3 }; speed = "100G" }
    let value = (if s[5] == 3 { "L3 " } else if s[5] == 2 { "L2 " } else { "" }) + (if s[4] { "PoE " } else { "" }) + "switch";
    SR.pdev(#{ id: s[0], name: s[1], prefix: "SW", value: value, generator: "switch", params: params, keywords: s[6],
        data: #{ Speed: speed }, label: "below" });
}

// routers (puck with 4 arrows)
fn router(id, name, value, kw, ports, caption, w, h, speed) {
    let w = w ?? 10 * G;
    let h = h ?? 7 * G;
    let cx = w / 2;
    let rx = w / 2 - 1.2 * G;
    let top = 1.4 * G;
    let bot = h - 1.6 * G;
    let ry = 1.6 * G;
    let art = [S::path("bg", ["M", cx - rx, top + ry], ["A", [rx, ry], false, true, cx + rx, top + ry], ["L", cx + rx, bot],
        ["A", [rx, ry], false, true, cx - rx, bot], ["Z"]),
        K::ellipse(cx, top + ry, rx, ry, ()), K::routerArrows(cx, top + ry, 2.1 * G)];
    let f = |x, y| [cx + (x - cx), top + ry + (y - top - ry) * (ry / (1.2 * G))];
    let arrows = art[2];
    for i in 0..arrows.len() { arrows[i] = S::map(S::join(arrows[i]), f) }
    art[2] = arrows;
    if C::truthy(caption) { art.push(S::text(caption, cx, (top + 2 * ry + bot) / 2 + 0.4, 1.0)) }
    // ports on the curved top / bottom sit on the ellipse
    for i in 0..ports.len() {
        let p = ports[i];
        if K::opt(p, "edge") == () && (p[1] == "b" || p[1] == "t") {
            let dx = (p[2] - cx) / rx;
            let k = ry * math::sqrt(math::max(0, 1 - dx * dx));
            let e = if p[1] == "b" { bot + k } else { top + ry - k };
            if type_of(p[-1]) == "map" { p[-1].edge = e } else { p.push(#{ edge: e }) }
            ports[i] = p;
        }
    }
    this.dev(#{ id: id, name: name, prefix: "R", value: value, keywords: kw, w: w, h: h, frame: false,
        body: [cx - rx, top, 2 * rx, bot + ry - top], art: art, ports: ports, data: #{ Speed: speed ?? "1G" } })
}
{
    SR.router("router", "Router", "Router", "router gateway layer 3 l3 routing", [
        ["wan", "l", 4 * G, #{ name: "WAN" }], ["lan1", "b", 3 * G], ["lan2", "b", 4 * G], ["lan3", "b", 6 * G], ["lan4", "b", 7 * G],
        ["console", "r", 4 * G], ["power", "b", 5 * G]], (), (), (), ());
    SR.router("router_edge", "Edge / Branch Router", "Edge router", "edge router branch cpe customer premises sd-wan", [
        ["wan1", "l", 3 * G, #{ name: "WAN1" }], ["wan2", "l", 5 * G, "sfp", #{ name: "WAN2 (SFP)" }], ["lan1", "b", 4 * G], ["lan2", "b", 6 * G],
        ["console", "r", 4 * G]], "EDGE", (), (), ());
    SR.router("router_core", "Core Router", "Core router", "core router backbone provider p pe bgp mpls carrier", [
        ["qsfp1", "l", 3 * G], ["qsfp2", "l", 5 * G], ["qsfp3", "r", 3 * G], ["qsfp4", "r", 5 * G], ["sfp1", "b", 3 * G], ["sfp2", "b", 5 * G],
        ["sfp3", "b", 7 * G], ["mgmt", "b", 9 * G], ["console", "b", 5 * G]], "CORE", 12 * G, 8 * G, "100G");
    SR.router("router_wireless", "Wireless Router", "Wi-Fi router", "wireless router wifi home soho cpe", [
        ["wan", "l", 4 * G, #{ name: "WAN" }], ["lan1", "b", 4 * G], ["lan2", "b", 6 * G], ["wlan0", "t", 5 * G, "none", #{ edge: 0 }]], (), (), (), ());
    let s = SR.symbols[-1];
    for it in S::join(K::whip(2.4 * G, 2.6 * G, 2.2 * G), K::whip(7.6 * G, 2.6 * G, 2.2 * G)) { s.graphics.insert(0, it) }
    for it in K::wifi(5 * G, 1.1 * G, 0.3, 0.5, 2, 45) { s.graphics.push(it) }
    SR.symbols[-1] = s;
}

// firewalls
fn fw(id, name, value, kw, caption, ports) {
        let w = 10 * G;
        let h = 7 * G;
        let art = [K::bricks(1 * G, 0.8 * G, 8 * G, 5.4 * G, 5, 4)];
        if C::truthy(caption) { art.push(S::rect(3.2 * G, 2.75 * G, 3.6 * G, 1.5 * G, "bg")); art.push(S::text(caption, 5 * G, 3.5 * G, 1.2)) }
        return this.dev(#{ id: id, name: name, prefix: "FW", value: value, keywords: kw, w: w, h: h, frame: false,
            body: [1 * G, 0.8 * G, 8 * G, 5.4 * G], art: art, ports: ports });
}
{
    SR.fw("firewall", "Firewall", "Firewall", "firewall fw packet filter security perimeter", (), [
        ["outside", "l", 3 * G, #{ name: "OUTSIDE" }], ["inside", "r", 3 * G, #{ name: "INSIDE" }], ["dmz", "b", 3 * G, #{ name: "DMZ" }],
        ["mgmt", "b", 7 * G], ["console", "t", 5 * G]]);
    SR.fw("ngfw", "Next-Gen Firewall", "NGFW", "ngfw next generation firewall utm application firewall ips security fw", "NGFW", [
        ["wan1", "l", 2 * G], ["wan2", "l", 4 * G], ["lan1", "r", 2 * G], ["lan2", "r", 4 * G], ["dmz", "b", 3 * G, #{ name: "DMZ" }],
        ["ha", "b", 5 * G, #{ name: "HA" }], ["mgmt", "b", 7 * G], ["console", "t", 5 * G]]);
    SR.fw("waf", "Web Application Firewall", "WAF", "waf web application firewall reverse proxy security", "WAF", [
        ["eth0", "l", 3 * G], ["eth1", "r", 3 * G], ["mgmt", "b", 5 * G]]);
}

// appliances on a 1U-style front panel with an icon
fn appliance(id, name, prefix, value, kw, icon, ports, w, h, data) {
        let w = w ?? 10 * G;
        let h = h ?? 5 * G;
        let art = [K::rrect(0.4, 0.4, w - 0.8, h - 0.8, 0.6, ())];
        for it in S::join(icon.call(w, h)) { art.push(it) }
        return this.dev(#{ id: id, name: name, prefix: prefix, value: value, keywords: kw, w: w, h: h, art: art, ports: ports, data: data });
}
{
    SR.appliance("load_balancer", "Load Balancer", "LB", "Load balancer", "load balancer lb adc application delivery controller slb reverse proxy",
        |w, h| {
            let cx = w / 2;
            let cy = h / 2;
            [S::line(2 * G, cy, 4 * G, cy), S::dot(4 * G, cy, 0.35), S::arrow(4 * G, cy, 7.4 * G, cy - 1.4 * G, 0.8), S::arrow(4 * G, cy, 7.6 * G, cy, 0.8),
                S::arrow(4 * G, cy, 7.4 * G, cy + 1.4 * G, 0.8)]
        }, [["vip", "l", 2 * G, #{ name: "VIP" }], ["pool1", "r", 1 * G], ["pool2", "r", 2 * G], ["pool3", "r", 3 * G], ["pool4", "r", 4 * G], ["mgmt", "b", 5 * G]], (), (), ());
    SR.appliance("gateway", "Gateway", "GW", "Gateway", "gateway protocol gateway border gateway nat",
        |w, h| {
            [S::rect(3.2 * G, 1 * G, 3.6 * G, 3 * G), S::line(5 * G, 1 * G, 5 * G, 4 * G), S::arrow(1.4 * G, 2 * G, 4.6 * G, 2 * G, 0.7),
                S::arrow(8.6 * G, 3 * G, 5.4 * G, 3 * G, 0.7)]
        }, [["wan", "l", 2 * G, #{ name: "WAN" }], ["lan", "r", 2 * G, #{ name: "LAN" }], ["console", "b", 5 * G]], (), (), ());
    SR.appliance("vpn_concentrator", "VPN Concentrator", "VPN", "VPN", "vpn concentrator ipsec ssl vpn remote access tunnel",
        |w, h| [K::lock(5 * G, 1.9 * G, 1.6 * G), S::line(1.2 * G, 3.2 * G, 3.6 * G, 3.2 * G), S::line(6.4 * G, 3.2 * G, 8.8 * G, 3.2 * G),
            S::line(1.2 * G, 1.6 * G, 3.6 * G, 1.6 * G), S::line(6.4 * G, 1.6 * G, 8.8 * G, 1.6 * G)],
        [["outside", "l", 2 * G, #{ name: "OUTSIDE" }], ["inside", "r", 2 * G, #{ name: "INSIDE" }], ["mgmt", "b", 5 * G]], (), (), ());
    SR.appliance("ids_ips", "IDS / IPS Sensor", "IPS", "IPS", "ids ips intrusion detection prevention sensor security tap monitor",
        |w, h| {
            [K::ellipse(5 * G, 2.5 * G, 2.6 * G, 1.4 * G, ()), S::circle(5 * G, 2.5 * G, 0.9 * G), S::dot(5 * G, 2.5 * G, 0.5)]
        }, [["eth0", "l", 2 * G], ["eth1", "r", 2 * G], ["mgmt", "b", 5 * G]], (), (), ());
    SR.appliance("proxy_server", "Proxy / Web Gateway", "PRX", "Proxy", "proxy server web gateway swg secure web gateway content filter",
        |w, h| [K::globe(3 * G, 2.5 * G, 1.4 * G), S::arrow(4.8 * G, 2.5 * G, 8.4 * G, 2.5 * G, 0.8), S::rect(6 * G, 1.5 * G, 1.4 * G, 2 * G)],
        [["eth0", "l", 2 * G], ["eth1", "r", 2 * G], ["mgmt", "b", 5 * G]], (), (), ());
    SR.appliance("wan_optimizer", "WAN Optimizer", "WOC", "WAN opt", "wan optimizer optimization accelerator riverbed compression",
        |w, h| [S::arrow(1.6 * G, 2.5 * G, 8.2 * G, 2.5 * G, 0.9), S::line(3 * G, 1.6 * G, 7 * G, 1.6 * G), S::line(3 * G, 3.4 * G, 7 * G, 3.4 * G),
            S::line(4 * G, 1.2 * G, 6 * G, 1.2 * G), S::line(4 * G, 3.8 * G, 6 * G, 3.8 * G)],
        [["wan", "l", 2 * G, #{ name: "WAN" }], ["lan", "r", 2 * G, #{ name: "LAN" }], ["mgmt", "b", 5 * G]], (), (), ());
    SR.appliance("sdwan_edge", "SD-WAN Edge", "SDW", "SD-WAN", "sd-wan sdwan edge appliance branch overlay",
        |w, h| [K::cloud(2.8 * G, 0.7 * G, 4.4 * G, 3 * G, ()), S::text("SD", 5 * G, 2.65 * G, 1.0)],
        [["wan1", "l", 1 * G], ["wan2", "l", 3 * G], ["lte", "t", 8 * G, "none", #{ name: "LTE" }], ["lan1", "r", 1 * G], ["lan2", "r", 3 * G], ["mgmt", "b", 5 * G]], (), (), ());
    SR.appliance("hub", "Hub / Repeater", "HUB", "Hub", "hub repeater shared ethernet legacy",
        |w, h| [S::line(1.5 * G, 2.5 * G, 8.5 * G, 2.5 * G), S::dot(5 * G, 2.5 * G, 0.4), S::text("HUB", 5 * G, 1.4 * G, 1.0)],
        [["port1", "b", 2 * G], ["port2", "b", 4 * G], ["port3", "b", 6 * G], ["port4", "b", 8 * G], ["uplink", "t", 5 * G, "rj"]], (), (), ());
    SR.appliance("modem", "Modem (DSL)", "MDM", "DSL modem", "modem dsl adsl vdsl broadband cpe",
        |w, h| [S::sine(2 * G, 8 * G, 2.6 * G, 0.9, 3), K::leds(3 * G, 4.0 * G, 5, 1.2, 0.22)],
        [["dsl", "l", 2 * G, "con", #{ name: "DSL (RJ11)" }], ["eth0", "r", 2 * G], ["power", "b", 5 * G]], (), (), ());
    SR.appliance("cable_modem", "Cable Modem", "MDM", "Cable modem", "cable modem docsis broadband hfc cpe",
        |w, h| [S::sine(2 * G, 8 * G, 2.2 * G, 0.9, 3), S::text("DOCSIS", 5 * G, 3.8 * G, 0.8)],
        [["coax", "l", 2 * G, "bnc", #{ name: "COAX (F)" }], ["eth0", "r", 2 * G], ["power", "b", 5 * G]], (), (), ());
    SR.appliance("ont", "Optical Network Terminal", "ONT", "ONT", "ont onu optical network terminal gpon xgs-pon ftth fiber cpe",
        |w, h| [S::text("ONT", 5 * G, 1.6 * G, 1.2), K::leds(3 * G, 3.4 * G, 5, 1.2, 0.22)],
        [["pon", "l", 2 * G, #{ name: "PON" }], ["lan1", "r", 1 * G], ["lan2", "r", 3 * G], ["power", "b", 5 * G]], (), (), ());
    SR.appliance("olt", "Optical Line Terminal", "OLT", "OLT", "olt optical line terminal gpon headend fiber access",
        |w, h| [S::text("OLT", 2.6 * G, 2.5 * G, 1.2)],
        [["pon1", "b", 5 * G], ["pon2", "b", 6 * G], ["pon3", "b", 7 * G], ["pon4", "b", 8 * G], ["uplink1", "l", 2 * G], ["uplink2", "l", 3 * G],
            ["mgmt", "t", 5 * G]], 10 * G, 5 * G, #{ Speed: "2.5G" });
}

// =================================================================================================
let WL = C::category("wireless", "Wireless");

{
    WL.dev(#{ id: "access_point", name: "Wireless Access Point", prefix: "AP", value: "AP", w: 8 * G, h: 6 * G, frame: false,
        body: [0.6 * G, 3.6 * G, 6.8 * G, 1.6 * G],
        keywords: "ap access point wifi wireless wlan 802.11 ceiling wap",
        art: [K::ellipse(4 * G, 4.4 * G, 3.4 * G, 0.8 * G, "bg"), K::wifi(4 * G, 3.2 * G, 0.5, 0.75, 3, 45), K::leds(2.2 * G, 4.4 * G, 3, 0.9, 0.2)],
        ports: [["eth0", "b", 4 * G, #{ name: "ETH (PoE)", edge: 5.2 * G }]], data: #{ Speed: "2.5G" } });
    WL.dev(#{ id: "access_point_outdoor", name: "Outdoor Access Point", prefix: "AP", value: "Outdoor AP", w: 6 * G, h: 8 * G, frame: false,
        body: [1.4 * G, 2.6 * G, 3.2 * G, 4.6 * G],
        keywords: "outdoor ap access point wifi wireless ip67 mesh",
        art: [K::rrect(1.4 * G, 2.6 * G, 3.2 * G, 4.6 * G, 0.5, "bg"), K::whip(2 * G, 2.6 * G, 2 * G), K::whip(4 * G, 2.6 * G, 2 * G),
            K::wifi(3 * G, 4.6 * G, 0.4, 0.6, 2, 45)],
        ports: [["eth0", "b", 3 * G, #{ name: "ETH (PoE)" }]] });
    WL.dev(#{ id: "wireless_controller", name: "Wireless LAN Controller", prefix: "WLC", value: "WLC", w: 10 * G, h: 5 * G,
        keywords: "wlc wireless lan controller wifi controller capwap",
        art: [K::wifi(2.4 * G, 3.6 * G, 0.5, 0.7, 3, 45), S::text("WLC", 6.4 * G, 2.5 * G, 1.4)],
        ports: [["sfp1", "b", 5 * G], ["sfp2", "b", 6 * G], ["eth0", "b", 8 * G, #{ name: "mgmt" }], ["console", "l", 2 * G], ["power", "r", 2 * G]] });
    WL.dev(#{ id: "wireless_bridge", name: "Point-to-Point Wireless Bridge", prefix: "WB", value: "PtP bridge", w: 6 * G, h: 8 * G, frame: false,
        body: [1 * G, 1 * G, 3 * G, 5 * G],
        keywords: "wireless bridge point to point ptp ptmp backhaul radio link",
        art: [S::rect(1 * G, 1 * G, 3 * G, 5 * G, "bg"), S::rect(1.5 * G, 1.5 * G, 2 * G, 4 * G), K::radiate(3.4 * G, 3.5 * G, 1.0 * G, 0.5 * G, 3, "r")],
        ports: [["eth0", "b", 2 * G, #{ name: "ETH (PoE)", edge: 6 * G }]] });
    WL.dev(#{ id: "mesh_node", name: "Mesh Wi-Fi Node", prefix: "AP", value: "Mesh", w: 6 * G, h: 7 * G, frame: false,
        body: [1.2 * G, 2.6 * G, 3.6 * G, 4 * G],
        keywords: "mesh wifi node satellite extender repeater wireless",
        art: [K::rrect(1.2 * G, 2.6 * G, 3.6 * G, 4 * G, 1.2, "bg"), K::wifi(3 * G, 2.2 * G, 0.4, 0.6, 2, 45), S::dot(3 * G, 5.6 * G, 0.25)],
        ports: [["eth0", "b", 3 * G]] });
}

// cellular base station: lattice mast with sector panels and a cabinet
fn mast(id, name, value, kw, caption, ports, h) {
        let h = h ?? 10 * G;
        let w = 8 * G;
        let cx = 4 * G;
        let top = 1.2 * G;
        let base = h - 1.0 * G;
        let art = [S::line(cx - 0.4 * G, top, cx - 1.4 * G, base), S::line(cx + 0.4 * G, top, cx + 1.4 * G, base)];
        let n = 4;
        for i in 0..=n - 1 {
            let y1 = top + (base - top) * i / n;
            let y2 = top + (base - top) * (i + 1) / n;
            let hw1 = 0.4 * G + (1.0 * G) * i / n;
            let hw2 = 0.4 * G + (1.0 * G) * (i + 1) / n;
            art.push(S::line(cx - hw1, y1, cx + hw2, y2));
            art.push(S::line(cx + hw1, y1, cx - hw2, y2));
            art.push(S::line(cx - hw2, y2, cx + hw2, y2));
        }
        art.push(S::rect(cx - 1.2 * G, top - 0.2 * G, 0.5 * G, 1.6 * G, "bg"));
        art.push(S::rect(cx + 0.7 * G, top - 0.2 * G, 0.5 * G, 1.6 * G, "bg"));
        for it in K::radiate(cx, top + 0.6 * G, 1.6 * G, 0.6 * G, 2, ()) { art.push(it) }
        art.push(S::line(cx - 2.6 * G, base, cx + 2.6 * G, base));
        if C::truthy(caption) {
            art.push(S::rect(cx + 1.6 * G, base - 2.2 * G, 2.2 * G, 2.2 * G, "bg"));
            art.push(S::text(caption, cx + 2.7 * G, base - 1.1 * G, 0.75));
        }
        return this.dev(#{ id: id, name: name, prefix: "BS", value: value, keywords: kw, w: w, h: h, frame: false,
            body: [cx - 2.6 * G, top, 5.2 * G, base - top], art: art, ports: ports });
}

{
    WL.mast("gnb", "5G Base Station (gNB)", "gNB", "gnb 5g nr base station cell site ran radio tower bts nodeb", "gNB",
        [["sfp1", "b", 6 * G, #{ name: "Fronthaul / backhaul", edge: 9 * G }], ["power", "b", 2 * G, #{ edge: 9 * G }]], ());
    WL.mast("enb", "4G Base Station (eNB)", "eNB", "enb lte 4g base station cell site ran radio tower bts", "eNB",
        [["sfp1", "b", 6 * G, #{ name: "Backhaul", edge: 9 * G }], ["power", "b", 2 * G, #{ edge: 9 * G }]], ());
    WL.mast("antenna_mast", "Antenna Mast / Tower", "Mast", "antenna mast tower lattice cell tower site", (),
        [["ant", "b", 4 * G, "none", #{ name: "Feeder", edge: 9 * G }]], ());
    WL.dev(#{ id: "small_cell", name: "Small Cell", prefix: "BS", value: "Small cell", w: 6 * G, h: 7 * G, frame: false,
        body: [1 * G, 2.4 * G, 4 * G, 4 * G],
        keywords: "small cell femtocell picocell 5g lte indoor radio",
        art: [K::rrect(1 * G, 2.4 * G, 4 * G, 4 * G, 0.5, "bg"), K::radiate(3 * G, 1.4 * G, 0.7 * G, 0.5 * G, 2, ()), S::text("5G", 3 * G, 4.4 * G, 1.2)],
        ports: [["eth0", "b", 3 * G, #{ name: "ETH (PoE)" }]] });
    // microwave link: dish on a pole
    WL.dev(#{ id: "microwave_link", name: "Microwave Link (dish)", prefix: "MW", value: "MW link", w: 6 * G, h: 8 * G, frame: false,
        body: [0.8 * G, 0.6 * G, 3 * G, 7.4 * G],
        keywords: "microwave link radio backhaul dish ptp e-band licensed",
        art: [S::path("bg", ["M", 2.6 * G, 0.6 * G], ["Q", 0.4 * G, 2.8 * G, 2.6 * G, 5.0 * G], ["Z"]), S::line(2.6 * G, 0.6 * G, 2.6 * G, 5 * G),
            S::line(2.0 * G, 2.8 * G, 4.6 * G, 2.8 * G), S::circle(4.8 * G, 2.8 * G, 0.3), S::line(2.6 * G, 2.8 * G, 3.2 * G, 2.8 * G),
            S::line(3.2 * G, 0.6 * G, 3.2 * G, 8 * G), S::rect(3.4 * G, 5.4 * G, 1.4 * G, 1.4 * G, "bg"), S::text("ODU", 4.1 * G, 7.2 * G, 0.6)],
        ports: [["eth0", "b", 4 * G, #{ edge: 6.8 * G, name: "IF / ETH" }]] });
    // satellite terminal (VSAT)
    WL.dev(#{ id: "satellite_terminal", name: "Satellite Terminal (VSAT)", prefix: "SAT", value: "VSAT", w: 8 * G, h: 8 * G, frame: false,
        body: [0.6 * G, 0.6 * G, 6.8 * G, 7 * G],
        keywords: "satellite terminal vsat dish starlink geo leo satcom ground station",
        art: [S::path("bg", ["M", 0.8 * G, 1.4 * G], ["Q", 1.4 * G, 5.8 * G, 6.4 * G, 4.6 * G], ["Z"]), S::line(3.0 * G, 3.6 * G, 5.6 * G, 1.4 * G),
            S::circle(5.8 * G, 1.2 * G, 0.4), S::line(3.6 * G, 4.4 * G, 3.6 * G, 7 * G), S::line(2 * G, 7 * G, 5.2 * G, 7 * G),
            S::rect(5.4 * G, 5.6 * G, 2 * G, 1.4 * G, "bg"), S::text("MODEM", 6.4 * G, 6.3 * G, 0.5)],
        ports: [["eth0", "b", 6 * G, #{ edge: 7 * G }]] });
    WL.dev(#{ id: "satellite", name: "Satellite", prefix: "SAT", value: "Satellite", w: 10 * G, h: 6 * G, frame: false,
        body: [3.8 * G, 2 * G, 2.4 * G, 2 * G],
        keywords: "satellite geo leo meo orbit space segment",
        art: [S::rect(3.8 * G, 2 * G, 2.4 * G, 2 * G, "bg"), S::rect(0.4 * G, 2.3 * G, 3 * G, 1.4 * G, "bg"), S::rect(6.6 * G, 2.3 * G, 3 * G, 1.4 * G, "bg"),
            S::line(3.4 * G, 3 * G, 3.8 * G, 3 * G), S::line(6.2 * G, 3 * G, 6.6 * G, 3 * G), S::line(1.4 * G, 2.3 * G, 1.4 * G, 3.7 * G),
            S::line(2.4 * G, 2.3 * G, 2.4 * G, 3.7 * G), S::line(7.6 * G, 2.3 * G, 7.6 * G, 3.7 * G), S::line(8.6 * G, 2.3 * G, 8.6 * G, 3.7 * G),
            S::path((), ["M", 4.2 * G, 4 * G], ["Q", 5 * G, 5.2 * G, 5.8 * G, 4 * G]), S::line(5 * G, 4.6 * G, 5 * G, 5.6 * G)],
        ports: [["air", "b", 5 * G, "none", #{ name: "Downlink", edge: 5.6 * G }]] });
    WL.dev(#{ id: "cellular_router", name: "Cellular Router (4G/5G)", prefix: "R", value: "5G router", w: 8 * G, h: 7 * G, frame: false,
        body: [0.6 * G, 3 * G, 6.8 * G, 3.6 * G],
        keywords: "cellular router 4g 5g lte modem mobile broadband failover m2m",
        art: [K::rrect(0.6 * G, 3 * G, 6.8 * G, 3.6 * G, 0.5, "bg"), K::whip(1.6 * G, 3 * G, 2.4 * G), K::whip(6.4 * G, 3 * G, 2.4 * G),
            S::text("5G", 4 * G, 4.4 * G, 1.2), K::leds(2.6 * G, 5.6 * G, 4, 1.0, 0.2)],
        ports: [["lan1", "b", 3 * G], ["lan2", "b", 5 * G], ["power", "l", 5 * G]] });
    WL.dev(#{ id: "lora_gateway", name: "LoRaWAN Gateway", prefix: "GW", value: "LoRa GW", w: 6 * G, h: 8 * G, frame: false,
        body: [1 * G, 3.4 * G, 4 * G, 4 * G],
        keywords: "lora lorawan gateway lpwan iot concentrator",
        art: [K::rrect(1 * G, 3.4 * G, 4 * G, 4 * G, 0.5, "bg"), K::whip(3 * G, 3.4 * G, 2.6 * G), K::radiate(3 * G, 1.2 * G, 0.6 * G, 0.5 * G, 2, ()),
            S::text("LoRa", 3 * G, 5.4 * G, 0.9)],
        ports: [["eth0", "b", 3 * G, #{ name: "ETH (PoE)", edge: 7.4 * G }]] });
    WL.dev(#{ id: "wifi_antenna", name: "Antenna (Wi-Fi / sector)", prefix: "ANT", value: "Antenna", w: 4 * G, h: 8 * G, frame: false,
        body: [1 * G, 0.6 * G, 2 * G, 5 * G],
        keywords: "antenna sector panel omni wifi external",
        art: [K::rrect(1 * G, 0.6 * G, 2 * G, 5 * G, 0.6, "bg"), S::line(2 * G, 5.6 * G, 2 * G, 7 * G), S::rect(1.5 * G, 7 * G, 1 * G, 0.5 * G, "bg")],
        ports: [["ant", "b", 2 * G, "n", #{ name: "RF", edge: 7.5 * G }]] });
}

// =================================================================================================
let INF = C::category("infrastructure", "Infrastructure");

for u in [12, 24, 42, 48] {
    INF.pdev(#{ id: "rack_" + u + "u", name: "Rack 19\" " + u + "U", prefix: "RK", value: u + "U rack", generator: "rack", params: #{ u: u },
        keywords: "rack 19 inch cabinet enclosure " + u + "u data center u positions", label: "below", data: #{ Ports: 0, Speed: "" } });
}
for n in [12, 24, 48] {
    INF.pdev(#{ id: "patch_panel_" + n, name: "Patch Panel " + n + "-port", prefix: "PP", value: n + "p patch", generator: "patch_panel",
        params: #{ n: n }, keywords: "patch panel rj45 copper cat6 cabling structured " + n, label: "below" });
}
for n in [12, 24] {
    INF.pdev(#{ id: "fiber_panel_" + n, name: "Fiber Patch Panel " + n + " LC", prefix: "FP", value: n + "F LC", generator: "fiber_panel",
        params: #{ n: n }, keywords: "fiber patch panel odf lc duplex optical distribution frame " + n, label: "below" });
}
INF.pdev(#{ id: "pdu_8", name: "PDU 8 outlets", prefix: "PDU", value: "PDU", generator: "pdu", params: #{ n: 8 },
    keywords: "pdu power distribution unit outlet strip rack metered switched", label: "below", data: #{ Ports: 0, Speed: "" } });
INF.pdev(#{ id: "pdu_16", name: "PDU 16 outlets", prefix: "PDU", value: "PDU", generator: "pdu", params: #{ n: 16 },
    keywords: "pdu power distribution unit outlet strip rack metered switched", label: "below", data: #{ Ports: 0, Speed: "" } });

{
    INF.dev(#{ id: "media_converter", name: "Media Converter", prefix: "MC", value: "Media conv.", w: 8 * G, h: 4 * G,
        keywords: "media converter copper fiber rj45 sfp ethernet extender",
        art: [S::arrow(2.4 * G, 1.6 * G, 5.6 * G, 1.6 * G, 0.7), S::arrow(5.6 * G, 2.4 * G, 2.4 * G, 2.4 * G, 0.7)],
        ports: [["eth0", "l", 2 * G], ["sfp1", "r", 2 * G], ["power", "b", 4 * G]] });
    INF.dev(#{ id: "sfp_module", name: "SFP Transceiver", prefix: "XCVR", value: "SFP+", w: 8 * G, h: 2 * G, frame: false,
        body: [0, 0.3 * G, 7.2 * G, 1.4 * G],
        keywords: "sfp sfp+ sfp28 transceiver optic module gbic 10g 25g",
        art: [S::rect(0, 0.3 * G, 5.2 * G, 1.4 * G, "bg"), S::rect(5.2 * G, 0.15 * G, 2 * G, 1.7 * G, "bg"), S::line(0.6 * G, 0.6 * G, 4.6 * G, 0.6 * G),
            S::circle(6.0 * G, 1 * G, 0.35), S::circle(6.6 * G, 1 * G, 0.35), S::path((), ["M", 7.2 * G, 0.15 * G], ["L", 7.8 * G, 0.15 * G], ["L", 7.8 * G, 1.85 * G], ["L", 7.2 * G, 1.85 * G])],
        ports: [["host", "l", 1 * G, "none", #{ name: "Host (edge connector)" }], ["lc", "r", 1 * G, "none", #{ name: "LC duplex" }]], data: #{ Speed: "10G" } });
    INF.dev(#{ id: "qsfp_module", name: "QSFP Transceiver", prefix: "XCVR", value: "QSFP28", w: 8 * G, h: 2 * G, frame: false,
        body: [0, 0.2 * G, 7.2 * G, 1.6 * G],
        keywords: "qsfp qsfp28 qsfp-dd osfp transceiver optic module 40g 100g 400g",
        art: [S::rect(0, 0.2 * G, 5 * G, 1.6 * G, "bg"), S::rect(5 * G, 0.05 * G, 2.2 * G, 1.9 * G, "bg"), S::rect(5.4 * G, 0.5 * G, 1.4 * G, 1 * G),
            S::line(0.6 * G, 0.6 * G, 4.4 * G, 0.6 * G), S::line(0.6 * G, 1.4 * G, 4.4 * G, 1.4 * G), S::path((), ["M", 7.2 * G, 0.3 * G], ["L", 8 * G, 1 * G], ["L", 7.2 * G, 1.7 * G])],
        ports: [["host", "l", 1 * G, "none", #{ name: "Host (edge connector)" }], ["mpo", "r", 1 * G, "none", #{ name: "MPO / LC" }]], data: #{ Speed: "100G" } });
    INF.dev(#{ id: "poe_injector", name: "PoE Injector", prefix: "PI", value: "PoE inj.", w: 8 * G, h: 4 * G,
        keywords: "poe injector midspan power over ethernet",
        art: [K::bolt(4 * G, 2 * G, 2.4 * G, ())],
        ports: [["data", "l", 2 * G, #{ name: "DATA IN" }], ["poe", "r", 2 * G, #{ name: "DATA+PWR OUT" }], ["power", "b", 4 * G]] });
    INF.dev(#{ id: "ups", name: "UPS", prefix: "UPS", value: "UPS", w: 8 * G, h: 10 * G,
        keywords: "ups uninterruptible power supply battery backup",
        art: [S::rect(1 * G, 1 * G, 6 * G, 2.4 * G), S::text("UPS", 4 * G, 2.2 * G, 1.4), K::bolt(4 * G, 5 * G, 2.6 * G, ()),
            S::rect(2.2 * G, 7 * G, 3.6 * G, 1.6 * G), S::rect(5.8 * G, 7.5 * G, 0.4 * G, 0.6 * G, "solid"), S::line(2.8 * G, 7.8 * G, 3.6 * G, 7.8 * G),
            S::line(4.4 * G, 7.8 * G, 5.2 * G, 7.8 * G), S::line(4.8 * G, 7.4 * G, 4.8 * G, 8.2 * G)],
        ports: [["ac_in", "l", 3 * G, "pwr", #{ name: "AC IN", type: "power_in" }], ["ac_out1", "r", 3 * G, "pwr", #{ name: "AC OUT 1", type: "power_out" }],
            ["ac_out2", "r", 5 * G, "pwr", #{ name: "AC OUT 2", type: "power_out" }], ["mgmt", "b", 4 * G, "rj", #{ name: "NMC" }]], data: #{ Ports: 1, Speed: "" } });
    INF.dev(#{ id: "kvm_switch", name: "KVM Switch", prefix: "KVM", value: "KVM", w: 10 * G, h: 4 * G,
        keywords: "kvm switch keyboard video mouse console ip kvm",
        art: [K::rackPanel(0, 0, 10 * G, 4 * G, 0.9), S::rect(1.6 * G, 0.8 * G, 2.4 * G, 1.6 * G), S::rect(1.4 * G, 2.7 * G, 2.8 * G, 0.6 * G), S::text("KVM", 6.6 * G, 2 * G, 1.3)],
        ports: [["srv1", "b", 4 * G, "usb", #{ name: "Server 1" }], ["srv2", "b", 5 * G, "usb", #{ name: "Server 2" }], ["srv3", "b", 6 * G, "usb", #{ name: "Server 3" }],
            ["srv4", "b", 7 * G, "usb", #{ name: "Server 4" }], ["console", "t", 3 * G, "usb", #{ name: "Local console" }], ["eth0", "t", 7 * G]] });
    INF.dev(#{ id: "console_server", name: "Console Server", prefix: "CS", value: "Console srv", w: 10 * G, h: 4 * G,
        keywords: "console server terminal server out of band oob serial",
        art: [K::rackPanel(0, 0, 10 * G, 4 * G, 0.9), S::text("OOB", 2.6 * G, 2 * G, 1.2)],
        ports: [["serial1", "b", 5 * G, #{ name: "Serial 1" }], ["serial2", "b", 6 * G, #{ name: "Serial 2" }], ["serial3", "b", 7 * G, #{ name: "Serial 3" }],
            ["serial4", "b", 8 * G, #{ name: "Serial 4" }], ["eth0", "t", 6 * G], ["lte", "t", 8 * G, "none", #{ name: "LTE" }]] });
    let nasArt = [];
    for i in 0..=3 {
        nasArt.push(S::rect(0.8 * G + i * 1.65 * G, 0.8 * G, 1.4 * G, 5.2 * G));
        nasArt.push(S::dot(0.8 * G + i * 1.65 * G + 0.7 * G, 1.4 * G, 0.2));
        nasArt.push(S::line(1.0 * G + i * 1.65 * G, 5.4 * G, 2.0 * G + i * 1.65 * G, 5.4 * G));
    }
    nasArt.push(S::text("NAS", 4 * G, 7 * G, 1.0));
    INF.dev(#{ id: "nas", name: "NAS Storage", prefix: "NAS", value: "NAS", w: 8 * G, h: 8 * G,
        keywords: "nas network attached storage file server nfs smb disk",
        art: nasArt,
        ports: [["eth0", "b", 2 * G], ["eth1", "b", 3 * G], ["power", "b", 6 * G]], data: #{ Speed: "10G" } });
    INF.dev(#{ id: "san_storage", name: "SAN Storage Array", prefix: "SAN", value: "SAN", w: 10 * G, h: 8 * G, frame: false,
        body: [0.4 * G, 0.4 * G, 9.2 * G, 7.2 * G],
        keywords: "san storage area network array fibre channel fc iscsi block storage disk",
        art: [S::rect(0.4 * G, 0.4 * G, 9.2 * G, 7.2 * G, "bg"), K::cylinder(1.2 * G, 1 * G, 2.2 * G, 3 * G, ()), K::cylinder(3.9 * G, 1 * G, 2.2 * G, 3 * G, ()),
            K::cylinder(6.6 * G, 1 * G, 2.2 * G, 3 * G, ()), S::text("SAN", 5 * G, 5.6 * G, 1.3)],
        ports: [["fc1", "b", 2 * G, "sfp", #{ name: "FC1" }], ["fc2", "b", 3 * G, "sfp", #{ name: "FC2" }], ["fc3", "b", 7 * G, "sfp", #{ name: "FC3" }],
            ["fc4", "b", 8 * G, "sfp", #{ name: "FC4" }], ["mgmt", "b", 5 * G]], data: #{ Speed: "32G FC" } });
    INF.dev(#{ id: "database", name: "Database Server", prefix: "DB", value: "DB", w: 6 * G, h: 8 * G, frame: false,
        body: [0.8 * G, 0.6 * G, 4.4 * G, 6.8 * G],
        keywords: "database db sql server data store",
        art: [K::cylinder(0.8 * G, 0.6 * G, 4.4 * G, 6.8 * G, ()), S::path((), ["M", 0.8 * G, 3 * G], ["A", [2.2 * G, 0.66 * G], false, false, 5.2 * G, 3 * G]),
            S::path((), ["M", 0.8 * G, 4.6 * G], ["A", [2.2 * G, 0.66 * G], false, false, 5.2 * G, 4.6 * G])],
        ports: [["eth0", "b", 3 * G, #{ edge: 7.4 * G }]] });
}

// clouds
fn cloud(id, name, value, kw, caption, inner) {
        let w = 12 * G;
        let h = 8 * G;
        let art = [K::cloud(0.6 * G, 0.4 * G, 10.8 * G, 7.4 * G, "bg")];
        if C::truthy(caption) { art.push(S::text(caption, 6 * G, 4.6 * G, 1.6)) }
        for it in S::join(inner ?? []) { art.push(it) }
        return this.dev(#{ id: id, name: name, prefix: "", value: value, keywords: kw, w: w, h: h, frame: false,
            body: [1.2 * G, 1.2 * G, 9.6 * G, 6.0 * G], art: art,
            ports: [["n", "t", 6 * G, "none", #{ name: "N", edge: 1.4 * G }], ["e", "r", 5 * G, "none", #{ name: "E", edge: 11.2 * G }],
                ["s", "b", 6 * G, "none", #{ name: "S", edge: 6.8 * G }], ["w", "l", 5 * G, "none", #{ name: "W", edge: 1.3 * G }]],
            data: #{ Ports: 4, Speed: "" } });
}

{
    INF.cloud("cloud", "Cloud", "Cloud", "cloud generic network", (), ());
    INF.cloud("internet", "Internet", "Internet", "internet www web public network isp", (), K::globe(6 * G, 4.4 * G, 1.6 * G));
    INF.cloud("wan_cloud", "WAN Cloud", "WAN", "wan wide area network cloud carrier", "WAN", ());
    INF.cloud("mpls_cloud", "MPLS Cloud", "MPLS", "mpls cloud provider vpn carrier l3vpn", "MPLS", ());
    INF.cloud("public_cloud", "Public Cloud (IaaS)", "IaaS", "public cloud iaas aws azure gcp vpc saas", "IaaS", ());
    INF.cloud("private_cloud", "Private Cloud", "Private cloud", "private cloud on premise datacenter", (), K::lock(6 * G, 3.8 * G, 1.6 * G));
}

// =================================================================================================
let IND = C::category("industrial", "Industrial & Timing");

for n in [5, 8] {
    IND.pdev(#{ id: "industrial_switch_" + n, name: "Industrial Ethernet Switch " + n + "-port", prefix: "SW", value: "Ind. switch",
        generator: "din_switch", params: #{ n: n, sfp: if n == 8 { 2 } else { 0 } },
        keywords: "industrial ethernet switch din rail hardened ot profinet ethernet/ip " + n, label: "right" });
}
fn din(id, name, prefix, value, kw, caption, ports, art, h) {
        let w = 6 * G;
        let h = h ?? 10 * G;
        let a = [S::rect(0.4 * G, 0, 5.2 * G, h, "bg"), S::rect(0, 3 * G, 0.4 * G, h - 6 * G, "bg"), S::text(caption, 3 * G, 1.4 * G, 0.95),
            K::leds(1.4 * G, 2.6 * G, 4, 0.9, 0.2)];
        for it in S::join(art ?? []) { a.push(it) }
        return this.dev(#{ id: id, name: name, prefix: prefix, value: value, keywords: kw, w: w, h: h, frame: false,
            body: [0.4 * G, 0, 5.2 * G, h], art: a, ports: ports, label: "right" });
}
{
    let rio = [];
    for i in 0..=5 { rio.push(S::rect(1.2 * G, 4 * G + i * 0.8 * G, 3.6 * G, 0.5 * G)) }
    IND.din("fieldbus_gateway", "Fieldbus Gateway", "GW", "Fieldbus GW", "fieldbus gateway profibus profinet modbus ethercat canopen protocol converter ot",
        "FB/ETH", [["eth0", "b", 2 * G], ["eth1", "b", 4 * G], ["fieldbus", "t", 3 * G, "con", #{ name: "PROFIBUS / RS-485" }], ["power", "r", 5 * G]],
        [S::arrow(1.6 * G, 5.2 * G, 4.4 * G, 5.2 * G, 0.6), S::arrow(4.4 * G, 6.2 * G, 1.6 * G, 6.2 * G, 0.6)], ());
    IND.din("serial_device_server", "Serial Device Server", "GW", "Serial srv", "serial device server rs-232 rs-485 to ethernet converter modbus gateway",
        "SER/ETH", [["eth0", "b", 3 * G], ["serial1", "t", 2 * G, #{ name: "RS-232" }], ["serial2", "t", 4 * G, #{ name: "RS-485" }], ["power", "r", 5 * G]],
        [S::text("RS485", 3 * G, 5.4 * G, 0.75), S::arrow(3 * G, 6.2 * G, 3 * G, 7.6 * G, 0.6)], ());
    IND.din("protocol_converter", "Modbus Gateway", "GW", "Modbus GW", "modbus gateway tcp rtu protocol converter industrial",
        "MODBUS", [["eth0", "b", 3 * G], ["rs485", "t", 3 * G, "con", #{ name: "RTU" }], ["power", "r", 5 * G]],
        [S::text("TCP", 3 * G, 7.2 * G, 0.8), S::text("RTU", 3 * G, 4.8 * G, 0.8), S::arrow(3 * G, 5.4 * G, 3 * G, 6.6 * G, 0.6)], ());
    IND.din("remote_io", "Remote I/O Station", "IO", "Remote I/O", "remote io i/o station distributed io profinet ethercat coupler",
        "I/O", [["eth0", "b", 2 * G], ["eth1", "b", 4 * G], ["power", "r", 5 * G]],
        rio, ());
}
// timing
fn timebox(id, name, prefix, value, kw, caption, ports, gps, extra) {
        let w = 10 * G;
        let h = 6 * G;
        let art = [K::rackPanel(0, 2 * G, w, 4 * G, 0.9), K::clock(3 * G, 4 * G, 1.4 * G, ()), S::text(caption, 7 * G, 4 * G, 1.0)];
        if C::truthy(gps) {
            art.push(S::path("bg", ["M", 8.2 * G, 1.2 * G], ["A", 0.8 * G, false, true, 9.8 * G, 1.2 * G], ["Z"]));
            art.push(S::line(9 * G, 1.2 * G, 9 * G, 2 * G));
        }
        for it in S::join(extra ?? []) { art.push(it) }
        return this.dev(#{ id: id, name: name, prefix: prefix, value: value, keywords: kw, w: w, h: h, frame: false,
            body: [0, 2 * G, w, 4 * G], art: art, ports: ports });
}
{
    IND.timebox("ptp_grandmaster", "GPS / PTP Grandmaster", "TS", "PTP GM", "gps ptp grandmaster ieee 1588 gnss timing clock gm boundary clock",
        "PTP GM", [["ant", "t", 9 * G, "none", #{ name: "GNSS ANT", edge: 0.4 * G }], ["eth0", "b", 6 * G, #{ name: "PTP" }], ["eth1", "b", 7 * G],
            ["pps", "b", 8 * G, "bnc", #{ name: "1PPS OUT" }], ["ref10m", "b", 9 * G, "bnc", #{ name: "10 MHz OUT" }], ["power", "l", 4 * G]], true, ());
    IND.timebox("time_server", "NTP Time Server", "TS", "NTP", "ntp time server stratum 1 clock sync",
        "NTP", [["ant", "t", 9 * G, "none", #{ name: "GNSS ANT", edge: 0.4 * G }], ["eth0", "b", 6 * G], ["eth1", "b", 7 * G], ["power", "l", 4 * G]], true, ());
    IND.timebox("ptp_boundary_clock", "PTP Boundary / Transparent Clock", "TS", "PTP BC", "ptp boundary clock transparent clock ieee 1588 timing switch",
        "PTP BC", [["eth0", "b", 5 * G, #{ name: "slave" }], ["eth1", "b", 6 * G, #{ name: "master" }], ["eth2", "b", 7 * G, #{ name: "master" }], ["eth3", "b", 8 * G, #{ name: "master" }]], false, ());
    IND.dev(#{ id: "gnss_antenna", name: "GNSS Antenna", prefix: "ANT", value: "GNSS", w: 4 * G, h: 5 * G, frame: false,
        body: [0.6 * G, 0.6 * G, 2.8 * G, 2.6 * G],
        keywords: "gnss gps antenna timing roof mushroom",
        art: [S::path("bg", ["M", 0.6 * G, 2.2 * G], ["A", 1.4 * G, false, true, 3.4 * G, 2.2 * G], ["Z"]), S::rect(1.6 * G, 2.2 * G, 0.8 * G, 1 * G, "bg"),
            S::line(2 * G, 3.2 * G, 2 * G, 4.4 * G)],
        ports: [["rf", "b", 2 * G, "n", #{ name: "RF (N)", edge: 4.4 * G }]], data: #{ Ports: 1, Speed: "" } });
}

// =================================================================================================
let LNK = C::category("links", "Ports, Links & Annotations");

fn port(id, name, kw, glyph, caption, num, w) {
        let w = w ?? 4 * G;
        let h = 4 * G;
        let art = [K::rrect(0.5 * G, 0.5 * G, w - 1 * G, 3 * G, 0.5, "bg"), S::text(caption, w / 2, 3 * G, 0.8)];
        let cx = w / 2;
        for it in S::join(glyph.call(cx, 1.7 * G)) { art.push(it) }
        return this.dev(#{ id: id, name: name, prefix: "", value: caption, keywords: kw, w: w, h: h, frame: false,
            body: [0.5 * G, 0.5 * G, w - 1 * G, 3 * G], art: art,
            ports: [[num, "l", 2 * G, "none"], [num + "_b", "r", 2 * G, "none", #{ name: num }]], label: "none" });
}

// tags / labels
fn tag(id, name, kw, caption, w, value) {
        let h = 2 * G;
        let art = [S::poly([1.0 * G, 0.2 * G, w - 0.6 * G, 0.2 * G, w - 0.6 * G, 1.8 * G, 1.0 * G, 1.8 * G, 0.4 * G, 1 * G], true, "bg"),
            S::circle(1.1 * G, 1 * G, 0.3), S::text(caption, (w + 0.8 * G) / 2, 1 * G, 1.0)];
        return this.dev(#{ id: id, name: name, prefix: "", value: value ?? caption, keywords: kw, w: w, h: h, frame: false,
            body: [0.4 * G, 0.2 * G, w - 1 * G, 1.6 * G], art: art,
            ports: [["a", "l", 1 * G, "none", #{ name: "A", edge: 0.4 * G }], ["b", "r", 1 * G, "none", #{ name: "B", edge: w - 0.6 * G }]], label: "none",
            data: #{ Ports: 0, Speed: "" } });
}

fn label(id, name, kw, caption, w) {
        let h = 3 * G;
        return this.dev(#{ id: id, name: name, prefix: "", value: caption, keywords: kw, w: w, h: h, frame: false,
            body: [0.3 * G, 0.5 * G, w - 0.6 * G, 2 * G],
            art: [K::rrect(0.3 * G, 0.5 * G, w - 0.6 * G, 2 * G, 0.8, "bg"), S::text(caption, w / 2, 1.5 * G, 1.0)],
            ports: [["n", "t", w / 2, "none", #{ name: "N", edge: 0.5 * G }], ["s", "b", w / 2, "none", #{ name: "S", edge: 2.5 * G }],
                ["w", "l", 1.5 * G - 0.5 * G, "none", #{ name: "W", edge: 0.3 * G }], ["e", "r", 1 * G, "none", #{ name: "E", edge: w - 0.3 * G }]],
            label: "none", data: #{ Ports: 0, Speed: "" } });
}

{
    LNK.port("ethernet_port", "Ethernet Port (RJ45)", "ethernet port rj45 jack copper socket wall outlet", |cx, cy| {
        [S::poly([cx - 1.6, cy + 1.2, cx - 1.6, cy - 0.8, cx - 0.8, cy - 0.8, cx - 0.8, cy - 1.3, cx + 0.8, cy - 1.3, cx + 0.8, cy - 0.8, cx + 1.6, cy - 0.8,
            cx + 1.6, cy + 1.2], true), S::line(cx - 1.0, cy + 1.2, cx - 1.0, cy + 0.6), S::line(cx - 0.4, cy + 1.2, cx - 0.4, cy + 0.6),
            S::line(cx + 0.2, cy + 1.2, cx + 0.2, cy + 0.6), S::line(cx + 0.8, cy + 1.2, cx + 0.8, cy + 0.6)]
    }, "RJ45", "eth", ());
    LNK.port("fiber_port", "Fiber Port (LC duplex)", "fiber port lc duplex optical socket", |cx, cy| {
        [S::rect(cx - 1.8, cy - 1.0, 3.6, 2.0), S::circle(cx - 0.8, cy, 0.55), S::circle(cx + 0.8, cy, 0.55), S::dot(cx - 0.8, cy, 0.15), S::dot(cx + 0.8, cy, 0.15)]
    }, "LC", "fiber", ());
    LNK.port("serial_port", "Serial Port (DB9)", "serial port db9 rs-232 com console", |cx, cy| {
        let t = [S::poly([cx - 1.9, cy - 1.0, cx + 1.9, cy - 1.0, cx + 1.4, cy + 1.0, cx - 1.4, cy + 1.0], true)];
        for i in 0..=4 { t.push(S::dot(cx - 1.2 + i * 0.6, cy - 0.4, 0.13)) }
        for i in 0..=3 { t.push(S::dot(cx - 0.9 + i * 0.6, cy + 0.4, 0.13)) }
        t
    }, "DB9", "serial", ());
    LNK.port("console_port", "Console Port (RJ45)", "console port rollover rj45 management serial", |cx, cy| {
        [S::rect(cx - 1.4, cy - 1.0, 2.8, 2.0), S::text(">_", cx, cy, 1.0)]
    }, "CONSOLE", "console", 6 * G);
    LNK.port("usb_port", "USB Port", "usb port type a type c socket", |cx, cy| {
        [S::rect(cx - 1.4, cy - 0.6, 2.8, 1.2), S::rect(cx - 1.0, cy - 0.6, 2.0, 0.5, "solid")]
    }, "USB", "usb", ());
    LNK.port("coax_port", "Coax Port (F / BNC)", "coax port f connector bnc catv", |cx, cy| {
        [S::circle(cx, cy, 1.1), S::circle(cx, cy, 0.6), S::dot(cx, cy, 0.18)]
    }, "COAX", "coax", ());
}
{
    LNK.tag("vlan_tag", "VLAN Tag", "vlan tag 802.1q label segment", "VLAN 10", 6 * G, "VLAN 10");
    LNK.tag("trunk_tag", "Trunk Tag", "trunk tag 802.1q tagged vlans allowed", "TRUNK", 6 * G, ());
    LNK.tag("lag_tag", "LAG / Port-Channel Tag", "lag lacp port channel bond etherchannel 802.3ad link aggregation", "LAG", 5 * G, ());
    LNK.tag("speed_tag", "Link Speed Tag", "link speed 1g 10g 25g 100g bandwidth label", "10G", 4 * G, ());
    LNK.label("subnet_label", "Subnet Label", "subnet label cidr network address prefix ip range", "10.0.0.0/24", 10 * G);
    LNK.label("ip_label", "IP Address Label", "ip address label host address", "192.168.1.1", 10 * G);
    LNK.label("zone_label", "Security Zone Label", "security zone label dmz trust untrust segment", "DMZ", 6 * G);
    // link pieces
    LNK.dev(#{ id: "wireless_link", name: "Wireless Link", prefix: "", value: "", w: 8 * G, h: 2 * G, frame: false, body: [0, 0, 8 * G, 2 * G],
        keywords: "wireless link radio lightning zigzag rf link",
        art: [S::poly([0, 1 * G, 2.6 * G, 1 * G, 3.6 * G, 0.2 * G, 4.4 * G, 1.8 * G, 5.4 * G, 1 * G, 8 * G, 1 * G])],
        ports: [["a", "l", 1 * G, "none", #{ name: "A" }], ["b", "r", 1 * G, "none", #{ name: "B" }]], label: "none", data: #{ Ports: 2, Speed: "" } });
    LNK.dev(#{ id: "fiber_link", name: "Fiber Link (spool)", prefix: "", value: "", w: 8 * G, h: 4 * G, frame: false, body: [0, 0, 8 * G, 4 * G],
        keywords: "fiber link optical cable spool dark fiber singlemode multimode",
        art: [S::line(0, 2 * G, 2.6 * G, 2 * G), S::line(5.4 * G, 2 * G, 8 * G, 2 * G), S::circle(4 * G, 2 * G, 1.4 * G, "bg"), S::circle(4 * G, 2 * G, 0.9 * G),
            S::circle(4 * G, 2 * G, 0.4 * G)],
        ports: [["a", "l", 2 * G, "none", #{ name: "A" }], ["b", "r", 2 * G, "none", #{ name: "B" }]], label: "none", data: #{ Ports: 2, Speed: "" } });
    LNK.dev(#{ id: "ethernet_cable", name: "Ethernet Cable", prefix: "", value: "", w: 10 * G, h: 2 * G, frame: false, body: [0, 0, 10 * G, 2 * G],
        keywords: "ethernet cable patch cord cat6 utp copper link",
        art: [S::rect(0, 0.5 * G, 1.6 * G, 1 * G, "bg"), S::rect(8.4 * G, 0.5 * G, 1.6 * G, 1 * G, "bg"), S::line(1.6 * G, 1 * G, 8.4 * G, 1 * G),
            S::rect(0.2 * G, 0.65 * G, 0.6 * G, 0.7 * G), S::rect(9.2 * G, 0.65 * G, 0.6 * G, 0.7 * G)],
        ports: [["a", "l", 1 * G, "none", #{ name: "A" }], ["b", "r", 1 * G, "none", #{ name: "B" }]], label: "none", data: #{ Ports: 2, Speed: "1G" } });
}

#{ id: "network", name: "Network Equipment", order: 40, categories: [EP, SR, WL, INF, IND, LNK] }
