// general.rhai — built-in general-purpose shapes: flowchart (ISO 5807), basic shapes, block arrows,
// containers and callouts.
//
// Every symbol is a master (see shapes.rhai): placing it adds ordinary diagram shapes that resize,
// take text, follow the format bar and glue connectors. Sizes are millimetres; shapes keep the
// application's default look (dark line, white fill, 10 pt text). Anchored coordinates ("R-8")
// keep heads, corners and bands at a fixed size when a shape is resized.

import "shapes" as D;

// Adds a master symbol to a category (CAT.add(t)); t = #{ id, name, keywords, description, shapes }.
fn add(t) {
    this.symbols.push(D::symbol(t));
}

// A one-shape master: a Path of w x h drawing `sections`.
fn shape1(id, name, keywords, description, w, h, sections, o) {
    #{ id: id, name: name, keywords: keywords, description: description, shapes: [D::path(0, 0, w, h, sections, o)] }
}

// A one-shape master: a closed polygon (flat point list in the w x h box).
fn poly1(id, name, keywords, description, w, h, pts, o) {
    shape1(id, name, keywords, description, w, h, [D::sec(D::poly_rows(pts))], o)
}

// --- flowchart -----------------------------------------------------------------------------------

let FC = C_cat("flowchart", "Flowchart");

fn C_cat(id, name) { #{ id: id, name: name, symbols: [] } }

FC.add(#{ id: "process", name: "Process", keywords: "flowchart process step action task operation box",
    description: "Any processing step (ISO 5807 process)", shapes: [D::rect(0, 0, 30, 18)] });
FC.add(#{ id: "decision", name: "Decision", keywords: "flowchart decision condition branch if choice diamond question",
    description: "A decision or switch with alternative exits", shapes: [D::diamond(0, 0, 30, 20)] });
