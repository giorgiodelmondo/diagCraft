// shapes.rhai — builds master shapes: library symbols that place ordinary diagram shapes (resizable,
// with editable text, formatted by the format bar, connectable) instead of a fixed-geometry symbol.
// Imported by the shape library scripts (`import "shapes" as D;`).
//
// A master symbol is `D::symbol(#{ id, name, keywords, description, shapes: [items] })`; it is
// written to the category file with a `shapes` array, each entry a shape in the `.diagcraft` page
// format (kind, cells, text, geometry, connections; connectors with begin / end). Items are shapes
// built here, or groups `D::group([items])` (nested groups allowed); `D::symbol` gives every shape a
// deterministic id and points group members to their group with `GroupId`.
//
// Coordinates are master millimetres, y down; a 2-D shape is given by its top-left corner and size:
//   D::rect(x, y, w, h, o)      a Rectangle shape        D::ellipse(x, y, w, h, o)   an Ellipse
//   D::diamond(x, y, w, h, o)   a Diamond                D::text(x, y, w, h, o)      a Text shape
//   D::path(x, y, w, h, sections, o)   a Path shape with its own geometry
//   D::connector(x1, y1, x2, y2, o)    a free connector
// The options map `o` (may be left out):
//   text: "..."          the shape's text
//   size: 10             font size, pt              bold / italic / underline: true
//   align: "l"|"c"|"r"   horizontal alignment       valign: "t"|"m"|"b"   vertical alignment
//   margin: mm or [left, top, right, bottom] in mm (the text block inside the shape box)
//   fill: "#rrggbb" | "none"     line: "#rrggbb" | "none"     dash: true or a LinePattern (2 dashed)
//   weight: line weight, mm      conns: "box" (edge midpoints) or [[x, y], [x, y, dirx, diry], ...]
//   lock: true (keep the aspect ratio when resized)       angle: degrees clockwise
//   label: [cx, cy, w, h]  the text block in shape-local mm (may lie outside the shape, e.g. below)
//   controls: [#{ x, y, xcon, ycon, prompt }, ...]  control handles of a Path shape (Controls rows
//     Row_1, Row_2...): x and y are coordinates as for geometry rows (a number moves in proportion,
//     an anchored string keeps its distance from the edge); xcon / ycon the VSDX behaviour codes
//     (0 proportional, 1 locked, 2 from the left / bottom, 3 from the centre, 4 from the right /
//     top; default from the coordinate); prompt the handle's tip. Geometry formulas refer to them
//     as Controls.Row_1 (X) and Controls.Row_1.Y.
// Connectors: begin / end (arrow heads: 0 none, 1 filled triangle, 2 open arrow, 3 open triangle,
//   5 wide filled, 10 open circle, 20 filled circle, 22 filled diamond, 23 open diamond),
//   route: "orthogonal" | "straight", via: [[x, y], ...] waypoints, text, size, dash.
//
// Geometry: sections are `D::sec(rows)` (closed: filled and stroked), `D::open(rows)` (stroked
// only) or `D::fillonly(rows)`; rows are `D::M(x, y)`, `D::L(x, y)`, `D::A(x, y, bow)` (circular
// arc through its bow, see below),
// `D::C(x, y, ax, ay, bx, by)` (cubic), `D::Q(x, y, ax, ay)` and `D::E(cx, cy, rx, ry)` (ellipse),
// in shape-local mm (origin at the shape's top-left). A coordinate is
//   - a number: proportional, it scales with the shape;
//   - an anchored string, fixed distance from an edge when the shape is resized: "L+3" / "R-3"
//     (from the left / right edge), "T+3" / "B-3" (top / bottom), "C", "C+2" (from the centre);
//   - a map #{ v: value at this size, f: "ShapeSheet formula" } (local inches, y up).
// A bow is a number (scales with the shape), "=1.2" (fixed mm) or #{ v, f }.
// ArcTo bows follow the model: travelling clockwise on screen, a negative bow bulges outwards.
// Anchored values become geometry formulas, which the formula engine re-evaluates on every resize.

// The default look of new shapes: dark ink, white paper (the format bar changes them as usual).
fn ink() { "#1f2329" }
fn paper() { "#ffffff" }
fn weight() { 0.35 }
fn font() { 10 }

