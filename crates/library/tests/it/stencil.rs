//! Stencils opened as libraries.

use diagcraft_library::{Catalog, LibraryKind, StencilMaster, create_instances};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Document, Endpoint, GlueMode, Shape, ShapeKind};

fn near(a: Point, b: Point) -> bool {
    (a - b).hypot() < 1e-9
}

fn master() -> Vec<Shape> {
    let a = Shape::create(ShapeKind::Rectangle, Point::new(10.0, 10.0), Size::new(10.0, 10.0));
    let b = Shape::create(ShapeKind::Rectangle, Point::new(40.0, 10.0), Size::new(10.0, 10.0));
    let mut c = Shape::new(ShapeKind::Connector);
    c.ends[0] =
        Endpoint { mode: GlueMode::Dynamic, target: Some(a.id), point: Point::new(15.0, 10.0), ..Endpoint::default() };
    c.ends[1] = Endpoint {
        mode: GlueMode::Dynamic,
        target: Some(diagcraft_model::ShapeId::new()),
        point: Point::new(35.0, 10.0),
        ..Endpoint::default()
    };
    vec![a, b, c]
}

#[test]
fn stencil_masters_become_symbols() {
    let mut cat = Catalog::default();
    let m = StencilMaster {
        name_u: "Box Pair".into(),
        name: "Box pair".into(),
        prompt: "Two boxes".into(),
        shapes: master(),
    };
    let dup = StencilMaster { name_u: "Box Pair".into(), ..m.clone() };
    let id = cat.add_stencil("My Stencil", vec![m, dup]);
    assert_eq!(id, "stencil_My_Stencil");
    let lib = cat.library(&id).unwrap();
    assert_eq!(lib.kind, LibraryKind::Stencil);
    assert_eq!(lib.categories[0].symbol_ids, ["stencil_My_Stencil:Box_Pair", "stencil_My_Stencil:Box_Pair_2"]);
    let s = cat.find("stencil_My_Stencil:Box_Pair").unwrap();
    assert_eq!(s.name, "Box pair");
    assert_eq!(s.size, Size::new(40.0, 10.0));

    let doc = Document::default();
    let shapes = create_instances(&cat, s, &doc, 0, Point::new(100.0, 100.0), &serde_json::Map::new()).unwrap();
    assert_eq!(shapes.len(), 3);
    let src = master();
    assert!(shapes.iter().zip(&src).all(|(a, b)| a.id != b.id));
    // bounds (5,5)-(45,15) centred at (100,100): delta (75, 90)
    assert!(near(shapes[0].pin(), Point::new(85.0, 100.0)));
    assert!(near(shapes[1].pin(), Point::new(115.0, 100.0)));
    let c = &shapes[2];
    assert_eq!(c.ends[0].target, Some(shapes[0].id));
    assert_eq!(c.ends[0].mode, GlueMode::Dynamic);
    assert!(near(c.ends[0].point, Point::new(90.0, 100.0)));
    // glued outside the master: freed
    assert_eq!(c.ends[1].mode, GlueMode::Free);
    assert_eq!(c.ends[1].target, None);
    assert!(near(c.ends[1].point, Point::new(110.0, 100.0)));
}
