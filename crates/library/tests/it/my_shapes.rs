//! My Shapes: entries saved from a drawing, loaded back and placed.

use diagcraft_library::my_shapes::{self, MY_SHAPES};
use diagcraft_library::{Catalog, LibraryKind, instantiate_master};
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Endpoint, GlueMode, Shape, ShapeKind, names};

fn boxed(at: (f64, f64)) -> Shape {
    let mut s = Shape::new(ShapeKind::Rectangle);
    s.set_pin(Point::new(at.0, at.1));
    s.set_size(Size::new(20.0, 10.0));
    s.set_value(names::FILL_FOREGND, "#ff0000");
    s
}

#[test]
fn saved_shapes_load_place_rename_and_go() {
    let root = std::env::temp_dir().join(format!("dc-my-shapes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (a, b) = (boxed((10.0, 10.0)), boxed((50.0, 10.0)));
    let mut link = Shape::new(ShapeKind::Connector);
    link.ends = [
        Endpoint { mode: GlueMode::Dynamic, target: Some(a.id), ..Endpoint::free(Point::new(20.0, 10.0)) },
        Endpoint { mode: GlueMode::Dynamic, target: Some(b.id), ..Endpoint::free(Point::new(40.0, 10.0)) },
    ];
    let id = my_shapes::add(&root, "  Pair  ", &[a.clone(), b, link]).unwrap();
    assert_eq!(id, format!("{MY_SHAPES}:pair"));
    // the same name again gets an id of its own
    assert_eq!(my_shapes::add(&root, "Pair", &[a]).unwrap(), format!("{MY_SHAPES}:pair_2"));
    assert!(my_shapes::add(&root, " ", &[boxed((0.0, 0.0))]).is_err());

    let mut cat = Catalog::new();
    cat.load_library(&my_shapes::dir(&root), LibraryKind::User).unwrap();
    let lib = cat.library(MY_SHAPES).unwrap();
    assert_eq!((lib.name.as_str(), lib.order), ("My Shapes", 1));
    let s = cat.find(&id).unwrap();
    assert_eq!(s.name, "Pair");
    let placed = instantiate_master(s, Point::new(100.0, 100.0));
    assert_eq!(placed.len(), 3);
    // placed round the point asked, the connector glued to the new copies
    assert!((placed[0].pin().x - 80.0).abs() < 1e-9 && (placed[1].pin().x - 120.0).abs() < 1e-9);
    assert_eq!(placed[2].ends[0].target, Some(placed[0].id));
    assert_eq!(placed[0].fill_color(), diagcraft_model::Color::rgb(255, 0, 0));

    my_shapes::rename(&root, "pair", "Two boxes").unwrap();
    my_shapes::remove(&root, "pair_2").unwrap();
    assert!(my_shapes::remove(&root, "pair_2").is_err());
    let mut cat = Catalog::new();
    cat.load_library(&my_shapes::dir(&root), LibraryKind::User).unwrap();
    let names: Vec<&str> = cat.symbols().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Two boxes"]);
    // the last one takes the library with it
    my_shapes::remove(&root, "pair").unwrap();
    assert!(!my_shapes::dir(&root).exists());
    let _ = std::fs::remove_dir_all(&root);
}
