//! The shape libraries (UML, state machine, BPMN, organisation chart, floor plan, timeline,
//! general): master symbols loaded from the library files, placed, serialized, drawn, resized.

use crate::load;
use diagcraft_engine::Session;
use diagcraft_io::{shape_from_json, shape_to_json};
use diagcraft_library::{Catalog, Symbol, create_instances, master_bounds, symbol_from_json, symbol_to_json};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Document, Shape, ShapeKind, names};
use serde_json::Map;
use std::collections::HashSet;

/// The shape libraries and the symbols of each category.
const SHAPE_LIBRARIES: &[(&str, &[(&str, usize)])] = &[
    (
        "uml",
        &[("class", 11), ("relationships", 9), ("usecase", 6), ("sequence", 17), ("activity", 13), ("component", 11)],
    ),
    ("statemachine", &[("states", 7), ("pseudostates", 9), ("transitions", 4)]),
    ("bpmn", &[("activities", 7), ("events", 9), ("gateways", 4), ("data", 4), ("flows", 7)]),
    ("orgchart", &[("positions", 7), ("teams", 3), ("lines", 3)]),
    ("floorplan", &[("walls", 8), ("rooms", 3), ("furniture", 8), ("fixtures", 7)]),
    ("timeline", &[("axes", 3), ("markers", 4), ("spans", 5)]),
    ("general", &[("flowchart", 29), ("basic", 24), ("arrows", 12), ("containers", 9)]),
];

fn shape_symbols(cat: &Catalog) -> Vec<&Symbol> {
    cat.symbols().into_iter().filter(|s| SHAPE_LIBRARIES.iter().any(|(lib, _)| s.library == *lib)).collect()
}

fn place(cat: &Catalog, s: &Symbol, at: Point) -> Vec<Shape> {
    let doc = Document::default();
    create_instances(cat, s, &doc, 0, at, &Map::new()).unwrap_or_else(|e| panic!("{}: {e}", s.id))
}