private fn has(o, key) { o != () && o[key] != () }
private fn opt(o, key, fallback) { if has(o, key) { o[key] } else { fallback } }
private fn inch(mm) { S::r(mm / 25.4 * 10000.0) / 10000.0 }

// --- cells ---------------------------------------------------------------------------------------

// The text cells of `o` added to `c`.
private fn text_cells(c, o) {
    let st = 0;
    if opt(o, "bold", false) { st += 1 }
    if opt(o, "italic", false) { st += 2 }
    if opt(o, "underline", false) { st += 4 }
    if st != 0 { c.CharStyle = st }
    if has(o, "align") {
        c.HorzAlign = switch o.align { "l" => 0, "r" => 2, _ => 1 };
    }
    if has(o, "valign") {
        c.VerticalAlign = switch o.valign { "t" => 0, "b" => 2, _ => 1 };
    }
    if has(o, "margin") {
        let m = o.margin;
        if type_of(m) != "array" { m = [m, m, m, m] }
        c.LeftMargin = inch(m[0]);
        c.TopMargin = inch(m[1]);
        c.RightMargin = inch(m[2]);
        c.BottomMargin = inch(m[3]);
    }
    c
}

// Line, fill and font cells of a 2-D shape.
private fn look(c, o) {
    c.LineWeight = opt(o, "weight", weight());
    let line = opt(o, "line", ink());
    c.LineColor = if line == "none" { ink() } else { line };
    c.LinePattern = if line == "none" { 0 } else if has(o, "dash") { if o.dash == true { 2 } else { o.dash } } else { 1 };
    let fill = opt(o, "fill", paper());
    c.FillForegnd = if fill == "none" { paper() } else { fill };
    c.FillPattern = if fill == "none" { 0 } else { 1 };
    c.CharSize = opt(o, "size", font());
    c.CharColor = ink();
    if has(o, "label") {
        // a text block of its own (shape-local mm, scaling with the shape), e.g. below a figure
        c["User.ldTxtX"] = o.label[0];
        c["User.ldTxtY"] = o.label[1];
        c["User.ldTxtW"] = o.label[2];
        c["User.ldTxtH"] = o.label[3];
    }
    text_cells(c, o)
}

// The box cells of a 2-D shape at (x, y) (top-left) with size (w, h).
private fn box_cells(x, y, w, h, o) {
    let c = #{ PinX: S::r(x + w / 2.0), PinY: S::r(y + h / 2.0), Width: S::r(w), Height: S::r(h), Angle: opt(o, "angle", 0) };
    if opt(o, "lock", false) { c.LockAspect = 1 }
    look(c, o)
}

// Connection points: "box" = the midpoints of the box edges, leaving outwards; or a list.
private fn conns(w, h, spec) {
    if spec == () { return [] }
    if type_of(spec) == "string" {
        return [
            #{ x: S::r(w / 2.0), y: 0, dirX: 0, dirY: -1 },
            #{ x: S::r(w), y: S::r(h / 2.0), dirX: 1, dirY: 0 },
            #{ x: S::r(w / 2.0), y: S::r(h), dirX: 0, dirY: 1 },
            #{ x: 0, y: S::r(h / 2.0), dirX: -1, dirY: 0 },
        ];
    }
    let out = [];
    for p in spec {
        let cp = #{ x: S::r(p[0]), y: S::r(p[1]) };
        if p.len() >= 4 {
            cp.dirX = p[2];
            cp.dirY = p[3];
        }
        out.push(cp);
    }
    out
}

private fn shape(kind, cells, o, w, h) {
    let s = #{ kind: kind, cells: cells };
    if has(o, "text") { s.text = o.text }
    let cp = conns(w, h, opt(o, "conns", ()));
    if cp.len() > 0 { s.connections = cp }
    s
}

// --- 2-D shapes ----------------------------------------------------------------------------------

