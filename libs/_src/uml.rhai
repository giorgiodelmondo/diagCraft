// uml.rhai — built-in UML 2.5 shapes: classes, relationships, use cases, sequence, activity,
// component and deployment diagrams.
//
// Every symbol is a master (see shapes.rhai): ordinary diagram shapes that resize, take text, follow
// the format bar and glue connectors. Classifiers are groups of compartments (one Rectangle per
// compartment, each with its own text): a double click enters the group, a second one edits the
// compartment. Relationships are connectors with the UML arrow heads and line patterns.

import "shapes" as D;

fn add(t) {
    this.symbols.push(D::symbol(t));
}

fn cat(id, name) { #{ id: id, name: name, symbols: [] } }

// Compartments stacked from the top: [[height, options], ...] of width w; a group.
fn compartments(w, parts) {
    let y = 0.0;
    let items = [];
    for p in parts {
        items.push(D::rect(0, y, w, p[0], p[1]));
        y += p[0];
    }
    D::group(items)
}

// A classifier name compartment (centred, bold unless `o` says otherwise).
fn name_box(text, o) {
    let n = #{ text: text, bold: true, margin: [1.5, 1, 1.5, 1] };
    for k in o.keys() { n[k] = o[k] }
    n
}
// A member compartment (left, top aligned).
fn members(text) { #{ text: text, align: "l", valign: "t", margin: [1.5, 1, 1.5, 1] } }

// A note with a folded corner (fixed fold) at (x, y).
fn note(x, y, w, h, text) {
    D::path(x, y, w, h, [
        D::sec([D::M(0, 0), D::L("R-5", 0), D::L("R", "T+5"), D::L("R", "B"), D::L(0, "B"), D::L(0, 0)]),
        D::open([D::M("R-5", 0), D::L("R-5", "T+5"), D::L("R", "T+5")]),
    ], #{ text: text, align: "l", valign: "t", margin: [1.5, 1.5, 5, 1.5] })
}

// A stick figure in a w x h box at (x, y), its name below.
fn actor(x, y, text) {
    D::path(x, y, 10, 20, [
        D::sec([D::E(5, 2.6, 2.6, 2.6)]),
        D::open([D::M(5, 5.2), D::L(5, 13), D::M(0, 8), D::L(10, 8), D::M(0, 20), D::L(5, 13), D::L(10, 20)]),
    ], #{ text: text, label: [5, 23, 30, 5] })
}

// A rounded rectangle (fixed corner radius r) at (x, y).
fn rounded(x, y, w, h, r, o) { D::path(x, y, w, h, [D::sec(D::rounded_rows(r))], o) }

// A relationship: a connector 40 mm long with heads and pattern.
fn relation(id, name, keywords, description, o) {
    #{ id: id, name: name, keywords: keywords, description: description, shapes: [D::connector(0, 0, 40, 0, o)] }
}

// --- class diagrams ------------------------------------------------------------------------------

let CL = cat("class", "Class");

CL.add(#{ id: "class", name: "Class", keywords: "uml class classifier attributes operations methods fields object oriented",
    description: "A class with name, attribute and operation compartments", shapes: [compartments(44, [
        [8, name_box("ClassName", #{})],
        [11, members("+ attribute: Type")],
        [11, members("+ operation(): Type")],
    ])] });
CL.add(#{ id: "class_simple", name: "Class (Name Only)", keywords: "uml class simple name only collapsed",
    description: "A class showing only its name", shapes: [D::rect(0, 0, 36, 10, name_box("ClassName", #{}))] });
CL.add(#{ id: "abstract_class", name: "Abstract Class", keywords: "uml abstract class italic classifier",
    description: "An abstract class (name in italics)", shapes: [compartments(44, [
        [8, name_box("AbstractClass", #{ italic: true })],
        [11, members("# attribute: Type")],
        [11, members("+ operation(): Type")],
    ])] });
CL.add(#{ id: "interface", name: "Interface", keywords: "uml interface contract protocol stereotype",
    description: "An interface with its operations", shapes: [compartments(44, [
        [12, name_box("«interface»\nInterfaceName", #{})],
        [11, members("+ operation(): Type")],
    ])] });
CL.add(#{ id: "enumeration", name: "Enumeration", keywords: "uml enumeration enum literals values",
    description: "An enumeration and its literals", shapes: [compartments(40, [
        [12, name_box("«enumeration»\nEnumName", #{})],
        [15, members("LITERAL_A\nLITERAL_B\nLITERAL_C")],
    ])] });
CL.add(#{ id: "data_type", name: "Data Type", keywords: "uml data type datatype value type struct",
    description: "A data type", shapes: [compartments(40, [
        [12, name_box("«dataType»\nTypeName", #{})],
        [11, members("+ field: Type")],
    ])] });
CL.add(#{ id: "object", name: "Object (Instance)", keywords: "uml object instance specification slots values",
    description: "An object with its slot values; the name is underlined", shapes: [compartments(44, [
        [8, name_box("object : ClassName", #{ bold: false, underline: true })],
        [11, members("attribute = value")],
    ])] });
CL.add(#{ id: "package", name: "Package", keywords: "uml package namespace folder module",
    description: "A package with its tab", shapes: [D::path(0, 0, 44, 30, [
        D::sec([D::M(0, 0), D::L(18, 0), D::L(18, "T+5"), D::L("R", "T+5"), D::L("R", "B"), D::L(0, "B"), D::L(0, 0)]),
        D::open([D::M(0, "T+5"), D::L(18, "T+5")]),
    ], #{ text: "Package", bold: true, margin: [1.5, 6, 1.5, 1] })] });
CL.add(#{ id: "note", name: "Note", keywords: "uml note comment annotation remark",
    description: "A comment with a folded corner", shapes: [note(0, 0, 36, 20, "Note")] });
CL.add(#{ id: "constraint", name: "Constraint", keywords: "uml constraint ocl rule invariant braces",
    description: "A constraint in braces", shapes: [D::text(0, 0, 36, 8, #{ text: "{constraint}" })] });
CL.add(relation("anchor", "Comment Anchor", "uml anchor note link comment connector dashed",
    "Attaches a note or constraint to an element", #{ dash: true, route: "straight" }));

// --- relationships -------------------------------------------------------------------------------

let RL = cat("relationships", "Relationships");

RL.add(relation("association", "Association", "uml association link relationship line",
    "A structural relationship", #{}));
RL.add(relation("directed_association", "Directed Association", "uml directed association navigable arrow",
    "An association navigable towards the end", #{ end: 2 }));
RL.add(relation("aggregation", "Aggregation", "uml aggregation shared whole part open diamond has",
    "Shared aggregation: the diamond marks the whole (begin)", #{ begin: 23 }));
RL.add(relation("composition", "Composition", "uml composition composite whole part filled diamond owns",
    "Composite aggregation: the diamond marks the whole (begin)", #{ begin: 22 }));
RL.add(relation("generalization", "Generalization", "uml generalization inheritance extends subclass superclass triangle is a",
    "Inheritance: the triangle points to the general class", #{ end: 3 }));
RL.add(relation("realization", "Realization", "uml realization implements interface dashed triangle",
    "A class realizes (implements) an interface", #{ end: 3, dash: true }));
RL.add(relation("dependency", "Dependency", "uml dependency uses depends dashed arrow",
    "A dependency on the element at the end", #{ end: 2, dash: true }));
RL.add(relation("usage", "Usage", "uml usage use dependency dashed arrow",
    "A usage dependency «use»", #{ end: 2, dash: true, text: "«use»" }));
RL.add(relation("containment", "Containment", "uml containment nesting owned member circle plus",
    "Nesting of a member in its namespace (circle at the owner)", #{ begin: 10 }));

// --- use case diagrams ---------------------------------------------------------------------------

let UC = cat("usecase", "Use Case");

UC.add(#{ id: "actor", name: "Actor", keywords: "uml actor user role person stick figure",
    description: "An actor (stick figure) with its name below", shapes: [actor(0, 0, "Actor")] });
UC.add(#{ id: "use_case", name: "Use Case", keywords: "uml use case usecase ellipse function goal",
    description: "A use case", shapes: [D::ellipse(0, 0, 36, 18, #{ text: "Use Case" })] });
UC.add(#{ id: "system_boundary", name: "System Boundary", keywords: "uml system boundary subject box scope",
    description: "The subject of the use cases", shapes: [D::rect(0, 0, 60, 80,
        #{ text: "System", bold: true, valign: "t", fill: "none", margin: [1.5, 1.5, 1.5, 1.5] })] });
UC.add(relation("include", "Include", "uml include includes dependency dashed use case",
    "The base use case includes the one at the end", #{ end: 2, dash: true, text: "«include»", route: "straight" }));
UC.add(relation("extend", "Extend", "uml extend extends extension dashed use case",
    "The use case extends the one at the end", #{ end: 2, dash: true, text: "«extend»", route: "straight" }));
UC.add(relation("uc_association", "Communication", "uml association communication actor use case line",
    "Links an actor to a use case", #{ route: "straight" }));

// --- sequence diagrams ---------------------------------------------------------------------------

let SQ = cat("sequence", "Sequence");

// A dashed lifeline stem below a head ending at y0, centred on x.
fn stem(x, y0, y1) {
    D::path(x - 1, y0, 2, y1 - y0, [D::open([D::M(1, 0), D::L(1, "B")])], #{ dash: true, fill: "none" })
}
// A message: a straight connector.
fn message(id, name, keywords, description, o) {
    o.route = "straight";
    relation(id, name, keywords, description, o)
}
// A combined fragment frame with its operator tag (fixed size) at the top left.
fn fragment(w, h, op) {
    D::path(0, 0, w, h, [
        D::sec(D::box_rows(0, 0, "R", "B")),
        D::open([D::M(0, "T+6"), D::L("L+14", "T+6"), D::L("L+17", "T+3"), D::L("L+17", 0)]),
    ], #{ fill: "none", text: op, bold: true, align: "l", valign: "t", margin: [1.5, 0.8, 1, 1] })
}
// A guard text at (x, y).
fn guard(x, y, text) { D::text(x, y, 30, 6, #{ text: text, align: "l", size: 9 }) }

SQ.add(#{ id: "lifeline", name: "Lifeline", keywords: "uml sequence lifeline participant object instance",
    description: "A participant: head and dashed lifeline", shapes: [D::group([
        D::rect(0, 0, 30, 10, #{ text: "object : Class" }),
        stem(15, 10, 70),
    ])] });
SQ.add(#{ id: "actor_lifeline", name: "Actor Lifeline", keywords: "uml sequence actor lifeline user participant",
    description: "An actor and its dashed lifeline", shapes: [D::group([
        actor(10, 0, "Actor"),
        stem(15, 26, 76),
    ])] });
SQ.add(#{ id: "activation", name: "Activation", keywords: "uml sequence activation execution specification focus bar",
    description: "An execution specification on a lifeline", shapes: [D::rect(0, 0, 3.5, 20)] });
SQ.add(message("message_sync", "Synchronous Message", "uml sequence message synchronous call filled arrow",
    "A call that waits for the reply", #{ end: 1, text: "message()" }));
SQ.add(message("message_async", "Asynchronous Message", "uml sequence message asynchronous signal open arrow",
    "A signal or asynchronous call", #{ end: 2, text: "signal" }));
SQ.add(message("message_reply", "Reply Message", "uml sequence reply return message dashed",
    "The reply to a synchronous call", #{ end: 2, dash: true, text: "result" }));
SQ.add(message("message_create", "Create Message", "uml sequence create message new instance dashed",
    "Creates the participant at the end", #{ end: 2, dash: true, text: "«create»" }));
SQ.add(#{ id: "message_self", name: "Self Message", keywords: "uml sequence self message recursion call itself",
    description: "A message from a lifeline to itself", shapes: [
        D::connector(0, 0, 0, 8, #{ end: 1, via: [[10, 0], [10, 8]], text: "self()" }),
    ] });
SQ.add(message("message_lost", "Lost Message", "uml sequence lost message filled circle",
    "A message whose receiver is unknown", #{ end: 20, text: "lost" }));
SQ.add(message("message_found", "Found Message", "uml sequence found message filled circle",
    "A message whose sender is unknown", #{ begin: 20, end: 2, text: "found" }));
SQ.add(#{ id: "fragment_alt", name: "Alternative Fragment (alt)", keywords: "uml sequence combined fragment alt alternative if else",
    description: "Alternatives, each with its guard", shapes: [D::group([
        fragment(80, 50, "alt"),
        D::path(0, 24, 80, 2, [D::open([D::M(0, 1), D::L("R", 1)])], #{ dash: true, fill: "none" }),
        guard(3, 8, "[condition]"),
        guard(3, 27, "[else]"),
    ])] });
SQ.add(#{ id: "fragment_loop", name: "Loop Fragment (loop)", keywords: "uml sequence combined fragment loop repeat while for",
    description: "Repeats its content", shapes: [D::group([fragment(80, 40, "loop"), guard(3, 8, "[while condition]")])] });
SQ.add(#{ id: "fragment_opt", name: "Option Fragment (opt)", keywords: "uml sequence combined fragment opt optional if",
    description: "Content that happens only when the guard holds", shapes: [D::group([fragment(80, 40, "opt"), guard(3, 8, "[condition]")])] });
SQ.add(#{ id: "fragment_par", name: "Parallel Fragment (par)", keywords: "uml sequence combined fragment par parallel concurrent",
    description: "Operands that run in parallel", shapes: [D::group([
        fragment(80, 50, "par"),
        D::path(0, 24, 80, 2, [D::open([D::M(0, 1), D::L("R", 1)])], #{ dash: true, fill: "none" }),
    ])] });
SQ.add(#{ id: "interaction_frame", name: "Interaction Frame (sd)", keywords: "uml sequence diagram frame sd interaction",
    description: "The frame of an interaction", shapes: [D::path(0, 0, 100, 70, [
        D::sec(D::box_rows(0, 0, "R", "B")),
        D::open([D::M(0, "T+6"), D::L("L+28", "T+6"), D::L("L+31", "T+3"), D::L("L+31", 0)]),
    ], #{ fill: "none", text: "sd Interaction", bold: true, align: "l", valign: "t", margin: [1.5, 0.8, 1, 1] })] });
SQ.add(#{ id: "interaction_use", name: "Interaction Use (ref)", keywords: "uml sequence interaction use ref reference",
    description: "Refers to another interaction", shapes: [D::group([
        D::path(0, 0, 60, 16, [
            D::sec(D::box_rows(0, 0, "R", "B")),
            D::open([D::M(0, "T+6"), D::L("L+9", "T+6"), D::L("L+12", "T+3"), D::L("L+12", 0)]),
        ], #{ text: "Interaction", margin: [1.5, 6, 1.5, 1] }),
        D::text(0, 0, 10, 6, #{ text: "ref", bold: true, align: "l", margin: [1.5, 0.5, 0.5, 0.5] }),
    ])] });
SQ.add(#{ id: "destruction", name: "Destruction", keywords: "uml sequence destruction destroy delete end x stop",
    description: "The end of a lifeline", shapes: [D::path(0, 0, 7, 7, [
        D::open([D::M(0, 0), D::L(7, 7), D::M(7, 0), D::L(0, 7)]),
    ], #{ fill: "none", weight: 0.5 })] });

// --- activity diagrams ---------------------------------------------------------------------------

let AC = cat("activity", "Activity");

AC.add(#{ id: "initial", name: "Initial Node", keywords: "uml activity initial node start begin black dot",
    description: "Where the activity starts", shapes: [D::ellipse(0, 0, 6, 6, #{ fill: D::ink(), lock: true })] });
AC.add(#{ id: "activity_final", name: "Activity Final", keywords: "uml activity final node end stop bullseye",
    description: "Ends the whole activity", shapes: [D::path(0, 0, 7, 7, [
        D::open([D::E(3.5, 3.5, 3.5, 3.5)]), D::sec([D::E(3.5, 3.5, 2.1, 2.1)]),
    ], #{ fill: D::ink(), lock: true })] });
AC.add(#{ id: "flow_final", name: "Flow Final", keywords: "uml activity flow final end of flow circle cross",
    description: "Ends one flow", shapes: [D::path(0, 0, 7, 7, [
        D::sec([D::E(3.5, 3.5, 3.5, 3.5)]), D::open([D::M(1.025, 1.025), D::L(5.975, 5.975), D::M(5.975, 1.025), D::L(1.025, 5.975)]),
    ], #{ lock: true })] });
AC.add(#{ id: "action", name: "Action", keywords: "uml activity action step task rounded",
    description: "An action", shapes: [rounded(0, 0, 32, 14, 3, #{ text: "Action" })] });
AC.add(#{ id: "decision", name: "Decision / Merge", keywords: "uml activity decision merge branch diamond choice",
    description: "Chooses one outgoing flow, or merges flows", shapes: [D::diamond(0, 0, 10, 10)] });
AC.add(#{ id: "fork_join", name: "Fork / Join", keywords: "uml activity fork join bar synchronization parallel concurrency",
    description: "Splits into concurrent flows, or joins them", shapes: [D::rect(0, 0, 40, 2.5, #{ fill: D::ink() })] });
AC.add(#{ id: "object_node", name: "Object Node", keywords: "uml activity object node data token pin",
    description: "An object flowing through the activity", shapes: [D::rect(0, 0, 30, 12, #{ text: "Object" })] });
AC.add(#{ id: "send_signal", name: "Send Signal", keywords: "uml activity send signal action event out",
    description: "Sends a signal", shapes: [D::path(0, 0, 34, 14, [D::sec(D::poly_rows([0, 0, "R-6", 0, "R", 7, "R-6", "B", 0, "B"]))],
        #{ text: "Send", margin: [1.5, 1, 6, 1] })] });
AC.add(#{ id: "accept_event", name: "Accept Event", keywords: "uml activity accept event receive signal wait in",
    description: "Waits for an event", shapes: [D::path(0, 0, 34, 14, [D::sec(D::poly_rows([0, 0, "R", 0, "R", "B", 0, "B", "L+6", 7]))],
        #{ text: "Event", margin: [6, 1, 1.5, 1] })] });
AC.add(#{ id: "time_event", name: "Time Event", keywords: "uml activity time event timer wait hourglass",
    description: "Waits for a time", shapes: [D::path(0, 0, 8, 10, [
        D::sec([D::M(0, 0), D::L("R", 0), D::L(0, "B"), D::L("R", "B"), D::L(0, 0)]),
    ], #{ text: "time", label: [4, 13, 24, 5] })] });
AC.add(#{ id: "partition", name: "Partition (Swimlane)", keywords: "uml activity partition swimlane lane responsibility",
    description: "A partition of the activity", shapes: [D::path(0, 0, 50, 100, [
        D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M(0, "T+8"), D::L("R", "T+8")]),
    ], #{ fill: "none", text: "Partition", bold: true, valign: "t", margin: [1, 1.6, 1, 1] })] });
AC.add(#{ id: "control_flow", name: "Control Flow", keywords: "uml activity control flow edge arrow",
    description: "Passes control to the next node", shapes: [D::connector(0, 0, 30, 0, #{ end: 2 })] });
AC.add(#{ id: "object_flow", name: "Object Flow", keywords: "uml activity object flow edge arrow data",
    description: "Passes objects to the next node", shapes: [D::connector(0, 0, 30, 0, #{ end: 2, text: "[object]" })] });

// --- component and deployment diagrams -----------------------------------------------------------

let CD = cat("component", "Component & Deployment");

// The component icon in the top-right corner, fixed size.
fn component_icon() {
    [
        D::open([
            D::M("R-9", "T+2"), D::L("R-3", "T+2"), D::L("R-3", "T+10"), D::L("R-9", "T+10"), D::L("R-9", "T+8.5"),
            D::M("R-9", "T+6.5"), D::L("R-9", "T+5.5"), D::M("R-9", "T+3.5"), D::L("R-9", "T+2"),
        ]),
        D::open(D::box_rows("R-10.5", "T+3.5", "R-7.5", "T+5.5")),
        D::open(D::box_rows("R-10.5", "T+6.5", "R-7.5", "T+8.5")),
    ]
}

CD.add(#{ id: "component", name: "Component", keywords: "uml component module service part icon",
    description: "A component", shapes: [D::path(0, 0, 44, 22, [D::sec(D::box_rows(0, 0, "R", "B"))] + component_icon(),
        #{ text: "«component»\nComponent", margin: [1.5, 1, 11, 1] })] });
CD.add(#{ id: "provided_interface", name: "Provided Interface", keywords: "uml provided interface lollipop ball realization",
    description: "An interface the component provides (ball)", shapes: [D::path(0, 0, 14, 6, [
        D::open([D::M(0, 3), D::L(8, 3)]), D::sec([D::E(11, 3, 3, 3)]),
    ], #{ text: "Interface", label: [11, -3.5, 30, 5] })] });
CD.add(#{ id: "required_interface", name: "Required Interface", keywords: "uml required interface socket cup usage",
    description: "An interface the component requires (socket)", shapes: [D::path(0, 0, 11, 8, [
        D::open([D::M(0, 4), D::L(7, 4)]), D::open([D::M(11, 0), D::A(11, 8, 4)]),
    ], #{ fill: "none", text: "Interface", label: [9, -3.5, 30, 5] })] });
CD.add(#{ id: "port", name: "Port", keywords: "uml port interaction point square",
    description: "A port on the boundary of a component", shapes: [D::rect(0, 0, 3.5, 3.5)] });
CD.add(#{ id: "node", name: "Node", keywords: "uml deployment node server machine 3d box",
    description: "A node (computational resource)", shapes: [D::path(0, 0, 50, 30, D::box3d(5),
        #{ text: "Node", bold: true, margin: [1.5, 6, 6.5, 1] })] });
CD.add(#{ id: "device", name: "Device", keywords: "uml deployment device hardware node 3d box",
    description: "A physical device", shapes: [D::path(0, 0, 50, 30, D::box3d(5),
        #{ text: "«device»\nDevice", margin: [1.5, 6, 6.5, 1] })] });
CD.add(#{ id: "execution_environment", name: "Execution Environment", keywords: "uml deployment execution environment runtime container os",
    description: "An execution environment on a node", shapes: [D::path(0, 0, 50, 30, D::box3d(5),
        #{ text: "«executionEnvironment»\nEnvironment", margin: [1.5, 6, 6.5, 1] })] });
CD.add(#{ id: "artifact", name: "Artifact", keywords: "uml deployment artifact file jar executable document",
    description: "An artifact (file) deployed to a node", shapes: [D::path(0, 0, 40, 20, [
        D::sec(D::box_rows(0, 0, "R", "B")),
        D::open([D::M("R-8", "T+2"), D::L("R-5", "T+2"), D::L("R-3", "T+4"), D::L("R-3", "T+10"), D::L("R-8", "T+10"), D::L("R-8", "T+2")]),
        D::open([D::M("R-5", "T+2"), D::L("R-5", "T+4"), D::L("R-3", "T+4")]),
    ], #{ text: "«artifact»\nfile.jar", margin: [1.5, 1, 9, 1] })] });
CD.add(relation("communication_path", "Communication Path", "uml deployment communication path link network association",
    "Connects nodes that communicate", #{}));
CD.add(relation("deploy", "Deployment", "uml deployment deploy dependency dashed",
    "Deploys an artifact to a node", #{ end: 2, dash: true, text: "«deploy»" }));
CD.add(relation("assembly", "Assembly", "uml assembly connector required provided wire",
    "Wires a required interface to a provided one", #{ end: 2 }));

#{ id: "uml", name: "UML", order: 60, categories: [CL, RL, UC, SQ, AC, CD] }
