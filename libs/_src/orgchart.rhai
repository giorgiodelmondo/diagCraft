// orgchart.rhai — built-in organisation chart shapes: positions, people, teams and reporting lines.
//
// Every symbol is a master (see shapes.rhai): ordinary diagram shapes that resize, take text, follow
// the format bar and glue connectors. Position boxes hold a name and a title on two lines; levels
// differ by colour. Automatic layout (top to bottom) arranges a
// chart linked with reporting lines.

import "shapes" as D;

fn add(t) {
    this.symbols.push(D::symbol(t));
}

fn one(id, name, keywords, description, s) {
    #{ id: id, name: name, keywords: keywords, description: description, shapes: [s] }
}

// A position box w x h: a rounded rectangle filled `fill`, its text in `ink`.
fn position(w, h, fill, ink, o) {
    o.conns = "box";
    o.fill = fill;
    let s = D::path(0, 0, w, h, [D::sec(D::rounded_rows(1.5))], o);
    s.cells.CharColor = ink;
    s
}

let PO = #{ id: "positions", name: "Positions", symbols: [] };

PO.add(one("executive", "Executive", "org chart executive ceo director president head chief leader",
    "The head of the organisation or of a division",
    position(40, 20, "#1f4e79", "#ffffff", #{ text: "Name\nTitle", bold: true, weight: 0.5 })));
PO.add(one("manager", "Manager", "org chart manager head of department lead supervisor",
    "Leads a department or a team", position(36, 18, "#2e75b6", "#ffffff", #{ text: "Name\nTitle" })));
PO.add(one("position", "Position", "org chart position employee staff role person job box",
    "A member of staff", position(32, 16, "#dbe7f3", "#1f2329", #{ text: "Name\nTitle" })));
PO.add(one("assistant", "Assistant", "org chart assistant secretary staff support aide",
    "Assists a position, placed beside it", position(28, 14, "#f2f2f2", "#1f2329", #{ text: "Name\nAssistant", size: 9 })));
PO.add(one("consultant", "Consultant", "org chart consultant external contractor advisor dashed",
    "Someone outside the line of reports", position(32, 16, "#ffffff", "#1f2329", #{ text: "Name\nConsultant", dash: true })));
PO.add(one("vacancy", "Vacancy", "org chart vacancy open position hiring vacant tbd dashed",
    "A position not filled yet", position(32, 16, "#fbe5d6", "#1f2329", #{ text: "Vacant\nTitle", dash: true, italic: true })));
PO.add(#{ id: "person", name: "Person with Photo", keywords: "org chart person photo picture employee portrait card",
    description: "A position with room for a photo on the left", shapes: [D::group([
        position(44, 18, "#dbe7f3", "#1f2329", #{ text: "Name\nTitle", margin: [16, 1, 1, 1] }),
        D::path(2, 2.5, 12, 13, [
            D::sec(D::box_rows(0, 0, "R", "B")),
            D::open([D::E(6, 4.5, 2.6, 2.6)]),
            D::open([D::M(1.5, 12.5), D::A(10.5, 12.5, -4.2)]),
        ], #{ fill: "#f2f2f2", weight: 0.25, lock: true }),
    ])] });

let TM = #{ id: "teams", name: "Teams & Units", symbols: [] };

TM.add(one("team", "Team Frame", "org chart team unit group department division frame container",
    "Frames the positions of a team", D::path(0, 0, 90, 50, [D::sec(D::rounded_rows(3))],
        #{ text: "Team", valign: "t", align: "l", fill: "#f7f9fc", dash: 4, margin: [2.5, 1.5, 2, 1] })));
TM.add(one("department", "Department", "org chart department unit division business area box",
    "A department, without a named person", D::path(0, 0, 36, 14, [D::sec(D::rounded_rows(1.5))],
        #{ text: "Department", bold: true, fill: "#fff2cc", conns: "box" })));
TM.add(one("location", "Location", "org chart location site office branch place",
    "A site or an office", D::path(0, 0, 32, 12, [
        D::sec(D::box_rows(0, 0, "R", "B")),
        D::open([D::M("L+2", "C-0.5"), D::L("L+4.5", "C-3"), D::L("L+7", "C-0.5")]),
        D::open(D::box_rows("L+2.8", "C-0.5", "L+6.2", "C+3")),
    ], #{ text: "Location", fill: "#e2f0d9", margin: [7, 1, 1, 1], conns: "box" })));

let LN = #{ id: "lines", name: "Reporting Lines", symbols: [] };

LN.add(one("reports_to", "Reports To", "org chart reporting line reports to manager link hierarchy",
    "A solid line of report", D::connector(0, 0, 0, 20, #{ weight: 0.5 })));
LN.add(one("dotted_line", "Dotted-Line Report", "org chart dotted line report matrix secondary functional",
    "A secondary (functional) line of report", D::connector(0, 0, 0, 20, #{ dash: 3, weight: 0.5 })));
LN.add(one("assistant_line", "Assistant Line", "org chart assistant line staff side straight",
    "Joins an assistant to the position it assists", D::connector(0, 0, 20, 0, #{ route: "straight", weight: 0.5 })));

#{ id: "orgchart", name: "Organisation Chart", order: 74, categories: [PO, TM, LN] }