#[test]
fn shape_libraries_load() {
    let (cat, errors, _) = load();
    assert!(errors.iter().all(|e| e.contains("generator")), "{errors:?}");
    let instruments = cat.library("instruments").unwrap().order;
    let mut last = instruments;
    for (lib, categories) in SHAPE_LIBRARIES {
        let l = cat.library(lib).unwrap_or_else(|| panic!("library {lib}"));
        assert!(l.order > last, "{lib} comes after the symbol libraries");
        last = l.order;
        let ids: Vec<&str> = l.categories.iter().map(|c| c.id.as_str()).collect();
        let expected: Vec<&str> = categories.iter().map(|(c, _)| *c).collect();
        assert_eq!(ids, expected, "{lib}");
        for (c, n) in *categories {
            let symbols = cat.symbols_in(lib, c);
            assert_eq!(symbols.len(), *n, "{lib}/{c}: {:?}", symbols.iter().map(|s| &s.local_id).collect::<Vec<_>>());
            for s in symbols {
                assert!(s.master.as_ref().is_some_and(|m| !m.is_empty()), "{} is a master", s.id);
                assert!(!s.keywords.is_empty() && !s.description.is_empty(), "{}: keywords and description", s.id);
                assert!(s.size.width > 0.0 && s.size.height > 0.0 && s.size.width.is_finite(), "{}", s.id);
                assert_eq!(s.label, "none", "{}", s.id);
            }
        }
    }
    let problems = cat.validate_all(2.54);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn master_symbols_round_trip_as_json() {
    let cat = load().0;
    for s in shape_symbols(&cat) {
        let json = symbol_to_json(s);
        assert!(json.contains_key("shapes") && !json.contains_key("graphics"), "{}", s.id);
        let back = symbol_from_json(&json, &s.library, &s.category).unwrap();
        assert_eq!(&back, s, "{}", s.id);
    }
}

#[test]
fn masters_place_serialize_and_draw() {
    let cat = load().0;
    let at = Point::new(150.0, 100.0);
    for s in shape_symbols(&cat) {
        let shapes = place(&cat, s, at);
        assert!(!shapes.is_empty(), "{}", s.id);
        let master = s.master.as_ref().unwrap();
        assert_eq!(shapes.len(), master.len(), "{}", s.id);
        let ids: HashSet<_> = shapes.iter().map(|x| x.id).collect();
        assert!(master.iter().all(|m| !ids.contains(&m.id)), "{}: new ids", s.id);
        // the master is centred where it is placed
        let b = master_bounds(&shapes).unwrap();
        // (a connector alone may be flat)
        let only_connectors = shapes.iter().all(Shape::is_connector);
        let extent = if only_connectors { b.width().max(b.height()) } else { b.width().min(b.height()) };
        assert!(extent > 0.0 && b.width().is_finite() && b.height().is_finite(), "{}: {b:?}", s.id);
        assert!((b.center() - at).hypot() < 1e-6, "{}: centred at {:?}", s.id, b.center());
        for x in &shapes {
            // JSON round trip (the page format and the clipboard)
            let back = shape_from_json(shape_to_json(x).as_object().unwrap()).unwrap();
            assert_eq!(&back, x, "{}", s.id);
            // members point to a group of the placed shapes
            if let Some(g) = x.parent_group_id() {
                assert!(shapes.iter().any(|o| o.id == g && o.is_group()), "{}: group of a member", s.id);
            }
            if !x.is_connector() && !x.is_group() {
                assert!(!x.text_value(names::LINE_COLOR).is_empty() && x.has_cell(names::CHAR_SIZE), "{}: look", s.id);
            }
        }
        let mut doc = Document::default();
        doc.pages[0].shapes.extend(shapes.iter().cloned());
        let scene = diagcraft_scene::build(&doc.pages[0], &diagcraft_scene::Options::default());
        assert!(!scene.items.is_empty(), "{}: draws", s.id);
        for item in &scene.items {
            let r = item.bounds;
            assert!(r.x0.is_finite() && r.y0.is_finite() && r.x1.is_finite() && r.y1.is_finite(), "{}: {r:?}", s.id);
        }
        // every drawing shape draws something within reach of the master's bounds
        let reach = b.inflate(20.0, 20.0);
        for item in &scene.items {
            assert!(reach.contains(item.bounds.origin()), "{}: {:?} far from {b:?}", s.id, item.bounds);
        }
    }
}

#[test]
fn groups_frame_their_members() {
    let cat = load().0;
    for id in ["uml:class", "uml:interface", "uml:lifeline", "statemachine:state_activities", "general:title_block"] {
        let s = cat.find(id).unwrap();
        let shapes = place(&cat, s, Point::new(80.0, 80.0));
        let group = &shapes[0];
        assert!(group.is_group(), "{id}: the group comes first (below its members)");
        let members: Vec<&Shape> = shapes.iter().filter(|x| x.parent_group_id() == Some(group.id)).collect();
        assert_eq!(members.len(), shapes.len() - 1, "{id}");
        let union = members.iter().map(|m| m.box_bounds()).reduce(|a, b| a.union(b)).unwrap();
        let gb = group.box_bounds();
        for (a, b) in [(union.x0, gb.x0), (union.y0, gb.y0), (union.x1, gb.x1), (union.y1, gb.y1)] {
            assert!((a - b).abs() < 1e-6, "{id}: {union:?} vs {gb:?}");
        }
    }
    // the class compartments: name, attributes, operations, stacked, each with its text
    let shapes = place(&cat, cat.find("uml:class").unwrap(), Point::new(80.0, 80.0));
    let texts: Vec<&str> = shapes[1..].iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["ClassName", "+ attribute: Type", "+ operation(): Type"]);
    assert!(shapes[1..].iter().all(|s| s.kind == ShapeKind::Rectangle));
    assert_eq!(shapes[1].number(names::CHAR_STYLE), 1.0); // bold name
    assert!((shapes[1].box_bounds().y1 - shapes[2].box_bounds().y0).abs() < 1e-9);
}

