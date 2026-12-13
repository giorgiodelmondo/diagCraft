use diagcraft_model::{A4_LANDSCAPE, Document, Shape, ShapeKind};

#[test]
fn new_document_has_one_a4_landscape_page_with_auto_size() {
    let doc = Document::default();
    assert_eq!(doc.pages.len(), 1);
    assert_eq!(doc.pages[0].size, A4_LANDSCAPE);
    assert!(doc.pages[0].auto_size);
    assert!(doc.pages[0].shapes.is_empty());
}

#[test]
fn shape_keeps_pin_and_size_cells() {
    let shape = Shape::new(ShapeKind::Rectangle, [50.0, 40.0], [30.0, 20.0]);
    assert_eq!(shape.number("PinX"), Some(50.0));
    assert_eq!(shape.number("PinY"), Some(40.0));
    assert_eq!(shape.number("Width"), Some(30.0));
    assert_eq!(shape.number("Height"), Some(20.0));
    assert_eq!(shape.number("Angle"), None);
}

#[test]
fn page_finds_shapes_by_id() {
    let mut doc = Document::default();
    let shape = Shape::new(ShapeKind::Ellipse, [10.0, 10.0], [5.0, 5.0]);
    let id = shape.id;
    doc.pages[0].shapes.push(shape);
    assert_eq!(doc.pages[0].shape(id).map(|s| s.kind), Some(ShapeKind::Ellipse));
}