FC.add(shape1("terminator", "Terminator", "flowchart terminator start end begin stop terminal stadium pill",
    "Start or end of a flow", 30, 12, [D::sec([
        D::M(#{ v: 6, f: "Height*0.5" }, 0), D::L(#{ v: 24, f: "Width-Height*0.5" }, 0),
        D::A(#{ v: 24, f: "Width-Height*0.5" }, "B", #{ v: -6, f: "-Height*0.5" }),
        D::L(#{ v: 6, f: "Height*0.5" }, "B"), D::A(#{ v: 6, f: "Height*0.5" }, 0, #{ v: -6, f: "-Height*0.5" }),
    ])], #{}));
FC.add(poly1("data", "Data (Input/Output)", "flowchart data input output io parallelogram read write",
    "Data input or output", 30, 18, ["L+5", 0, "R", 0, "R-5", "B", 0, "B"], #{}));
FC.add(shape1("predefined_process", "Predefined Process", "flowchart predefined process subroutine subprocess function call module",
    "A process defined elsewhere (subroutine)", 30, 18,
    [D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M("L+3", 0), D::L("L+3", "B"), D::M("R-3", 0), D::L("R-3", "B")])], #{}));
FC.add(shape1("document", "Document", "flowchart document report paper printout file",
    "A human-readable document", 30, 20, [D::sec(D::document_rows(0, 0, 30, 20))], #{ margin: [1, 1, 1, 4] }));
FC.add(shape1("multi_document", "Multiple Documents", "flowchart multiple documents multi document reports papers",
    "Several documents", 30, 22, [
        D::sec(D::document_rows(0, 3, 26, 22)),
        D::open([D::M(2, 3), D::L(2, 1.5), D::L(28, 1.5), D::L(28, 17), D::L(26, 17)]),
        D::open([D::M(4, 1.5), D::L(4, 0), D::L(30, 0), D::L(30, 15.5), D::L(28, 15.5)]),
    ], #{ margin: [1, 4, 5, 4] }));
FC.add(poly1("manual_input", "Manual Input", "flowchart manual input keyboard entry typed",
    "Data entered manually", 30, 18, [0, 6, "R", 0, "R", "B", 0, "B"], #{ margin: [1, 6, 1, 1] }));
FC.add(poly1("manual_operation", "Manual Operation", "flowchart manual operation offline human task trapezoid",
    "A process done by hand", 30, 18, [0, 0, "R", 0, "R-5", "B", "L+5", "B"], #{}));
FC.add(poly1("preparation", "Preparation", "flowchart preparation initialization setup hexagon loop init",
    "Preparation or initialization", 30, 16, ["L+5", 0, "R-5", 0, "R", 8, "R-5", "B", "L+5", "B", 0, 8], #{}));
FC.add(shape1("database", "Database", "flowchart database db stored data disk direct access storage cylinder",
    "A database (direct access storage)", 24, 26, D::cylinder(3.5), #{ margin: [1, 8, 1, 1] }));
FC.add(shape1("stored_data", "Stored Data", "flowchart stored data storage generic store",
    "Data stored in any form", 30, 18, [D::sec([
        D::M("L+5", 0), D::L("R", 0), D::A("R", "B", "=4"), D::L("L+5", "B"), D::A("L+5", 0, "=-4"),
    ])], #{ margin: [5, 1, 5, 1] }));
FC.add(shape1("internal_storage", "Internal Storage", "flowchart internal storage memory ram",
    "Data held in internal memory", 24, 20,
    [D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M("L+4", 0), D::L("L+4", "B"), D::M(0, "T+4"), D::L("R", "T+4")])],
    #{ margin: [5, 5, 1, 1] }));
FC.add(shape1("direct_access_storage", "Direct Access Storage", "flowchart direct access storage drum hard disk horizontal cylinder",
    "Direct access storage (drum)", 30, 16, D::hcylinder(3), #{ margin: [4, 1, 7, 1] }));
FC.add(poly1("off_page_reference", "Off-page Reference", "flowchart off page reference connector continuation goto",
    "Continues on another page", 16, 16, [0, 0, "R", 0, "R", 10, 8, "B", 0, 10], #{ margin: [1, 1, 1, 5] }));
FC.add(#{ id: "on_page_connector", name: "On-page Connector", keywords: "flowchart on page connector reference circle junction label",
    description: "Joins flow lines on the same page", shapes: [D::ellipse(0, 0, 9, 9, #{ lock: true })] });
FC.add(shape1("delay", "Delay", "flowchart delay wait pause d shape",
    "A wait or delay", 26, 16, [D::sec([
        D::M(0, 0), D::L(#{ v: 18, f: "Width-Height*0.5" }, 0),
        D::A(#{ v: 18, f: "Width-Height*0.5" }, "B", #{ v: -8, f: "-Height*0.5" }), D::L(0, "B"), D::L(0, 0),
    ])], #{}));
FC.add(shape1("display", "Display", "flowchart display screen monitor output show",
    "Information shown on a display", 30, 16, [D::sec([
        D::M(0, 8), D::L("L+6", 0), D::L(#{ v: 24, f: "Width-Height*0.375" }, 0),
        D::A(#{ v: 24, f: "Width-Height*0.375" }, "B", #{ v: -6, f: "-Height*0.375" }), D::L("L+6", "B"), D::L(0, 8),
    ])], #{}));
FC.add(poly1("merge", "Merge", "flowchart merge triangle down combine storage offline",
    "Merges several sets into one", 20, 16, [0, 0, "R", 0, 10, "B"], #{ margin: [5, 1, 5, 6] }));
FC.add(poly1("extract", "Extract", "flowchart extract triangle up split",
    "Extracts sets from one", 20, 16, [10, 0, "R", "B", 0, "B"], #{ margin: [5, 6, 5, 1] }));
FC.add(poly1("loop_limit", "Loop Limit", "flowchart loop limit begin end repeat iteration",
    "Start or end of a loop", 30, 16, ["L+4", 0, "R-4", 0, "R", "T+4", "R", "B", 0, "B", 0, "T+4"], #{}));
FC.add(shape1("collate", "Collate", "flowchart collate hourglass order",
    "Collates sets", 16, 20, [D::sec([D::M(0, 0), D::L("R", 0), D::L(0, "B"), D::L("R", "B"), D::L(0, 0)])], #{}));
FC.add(shape1("sort", "Sort", "flowchart sort order arrange",
    "Sorts a set", 20, 20, [D::sec(D::poly_rows([10, 0, "R", 10, 10, "B", 0, 10])), D::open([D::M(0, 10), D::L("R", 10)])], #{}));
FC.add(poly1("card", "Punched Card", "flowchart card punched card",
    "Data on a punched card", 30, 18, ["L+5", 0, "R", 0, "R", "B", 0, "B", 0, "T+5"], #{}));
FC.add(shape1("paper_tape", "Punched Tape", "flowchart paper tape punched tape",
    "Data on punched tape", 30, 18, [D::sec([
        D::M(0, 3), D::C(15, 3, 5, 6.5, 10, 6.5), D::C(30, 3, 20, -0.5, 25, -0.5), D::L(30, 15),
        D::C(15, 15, 25, 11.5, 20, 11.5), D::C(0, 15, 10, 18.5, 5, 18.5), D::L(0, 3),
    ])], #{}));
FC.add(shape1("or", "Or", "flowchart or circle plus logic junction",
    "Logical or of flows", 12, 12, [D::sec([D::E(6, 6, 6, 6)]), D::open([D::M(6, 0), D::L(6, 12), D::M(0, 6), D::L(12, 6)])],
    #{ lock: true }));
FC.add(shape1("summing_junction", "Summing Junction", "flowchart summing junction and circle cross logic",
    "Logical and of flows", 12, 12, [D::sec([D::E(6, 6, 6, 6)]),
        D::open([D::M(1.757, 1.757), D::L(10.243, 10.243), D::M(10.243, 1.757), D::L(1.757, 10.243)])], #{ lock: true }));
FC.add(shape1("annotation", "Annotation", "flowchart annotation comment note remark bracket",
    "A comment on a step", 30, 16, [D::open([D::M("L+4", 0), D::L(0, 0), D::L(0, "B"), D::L("L+4", "B")])],
    #{ fill: "none", align: "l", margin: [3, 1, 1, 1], text: "Comment" }));
FC.add(#{ id: "flow_line", name: "Flow Line", keywords: "flowchart flow line arrow connector link edge",
    description: "Connects the steps of a flow", shapes: [D::connector(0, 0, 30, 0, #{ end: 1 })] });

// --- basic shapes --------------------------------------------------------------------------------

let BS = C_cat("basic", "Basic Shapes");

BS.add(#{ id: "rectangle", name: "Rectangle", keywords: "rectangle box block square shape",
    description: "A rectangle", shapes: [D::rect(0, 0, 30, 20)] });
BS.add(shape1("rounded_rectangle", "Rounded Rectangle", "rounded rectangle box round corners",
    "A rectangle with rounded corners", 30, 20, [D::sec(D::rounded_control_rows(3, 30, 20))],
    #{ controls: [D::radius_control(3)] }));
BS.add(#{ id: "square", name: "Square", keywords: "square box",
    description: "A square", shapes: [D::rect(0, 0, 20, 20, #{ lock: true })] });
BS.add(#{ id: "ellipse", name: "Ellipse", keywords: "ellipse oval",
    description: "An ellipse", shapes: [D::ellipse(0, 0, 30, 20)] });
BS.add(#{ id: "circle", name: "Circle", keywords: "circle round disc",
    description: "A circle", shapes: [D::ellipse(0, 0, 20, 20, #{ lock: true })] });
BS.add(#{ id: "diamond", name: "Diamond", keywords: "diamond rhombus lozenge",
    description: "A diamond", shapes: [D::diamond(0, 0, 24, 24)] });
BS.add(poly1("triangle", "Triangle", "triangle isosceles", "An isosceles triangle", 24, 20, [12, 0, "R", "B", 0, "B"],
    #{ margin: [6, 8, 6, 1] }));
BS.add(poly1("right_triangle", "Right Triangle", "right triangle right angled", "A right triangle", 20, 20, [0, 0, "R", "B", 0, "B"],
    #{ margin: [1, 8, 8, 1] }));
BS.add(poly1("parallelogram", "Parallelogram", "parallelogram slanted", "A parallelogram", 30, 18,
    ["L+6", 0, "R", 0, "R-6", "B", 0, "B"], #{}));
BS.add(poly1("trapezoid", "Trapezoid", "trapezoid trapezium", "A trapezoid", 30, 18, ["L+6", 0, "R-6", 0, "R", "B", 0, "B"], #{}));
BS.add(shape1("pentagon", "Pentagon", "pentagon five sides polygon", "A regular pentagon", 22, 21,
    [D::sec(D::ngon_rows(5, 22, 21))], #{}));
BS.add(shape1("hexagon", "Hexagon", "hexagon six sides polygon", "A hexagon", 26, 22,
    [D::sec(D::poly_rows([6.5, 0, 19.5, 0, 26, 11, 19.5, 22, 6.5, 22, 0, 11]))], #{}));
BS.add(shape1("octagon", "Octagon", "octagon eight sides polygon stop", "A regular octagon", 22, 22,
    [D::sec(D::poly_rows([6.44, 0, 15.56, 0, 22, 6.44, 22, 15.56, 15.56, 22, 6.44, 22, 0, 15.56, 0, 6.44]))], #{}));
BS.add(shape1("star", "Star", "star five points rating", "A five-pointed star", 22, 21,
    [D::sec(D::star_rows(5, 0.382, 22, 21))], #{}));
BS.add(shape1("star6", "Six-pointed Star", "star six points hexagram", "A six-pointed star", 22, 24,
    [D::sec(D::star_rows(6, 0.577, 22, 24))], #{}));
BS.add(poly1("cross", "Cross", "cross plus add", "A cross", 20, 20,
    ["L+6", 0, "R-6", 0, "R-6", "T+6", "R", "T+6", "R", "B-6", "R-6", "B-6", "R-6", "B", "L+6", "B", "L+6", "B-6", 0, "B-6", 0, "T+6", "L+6", "T+6"],
    #{}));
BS.add(shape1("cylinder", "Cylinder", "cylinder can database drum", "An upright cylinder", 20, 26, D::cylinder(3), #{ margin: [1, 7, 1, 1] }));
BS.add(shape1("cube", "Cube", "cube box 3d block", "A box in perspective", 24, 24, D::box3d(5), #{ margin: [1, 6, 6, 1] }));
BS.add(shape1("cloud", "Cloud", "cloud internet weather", "A cloud", 36, 24,
    [D::sec(D::cloud_rows(18, 12, 14.4, 9.2, 9))], #{}));
BS.add(shape1("heart", "Heart", "heart love like", "A heart", 22, 20, [D::sec([
    D::M(11, 20), D::L(9.405, 18.561), D::C(0, 5.995, 3.74, 13.471, 0, 10.114), D::C(6.05, 0, 0, 2.638, 2.662, 0),
    D::C(11, 2.278, 7.964, 0, 9.801, 0.883), D::C(15.95, 0, 12.199, 0.883, 14.036, 0), D::C(22, 5.995, 19.338, 0, 22, 2.638),
    D::C(12.595, 18.572, 22, 10.114, 18.26, 13.471), D::L(11, 20),
])], #{}));
BS.add(shape1("plaque", "Plaque", "plaque concave corners label tag", "A rectangle with concave corners", 30, 20, [D::sec([
    D::M("L+4", 0), D::L("R-4", 0), D::A("R", "T+4", "=1.1716"), D::L("R", "B-4"), D::A("R-4", "B", "=1.1716"),
    D::L("L+4", "B"), D::A(0, "B-4", "=1.1716"), D::L(0, "T+4"), D::A("L+4", 0, "=1.1716"),
])], #{}));
BS.add(shape1("donut", "Donut", "donut ring annulus torus", "A ring", 22, 22, [D::sec([D::E(11, 11, 11, 11), D::E(11, 11, 6, 6)])],
    #{ lock: true }));
BS.add(shape1("frame", "Frame", "frame border picture frame hollow rectangle", "A hollow rectangle", 30, 22,
    [D::sec(D::box_rows(0, 0, "R", "B")), D::sec(D::box_rows("L+3", "T+3", "R-3", "B-3"))], #{}));
BS.add(shape1("snip_rectangle", "Snipped Rectangle", "snipped corner rectangle cut corner tag", "A rectangle with a cut corner",
    30, 20, [D::sec(D::poly_rows([0, 0, "R-5", 0, "R", "T+5", "R", "B", 0, "B"]))], #{}));

// --- block arrows --------------------------------------------------------------------------------

let BA = C_cat("arrows", "Block Arrows");

// The head and shaft of a left or right arrow follow control handle 1: the head's start (kept from
// the tip's edge on resize) and the shaft's top edge (in proportion to the height).
let HEAD = #{ v: 30, f: "Controls.Row_1" };
let TAIL = #{ v: 10, f: "Controls.Row_1" };
let SHAFT_TOP = #{ v: 5, f: "Controls.Row_1.Y" };
let SHAFT_BOTTOM = #{ v: 15, f: "Height-Controls.Row_1.Y" };
let HEAD_PROMPT = "Drag to change the head and the shaft";
BA.add(poly1("arrow_right", "Right Arrow", "block arrow right direction next forward",
    "A thick arrow pointing right", 40, 20, [0, SHAFT_TOP, HEAD, SHAFT_TOP, HEAD, 0, "R", 10, HEAD, "B", HEAD, SHAFT_BOTTOM, 0, SHAFT_BOTTOM],
    #{ margin: [1, 5, 10, 5], controls: [#{ x: "R-10", y: 5, prompt: HEAD_PROMPT }] }));
BA.add(poly1("arrow_left", "Left Arrow", "block arrow left direction back previous",
    "A thick arrow pointing left", 40, 20, ["R", SHAFT_TOP, TAIL, SHAFT_TOP, TAIL, 0, 0, 10, TAIL, "B", TAIL, SHAFT_BOTTOM, "R", SHAFT_BOTTOM],
    #{ margin: [10, 5, 1, 5], controls: [#{ x: "L+10", y: 5, prompt: HEAD_PROMPT }] }));
BA.add(poly1("arrow_up", "Up Arrow", "block arrow up direction rise increase",
    "A thick arrow pointing up", 20, 40, [5, "B", 5, "T+10", 0, "T+10", 10, 0, "R", "T+10", 15, "T+10", 15, "B"], #{ margin: [5, 10, 5, 1] }));
BA.add(poly1("arrow_down", "Down Arrow", "block arrow down direction fall decrease",
    "A thick arrow pointing down", 20, 40, [5, 0, 15, 0, 15, "B-10", "R", "B-10", 10, "B", 0, "B-10", 5, "B-10"], #{ margin: [5, 1, 5, 10] }));
BA.add(poly1("arrow_left_right", "Left-Right Arrow", "block arrow double left right both ways exchange",
    "A thick arrow pointing both ways", 50, 20,
    [0, 10, "L+10", 0, "L+10", 5, "R-10", 5, "R-10", 0, "R", 10, "R-10", "B", "R-10", 15, "L+10", 15, "L+10", "B"], #{ margin: [10, 5, 10, 5] }));
BA.add(poly1("arrow_up_down", "Up-Down Arrow", "block arrow double up down vertical both ways",
    "A thick vertical arrow pointing both ways", 20, 50,
    [10, 0, "R", "T+10", 15, "T+10", 15, "B-10", "R", "B-10", 10, "B", 0, "B-10", 5, "B-10", 5, "T+10", 0, "T+10"], #{ margin: [5, 10, 5, 10] }));
BA.add(poly1("arrow_quad", "Quad Arrow", "block arrow quad four way cross move all directions",
    "A four-way arrow", 40, 40, [20, 0, 29, 8, 24, 8, 24, 16, 32, 16, 32, 11, 40, 20, 32, 29, 32, 24, 24, 24, 24, 32, 29, 32, 20, 40,
        11, 32, 16, 32, 16, 24, 8, 24, 8, 29, 0, 20, 8, 11, 8, 16, 16, 16, 16, 8, 11, 8], #{}));
BA.add(shape1("arrow_u_turn", "U-Turn Arrow", "block arrow u turn return back loop",
    "A thick arrow that turns back", 30, 36, [D::sec([
        D::M(0, 36), D::L(0, 12), D::A(24, 12, -12), D::L(24, 24), D::L(30, 24), D::L(21, 34), D::L(12, 24), D::L(18, 24),
        D::L(18, 12), D::A(6, 12, 6), D::L(6, 36), D::L(0, 36),
    ])], #{}));
BA.add(poly1("chevron", "Chevron", "block arrow chevron process step stage",
    "A chevron (process step)", 36, 16, [0, 0, "R-8", 0, "R", 8, "R-8", "B", 0, "B", "L+8", 8], #{ margin: [9, 1, 9, 1] }));
BA.add(poly1("arrow_pentagon", "Pentagon Arrow", "block arrow pentagon home plate step stage",
    "A pentagon arrow (process step)", 36, 16, [0, 0, "R-8", 0, "R", 8, "R-8", "B", 0, "B"], #{ margin: [1, 1, 8, 1] }));
BA.add(poly1("arrow_notched", "Notched Right Arrow", "block arrow notched right",
    "A right arrow with a notched tail", 40, 20, [0, 5, "R-10", 5, "R-10", 0, "R", 10, "R-10", "B", "R-10", 15, 0, 15, "L+5", 10],
    #{ margin: [6, 5, 10, 5] }));
BA.add(shape1("arrow_curved", "Curved Arrow", "block arrow curved circular turn rotate",
    "A thick curved arrow", 36, 22, [D::sec([
        D::M(0, 22), D::A(28, 8, -10), D::L(28, 2), D::L(36, 11), D::L(28, 19), D::L(28, 14), D::A(6, 22, 7), D::L(0, 22),
    ])], #{}));

// --- containers and callouts ---------------------------------------------------------------------

let CC = C_cat("containers", "Containers & Callouts");

CC.add(shape1("container", "Container", "container group box title bar panel section",
    "A box with a title bar", 60, 40, [D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M(0, "T+8"), D::L("R", "T+8")])],
    #{ text: "Container", bold: true, valign: "t", margin: [2, 1.6, 2, 1] }));
CC.add(shape1("swimlane_vertical", "Swimlane (Vertical)", "swimlane lane vertical column pool responsibility",
    "A vertical lane with a header", 40, 90, [D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M(0, "T+8"), D::L("R", "T+8")])],
    #{ fill: "none", text: "Lane", bold: true, valign: "t", margin: [1, 1.6, 1, 1] }));
CC.add(#{ id: "swimlane_horizontal", name: "Swimlane (Horizontal)", keywords: "swimlane lane horizontal row pool responsibility",
    description: "A horizontal lane with a header", shapes: [D::group([
        D::path(0, 0, 100, 36, [D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M("L+8", 0), D::L("L+8", "B")])], #{ fill: "none" }),
        D::text(-14, 14, 36, 8, #{ text: "Lane", bold: true, angle: -90 }),
    ])] });
CC.add(shape1("frame_titled", "Frame", "frame titled frame boundary region tag",
    "A frame with a name tag", 70, 45, [
        D::sec(D::box_rows(0, 0, "R", "B")),
        D::open([D::M(0, "T+6"), D::L("L+20", "T+6"), D::L("L+23", "T+3"), D::L("L+23", 0)]),
    ], #{ fill: "none", text: "Frame", align: "l", valign: "t", margin: [1.5, 0.8, 1, 1] }));
CC.add(shape1("callout_rect", "Rectangular Callout", "callout speech balloon bubble comment rectangular pointer",
    "A callout with a pointer", 40, 28, [D::sec(D::poly_rows([0, 0, "R", 0, "R", "B-8", 16, "B-8",
        #{ v: 6, f: "Controls.Row_1" }, #{ v: 28, f: "Controls.Row_1.Y" }, 10, "B-8", 0, "B-8"]))],
    #{ margin: [1, 1, 1, 9], controls: [#{ x: 6, y: "B", prompt: "Drag to move the pointer" }] }));
CC.add(shape1("callout_rounded", "Rounded Callout", "callout speech balloon bubble comment rounded pointer",
    "A rounded callout with a pointer", 40, 28, [D::sec([
        D::M("L+3", 0), D::L("R-3", 0), D::A("R", "T+3", "=-0.8787"), D::L("R", "B-11"), D::A("R-3", "B-8", "=-0.8787"),
        D::L(16, "B-8"), D::L(6, "B"), D::L(10, "B-8"), D::L("L+3", "B-8"), D::A(0, "B-11", "=-0.8787"), D::L(0, "T+3"),
        D::A("L+3", 0, "=-0.8787"),
    ])], #{ margin: [1, 1, 1, 9] }));
CC.add(shape1("callout_cloud", "Cloud Callout", "callout cloud thought bubble think",
    "A thought bubble", 40, 30, [
        D::sec(D::cloud_rows(21, 11, 16, 8.4, 9)), D::sec([D::E(7.5, 24, 2.2, 1.6)]), D::sec([D::E(3.5, 28.2, 1.3, 1)]),
    ], #{ margin: [3, 1, 1, 9] }));
CC.add(shape1("sticky_note", "Sticky Note", "sticky note post-it memo reminder yellow",
    "A sticky note", 30, 30, [
        D::sec([D::M(0, 0), D::L("R", 0), D::L("R", "B-6"), D::L("R-6", "B"), D::L(0, "B"), D::L(0, 0)]),
        D::open([D::M("R", "B-6"), D::L("R-5", "B-5"), D::L("R-6", "B")]),
    ], #{ fill: "#fff3b0", align: "l", valign: "t", margin: 2, text: "Note" }));
CC.add(#{ id: "title_block", name: "Title Block", keywords: "title block drawing frame sheet revision author legend",
    description: "A drawing title block", shapes: [D::group([
        D::rect(0, 0, 90, 12, #{ text: "Title", bold: true, size: 12 }),
        D::rect(0, 12, 30, 9, #{ text: "Drawn by:", size: 8, align: "l", valign: "t", margin: 1 }),
        D::rect(30, 12, 30, 9, #{ text: "Date:", size: 8, align: "l", valign: "t", margin: 1 }),
        D::rect(60, 12, 30, 9, #{ text: "Rev:", size: 8, align: "l", valign: "t", margin: 1 }),
        D::rect(0, 21, 60, 9, #{ text: "Project:", size: 8, align: "l", valign: "t", margin: 1 }),
        D::rect(60, 21, 30, 9, #{ text: "Sheet 1 of 1", size: 8, align: "l", valign: "t", margin: 1 }),
    ])] });

#{ id: "general", name: "General Shapes", order: 80, categories: [FC, BS, BA, CC] }
