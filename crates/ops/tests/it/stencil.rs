//! Stencils saved from a page: one master per top-level shape.

use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Page, Shape, ShapeKind};
use diagcraft_ops::stencil::{master, page_masters, save_stencil};

#[test]
fn a_page_saves_as_a_stencil_of_its_shapes() {
    let mut page = Page::new("P");
    let mut a = Shape::create(ShapeKind::Rectangle, Point::new(100.0, 100.0), Size::new(30.0, 20.0));
    a.text = "Valve\nsecond line".into();
    let b = Shape::create(ShapeKind::Ellipse, Point::new(200.0, 50.0), Size::new(10.0, 10.0));
    let mut link = Shape::new(ShapeKind::Connector);
    link.ends[0].point = Point::new(100.0, 100.0);
    link.ends[1].point = Point::new(200.0, 50.0);
    page.shapes = vec![a, b, link];
    let masters = page_masters(&page);
    let names: Vec<&str> = masters.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["Valve", "Ellipse"]);
    // each master starts at its page's top left corner, its page its size
    let (_, p) = &masters[0];
    assert_eq!(p.size, Size::new(30.0, 20.0));
    assert_eq!(p.shapes[0].pin(), Point::new(15.0, 10.0));
    assert_eq!(p.shapes[0].fill_color(), page.shapes[0].fill_color());
    assert_ne!(p.shapes[0].id, page.shapes[0].id);

    let file = std::env::temp_dir().join(format!("dc-stencil-{}.vssx", std::process::id()));
    save_stencil(&masters, &file).unwrap();
    let (read, _) = diagcraft_vsdx::read::read_stencil(&std::fs::read(&file).unwrap()).unwrap();
    let _ = std::fs::remove_file(&file);
    let read_names: Vec<String> = read.iter().map(|m| m.name.clone()).collect();
    assert_eq!(read_names, ["Valve", "Ellipse"]);
    assert!(save_stencil(&[], &file).is_err());
    assert_eq!(master("x", &[]).1.size, Size::new(10.0, 10.0));
}
