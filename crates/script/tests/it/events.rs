//! Events (lDiagrams events).

use diagcraft_script::Event;

use crate::Fixture;

#[test]
fn events() {
    let mut f = Fixture::new();
    f.ok(r#"
        let changes = 0;
        let selections = 0;
        let added = [];
        let removed = 0;
        let saved = ();
        ld.on("document_changed", || { changes += 1; });
        ld.on("selection_changed", || { selections += 1; });
        ld.on("shape_added", |s| { added.push(s.text); });
        ld.on("shape_removed", |id| { removed += 1; });
        ld.on("before_save", |path| { saved = path; });
        let bad = ld.on("document_changed", || { throw "handler bug"; });
    "#);
    f.ok("app.page.add_shape(#{text: \"one\"}); app.page.add_shape(#{text: \"two\"});");
    // Coalesced: one notification for the whole run.
    assert_eq!(f.eval("changes"), "1");
    assert_eq!(f.eval("added"), r#"["one", "two"]"#);
    assert_eq!(f.errors().len(), 1);
    assert!(f.errors()[0].contains("handler bug"));
    f.ok("ld.off(bad)");
    assert_eq!(f.eval("ld.off(bad)"), "false");

    // Changes from outside scripts (the UI) arrive when the app flushes.
    f.ed.undo();
    f.rt.flush_events(&mut f.ed);
    assert_eq!(f.eval("changes"), "2");
    assert_eq!(f.eval("removed"), "2");

    f.rt.notify_selection_changed(&mut f.ed);
    assert_eq!(f.eval("selections"), "1");
    // A selection change the app makes is found by the flush.
    f.ok("app.page.add_shape(#{text: \"three\"})");
    let id = f.page().shapes[0].id;
    f.ed.set_selection(&[id]);
    f.rt.flush_events(&mut f.ed);
    assert_eq!(f.eval("selections"), "2");

    f.rt.notify_before_save(&mut f.ed, "x.diagcraft");
    assert_eq!(f.eval("saved"), "x.diagcraft");
    f.rt.fire(&mut f.ed, Event::DocumentChanged);
    assert_eq!(f.eval("changes"), "4"); // "three" was one, the explicit event another
    assert!(!f.run("ld.on(\"no_such_event\", || {})").ok);
    assert_eq!(f.errors().len(), 1);
    assert!(f.rt.has_handlers("before_save"));
}
