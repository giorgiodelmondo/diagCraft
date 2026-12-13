//! Palette actions registered by scripts (lDiagrams paletteActionRegistration,
//! actionErrorsReachHandler).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use diagcraft_engine::{CommandRegistry, CommandSpec, Editor};
use diagcraft_script::{ErrorSource, Host, ScriptError};

use crate::Fixture;

/// A host with one application command, `test.cpp`.
struct TestHost(Arc<AtomicBool>);

impl Host for TestHost {
    fn commands(&self) -> Vec<CommandSpec> {
        vec![CommandSpec::new("test.cpp", "Host Action", "Test")]
    }

    fn trigger(&mut self, editor: &mut Editor, id: &str) -> bool {
        if id != "test.cpp" {
            return false;
        }
        self.0.store(true, Ordering::SeqCst);
        editor.session.edit("Host Edit", |doc| doc.pages[0].name = "host".to_owned());
        true
    }
}

#[test]
fn palette_action_registration() {
    let mut f = Fixture::new();
    f.ok(r#"
        let hits = 0;
        app.register_action(#{
            id: "test.addBox", title: "Add Test Box", category: "Testing",
            keywords: ["box", "demo"], shortcut: "Ctrl+Shift+B",
            run: || { hits += 1; app.page.add_shape(#{text: `box${hits}`}); },
        });
        app.register_action(#{ id: "test.fail", title: "Failing Action",
            run: || { app.page.add_shape(#{text: "partial"}); throw "action failed"; } });
    "#);
    let actions = f.rt.actions();
    let a = actions.iter().find(|a| a.id == "test.addBox").unwrap();
    assert_eq!(a.title, "Add Test Box");
    assert_eq!(a.category, "Testing");
    assert_eq!(a.keywords, ["box", "demo"]);
    assert_eq!(a.shortcut.as_deref(), Some("Ctrl+Shift+B"));
    assert_eq!(actions.iter().find(|a| a.id == "test.fail").unwrap().category, "Script");
    // Found by the palette search once the app adds them to its registry.
    let mut registry = CommandRegistry::new();
    for a in actions {
        registry.add(a);
    }
    let matches = registry.search("test box", 5);
    assert_eq!(matches.first().map(|m| m.command.id.as_str()), Some("test.addBox"));

    // Run like any palette action: one undo step per run, labelled with the title.
    let before = f.undo_count();
    assert!(f.rt.run_action(&mut f.ed, "test.addBox").unwrap().ok);
    assert!(f.rt.run_action(&mut f.ed, "test.addBox").unwrap().ok);
    assert_eq!(f.shape_count(), 2);
    assert_eq!(f.undo_count(), before + 2);
    assert_eq!(f.ed.session.undo_text(), Some("Add Test Box"));
    assert!(f.rt.run_action(&mut f.ed, "no.such").is_none());

    // Failing action: error reported, changes rolled back.
    assert!(!f.rt.run_action(&mut f.ed, "test.fail").unwrap().ok);
    assert_eq!(f.shape_count(), 2);
    assert_eq!(f.errors().len(), 1);
    assert!(f.errors()[0].contains("action failed"));

    // app.actions from scripts: list, and trigger of a script action and of a host command.
    let ran = Arc::new(AtomicBool::new(false));
    f.rt.set_host(Box::new(TestHost(Arc::clone(&ran))));
    f.ok(r#"
        let found = false;
        for a in app.actions.list() {
            if a.id == "test.addBox" { found = a.script && a.category == "Testing"; }
        }
        if !found { throw "not listed"; }
        app.actions.trigger("test.addBox");
        app.actions.trigger("test.cpp");
    "#);
    assert!(ran.load(Ordering::SeqCst));
    assert_eq!(f.page().name, "host");
    assert_eq!(f.eval("hits"), "3");
    assert!(!f.run("app.actions.trigger(\"no.such.action\")").ok);

    // Re-registering replaces.
    f.ok("app.register_action(#{id: \"test.addBox\", title: \"Replaced\", run: || {}})");
    let actions = f.rt.actions();
    assert_eq!(actions.iter().filter(|a| a.id == "test.addBox").count(), 1);
    assert_eq!(actions.iter().find(|a| a.id == "test.addBox").unwrap().title, "Replaced");
    assert!(!f.run("app.register_action(#{id: \"x\"})").ok);
}

#[test]
fn action_errors_reach_handler() {
    let mut f = Fixture::new();
    let reported: Arc<Mutex<Vec<ScriptError>>> = Arc::new(Mutex::new(Vec::new()));
    let r = Arc::clone(&reported);
    f.rt.set_error_handler(move |e| r.lock().unwrap().push(e.clone()));
    f.ok(r#"
        app.register_action(#{ id: "t.user", title: "User Thing", run: || ld.user_error("Pick a shape") });
        app.register_action(#{ id: "t.bug", title: "Buggy Thing", run: || { let x = (); x.y } });
        app.register_action(#{ id: "t.ok", title: "Fine", run: || {} });
    "#);
    for id in ["t.user", "t.bug", "t.ok"] {
        f.rt.run_action(&mut f.ed, id).unwrap();
    }
    {
        let reported = reported.lock().unwrap();
        assert_eq!(reported.len(), 2);
        assert_eq!(reported[0].title, "User Thing");
        assert_eq!(reported[0].id, "t.user");
        assert!(reported[0].user);
        assert_eq!(reported[0].message, "Pick a shape");
        assert_eq!(reported[0].source, ErrorSource::Action);
        assert_eq!(reported[1].title, "Buggy Thing");
        assert!(!reported[1].user);
        assert!(!reported[1].message.is_empty());
        assert!(reported[1].details.contains("Buggy Thing:"), "{}", reported[1].details);
    }
    assert_eq!(f.errors().len(), 2); // still logged

    // Triggered from a running script: the error goes to that script (no handler call).
    let r = f.run("app.actions.trigger(\"t.user\")");
    assert!(!r.ok && r.user_error);
    assert_eq!(reported.lock().unwrap().len(), 2);

    // Autoload failures.
    let dir = crate::temp_dir("autoload");
    std::fs::write(dir.join("bad.rhai"), "let t = ();\nprint(t.field);\n").unwrap();
    std::fs::write(dir.join("good.rhai"), "let autoloaded = 42;\n").unwrap();
    assert_eq!(f.rt.autoload(&mut f.ed, &[dir]), 1);
    let reported = reported.lock().unwrap();
    assert_eq!(reported.len(), 3);
    assert_eq!(reported[2].source, ErrorSource::Autoload);
    assert!(reported[2].title.contains("bad.rhai"));
    assert!(reported[2].details.contains("bad.rhai:2:"), "{}", reported[2].details);
    drop(reported);
    assert_eq!(f.eval("autoloaded"), "42");
}
