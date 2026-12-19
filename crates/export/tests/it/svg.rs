//! SVG export.

use crate::{
    BLACK, by_id, connector, doc_with, group_of, near, page, path_extent, path_numbers, rect, set, shape, symbol, text,
};
use craft::xml::{El, parse};
use diagcraft_export::{Content, SvgOptions, page_svg};
use diagcraft_model::kurbo::{Point, Rect, Size};
use diagcraft_model::{Color, Document, Page, ShapeKind, names};

fn svg_of(doc: &Document) -> (String, El) {
    let svg = page_svg(doc, 0, &SvgOptions::default());
    let root = parse(svg.as_bytes()).unwrap_or_else(|e| panic!("not well-formed: {e:?}\n{svg}"));
    (svg, root)
}

fn children<'a>(el: &'a El, name: &'a str) -> Vec<&'a El> {
    el.descendants().filter(|e| e.local() == name).collect()
}

#[test]
fn page_size_view_box_title_and_background() {
    let mut p = page();
    p.size = Size::new(297.0, 210.0);
    let (svg, root) = svg_of(&doc_with(p));
    assert!(svg.starts_with("<?xml"));
    assert_eq!(root.local(), "svg");
    assert_eq!(root.attr("width"), Some("297.000mm"));
    assert_eq!(root.attr("height"), Some("210.000mm"));
    assert_eq!(root.attr("viewBox"), Some("0.000 0.000 297.000 210.000"));
    assert_eq!(root.child("title").map(|t| t.text().into_owned()), Some("Sheet 1".to_owned()));
    let bg = root.child("rect").unwrap();
    assert_eq!(bg.attr("fill"), Some("#ffffff"));
    assert_eq!(bg.attr("width"), Some("297.000"));

    // transparent, another colour, no title, a region
    let mut p = page();
    p.size = Size::new(100.0, 50.0);
    let doc = doc_with(p);
    let options = SvgOptions { transparent: true, title: false, ..SvgOptions::default() };
    let root = parse(page_svg(&doc, 0, &options).as_bytes()).unwrap();
    assert!(root.child("rect").is_none() && root.child("title").is_none());
    let options = SvgOptions {
        background: Color::rgb(0x10, 0x20, 0x30),
        content: Content { region: Some(Rect::new(10.0, 5.0, 30.0, 25.0)), ..Content::default() },
        ..SvgOptions::default()
    };
    let root = parse(page_svg(&doc, 0, &options).as_bytes()).unwrap();
    assert_eq!(root.attr("width"), Some("20.000mm"));
    assert_eq!(root.attr("viewBox"), Some("10.000 5.000 20.000 20.000"));
    assert_eq!(root.child("rect").unwrap().attr("fill"), Some("#102030"));
    // no such page
    assert!(page_svg(&doc, 3, &SvgOptions::default()).is_empty());
}

#[test]
fn rectangle_fill_and_stroke() {
    let mut p = page();
    let a = rect(&mut p, (50.0, 40.0), (40.0, 20.0));
    set(&mut p, a, names::LINE_COLOR, BLACK);
    set(&mut p, a, names::FILL_FOREGND, "#ff0000");
    set(&mut p, a, names::LINE_WEIGHT, 0.5);
    let (_, root) = svg_of(&doc_with(p));
    let g = group_of(&root, a);
    let paths = children(g, "path");
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[0].attr("fill"), Some("#ff0000"));
    assert_eq!(paths[0].attr("fill-rule"), Some("evenodd"));
    let (x0, y0, x1, y1) = path_extent(paths[0].attr("d").unwrap());
    assert!(near(x0, 30.0, 1e-3) && near(y0, 30.0, 1e-3) && near(x1, 70.0, 1e-3) && near(y1, 50.0, 1e-3));
    let s = paths[1];
    assert_eq!(s.attr("fill"), Some("none"));
    assert_eq!(s.attr("stroke"), Some(BLACK));
    assert_eq!(s.attr("stroke-width"), Some("0.500"));
    assert_eq!(s.attr("stroke-linejoin"), Some("miter"));
    assert_eq!(s.attr("stroke-linecap"), Some("butt"));
    assert!(s.attr("stroke-dasharray").is_none());
}

#[test]
fn ellipse_is_curved_and_transparent_colours_keep_their_opacity() {
    let mut p = page();
    let e = shape(&mut p, ShapeKind::Ellipse, (100.0, 100.0), (60.0, 30.0));
    set(&mut p, e, names::FILL_FOREGND, "#8000ff00");
    let (_, root) = svg_of(&doc_with(p));
    let paths = children(group_of(&root, e), "path");
    let d = paths[0].attr("d").unwrap();
    assert!(d.contains('C'), "an ellipse is drawn with curves: {d}");
    let (x0, y0, x1, y1) = path_extent(d);
    assert!(near(x0, 70.0, 0.01) && near(x1, 130.0, 0.01) && near(y0, 85.0, 0.01) && near(y1, 115.0, 0.01));
    assert_eq!(paths[0].attr("fill"), Some("#00ff00"));
    assert_eq!(paths[0].attr("fill-opacity"), Some("0.502"));
}