#[test]
fn connector_masters_have_their_heads() {
    let cat = load().0;
    // (symbol, begin arrow, end arrow, line pattern)
    let table: &[(&str, f64, f64, f64)] = &[
        ("uml:association", 0.0, 0.0, 1.0),
        ("uml:directed_association", 0.0, 2.0, 1.0),
        ("uml:aggregation", 23.0, 0.0, 1.0),
        ("uml:composition", 22.0, 0.0, 1.0),
        ("uml:generalization", 0.0, 3.0, 1.0),
        ("uml:realization", 0.0, 3.0, 2.0),
        ("uml:dependency", 0.0, 2.0, 2.0),
        ("uml:usage", 0.0, 2.0, 2.0),
        ("uml:include", 0.0, 2.0, 2.0),
        ("uml:extend", 0.0, 2.0, 2.0),
        ("uml:anchor", 0.0, 0.0, 2.0),
        ("uml:message_sync", 0.0, 1.0, 1.0),
        ("uml:message_async", 0.0, 2.0, 1.0),
        ("uml:message_reply", 0.0, 2.0, 2.0),
        ("uml:message_create", 0.0, 2.0, 2.0),
        ("uml:control_flow", 0.0, 2.0, 1.0),
        ("statemachine:transition", 0.0, 2.0, 1.0),
        ("statemachine:self_transition", 0.0, 2.0, 1.0),
        ("general:flow_line", 0.0, 1.0, 1.0),
    ];
    for &(id, begin, end, pattern) in table {
        let s = cat.find(id).unwrap_or_else(|| panic!("{id}"));
        let shapes = place(&cat, s, Point::new(60.0, 60.0));
        let [c] = shapes.as_slice() else { panic!("{id}: one connector") };
        assert!(c.is_connector(), "{id}");
        assert_eq!(c.number(names::BEGIN_ARROW), begin, "{id} begin");
        assert_eq!(c.number(names::END_ARROW), end, "{id} end");
        assert_eq!(c.number(names::LINE_PATTERN), pattern, "{id} pattern");
        assert!(c.ends.iter().all(|e| e.glued_to().is_none()), "{id}: free ends");
    }
    let usage = place(&cat, cat.find("uml:usage").unwrap(), Point::new(60.0, 60.0));
    assert_eq!(usage[0].text, "«use»");
    // the self transition's waypoints move with it
    let s = cat.find("statemachine:self_transition").unwrap();
    let a = place(&cat, s, Point::new(0.0, 0.0));
    let b = place(&cat, s, Point::new(50.0, 20.0));
    let wa = diagcraft_model::connector_waypoints(&a[0]);
    let wb = diagcraft_model::connector_waypoints(&b[0]);
    assert_eq!(wa.len(), 2);
    for (p, q) in wa.iter().zip(&wb) {
        assert!(((*q - *p) - diagcraft_model::kurbo::Vec2::new(50.0, 20.0)).hypot() < 1e-6);
    }
}

#[test]
fn search_finds_shapes() {
    let cat = load().0;
    let top = |q: &str, n: usize| -> Vec<String> { cat.search(q, n).iter().map(|h| h.symbol.id.clone()).collect() };
    assert_eq!(top("class", 1), ["uml:class"]);
    assert!(top("state", 3).contains(&"statemachine:state".to_owned()), "{:?}", top("state", 3));
    let decision = top("decision", 3);
    assert!(decision.contains(&"general:decision".to_owned()), "{decision:?}");
    assert!(top("generalization", 3).contains(&"uml:generalization".to_owned()));
    assert!(top("inheritance", 3).contains(&"uml:generalization".to_owned()));
    assert!(top("lifeline", 2).contains(&"uml:lifeline".to_owned()));
    assert!(top("initial pseudostate", 1).contains(&"statemachine:initial".to_owned()));
    assert!(top("terminator", 1).contains(&"general:terminator".to_owned()));
    assert!(top("block arrow right", 3).contains(&"general:arrow_right".to_owned()));
    assert!(top("callout", 5).iter().any(|id| id.starts_with("general:callout")));
}

