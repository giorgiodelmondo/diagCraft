//! One undo step per run, transactions and rollback (lDiagrams scriptRunIsOneUndoStep,
//! transactionRollback).

use crate::Fixture;

#[test]
fn script_run_is_one_undo_step() {
    let mut f = Fixture::new();
    let before = f.undo_count();
    f.ok("for i in 1..=5 { app.page.add_shape(#{x: i * 20, text: `S${i}`}); }");
    assert_eq!(f.shape_count(), 5);
    assert_eq!(f.undo_count(), before + 1);
    assert_eq!(f.ed.session.undo_text(), Some("Script: console"));
    f.ed.undo();
    assert_eq!(f.shape_count(), 0);
    f.ed.redo();
    assert_eq!(f.shape_count(), 5);

    // Two explicit transactions = two undo steps; the name becomes the undo text.
    let mid = f.undo_count();
    f.ok(r#"
        ld.transaction("First", || { app.page.add_shape(); });
        ld.transaction("Second", || { app.page.add_shape(); app.page.add_shape(); });
    "#);
    assert_eq!(f.undo_count(), mid + 2);
    assert_eq!(f.ed.session.undo_text(), Some("Second"));
    assert_eq!(f.shape_count(), 8);
    f.ed.undo();
    assert_eq!(f.shape_count(), 6);

    // doc.undo() from a script.
    f.ok("doc.undo()");
    assert_eq!(f.shape_count(), 5);
    f.ok("doc.redo()");
    assert_eq!(f.shape_count(), 6);
    assert!(!f.run("ld.transaction(|| doc.undo())").ok);
}

#[test]
fn transaction_rollback() {
    let mut f = Fixture::new();
    let before = f.undo_count();
    // A failing transaction leaves no trace.
    let r = f.run(
        r#"
        ld.transaction("Doomed", || {
            app.page.add_shape(#{text: "A"});
            app.page.add_shape(#{text: "B"});
            throw "boom";
        });
    "#,
    );
    assert!(!r.ok);
    assert!(r.error.contains("boom"));
    assert_eq!(f.shape_count(), 0);
    assert_eq!(f.undo_count(), before);

    // A failing run is rolled back as a whole, including changes of existing shapes.
    f.ok("let keep = app.page.add_shape(#{text: \"keep\"});");
    assert_eq!(f.undo_count(), before + 1);
    assert!(!f.run("keep.text = \"changed\"; keep.x = 1; app.page.add_shape(); throw \"nope\";").ok);
    assert_eq!(f.shape_count(), 1);
    assert_eq!(f.page().shapes[0].text, "keep");
    assert_eq!(f.undo_count(), before + 1);

    // try around a transaction: only the transaction is rolled back, the script continues.
    f.ok(r#"
        let caught = ();
        try {
            ld.transaction("Inner", || {
                app.page.add_shape(#{text: "rolled back"});
                throw "inner failure";
            });
        } catch (err) {
            caught = err;
        }
        if caught != "inner failure" { throw `caught ${caught}`; }
        app.page.add_shape(#{text: "survivor"});
    "#);
    assert!(f.shape_with_text("survivor").is_some());
    assert!(f.shape_with_text("rolled back").is_none());
    assert_eq!(f.undo_count(), before + 2);

    // Nested transactions join their parent; a failing nested one rolls back only itself.
    f.ok(r#"
        ld.transaction("Outer", || {
            app.page.add_shape(#{text: "outer"});
            ld.transaction("Nested", || { app.page.add_shape(#{text: "nested"}); });
            try {
                ld.transaction("Bad", || { app.page.add_shape(#{text: "bad"}); throw "x"; });
            } catch {}
        });
    "#);
    assert_eq!(f.undo_count(), before + 3);
    assert_eq!(f.ed.session.undo_text(), Some("Outer"));
    assert!(f.shape_with_text("nested").is_some());
    assert!(f.shape_with_text("bad").is_none());
}