#[test]
fn dashed_and_dotted_lines() {
    let mut p = page();
    let a = rect(&mut p, (50.0, 50.0), (40.0, 20.0));
    let b = rect(&mut p, (150.0, 50.0), (40.0, 20.0));
    let line = p.insert(diagcraft_model::drawing::make_line(Point::new(20.0, 150.0), Point::new(120.0, 150.0)), None);
    set(&mut p, a, names::LINE_PATTERN, 2);
    set(&mut p, b, names::LINE_PATTERN, 3);
    set(&mut p, line, names::LINE_PATTERN, 6);
    set(&mut p, line, names::LINE_WEIGHT, 0.5);
    let (_, root) = svg_of(&doc_with(p));
    let dash = |id| children(group_of(&root, id), "path").last().unwrap().attr("stroke-dasharray").map(str::to_owned);
    assert_eq!(dash(a).as_deref(), Some("1.400 1.050")); // 4 3 × 0.35
    assert_eq!(dash(b).as_deref(), Some("0.350 0.700"));
    assert_eq!(dash(line).as_deref(), Some("4.000 1.500"));
    let paths = children(group_of(&root, line), "path");
    assert_eq!(paths.len(), 1, "an open line is not filled");
    assert_eq!(path_numbers(paths[0].attr("d").unwrap()), vec![20.0, 150.0, 120.0, 150.0]);
}

#[test]
fn connector_with_arrow_jump_and_label() {
    let mut p = page();
    let a = rect(&mut p, (40.0, 50.0), (30.0, 20.0));
    let b = rect(&mut p, (160.0, 50.0), (30.0, 20.0));
    let c = connector(&mut p, a, b);
    set(&mut p, c, names::LINE_COLOR, BLACK);
    set(&mut p, c, names::BEGIN_ARROW, 10);
    text(&mut p, c, "clk & <data>");
    // a vertical connector crossing it: one of them jumps
    let t = rect(&mut p, (100.0, 10.0), (20.0, 8.0));
    let u = rect(&mut p, (100.0, 100.0), (20.0, 8.0));
    let v = connector(&mut p, t, u);
    let doc = doc_with(p);
    let (svg, root) = svg_of(&doc);
    assert!(svg.contains("clk &amp; &lt;data&gt;"));
    let g = group_of(&root, c);
    let paths = children(g, "path");
    // line, end arrow (filled), begin open circle (background fill + outline)
    assert_eq!(paths.len(), 4);
    let line = paths[0];
    assert_eq!(line.attr("stroke"), Some(BLACK));
    assert_eq!(line.attr("stroke-linejoin"), Some("round"));
    let (x0, _, x1, _) = path_extent(line.attr("d").unwrap());
    assert!(near(x0, 55.0, 0.01) && near(x1, 145.0, 0.01), "routed between the boxes: {x0} {x1}");
    assert_eq!(paths[1].attr("fill"), Some(BLACK));
    assert_eq!(paths[1].attr("stroke"), None);
    assert_eq!(paths[2].attr("fill"), Some("#ffffff"), "open heads are filled with the page colour");
    // the label: knockout behind centred text
    let label = g.find("g").unwrap();
    let knock = label.child("rect").unwrap();
    assert_eq!(knock.attr("fill"), Some("#ffffff"));
    let txt = label.child("text").unwrap();
    assert_eq!(txt.attr("text-anchor"), Some("middle"));
    assert_eq!(txt.deep_text(), "clk & <data>");
    let w: f64 = knock.attr("width").unwrap().parse().unwrap();
    assert!(w > 15.0 && w < 30.0, "knockout width {w}");
    // the crossing: one connector carries a jump arc (a curve)
    let curved = |id| children(group_of(&root, id), "path")[0].attr("d").unwrap().contains(['C', 'Q']);
    assert!(curved(c) != curved(v), "exactly one connector jumps");
}

