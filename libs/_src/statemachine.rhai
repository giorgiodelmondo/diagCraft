// statemachine.rhai — built-in UML state machine shapes: states, pseudostates and transitions.
//
// Every symbol is a master (see shapes.rhai): ordinary diagram shapes that resize, take text, follow
// the format bar and glue connectors. States are rounded rectangles with a fixed corner radius;
// compartments (internal activities, composite state title) keep a fixed height when resized.

import "shapes" as D;

fn add(t) {
    this.symbols.push(D::symbol(t));
}

// A one-shape master.
fn one(id, name, keywords, description, s) {
    #{ id: id, name: name, keywords: keywords, description: description, shapes: [s] }
}

// A rounded state body w x h at (x, y) with a title band of height `band` (0: none).
fn state_body(x, y, w, h, band, o) {
    let secs = [D::sec(D::rounded_rows(3))];
    if band > 0 { secs.push(D::open([D::M(0, `T+${band}`), D::L("R", `T+${band}`)])) }
    D::path(x, y, w, h, secs, o)
}

let ST = #{ id: "states", name: "States", symbols: [] };

ST.add(one("initial", "Initial Pseudostate", "state machine initial pseudostate start begin black dot",
    "Where the state machine starts", D::ellipse(0, 0, 6, 6, #{ fill: D::ink(), lock: true })));
ST.add(one("final", "Final State", "state machine final state end stop bullseye",
    "The state machine completes", D::path(0, 0, 7, 7, [D::open([D::E(3.5, 3.5, 3.5, 3.5)]), D::sec([D::E(3.5, 3.5, 2.1, 2.1)])],
        #{ fill: D::ink(), lock: true })));
ST.add(one("state", "State", "state machine state simple rounded rectangle status mode",
    "A simple state", state_body(0, 0, 32, 14, 0, #{ text: "State" })));
ST.add(#{ id: "state_activities", name: "State with Activities", keywords: "state machine state internal activities entry do exit behavior compartment",
    description: "A state with entry, do and exit behaviours", shapes: [D::group([
        state_body(0, 0, 40, 26, 7, #{ text: "State", valign: "t", margin: [1.5, 1.2, 1.5, 1] }),
        D::text(0, 7, 40, 19, #{ text: "entry / action\ndo / activity\nexit / action", align: "l", valign: "t", size: 9, margin: [2, 1, 1.5, 1] }),
    ])] });
ST.add(one("composite_state", "Composite State", "state machine composite state superstate nested region container",
    "A state containing substates", state_body(0, 0, 80, 50, 7, #{ text: "Composite State", valign: "t", margin: [1.5, 1.2, 1.5, 1] })));
ST.add(one("region_divider", "Region Divider", "state machine orthogonal region divider concurrent dashed line",
    "Separates the orthogonal regions of a composite state",
    D::path(0, 0, 80, 2, [D::open([D::M(0, 1), D::L("R", 1)])], #{ dash: true, fill: "none" })));
ST.add(one("submachine_state", "Submachine State", "state machine submachine state reference nested machine",
    "A state that refers to another state machine", D::path(0, 0, 40, 16, [
        D::sec(D::rounded_rows(3)),
        D::open([D::M("R-11", "B-5"), D::L("R-8", "B-5")]),
        D::open([
            D::M("R-13", "B-6.25"), D::L("R-11", "B-6.25"), D::L("R-11", "B-3.75"), D::L("R-13", "B-3.75"), D::L("R-13", "B-6.25"),
        ]),
        D::open([
            D::M("R-8", "B-6.25"), D::L("R-6", "B-6.25"), D::L("R-6", "B-3.75"), D::L("R-8", "B-3.75"), D::L("R-8", "B-6.25"),
        ]),
    ], #{ text: "State : Machine", margin: [1.5, 1, 1.5, 4] })));

let PS = #{ id: "pseudostates", name: "Pseudostates", symbols: [] };

PS.add(one("choice", "Choice", "state machine choice pseudostate decision branch diamond guard",
    "Chooses a transition by its guards", D::diamond(0, 0, 10, 10)));
PS.add(one("junction", "Junction", "state machine junction pseudostate merge static branch dot",
    "Joins or splits transition paths", D::ellipse(0, 0, 4, 4, #{ fill: D::ink(), lock: true })));
PS.add(one("fork", "Fork", "state machine fork pseudostate split concurrent bar",
    "Splits into concurrent regions", D::rect(0, 0, 36, 2.5, #{ fill: D::ink() })));
PS.add(one("join", "Join", "state machine join pseudostate synchronize concurrent bar",
    "Joins concurrent regions", D::rect(0, 0, 2.5, 36, #{ fill: D::ink() })));
PS.add(one("shallow_history", "Shallow History", "state machine shallow history pseudostate h resume",
    "Resumes the last active substate", D::ellipse(0, 0, 8, 8, #{ text: "H", lock: true, size: 9, margin: 0 })));
PS.add(one("deep_history", "Deep History", "state machine deep history pseudostate h* resume nested",
    "Resumes the last active nested configuration", D::ellipse(0, 0, 8, 8, #{ text: "H*", lock: true, size: 9, margin: 0 })));
PS.add(one("entry_point", "Entry Point", "state machine entry point pseudostate circle boundary",
    "An entry into a composite state or submachine", D::ellipse(0, 0, 5, 5, #{ lock: true })));
PS.add(one("exit_point", "Exit Point", "state machine exit point pseudostate circle cross boundary",
    "An exit from a composite state or submachine", D::path(0, 0, 5, 5, [
        D::sec([D::E(2.5, 2.5, 2.5, 2.5)]), D::open([D::M(0.732, 0.732), D::L(4.268, 4.268), D::M(4.268, 0.732), D::L(0.732, 4.268)]),
    ], #{ lock: true })));
PS.add(one("terminate", "Terminate", "state machine terminate pseudostate x destroy stop",
    "Terminates the state machine", D::path(0, 0, 7, 7, [D::open([D::M(0, 0), D::L(7, 7), D::M(7, 0), D::L(0, 7)])],
        #{ fill: "none", weight: 0.5 })));

let TR = #{ id: "transitions", name: "Transitions & Notes", symbols: [] };

TR.add(one("transition", "Transition", "state machine transition arrow event guard action trigger",
    "A transition labelled event [guard] / action",
    D::connector(0, 0, 40, 0, #{ end: 2, route: "straight", text: "event [guard] / action" })));
TR.add(one("self_transition", "Self Transition", "state machine self transition loop arrow event same state",
    "A transition back to the same state",
    D::connector(0, 0, 14, 0, #{ end: 2, via: [[0, -8], [14, -8]], text: "event" })));
TR.add(one("note", "Note", "state machine note comment annotation", "A comment with a folded corner", D::path(0, 0, 36, 20, [
    D::sec([D::M(0, 0), D::L("R-5", 0), D::L("R", "T+5"), D::L("R", "B"), D::L(0, "B"), D::L(0, 0)]),
    D::open([D::M("R-5", 0), D::L("R-5", "T+5"), D::L("R", "T+5")]),
], #{ text: "Note", align: "l", valign: "t", margin: [1.5, 1.5, 5, 1.5] })));
TR.add(one("anchor", "Comment Anchor", "state machine anchor note link comment dashed",
    "Attaches a note to an element", D::connector(0, 0, 30, 0, #{ dash: true, route: "straight" })));

#{ id: "statemachine", name: "State Machine", order: 70, categories: [ST, PS, TR] }
