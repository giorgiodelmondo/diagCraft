// bpmn.rhai — built-in BPMN 2.0 shapes: activities, events, gateways, data, flows, pools and lanes.
//
// Every symbol is a master (see shapes.rhai): ordinary diagram shapes that resize, take text, follow
// the format bar and glue connectors. Events and gateways keep their aspect ratio; markers inside
// them scale with the shape. Task corners keep a fixed radius.

import "shapes" as D;

fn add(t) {
    this.symbols.push(D::symbol(t));
}

// A one-shape master.
fn one(id, name, keywords, description, s) {
    #{ id: id, name: name, keywords: keywords, description: description, shapes: [s] }
}

// A rounded activity w x h with extra `marks` sections (anchored to the bottom centre).
fn activity(w, h, marks, o) {
    let secs = [D::sec(D::rounded_rows(2.5))];
    for m in marks { secs.push(m) }
    D::path(0, 0, w, h, secs, o)
}

// The "+" box of a collapsed sub-process, at the bottom centre.
fn plus_marker() {
    [
        D::open(D::box_rows("C-2", "B-5", "C+2", "B-1")),
        D::open([D::M("C", "B-4.4"), D::L("C", "B-1.6"), D::M("C-1.4", "B-3"), D::L("C+1.4", "B-3")]),
    ]
}

// A circle event of diameter d with extra sections.
fn event(d, inner, o) {
    let r = d / 2.0;
    let secs = [D::sec([D::E(r, r, r, r)])];
    for s in inner { secs.push(s) }
    o.lock = true;
    o.conns = "box";
    if o.label == () { o.label = [r, d + 3, 24, 6] }
    o.size = 8;
    D::path(0, 0, d, d, secs, o)
}

// The envelope of message events, in a d x d box.
fn envelope(d) {
    let x0 = d * 0.28;
    let x1 = d * 0.72;
    let y0 = d * 0.34;
    let y1 = d * 0.66;
    [D::open(D::box_rows(x0, y0, x1, y1)), D::open([D::M(x0, y0), D::L(d * 0.5, d * 0.5), D::L(x1, y0)])]
}

// The clock of timer events, in a d x d box.
fn clock(d) {
    let c = d / 2.0;
    [D::open([D::E(c, c, d * 0.3, d * 0.3)]), D::open([D::M(c, d * 0.28), D::L(c, c), D::L(d * 0.66, c)])]
}

