//! The built-in templates.

use crate::catalog;
use diagcraft_ops::templates::{TEMPLATES, build};

#[test]
fn every_template_builds_glued_and_inside_its_page() {
    for t in TEMPLATES {
        let doc = build(catalog(), t.id).unwrap_or_else(|e| panic!("{}: {e}", t.id));
        let page = &doc.pages[0];
        assert!(page.shapes.len() >= 6, "{}: {} shapes", t.id, page.shapes.len());
        for s in page.shapes.iter().filter(|s| !s.is_connector()) {
            let p = s.pin();
            assert!(
                p.x > 0.0 && p.y > 0.0 && p.x < page.size.width && p.y < page.size.height,
                "{}: {:?} at {p:?} is off the page",
                t.id,
                s.kind
            );
        }
        // connectors between shapes are glued at both ends
        for c in page.shapes.iter().filter(|s| s.is_connector() && s.ends.iter().any(|e| e.target.is_some())) {
            assert!(c.ends.iter().all(|e| e.target.is_some()), "{}: a connector end is loose", t.id);
        }
        // the drawing saves and reads back
        let bytes = diagcraft_io::diagcraft::write(&doc).unwrap();
        let back = diagcraft_io::diagcraft::read(&bytes).unwrap();
        assert_eq!(back.pages[0].shapes.len(), page.shapes.len());
    }
    let plan = build(catalog(), "floorplan").unwrap();
    assert_eq!(plan.pages[0].scale, 50.0);
}