#[test]
fn text_attributes_alignment_and_lines() {
    let mut p = page();
    let a = rect(&mut p, (60.0, 60.0), (80.0, 40.0));
    text(&mut p, a, "First line\nSecond & last");
    set(&mut p, a, names::CHAR_STYLE, 7);
    set(&mut p, a, names::CHAR_SIZE, 12.0);
    set(&mut p, a, "CharFont", "Times New Roman");
    set(&mut p, a, names::CHAR_COLOR, "#123456");
    set(&mut p, a, "HorzAlign", 0);
    set(&mut p, a, "VerticalAlign", 0);
    let b = shape(&mut p, ShapeKind::Text, (200.0, 60.0), (30.0, 40.0));
    text(&mut p, b, "a rather long sentence that has to wrap in a narrow box");
    set(&mut p, b, "HorzAlign", 2);
    let (_, root) = svg_of(&doc_with(p));
    let t = group_of(&root, a).find("text").unwrap();
    assert!(t.attr("font-family").unwrap().starts_with("'Times New Roman'"));
    assert_eq!(t.attr("font-size"), Some("4.233"));
    assert_eq!(t.attr("font-weight"), Some("bold"));
    assert_eq!(t.attr("font-style"), Some("italic"));
    assert_eq!(t.attr("text-decoration"), Some("underline"));
    assert_eq!(t.attr("fill"), Some("#123456"));
    assert_eq!(t.attr("text-anchor"), None, "left aligned = start");
    let spans = children(t, "tspan");
    assert_eq!(spans.iter().map(|s| s.text().into_owned()).collect::<Vec<_>>(), vec!["First line", "Second & last"]);
    let y = |s: &El| s.attr_f64("y").unwrap();
    let x = |s: &El| s.attr_f64("x").unwrap();
    // block coordinates: left edge less the 1 mm margin, top aligned
    assert!(near(x(spans[0]), -39.0, 1e-3));
    assert!(y(spans[0]) > -19.0 && y(spans[0]) < -19.0 + 4.233 * 1.2);
    assert!(near(y(spans[1]) - y(spans[0]), 4.233 * 1.2, 1e-2));
    assert_eq!(group_of(&root, a).find("g").unwrap().attr("transform"), Some("translate(60.000 60.000)"));
    // wrapping, right aligned
    let t = group_of(&root, b).find("text").unwrap();
    assert_eq!(t.attr("text-anchor"), Some("end"));
    assert_eq!(t.attr("font-family"), Some("Arial, Helvetica, sans-serif"));
    let spans = children(t, "tspan");
    assert!(spans.len() >= 4, "wrapped into {} lines", spans.len());
    let joined: Vec<String> = spans.iter().map(|s| s.text().into_owned()).collect();
    assert_eq!(joined.join(" "), "a rather long sentence that has to wrap in a narrow box");
    assert!(spans.iter().all(|s| near(x(s), 14.0, 1e-3)));
}

#[test]
fn library_symbol_paths() {
    let mut p = page();
    let s = symbol(&mut p, (100.0, 100.0));
    text(&mut p, s, "R1");
    let (_, root) = svg_of(&doc_with(p));
    let g = group_of(&root, s);
    let paths = children(g, "path");
    assert_eq!(paths.len(), 2);
    // the body alone is filled; the lead is stroked with it
    let (x0, y0, x1, y1) = path_extent(paths[0].attr("d").unwrap());
    assert!(near(x0, 95.0, 1e-3) && near(x1, 105.0, 1e-3) && near(y0, 95.0, 1e-3) && near(y1, 105.0, 1e-3));
    let (x0, _, x1, _) = path_extent(paths[1].attr("d").unwrap());
    assert!(near(x0, 90.0, 1e-3) && near(x1, 105.0, 1e-3));
    assert_eq!(g.find("text").unwrap().deep_text(), "R1");
}

#[test]
fn group_members_are_drawn() {
    let mut p = page();
    let a = rect(&mut p, (50.0, 50.0), (20.0, 10.0));
    let b = shape(&mut p, ShapeKind::Ellipse, (90.0, 50.0), (20.0, 10.0));
    let g = diagcraft_engine::edit::group(&mut p, &[a, b]).unwrap();
    text(&mut p, g, "Group label");
    let (_, root) = svg_of(&doc_with(p));
    assert_eq!(children(group_of(&root, a), "path").len(), 2);
    assert_eq!(children(group_of(&root, b), "path").len(), 2);
    // the frame draws only its text
    let frame = group_of(&root, g);
    assert!(children(frame, "path").is_empty());
    assert_eq!(frame.find("text").unwrap().deep_text(), "Group label");
    // members come after (above) the frame
    let ids: Vec<&str> = root.children("g").filter_map(|e| e.attr("id")).collect();
    let pos = |id| ids.iter().position(|x| *x == format!("shape-{id}")).unwrap();
    assert!(pos(g) < pos(a) && pos(g) < pos(b));
}

