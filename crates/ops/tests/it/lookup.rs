//! find_page / find_shape.

use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{Document, Shape, ShapeKind};
use diagcraft_ops::{PageSpec, find_page, find_shape};

#[test]
fn pages_by_index_and_name() {
    let mut doc = Document::default();
    doc.add_page();
    doc.pages[1].name = "Power".into();
    assert_eq!(find_page(&doc, PageSpec::Index(1)), Ok(0));
    assert_eq!(find_page(&doc, PageSpec::Index(2)), Ok(1));
    assert_eq!(find_page(&doc, PageSpec::Index(3)).unwrap_err(), "no page 3 (the drawing has 2 page(s))");
    assert!(find_page(&doc, PageSpec::Index(0)).is_err());
    assert!(find_page(&doc, PageSpec::Index(-1)).is_err());
    assert_eq!(find_page(&doc, PageSpec::Name("Power")), Ok(1));
    assert_eq!(find_page(&doc, PageSpec::Name("power")), Ok(1));
    assert_eq!(find_page(&doc, PageSpec::Name("Ground")).unwrap_err(), "no page named 'Ground'");
}

#[test]
fn shapes_by_id_on_any_page() {
    let mut doc = Document::default();
    doc.add_page();
    let s = Shape::create(ShapeKind::Rectangle, Point::new(1.0, 1.0), Size::new(2.0, 2.0));
    let id = doc.pages[1].insert(s, None);
    assert_eq!(find_shape(&doc, &id.to_string()), Ok((1, id)));
    assert_eq!(find_shape(&doc, &format!(" {{{id}}} ")), Ok((1, id)), "Qt braces");
    let err = find_shape(&doc, "00000000-0000-0000-0000-000000000001").unwrap_err();
    assert!(err.starts_with("no shape with id"), "{err}");
    assert!(find_shape(&doc, "garbage").is_err());
}