fn rect(x, y, w, h) { rect(x, y, w, h, #{}) }
fn rect(x, y, w, h, o) { shape("Rectangle", box_cells(x, y, w, h, o), o, w, h) }
fn ellipse(x, y, w, h) { ellipse(x, y, w, h, #{}) }
fn ellipse(x, y, w, h, o) { shape("Ellipse", box_cells(x, y, w, h, o), o, w, h) }
fn diamond(x, y, w, h) { diamond(x, y, w, h, #{}) }
fn diamond(x, y, w, h, o) { shape("Diamond", box_cells(x, y, w, h, o), o, w, h) }

// A Text shape: no line, no fill.
fn text(x, y, w, h, o) {
    let o2 = o;
    o2.fill = "none";
    o2.line = "none";
    shape("Text", box_cells(x, y, w, h, o2), o2, w, h)
}

// A Path shape drawing `sections` (see the rows below) in its box.
fn path(x, y, w, h, sections) { path(x, y, w, h, sections, #{}) }
fn path(x, y, w, h, sections, o) {
    let s = shape("Path", box_cells(x, y, w, h, o), o, w, h);
    let secs = [];
    for sec in sections {
        let rows = [];
        for r in sec.rows { rows.push(resolve_row(r, w, h)) }
        let out = #{ rows: rows };
        if sec.noFill == true { out.noFill = true }
        if sec.noLine == true { out.noLine = true }
        secs.push(out);
    }
    s.geometry = #{ refWidth: S::r(w), refHeight: S::r(h), sections: secs };
    if has(o, "controls") { s.cells = control_cells(s.cells, o.controls, w, h) }
    s
}

// The behaviour code of an anchored coordinate: from its edge, else proportional.
private fn con_of(v) {
    if type_of(v) != "string" { return 0 }
    switch v.sub_string(0, 1) { "L" => 2, "B" => 2, "C" => 3, "R" => 4, "T" => 4, _ => 0 }
}

// The Controls rows of `list` (see `controls` above) as `Control.Row_<n>.<cell>` cells: positions
// in inches from the bottom-left corner, y up.
private fn control_cells(c, list, w, h) {
    let n = 0;
    for k in list {
        n += 1;
        let row = `Control.Row_${n}.`;
        let x = coord(k.x, true, w, h);
        let y = coord(k.y, false, w, h);
        let fx = if x[1] != () { x[1] } else { "Width*" + fnum(x[0] / w) };
        let fy = if y[1] != () { y[1] } else { "Height*" + fnum((h - y[0]) / h) };
        c[row + "X"] = #{ v: inch(x[0]), f: fx };
        c[row + "Y"] = #{ v: inch(h - y[0]), f: fy };
        c[row + "XDyn"] = #{ v: inch(x[0]), f: `Controls.Row_${n}` };
        c[row + "YDyn"] = #{ v: inch(h - y[0]), f: `Controls.Row_${n}.Y` };
        c[row + "XCon"] = opt(k, "xcon", con_of(k.x));
        c[row + "YCon"] = opt(k, "ycon", con_of(k.y));
        c[row + "CanGlue"] = 0;
        c[row + "Prompt"] = opt(k, "prompt", "");
    }
    c
}

// --- geometry ------------------------------------------------------------------------------------

fn sec(rows) { #{ rows: rows } }
fn open(rows) { #{ rows: rows, noFill: true } }
fn fillonly(rows) { #{ rows: rows, noLine: true } }

fn M(x, y) { #{ t: "MoveTo", x: x, y: y } }
fn L(x, y) { #{ t: "LineTo", x: x, y: y } }
fn A(x, y, bow) { #{ t: "ArcTo", x: x, y: y, a: bow } }
fn C(x, y, ax, ay, bx, by) { #{ t: "CubicTo", x: x, y: y, a: ax, b: ay, c: bx, d: by } }
fn Q(x, y, ax, ay) { #{ t: "QuadTo", x: x, y: y, a: ax, b: ay } }
// An ellipse centred at (cx, cy) with radii rx, ry (a closed section of its own; proportional
// numbers only).
fn E(cx, cy, rx, ry) { #{ t: "Ellipse", x: cx, y: cy, a: cx + rx, b: cy, c: cx, d: cy + ry } }

// A rectangle as rows (closed), from (x0, y0) to (x1, y1).
fn box_rows(x0, y0, x1, y1) { [M(x0, y0), L(x1, y0), L(x1, y1), L(x0, y1), L(x0, y0)] }
// A closed polygon from a flat list [x0, y0, x1, y1, ...].
fn poly_rows(pts) {
    let rows = [M(pts[0], pts[1])];
    let i = 2;
    while i < pts.len() {
        rows.push(L(pts[i], pts[i + 1]));
        i += 2;
    }
    rows.push(L(pts[0], pts[1]));
    rows
}
// A rounded rectangle (w x h) with fixed corner radius r: rows, clockwise from the top-left.
fn rounded_rows(r) {
    let b = "=" + tostring(-r * 0.2929);
    [
        M(`L+${r}`, 0), L(`R-${r}`, 0), A("R", `T+${r}`, b), L("R", `B-${r}`), A(`R-${r}`, "B", b),
        L(`L+${r}`, "B"), A(0, `B-${r}`, b), L(0, `T+${r}`), A(`L+${r}`, 0, b),
    ]
}

// A rounded rectangle (w x h) whose corner radius is control handle 1 (`radius_control(r)`), at
// most half the width and the height: rows, clockwise from the top-left.
fn rounded_control_rows(r, w, h) {
    let k = "MIN(Controls.Row_1,Width*0.5,Height*0.5)";
    let b = #{ v: S::r(-r * 0.2929), f: "-" + k + "*0.2929" };
    let left = #{ v: r, f: k };
    let right = #{ v: w - r, f: "Width-" + k };
    let top = #{ v: r, f: "Height-" + k };
    let bottom = #{ v: h - r, f: k };
    [M(left, 0), L(right, 0), A("R", top, b), L("R", bottom), A(right, "B", b), L(left, "B"), A(0, bottom, b), L(0, top), A(left, 0, b)]
}
// The control handle of `rounded_control_rows`: on the top edge, r from the left corner.
fn radius_control(r) { #{ x: `L+${r}`, y: "T", ycon: 1, prompt: "Drag to change the corner radius" } }

private fn fnum(v) {
    let t = tostring(S::r(v));
    if t.ends_with(".0") { t.sub_string(0, t.len() - 2) } else { t }
}

// A coordinate on one axis: [value at this size, formula or ()].
private fn coord(v, horizontal, w, h) {
    if type_of(v) == "map" { return [v.v, v.f] }
    if type_of(v) != "string" { return [S::r(v), ()] }
    let edge = v.sub_string(0, 1);
    let rest = v.sub_string(1);
    let off = if rest == "" { 0.0 } else { parse_float(rest) };
    let size = if horizontal { w } else { h };
    let base = switch edge { "L" => 0.0, "T" => 0.0, "C" => size / 2.0, _ => size };
    let value = S::r(base + off);
    // formulas are y-up: from the top is Height minus the offset, from the bottom the offset
    let up = if horizontal { off } else { -off };
    let expr = switch edge { "L" => "", "T" => "Height", "C" => if horizontal { "Width*0.5" } else { "Height*0.5" }, _ => if horizontal { "Width" } else { "" } };
    if expr == "" { return [value, fnum(up) + " mm"] }
    if off == 0.0 { return [value, expr] }
    [value, expr + (if up < 0.0 { "-" } else { "+" }) + fnum(math::abs(up)) + " mm"]
}

// A bow: number (proportional), "=v" (fixed mm) or #{ v, f }.
private fn bow(v) {
    if type_of(v) == "map" { return [v.v, v.f] }
    if type_of(v) == "string" {
        let mm = parse_float(v.sub_string(1));
        return [S::r(mm), fnum(mm) + " mm"];
    }
    [S::r(v), ()]
}

private fn resolve_row(r, w, h) {
    let out = #{ t: r.t };
    let f = #{};
    let x = coord(r.x, true, w, h);
    out.x = x[0];
    if x[1] != () { f.X = x[1] }
    let y = coord(r.y, false, w, h);
    out.y = y[0];
    if y[1] != () { f.Y = y[1] }
    if r.t == "ArcTo" {
        let a = bow(r.a);
        out.a = a[0];
        if a[1] != () { f.A = a[1] }
    } else if r.t == "Ellipse" {
        // (a, b) the end of the horizontal axis, (c, d) the end of the vertical one
        out.a = S::r(r.a);
        out.b = S::r(r.b);
        out.c = S::r(r.c);
        out.d = S::r(r.d);
    } else if r.t == "CubicTo" || r.t == "QuadTo" {
        let a = coord(r.a, true, w, h);
        let b = coord(r.b, false, w, h);
        out.a = a[0];
        out.b = b[0];
        if a[1] != () { f.A = a[1] }
        if b[1] != () { f.B = b[1] }
        if r.t == "CubicTo" {
            let c = coord(r.c, true, w, h);
            let d = coord(r.d, false, w, h);
            out.c = c[0];
            out.d = d[0];
            if c[1] != () { f.C = c[1] }
            if d[1] != () { f.D = d[1] }
        }
    }
    if f.len() > 0 { out.f = f }
    out
}

// --- connectors ----------------------------------------------------------------------------------

fn connector(x1, y1, x2, y2) { connector(x1, y1, x2, y2, #{}) }
fn connector(x1, y1, x2, y2, o) {
    let c = #{
        LineWeight: opt(o, "weight", weight()), LineColor: ink(),
        LinePattern: if has(o, "dash") { if o.dash == true { 2 } else { o.dash } } else { 1 },
        BeginArrow: opt(o, "begin", 0), EndArrow: opt(o, "end", 0),
        RouteStyle: opt(o, "route", "orthogonal"),
        CharSize: opt(o, "size", 9), CharColor: ink(),
    };
    c = text_cells(c, o);
    if has(o, "via") {
        let text = "";
        for p in o.via {
            if text != "" { text += ";" }
            text += fnum(p[0]) + "," + fnum(p[1]);
        }
        c["User.ldWaypoints"] = text;
    }
    let s = #{
        kind: "Connector", cells: c,
        begin: #{ mode: "free", x: S::r(x1), y: S::r(y1) },
        end: #{ mode: "free", x: S::r(x2), y: S::r(y2) },
    };
    if has(o, "text") { s.text = o.text }
    s
}

// --- groups and symbols --------------------------------------------------------------------------

// A group of items (shapes or groups); its box frames the members.
fn group(items) { #{ group: items } }

private fn uid(i) {
    let s = `${i + 1}`;
    while s.len() < 12 { s = "0" + s }
    "00000000-0000-4000-8000-" + s
}

// [x0, y0, x1, y1] of the 2-D shapes among `items` (groups included), or ().
private fn bounds(items) {
    let b = ();
    for it in items {
        let r = ();
        if it.group != () {
            r = bounds(it.group);
        } else if it.kind != "Connector" {
            let c = it.cells;
            let hw = c.Width / 2.0;
            let hh = c.Height / 2.0;
            if math::abs(c.Angle) == 90 || math::abs(c.Angle) == 270 {
                // quarter turns: the box on the page is turned
                hw = c.Height / 2.0;
                hh = c.Width / 2.0;
            }
            r = [c.PinX - hw, c.PinY - hh, c.PinX + hw, c.PinY + hh];
        }
        if r == () { continue }
        if b == () {
            b = r;
        } else {
            b = [math::min(b[0], r[0]), math::min(b[1], r[1]), math::max(b[2], r[2]), math::max(b[3], r[3])];
        }
    }
    b
}

private fn flatten(list, items, parent) {
    for it in items {
        if it.group != () {
            let b = bounds(it.group);
            let g = #{
                kind: "Group",
                cells: #{
                    PinX: S::r((b[0] + b[2]) / 2.0), PinY: S::r((b[1] + b[3]) / 2.0),
                    Width: S::r(b[2] - b[0]), Height: S::r(b[3] - b[1]), Angle: 0, FillPattern: 0, LinePattern: 0,
                },
            };
            let gid = uid(list.len());
            g.id = gid;
            if parent != () { g.cells.GroupId = parent }
            list.push(g);
            list = flatten(list, it.group, gid);
        } else {
            let s = it;
            s.id = uid(list.len());
            if parent != () { s.cells.GroupId = parent }
            list.push(s);
        }
    }
    list
}

// A master symbol: #{ id, name, keywords, description, shapes: [items] }.
fn symbol(t) {
    let out = #{ id: t.id, name: t.name, shapes: flatten([], t.shapes, ()) };
    if t.keywords != () { out.keywords = t.keywords }
    if t.description != () { out.description = t.description }
    out
}

// --- shape outlines ------------------------------------------------------------------------------

// A flat point list [x0, y0, x1, y1, ...] fitted into the box w x h.
fn fit(pts, w, h) {
    let x0 = pts[0];
    let x1 = pts[0];
    let y0 = pts[1];
    let y1 = pts[1];
    let i = 0;
    while i < pts.len() {
        x0 = math::min(x0, pts[i]);
        x1 = math::max(x1, pts[i]);
        y0 = math::min(y0, pts[i + 1]);
        y1 = math::max(y1, pts[i + 1]);
        i += 2;
    }
    let out = [];
    i = 0;
    while i < pts.len() {
        out.push(S::r((pts[i] - x0) / (x1 - x0) * w));
        out.push(S::r((pts[i + 1] - y0) / (y1 - y0) * h));
        i += 2;
    }
    out
}

// A regular n-gon (a vertex on top) fitted into w x h, as rows.
fn ngon_rows(n, w, h) { star_rows(n, 1.0, w, h) }

// A star with n points (inner radius `inner`, outer 1) fitted into w x h, as rows.
fn star_rows(n, inner, w, h) {
    let k = if inner == 1.0 { n } else { 2 * n };
    let pts = [];
    for i in 0..k {
        let a = -math::pi / 2.0 + i * 2.0 * math::pi / k;
        let r = if inner != 1.0 && i % 2 == 1 { inner } else { 1.0 };
        pts.push(r * math::cos(a));
        pts.push(r * math::sin(a));
    }
    poly_rows(fit(pts, w, h))
}

// A box in perspective (cube, node) with a fixed depth d: [silhouette, inner edges].
fn box3d(d) {
    [
        sec([M(0, `T+${d}`), L(`L+${d}`, 0), L("R", 0), L("R", `B-${d}`), L(`R-${d}`, "B"), L(0, "B"), L(0, `T+${d}`)]),
        open([M(0, `T+${d}`), L(`R-${d}`, `T+${d}`), L(`R-${d}`, "B"), M(`R-${d}`, `T+${d}`), L("R", 0)]),
    ]
}

// An upright cylinder whose end ellipses have the fixed half height ry: [body, front of the top].
fn cylinder(ry) {
    let k = ry / 3.0;
    let f = ry * 7.0 / 3.0;
    [
        sec([
            M(0, `T+${ry}`), L(0, `B-${ry}`), C("R", `B-${ry}`, 0, `B+${k}`, "R", `B+${k}`), L("R", `T+${ry}`),
            C(0, `T+${ry}`, "R", `T-${k}`, 0, `T-${k}`),
        ]),
        open([M(0, `T+${ry}`), C("R", `T+${ry}`, 0, `T+${f}`, "R", `T+${f}`)]),
    ]
}

// A cylinder lying on its side, end ellipses of fixed half width rx: [body, front of the right end].
fn hcylinder(rx) {
    let k = rx / 3.0;
    let f = rx * 7.0 / 3.0;
    [
        sec([
            M(`L+${rx}`, 0), L(`R-${rx}`, 0), C(`R-${rx}`, "B", `R+${k}`, 0, `R+${k}`, "B"), L(`L+${rx}`, "B"),
            C(`L+${rx}`, 0, `L-${k}`, "B", `L-${k}`, 0),
        ]),
        open([M(`R-${rx}`, 0), C(`R-${rx}`, "B", `R-${f}`, 0, `R-${f}`, "B")]),
    ]
}

// A document (wavy bottom edge) in the box (x0, y0)-(x1, y1) of a w x h shape, proportional rows.
fn document_rows(x0, y0, x1, y1) {
    let w = x1 - x0;
    let h = y1 - y0;
    let yb = y0 + 0.82 * h;
    [
        M(x0, y0), L(x1, y0), L(x1, yb),
        C(x0 + 0.5 * w, yb, x0 + 0.8 * w, y0 + 0.64 * h, x0 + 0.7 * w, y0 + 0.64 * h),
        C(x0, yb, x0 + 0.3 * w, y0 + 1.0 * h, x0 + 0.2 * w, y0 + 1.0 * h),
        L(x0, y0),
    ]
}

// A cloud of n bumps round the ellipse (cx, cy, rx, ry), proportional rows.
fn cloud_rows(cx, cy, rx, ry, n) {
    let pts = [];
    for i in 0..n {
        let a = -math::pi / 2.0 + 0.3 + i * 2.0 * math::pi / n;
        pts.push([S::r(cx + rx * math::cos(a)), S::r(cy + ry * math::sin(a))]);
    }
    let rows = [M(pts[0][0], pts[0][1])];
    for i in 1..=n {
        let p = pts[(i - 1) % n];
        let q = pts[i % n];
        let chord = math::sqrt((q[0] - p[0]) * (q[0] - p[0]) + (q[1] - p[1]) * (q[1] - p[1]));
        rows.push(A(q[0], q[1], S::r(-0.32 * chord)));
    }
    rows
}