#[test]
fn rotated_and_flipped_shapes() {
    let mut p = page();
    let r = rect(&mut p, (100.0, 100.0), (40.0, 10.0));
    set(&mut p, r, names::ANGLE, 90.0);
    text(&mut p, r, "Up");
    // a triangle pointing right; flipped it points left
    let tri = |p: &mut Page, y: f64| {
        let s = diagcraft_model::drawing::make_polyline(
            &[Point::new(0.0, y), Point::new(20.0, y + 5.0), Point::new(0.0, y + 10.0)],
            true,
        )
        .unwrap();
        p.insert(s, None)
    };
    let plain = tri(&mut p, 150.0);
    let flipped = tri(&mut p, 170.0);
    set(&mut p, flipped, names::FLIP_X, 1);
    let (_, root) = svg_of(&doc_with(p));
    let d = |id| children(group_of(&root, id), "path")[0].attr("d").unwrap().to_owned();
    let (x0, y0, x1, y1) = path_extent(&d(r));
    assert!(near(x1 - x0, 10.0, 1e-3) && near(y1 - y0, 40.0, 1e-3), "rotated box");
    let g = group_of(&root, r).find("g").unwrap();
    assert_eq!(g.attr("transform"), Some("translate(100.000 100.000) rotate(90)"));
    // the tip: the vertex at mid height
    let tip = |id| {
        let n = path_numbers(&d(id));
        let pts: Vec<(f64, f64)> = n.chunks(2).map(|c| (c[0], c[1])).collect();
        let (x0, y0, _, y1) = path_extent(&d(id));
        let mid = (y0 + y1) / 2.0;
        pts.iter().find(|p| near(p.1, mid, 1e-3)).map(|p| p.0 - x0).unwrap()
    };
    assert!(near(tip(plain), 20.0, 1e-3));
    assert!(near(tip(flipped), 0.0, 1e-3));
}

#[test]
fn only_some_shapes() {
    let mut p = page();
    let a = rect(&mut p, (50.0, 50.0), (20.0, 10.0));
    let b = rect(&mut p, (90.0, 50.0), (20.0, 10.0));
    let doc = doc_with(p);
    let only = [b];
    let options = SvgOptions { content: Content { only: Some(&only), ..Content::default() }, ..SvgOptions::default() };
    let root = parse(page_svg(&doc, 0, &options).as_bytes()).unwrap();
    assert!(root.descendants().all(|e| e.attr("id") != Some(&format!("shape-{a}"))));
    let _ = by_id(&root, &format!("shape-{b}"));
}

#[test]
fn character_runs_are_nested_tspans() {
    use diagcraft_model::runs;
    let mut p = page();
    let a = rect(&mut p, (60.0, 60.0), (120.0, 40.0));
    text(&mut p, a, "Plain bold red\nnext");
    let s = p.shape_mut(a).unwrap();
    runs::toggle_style(s, 6, 10, runs::BOLD);
    runs::set_range_color(s, 11, 14, Color::parse("#ff0000"));
    runs::set_range_size(s, 15, 19, Some(24.0));
    let (_, root) = svg_of(&doc_with(p));
    let t = group_of(&root, a).find("text").unwrap();
    assert_eq!(t.attr("font-weight"), None);
    let lines: Vec<&El> = t.children("tspan").collect();
    assert_eq!(lines.len(), 2);
    let parts = children(lines[0], "tspan");
    let texts: Vec<String> = parts.iter().map(|s| s.text().into_owned()).collect();
    assert_eq!(texts, vec!["Plain ", "bold", " ", "red"]);
    assert_eq!(parts[0].attr("font-weight"), None);
    assert_eq!(parts[1].attr("font-weight"), Some("bold"));
    assert_eq!(parts[3].attr("fill"), Some("#ff0000"));
    assert_eq!(children(lines[1], "tspan")[0].attr("font-size"), Some("8.467"));
}

#[test]
fn the_background_page_is_drawn_first() {
    let mut front = page();
    let a = rect(&mut front, (50.0, 40.0), (40.0, 20.0));
    set(&mut front, a, names::FILL_FOREGND, "#0000ff");
    let mut back = page();
    back.name = "Frame".into();
    back.background = true;
    let b = rect(&mut back, (20.0, 20.0), (10.0, 10.0));
    set(&mut back, b, names::FILL_FOREGND, "#ff0000");
    front.back_page = Some(back.id);
    let mut doc = doc_with(front);
    doc.pages.push(back);
    let fills = |root: &El| -> Vec<String> {
        children(root, "path")
            .iter()
            .filter_map(|p| p.attr("fill"))
            .filter(|f| *f != "none")
            .map(str::to_owned)
            .collect()
    };
    let (_, root) = svg_of(&doc);
    assert_eq!(fills(&root), ["#ff0000", "#0000ff"]);
    // only the shapes asked for: no background
    let options = SvgOptions { content: Content { only: Some(&[a]), ..Content::default() }, ..SvgOptions::default() };
    let root = parse(page_svg(&doc, 0, &options).as_bytes()).unwrap();
    assert_eq!(fills(&root), ["#0000ff"]);
    // the background page alone
    let root = parse(page_svg(&doc, 1, &SvgOptions::default()).as_bytes()).unwrap();
    assert_eq!(fills(&root), ["#ff0000"]);
}