/// Width of the shape `s` as resized, and the page x of geometry row `row` of section 0.
fn row_x(s: &Shape, row: usize) -> f64 {
    let r = &s.geometry[0].rows[row];
    (s.local_to_page() * Point::new(r.x, r.y)).x
}

#[test]
fn anchored_geometry_keeps_its_size_when_resized() {
    let cat = load().0;
    let s = cat.find("general:rounded_rectangle").unwrap();
    let mut doc = Document::default();
    doc.pages[0].shapes = place(&cat, s, Point::new(100.0, 100.0));
    let id = doc.pages[0].shapes[0].id;
    let mut session = Session::new(doc);
    let before = session.document().pages[0].shapes[0].clone();
    // row 1 ends the top edge 3 mm before the right edge
    assert!((row_x(&before, 1) - (before.box_bounds().x1 - 3.0)).abs() < 1e-6);
    session.edit("Resize", |doc| {
        let s = doc.pages[0].shape_mut(id).unwrap();
        s.set_size(Size::new(90.0, 20.0));
    });
    let after = session.document().pages[0].shape(id).unwrap().clone();
    let right = after.box_bounds().x1;
    assert!((row_x(&after, 1) - (right - 3.0)).abs() < 1e-6, "{} vs {}", row_x(&after, 1), right - 3.0);
    assert!((row_x(&after, 0) - (after.box_bounds().x0 + 3.0)).abs() < 1e-6);
    // the corner arc keeps its 3 mm radius: its bow in page terms is unchanged
    let bow = |s: &Shape| {
        let k = s.size().width / s.ref_size.width * s.size().height / s.ref_size.height;
        s.geometry[0].rows[2].a * k.sqrt()
    };
    assert!((bow(&after) - bow(&before)).abs() < 1e-6, "{} vs {}", bow(&after), bow(&before));
}

/// Places `id` at (100, 100) in an editor with it selected.
fn editor_with(cat: &Catalog, id: &str) -> (diagcraft_engine::Editor, diagcraft_model::ShapeId) {
    let mut doc = Document::default();
    doc.pages[0].shapes = place(cat, cat.find(id).unwrap(), Point::new(100.0, 100.0));
    let shape = doc.pages[0].shapes[0].id;
    let mut e = diagcraft_engine::Editor::new(Session::new(doc));
    e.set_selection(&[shape]);
    (e, shape)
}

fn drag(e: &mut diagcraft_engine::Editor, from: Point, to: Point) {
    use diagcraft_engine::PointerAt;
    e.press(PointerAt::at(from));
    e.drag(PointerAt::at(to));
    e.release(PointerAt::at(to));
}

