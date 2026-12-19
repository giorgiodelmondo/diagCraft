// timeline.rhai — built-in timeline and roadmap shapes: axes, milestones, events, spans and phases.
//
// Every symbol is a master (see shapes.rhai): ordinary diagram shapes that resize, take text, follow
// the format bar and glue connectors. Markers keep their aspect ratio and carry their label below or
// above them; bars and phases stretch along the time axis.

import "shapes" as D;

fn add(t) {
    this.symbols.push(D::symbol(t));
}

fn one(id, name, keywords, description, s) {
    #{ id: id, name: name, keywords: keywords, description: description, shapes: [s] }
}

// An axis `w` long with `n` intervals: a bar 3 mm high and ticks below it.
fn axis(w, n, o) {
    let ticks = [];
    for i in 0..=n {
        let x = w * i / n;
        ticks.push(D::M(x, 3));
        ticks.push(D::L(x, 5));
    }
    D::path(0, 0, w, 5, [D::sec(D::box_rows(0, 0, "R", 3)), D::open(ticks)], o)
}

// `s` with white text (on dark fills).
fn white(s) {
    s.cells.CharColor = "#ffffff";
    s
}

let AX = #{ id: "axes", name: "Axes", symbols: [] };

AX.add(one("timeline", "Timeline", "timeline axis time line bar horizontal roadmap",
    "The time axis: a bar with ticks", axis(160.0, 8, #{ fill: "#1f2329" })));
AX.add(#{ id: "year_months", name: "Year in Months", keywords: "timeline year months axis calendar jan dec scale labels",
    description: "A year in twelve labelled months", shapes: [D::group(year_items())] });
AX.add(one("today", "Today Marker", "timeline today now current date marker dashed vertical line",
    "Marks the present on the axis", D::path(0, 0, 4, 40, [
        D::open([D::M(2, 4), D::L(2, "B")]),
        D::sec(D::poly_rows([0, 0, 4, 0, 2, 3])),
    ], #{ dash: 2, fill: "#c00000", line: "#c00000", label: [2, -3, 20, 5], text: "Today", size: 8 })));

fn year_items() {
    let items = [axis(144.0, 12, #{ fill: "#1f2329" })];
    let names = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    for i in 0..12 {
        items.push(D::text(12.0 * i, 6, 12, 5, #{ text: names[i], size: 8 }));
    }
    items
}

let MK = #{ id: "markers", name: "Milestones & Events", symbols: [] };

MK.add(one("milestone", "Milestone", "timeline milestone diamond deadline key date goal",
    "A key date, labelled below", D::diamond(0, 0, 7, 7,
        #{ fill: "#c00000", lock: true, text: "Milestone", size: 8, label: [3.5, 10.5, 30, 6], conns: "box" })));
MK.add(one("event", "Event", "timeline event point date dot circle happening",
    "Something that happened on a date, labelled above", D::ellipse(0, 0, 5, 5,
        #{ fill: "#2e75b6", lock: true, text: "Event", size: 8, label: [2.5, -3.5, 30, 6], conns: "box" })));
MK.add(one("flag", "Flag", "timeline flag marker release launch start finish",
    "A release or a launch on a pole", D::path(0, 0, 12, 20, [
        D::open([D::M(0, 0), D::L(0, "B")]),
        D::sec(D::poly_rows([0, 0, 12, 3.5, 0, 7])),
    ], #{ fill: "#548235", label: [6, 23, 30, 6], text: "Release", size: 8 })));
MK.add(#{ id: "callout_event", name: "Event with Note", keywords: "timeline event note description callout line date",
    description: "An event with a note on a leader line", shapes: [D::group([
        D::ellipse(13.5, 26, 5, 5, #{ fill: "#2e75b6", lock: true, conns: "box" }),
        D::path(15.5, 14, 1, 12, [D::open([D::M(0.5, 0), D::L(0.5, "B")])], #{ fill: "none", weight: 0.25 }),
        D::rect(0, 0, 32, 14, #{ text: "Date\nWhat happened", size: 8, fill: "#f2f2f2", weight: 0.25 }),
    ])] });

let SP = #{ id: "spans", name: "Spans & Phases", symbols: [] };

SP.add(one("span", "Span", "timeline span bar duration interval period task gantt",
    "A period of time", D::path(0, 0, 50, 7, [D::sec(D::rounded_rows(1.5))],
        #{ text: "Span", fill: "#9dc3e6", size: 8, conns: "box" })));
SP.add(one("bracket_span", "Bracket", "timeline bracket span period range interval brace",
    "Marks a range of the axis", D::path(0, 0, 50, 5, [
        D::open([D::M(0, "B"), D::L(0, 0), D::L("R", 0), D::L("R", "B")]),
    ], #{ fill: "none", text: "Period", size: 8, label: [25, -3, 50, 5] })));
SP.add(one("phase", "Phase", "timeline phase stage chevron roadmap step arrow",
    "A phase of a roadmap; chevrons chain end to end", white(D::path(0, 0, 40, 12, [
        D::sec(D::poly_rows([0, 0, "R-5", 0, "R", 6, "R-5", "B", 0, "B", "L+5", 6])),
    ], #{ text: "Phase", fill: "#2e75b6", conns: "box", margin: [6, 1, 6, 1] }))));
SP.add(one("first_phase", "First Phase", "timeline first phase start stage chevron roadmap",
    "The first phase of a roadmap, flat at its start", white(D::path(0, 0, 40, 12, [
        D::sec(D::poly_rows([0, 0, "R-5", 0, "R", 6, "R-5", "B", 0, "B"])),
    ], #{ text: "Phase", fill: "#1f4e79", conns: "box", margin: [2, 1, 6, 1] }))));
SP.add(one("swimlane", "Track", "timeline track lane row swimlane workstream band",
    "A horizontal band for one workstream", D::path(0, 0, 160, 14, [
        D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M("L+24", 0), D::L("L+24", "B")]),
    ], #{ text: "Track", fill: "#f2f2f2", weight: 0.25, align: "l", margin: [2, 1, 137, 1] })));

#{ id: "timeline", name: "Timeline", order: 78, categories: [AX, MK, SP] }