// A gateway diamond (lock aspect) with a marker.
fn gateway(marks) {
    let secs = [D::sec(D::poly_rows([6, 0, 12, 6, 6, 12, 0, 6]))];
    for m in marks { secs.push(m) }
    D::path(0, 0, 12, 12, secs, #{ lock: true, conns: "box", label: [6, 15, 24, 6], size: 8 })
}

let AC = #{ id: "activities", name: "Activities", symbols: [] };

AC.add(one("task", "Task", "bpmn task activity step work action rounded",
    "An atomic piece of work", activity(30, 20, [], #{ text: "Task", conns: "box" })));
AC.add(one("user_task", "User Task", "bpmn user task human person manual activity",
    "Work done by a person with the help of software", activity(30, 20, [
        D::open([D::E(4.5, 3.5, 1.4, 1.4)]),
        D::open([D::M("L+2", "T+8"), D::L("L+2", "T+6.5"), D::L("L+7", "T+6.5"), D::L("L+7", "T+8")]),
    ], #{ text: "User Task", conns: "box", margin: [1, 4, 1, 1] })));
AC.add(one("service_task", "Service Task", "bpmn service task automatic system gear activity",
    "Work done by a service or an application", activity(30, 20, [
        D::open([D::E(4.5, 4.5, 2.2, 2.2)]),
        D::open([D::E(4.5, 4.5, 0.9, 0.9)]),
    ], #{ text: "Service Task", conns: "box", margin: [1, 4, 1, 1] })));
AC.add(one("subprocess", "Sub-Process", "bpmn sub-process subprocess collapsed activity plus",
    "A collapsed sub-process", activity(30, 20, plus_marker(), #{ text: "Sub-Process", conns: "box", margin: [1, 1, 1, 5] })));
AC.add(one("expanded_subprocess", "Expanded Sub-Process", "bpmn expanded sub-process subprocess container activity",
    "A sub-process showing its own flow", activity(80, 50, [], #{ text: "Sub-Process", align: "l", valign: "t", margin: [2, 1.5, 2, 1] })));
AC.add(one("call_activity", "Call Activity", "bpmn call activity reusable global process thick",
    "Calls a process defined elsewhere", activity(30, 20, [], #{ text: "Call Activity", weight: 1.0, conns: "box" })));
AC.add(one("transaction", "Transaction", "bpmn transaction sub-process double border compensation",
    "A sub-process that succeeds or is undone as a whole", D::path(0, 0, 40, 26, [
        D::sec(D::rounded_rows(2.5)),
        D::open([
            D::M("L+3", "T+1"), D::L("R-3", "T+1"), D::A("R-1", "T+3", "=-0.586"), D::L("R-1", "B-3"),
            D::A("R-3", "B-1", "=-0.586"), D::L("L+3", "B-1"), D::A("L+1", "B-3", "=-0.586"), D::L("L+1", "T+3"),
            D::A("L+3", "T+1", "=-0.586"),
        ]),
    ], #{ text: "Transaction", conns: "box" })));

let EV = #{ id: "events", name: "Events", symbols: [] };

EV.add(one("start_event", "Start Event", "bpmn start event begin circle trigger",
    "Where a process starts", event(10, [], #{})));
EV.add(one("message_start_event", "Message Start Event", "bpmn message start event envelope receive begin",
    "Starts on a message", event(10, envelope(10), #{})));
EV.add(one("timer_start_event", "Timer Start Event", "bpmn timer start event clock schedule time begin",
    "Starts at a time or a period", event(10, clock(10), #{})));
EV.add(one("intermediate_event", "Intermediate Event", "bpmn intermediate event double circle catch throw",
    "Something that happens during the process", event(10, [D::open([D::E(5, 5, 4.1, 4.1)])], #{})));
EV.add(one("message_intermediate_event", "Message Intermediate Event", "bpmn message intermediate event envelope catch wait",
    "Waits for a message", event(10, [D::open([D::E(5, 5, 4.1, 4.1)]), envelope(10)[0], envelope(10)[1]], #{})));
EV.add(one("timer_intermediate_event", "Timer Intermediate Event", "bpmn timer intermediate event clock delay wait",
    "Waits for a time or a period", event(10, [D::open([D::E(5, 5, 4.1, 4.1)]), clock(10)[0], clock(10)[1]], #{})));
EV.add(one("end_event", "End Event", "bpmn end event stop finish thick circle",
    "Where a path of the process ends", event(10, [], #{ weight: 1.2 })));
EV.add(#{ id: "terminate_end_event", name: "Terminate End Event", keywords: "bpmn terminate end event stop all filled",
    description: "Ends the whole process at once", shapes: [D::group([
        event(10, [], #{ weight: 1.2 }), D::ellipse(2.2, 2.2, 5.6, 5.6, #{ fill: D::ink(), lock: true }),
    ])] });
EV.add(one("error_end_event", "Error End Event", "bpmn error end event fault exception lightning",
    "Ends with an error", event(10, [D::open(D::poly_rows([3, 7.4, 4.2, 3, 5.8, 5.6, 7, 2.6, 5.8, 7, 4.2, 4.4]))], #{ weight: 1.2 })));

let GW = #{ id: "gateways", name: "Gateways", symbols: [] };

GW.add(one("exclusive_gateway", "Exclusive Gateway", "bpmn exclusive gateway xor decision branch x diamond",
    "One of the outgoing paths is taken", gateway([D::open([D::M(4, 4), D::L(8, 8), D::M(8, 4), D::L(4, 8)])])));
GW.add(one("parallel_gateway", "Parallel Gateway", "bpmn parallel gateway and fork join plus diamond",
    "All outgoing paths are taken; incoming paths are joined", gateway([D::open([D::M(6, 3.2), D::L(6, 8.8), D::M(3.2, 6), D::L(8.8, 6)])])));
GW.add(one("inclusive_gateway", "Inclusive Gateway", "bpmn inclusive gateway or one or more circle diamond",
    "One or more outgoing paths are taken", gateway([D::open([D::E(6, 6, 2.6, 2.6)])])));
GW.add(one("event_gateway", "Event-Based Gateway", "bpmn event based gateway race wait first event pentagon",
    "The path of the first event that happens is taken", gateway([
        D::open([D::E(6, 6, 3.2, 3.2)]), D::open([D::E(6, 6, 2.6, 2.6)]),
        D::open(D::poly_rows([6, 4.4, 7.6, 5.6, 7, 7.5, 5, 7.5, 4.4, 5.6])),
    ])));

let DT = #{ id: "data", name: "Data & Artifacts", symbols: [] };

DT.add(one("data_object", "Data Object", "bpmn data object document file information folded",
    "Information the process reads or writes", D::path(0, 0, 10, 13, [
        D::sec([D::M(0, 0), D::L("R-3", 0), D::L("R", "T+3"), D::L("R", "B"), D::L(0, "B"), D::L(0, 0)]),
        D::open([D::M("R-3", 0), D::L("R-3", "T+3"), D::L("R", "T+3")]),
    ], #{ label: [5, 16, 24, 6], size: 8 })));
DT.add(one("data_store", "Data Store", "bpmn data store database storage persistent cylinder",
    "Information kept beyond the process", D::path(0, 0, 14, 13, [
        D::sec([
            D::M(0, "T+2"), D::A("R", "T+2", "=-2"), D::L("R", "B-2"), D::A(0, "B-2", "=-2"), D::L(0, "T+2"),
        ]),
        D::open([D::M(0, "T+2"), D::A("R", "T+2", "=2")]),
    ], #{ label: [7, 16, 24, 6], size: 8 })));
DT.add(one("text_annotation", "Text Annotation", "bpmn text annotation comment note bracket",
    "A comment for the reader", D::path(0, 0, 30, 14, [
        D::fillonly(D::box_rows(0, 0, "R", "B")),
        D::open([D::M("L+3", 0), D::L(0, 0), D::L(0, "B"), D::L("L+3", "B")]),
    ], #{ text: "Annotation", align: "l", line: "#1f2329", fill: "none", margin: [2, 1, 1, 1] })));
DT.add(one("group", "Group", "bpmn group category dashed rounded frame",
    "Groups elements for documentation", D::path(0, 0, 60, 40, [D::open(D::rounded_rows(3))],
        #{ dash: 4, fill: "none", text: "Group", valign: "t", margin: [1, 1, 1, 1] })));

let FL = #{ id: "flows", name: "Flows, Pools & Lanes", symbols: [] };

FL.add(one("sequence_flow", "Sequence Flow", "bpmn sequence flow arrow order next",
    "The order of activities", D::connector(0, 0, 30, 0, #{ end: 5 })));
FL.add(one("conditional_flow", "Conditional Flow", "bpmn conditional sequence flow condition guard arrow diamond",
    "A sequence flow taken when its condition holds", D::connector(0, 0, 30, 0, #{ begin: 23, end: 5, text: "[condition]" })));
FL.add(one("default_flow", "Default Flow", "bpmn default sequence flow otherwise else arrow",
    "The flow taken when no other condition holds", D::connector(0, 0, 30, 0, #{ end: 5, text: "default" })));
FL.add(one("message_flow", "Message Flow", "bpmn message flow dashed communication pool participant",
    "Messages between participants", D::connector(0, 0, 30, 0, #{ begin: 10, end: 3, dash: true, route: "straight" })));
FL.add(one("association", "Association", "bpmn association dotted link artifact annotation",
    "Links an artifact to an element", D::connector(0, 0, 30, 0, #{ dash: 3, route: "straight" })));
FL.add(#{ id: "pool", name: "Pool", keywords: "bpmn pool participant swimlane organisation horizontal",
    description: "A participant, its name in the band on the left", shapes: [D::group([
        D::path(0, 0, 160, 50, [D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M("L+8", 0), D::L("L+8", "B")])], #{}),
        D::text(-21, 21, 50, 8, #{ text: "Pool", angle: -90, bold: true }),
    ])] });
FL.add(#{ id: "lane", name: "Lane", keywords: "bpmn lane swimlane role department partition",
    description: "A partition of a pool, its name in the band on the left", shapes: [D::group([
        D::path(0, 0, 152, 25, [D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M("L+7", 0), D::L("L+7", "B")])], #{}),
        D::text(-9, 9, 25, 7, #{ text: "Lane", angle: -90, size: 9 }),
    ])] });

#{ id: "bpmn", name: "BPMN", order: 72, categories: [AC, EV, GW, DT, FL] }