#[test]
fn control_handles_reshape_built_in_shapes() {
    let cat = load().0;
    let near = |a: Point, b: Point| (a - b).hypot() < 1e-3;

    // rounded rectangle 30 x 20: the handle on the top edge, 3 mm from the left corner
    let (mut e, id) = editor_with(&cat, "general:rounded_rectangle");
    let h = e.control_handles();
    assert_eq!(h.len(), 1);
    assert!(near(h[0].point, Point::new(88.0, 90.0)), "{:?}", h[0].point);
    assert_eq!(h[0].prompt, "Drag to change the corner radius");
    // dragged right (and down: the handle stays on the edge), the radius grows to 6 mm
    drag(&mut e, Point::new(88.0, 90.0), Point::new(91.0, 95.0));
    assert!(near(e.control_handles()[0].point, Point::new(91.0, 90.0)));
    let s = e.page().unwrap().shape(id).unwrap();
    assert!((row_x(s, 0) - 91.0).abs() < 1e-6 && (row_x(s, 1) - 109.0).abs() < 1e-6, "{}", row_x(s, 1));
    // past half the height the radius stops at 10 mm
    drag(&mut e, Point::new(91.0, 90.0), Point::new(110.0, 90.0));
    let s = e.page().unwrap().shape(id).unwrap();
    assert!((row_x(s, 0) - 95.0).abs() < 1e-6, "{}", row_x(s, 0));
    assert!(e.undo() && e.undo());
    let s = e.page().unwrap().shape(id).unwrap();
    assert!((row_x(s, 0) - 88.0).abs() < 1e-6);

    // right arrow 40 x 20: the head starts 10 mm from the tip, the shaft 5 mm below the top
    let (mut e, id) = editor_with(&cat, "general:arrow_right");
    let h = e.control_handles();
    assert!(near(h[0].point, Point::new(110.0, 95.0)), "{:?}", h[0].point);
    drag(&mut e, Point::new(110.0, 95.0), Point::new(100.0, 93.0));
    let s = e.page().unwrap().shape(id).unwrap();
    let corner = |s: &Shape, i: usize| s.local_to_page() * Point::new(s.geometry[0].rows[i].x, s.geometry[0].rows[i].y);
    assert!(near(corner(s, 1), Point::new(100.0, 93.0)), "{:?}", corner(s, 1));
    // the shaft's bottom edge mirrors the top one
    assert!(near(corner(s, 5), Point::new(100.0, 107.0)), "{:?}", corner(s, 5));

    // left arrow: the head starts 10 mm from the left tip
    let (e, _) = editor_with(&cat, "general:arrow_left");
    assert!(near(e.control_handles()[0].point, Point::new(90.0, 95.0)), "{:?}", e.control_handles()[0].point);

    // rectangular callout 40 x 28: the pointer's tip moves anywhere
    let (mut e, id) = editor_with(&cat, "general:callout_rect");
    let tip = e.control_handles()[0].point;
    assert!(near(tip, Point::new(86.0, 114.0)), "{tip:?}");
    drag(&mut e, tip, Point::new(70.0, 125.0));
    let s = e.page().unwrap().shape(id).unwrap();
    assert!(near(corner(s, 4), Point::new(70.0, 125.0)), "{:?}", corner(s, 4));
}

/// Writes one drawing per shape library with every master laid out (for looking at them):
/// `DIAGCRAFT_MASTER_SHEETS=<dir> cargo test -p diagcraft-library --test it master_sheets -- --ignored`.
#[test]
#[ignore = "writes preview drawings"]
fn master_sheets() {
    let Ok(dir) = std::env::var("DIAGCRAFT_MASTER_SHEETS") else { return };
    let cat = load().0;
    for (lib, categories) in SHAPE_LIBRARIES {
        let mut doc = Document::default();
        let page = &mut doc.pages[0];
        page.set_size(Size::new(420.0, 600.0));
        let (mut x, mut y, mut row_h) = (10.0, 10.0, 0.0_f64);
        for (c, _) in *categories {
            for s in cat.symbols_in(lib, c) {
                let w = s.size.width.max(24.0) + 12.0;
                if x + w > 410.0 {
                    x = 10.0;
                    y += row_h + 14.0;
                    row_h = 0.0;
                }
                let h = s.size.height;
                page.shapes.extend(place(&cat, s, Point::new(x + w / 2.0, y + h / 2.0 + 4.0)));
                let mut label = Shape::create(ShapeKind::Text, Point::new(x + w / 2.0, y), Size::new(w, 4.0));
                label.text.clone_from(&s.name);
                label.set_value(names::CHAR_SIZE, 6.0);
                page.shapes.push(label);
                x += w;
                row_h = row_h.max(h + 10.0);
            }
            x = 10.0;
            y += row_h + 14.0;
            row_h = 0.0;
        }
        let bytes = diagcraft_io::diagcraft::write(&doc).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(format!("{lib}.diagcraft")), bytes).unwrap();
    }
}
