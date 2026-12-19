// floorplan.rhai — built-in floor plan shapes: walls, openings, rooms, furniture and fixtures.
//
// Every symbol is a master (see shapes.rhai): ordinary diagram shapes that resize, take text, follow
// the format bar and glue connectors. Sizes suit a page drawn at 1:50 (Page Setup → drawing scale):
// a 900 mm door is 18 mm on paper. Doors and fixtures keep their aspect ratio; walls and windows
// stretch along their length.

import "shapes" as D;

fn add(t) {
    this.symbols.push(D::symbol(t));
}

fn one(id, name, keywords, description, s) {
    #{ id: id, name: name, keywords: keywords, description: description, shapes: [s] }
}

// A thin outline (furniture and fixtures).
fn thin(o) {
    o.weight = 0.25;
    o
}

let WL = #{ id: "walls", name: "Walls & Openings", symbols: [] };

WL.add(one("wall", "Wall", "floor plan wall partition structure thick solid",
    "A wall 200 mm thick; stretch it to its length", D::rect(0, 0, 100, 4, #{ fill: "#595959", weight: 0.35 })));
WL.add(one("thin_wall", "Partition Wall", "floor plan partition wall thin stud drywall",
    "A partition 100 mm thick", D::rect(0, 0, 100, 2, #{ fill: "#a6a6a6", weight: 0.25 })));
WL.add(one("door", "Door", "floor plan door single swing opening leaf arc entrance",
    "A single door (900 mm) with its swing", D::path(0, 0, 18, 18, [
        D::open([D::M(0, 18), D::L(0, 0)]),
        D::open([D::M(0, 0), D::A(18, 18, -5.272)]),
    ], #{ fill: "none", lock: true, weight: 0.35 })));
WL.add(one("double_door", "Double Door", "floor plan double door two leaves swing opening entrance",
    "Two leaves of 750 mm", D::path(0, 0, 30, 15, [
        D::open([D::M(0, 15), D::L(0, 0), D::A(15, 15, -4.393)]),
        D::open([D::M(30, 15), D::L(30, 0), D::A(15, 15, 4.393)]),
    ], #{ fill: "none", lock: true, weight: 0.35 })));
WL.add(one("sliding_door", "Sliding Door", "floor plan sliding door pocket slide opening",
    "Two sliding panels", D::path(0, 0, 30, 4, [
        D::sec(D::box_rows(0, 0, 16, 1.6)), D::sec(D::box_rows(14, 2.4, 30, 4)),
    ], #{ weight: 0.25 })));
WL.add(one("window", "Window", "floor plan window glazing pane opening wall",
    "A window in a 200 mm wall; stretch it to its width", D::path(0, 0, 24, 4, [
        D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M(0, 1.6), D::L("R", 1.6), D::M(0, 2.4), D::L("R", 2.4)]),
    ], #{ weight: 0.25 })));
WL.add(one("opening", "Opening", "floor plan opening doorway gap passage archway",
    "A doorway without a door", D::path(0, 0, 18, 4, [
        D::open([D::M(0, 0), D::L(0, "B"), D::M("R", 0), D::L("R", "B")]),
        D::open([D::M(0, 2), D::L("R", 2)]),
    ], #{ fill: "none", dash: 2, weight: 0.25 })));
WL.add(one("column", "Column", "floor plan column pillar post structure square",
    "A 400 mm column", D::rect(0, 0, 8, 8, #{ fill: "#595959", lock: true })));

let RM = #{ id: "rooms", name: "Rooms & Stairs", symbols: [] };

RM.add(one("room", "Room", "floor plan room space area office kitchen bedroom label",
    "A room with its name and area", D::rect(0, 0, 80, 60,
        #{ text: "Room\n12 m²", fill: "#f7f4ee", weight: 0.25, conns: "box" })));
RM.add(one("stairs", "Stairs", "floor plan stairs staircase steps flight up arrow",
    "A straight flight with its direction", D::path(0, 0, 20, 50, [
        D::sec(D::box_rows(0, 0, "R", "B")),
        D::open([
            D::M(0, 5), D::L("R", 5), D::M(0, 10), D::L("R", 10), D::M(0, 15), D::L("R", 15), D::M(0, 20), D::L("R", 20),
            D::M(0, 25), D::L("R", 25), D::M(0, 30), D::L("R", 30), D::M(0, 35), D::L("R", 35), D::M(0, 40), D::L("R", 40),
            D::M(0, 45), D::L("R", 45),
        ]),
        D::open([D::M(10, 46), D::L(10, 4), D::M(8, 7), D::L(10, 4), D::L(12, 7)]),
    ], #{ weight: 0.25 })));
RM.add(one("dimension", "Dimension Line", "floor plan dimension measure length distance arrow",
    "A dimension line; type its length as the text", D::connector(0, 0, 50, 0,
        #{ begin: 1, end: 1, route: "straight", text: "2.50 m", weight: 0.18 })));

let FU = #{ id: "furniture", name: "Furniture", symbols: [] };

FU.add(one("table", "Table", "floor plan table dining rectangular meeting desk furniture",
    "A 1600 x 800 mm table", D::rect(0, 0, 32, 16, thin(#{}))));
FU.add(one("round_table", "Round Table", "floor plan round table circular dining furniture",
    "A table 1000 mm across", D::ellipse(0, 0, 20, 20, thin(#{ lock: true }))));
FU.add(one("chair", "Chair", "floor plan chair seat furniture",
    "A chair (450 mm)", D::path(0, 0, 9, 9, [
        D::sec(D::box_rows(0, 1.8, 9, 9)), D::sec(D::box_rows(0.5, 0, 8.5, 1.8)),
    ], thin(#{ lock: true }))));
FU.add(one("desk", "Desk", "floor plan desk office workstation computer furniture",
    "A 1400 x 700 mm desk with its chair", D::path(0, 0, 28, 22, [
        D::sec(D::box_rows(0, 0, 28, 14)),
        D::sec(D::box_rows(9.5, 15, 18.5, 22)),
    ], thin(#{ lock: true }))));
FU.add(one("sofa", "Sofa", "floor plan sofa couch settee three seater furniture",
    "A three-seat sofa (2000 mm)", D::path(0, 0, 40, 18, [
        D::sec(D::box_rows(0, 0, 40, 18)),
        D::open([D::M(4, 4), D::L(36, 4), D::L(36, 18), D::M(4, 4), D::L(4, 18), D::M(15, 4), D::L(15, 18), D::M(25, 4), D::L(25, 18)]),
    ], thin(#{ lock: true }))));
FU.add(one("bed", "Double Bed", "floor plan bed double queen bedroom sleep furniture",
    "A 1600 x 2000 mm bed", D::path(0, 0, 32, 40, [
        D::sec(D::box_rows(0, 0, 32, 40)),
        D::open(D::box_rows(2.5, 2, 14.5, 8)), D::open(D::box_rows(17.5, 2, 29.5, 8)),
        D::open([D::M(0, 11), D::L(32, 11)]),
    ], thin(#{ lock: true }))));
FU.add(one("single_bed", "Single Bed", "floor plan bed single twin bedroom sleep furniture",
    "A 900 x 2000 mm bed", D::path(0, 0, 18, 40, [
        D::sec(D::box_rows(0, 0, 18, 40)), D::open(D::box_rows(2.5, 2, 15.5, 8)), D::open([D::M(0, 11), D::L(18, 11)]),
    ], thin(#{ lock: true }))));
FU.add(one("wardrobe", "Wardrobe", "floor plan wardrobe closet cupboard storage furniture",
    "A wardrobe 600 mm deep", D::path(0, 0, 30, 12, [
        D::sec(D::box_rows(0, 0, "R", "B")), D::open([D::M(0, "B"), D::L("R", 0)]),
    ], thin(#{}))));

let FX = #{ id: "fixtures", name: "Kitchen & Bath", symbols: [] };

FX.add(one("toilet", "Toilet", "floor plan toilet wc lavatory bathroom fixture",
    "A toilet", D::path(0, 0, 8, 14, [
        D::sec(D::box_rows(0, 0, 8, 3.5)),
        D::sec([D::E(4, 9, 3.5, 4.5)]),
    ], thin(#{ lock: true }))));
FX.add(one("basin", "Washbasin", "floor plan washbasin sink lavatory bathroom fixture",
    "A washbasin", D::path(0, 0, 12, 9, [
        D::sec(D::box_rows(0, 0, 12, 9)), D::open([D::E(6, 5, 4, 3)]),
    ], thin(#{ lock: true }))));
FX.add(one("bathtub", "Bathtub", "floor plan bathtub bath tub bathroom fixture",
    "A 1700 x 750 mm bathtub", D::path(0, 0, 34, 15, [
        D::sec(D::box_rows(0, 0, 34, 15)),
        D::open([D::M(8.5, 2), D::L(25.5, 2), D::A(25.5, 13, -5.5), D::L(8.5, 13), D::A(8.5, 2, -5.5)]),
    ], thin(#{ lock: true }))));
FX.add(one("shower", "Shower", "floor plan shower tray cubicle bathroom fixture",
    "A 900 x 900 mm shower tray", D::path(0, 0, 18, 18, [
        D::sec(D::box_rows(0, 0, 18, 18)), D::open([D::M(0, 0), D::L(18, 18), D::M(18, 0), D::L(0, 18)]),
        D::open([D::E(9, 9, 1.2, 1.2)]),
    ], thin(#{ lock: true }))));
FX.add(one("kitchen_sink", "Kitchen Sink", "floor plan kitchen sink double bowl fixture",
    "A double-bowl sink", D::path(0, 0, 24, 12, [
        D::sec(D::box_rows(0, 0, 24, 12)), D::open(D::box_rows(1.5, 1.5, 11, 10.5)), D::open(D::box_rows(13, 1.5, 22.5, 10.5)),
    ], thin(#{ lock: true }))));
FX.add(one("cooktop", "Cooktop", "floor plan cooktop hob stove burners kitchen fixture",
    "A four-burner cooktop", D::path(0, 0, 12, 12, [
        D::sec(D::box_rows(0, 0, 12, 12)),
        D::open([D::E(3.2, 3.2, 2, 2)]), D::open([D::E(8.8, 3.2, 2, 2)]),
        D::open([D::E(3.2, 8.8, 2, 2)]), D::open([D::E(8.8, 8.8, 2, 2)]),
    ], thin(#{ lock: true }))));
FX.add(one("counter", "Counter", "floor plan counter worktop kitchen cabinet base unit",
    "A worktop 600 mm deep; stretch it to its length", D::rect(0, 0, 60, 12, thin(#{ fill: "#f2f2f2" }))));

#{ id: "floorplan", name: "Floor Plan", order: 76, categories: [WL, RM, FU, FX] }
