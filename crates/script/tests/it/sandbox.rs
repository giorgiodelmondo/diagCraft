//! Sandbox, output, errors and limits (lDiagrams sandboxBlocksIoOs, trustedPermissions,
//! printAndTraceback, errorCleanup, userErrorClassification, runawayLoopStopped).

use std::time::Instant;

use diagcraft_script::{Limits, Permissions, clean_error_message};

use crate::Fixture;

#[test]
fn sandbox_blocks_files_and_environment() {
    let mut f = Fixture::new();
    // No io / os libraries, no eval; the safe clock functions exist.
    assert!(!f.run("io").ok);
    assert!(!f.run("os.execute(\"echo hi\")").ok);
    assert!(!f.run("eval(\"1 + 1\")").ok);
    assert_eq!(f.eval("type_of(ld.time())"), "f64");
    assert_eq!(f.eval("type_of(ld.clock())"), "f64");
    assert_eq!(f.eval("ld.trusted"), "false");
    assert!(!f.run("ld.read_file(\"Cargo.toml\")").ok);
    assert!(!f.run("ld.write_file(\"x.txt\", \"x\")").ok);
    assert!(!f.run("ld.getenv(\"PATH\")").ok);
    // Modules only from the script folders' lib/, scripts only below a script folder.
    assert!(!f.run("import \"no_such_module\" as m;").ok);
    assert!(!f.run("import \"../Cargo\" as m;").ok);
    assert!(!f.run("ld.run_script(\"../Cargo.toml\")").ok);
    let abs = crate::repo().join("Cargo.toml").display().to_string().replace('\\', "/");
    assert!(!f.run(&format!("ld.run_script(\"{abs}\")")).ok);
    assert_eq!(f.eval("import \"ld_util\" as util; util::map([1, 2], |v, i| v * 10 + i)"), "[11, 22]");
}

#[test]
fn trusted_permissions() {
    let mut f = Fixture::with_permissions(Permissions::trusted());
    assert_eq!(f.eval("ld.trusted"), "true");
    assert_eq!(f.eval("type_of(ld.getenv(\"PATH\"))"), "string");
    let path = crate::temp_dir("trusted").join("note.txt").display().to_string().replace('\\', "/");
    f.ok(&format!("ld.write_file(\"{path}\", \"hello\")"));
    assert_eq!(f.eval(&format!("ld.read_file(\"{path}\")")), "hello");
}

#[test]
fn print_and_error_positions() {
    let mut f = Fixture::new();
    f.ok("print(\"hello\"); print(42);");
    assert_eq!(f.printed(), ["hello", "42"]);
    let r = f.run("fn inner() { throw \"bad thing\"; }\ninner()");
    assert!(!r.ok);
    assert!(r.error.contains("bad thing"), "{}", r.error);
    assert!(r.error.contains("inner"), "{}", r.error); // the call chain
    assert_eq!(r.message, "bad thing");
    // Binding errors carry the script position.
    let r = f.run("app.page.add_shape(#{kind: \"banana\"})");
    assert!(!r.ok);
    assert!(r.error.contains("console:1:") && r.error.contains("banana"), "{}", r.error);
}

#[test]
fn error_cleanup() {
    assert_eq!(clean_error_message("rf.rhai:890: no chain"), "no chain");
    assert_eq!(clean_error_message("console:1: banana\nRuntime error: banana (line 1, position 5)"), "banana");
    assert_eq!(clean_error_message("a.rhai:1: b_c.rhai:22: inner: detail"), "inner: detail");
    assert_eq!(clean_error_message("plain message, 3 items: x"), "plain message, 3 items: x");
    assert_eq!(clean_error_message("rf.rhai:3:\nmore"), "Unknown error");
    // A run fills message (clean) next to error (position + Rhai's error).
    let mut f = Fixture::new();
    let r = f.run("let t = ();\nt.x");
    assert!(!r.ok);
    assert!(r.error.starts_with("console:2:"), "{}", r.error);
    assert!(!r.message.starts_with("console"), "{}", r.message);
    assert!(!r.user_error);
    let syntax = f.run("let x = = 1;");
    assert!(!syntax.ok && !syntax.user_error);
    assert!(syntax.error.starts_with("console:1:"), "{}", syntax.error);
    assert!(!syntax.message.starts_with("console"), "{}", syntax.message);
}

#[test]
fn user_error_classification() {
    let mut f = Fixture::new();
    let r = f.run("ld.user_error(\"Select one block first.\")");
    assert!(!r.ok && r.user_error);
    assert_eq!(r.message, "Select one block first.");
    assert!(r.error.contains("console:1:"), "{}", r.error); // position stays in the details
    // Maps with user = true, and through ld.transaction (rolled back, error object kept).
    let r = f.run("throw #{ message: \"Nothing to do\", user: true }");
    assert!(!r.ok && r.user_error);
    assert_eq!(r.message, "Nothing to do");
    let before = f.shape_count();
    let r = f.run("ld.transaction(\"T\", || { app.page.add_shape(#{ text: \"x\" }); ld.user_error(\"Empty page\"); })");
    assert!(!r.ok && r.user_error);
    assert_eq!(r.message, "Empty page");
    assert_eq!(f.shape_count(), before);
    // Script bugs: strings and runtime errors.
    let r = f.run("throw \"boom\"");
    assert!(!r.ok && !r.user_error);
    assert_eq!(r.message, "boom");
    let r = f.run("throw #{ message: \"not for users\" }");
    assert!(!r.ok && !r.user_error);
    assert_eq!(r.message, "not for users");
    let r = f.run("throw #{ code: 1 }");
    assert!(!r.ok && !r.user_error);
    assert!(r.message.contains("map"), "{}", r.message);
    // Catchable inside scripts; the error is the map.
    let caught = f.eval("let r = (); try { ld.user_error(\"x y\"); } catch (e) { r = `${e.message}|${e.user}`; } r");
    assert_eq!(caught, "x y|true");
    // The flag does not leak into the next failure.
    let r = f.run("throw \"later bug\"");
    assert!(!r.user_error);
}

#[test]
fn runaway_loop_stopped() {
    let mut f = Fixture::new();
    f.rt.set_limits(Limits { max_operations: 2_000_000, ..Limits::default() });
    let r = f.run("loop {}");
    assert!(!r.ok);
    assert!(r.error.contains("operation limit"), "{}", r.error);

    // A script cannot swallow the stop with try / catch.
    let r = f.run("loop { try { loop {} } catch {} }");
    assert!(!r.ok);
    assert!(r.error.contains("stopped"), "{}", r.error);

    // Changes made before the stop are rolled back.
    let r = f.run("app.page.add_shape(); loop {}");
    assert!(!r.ok);
    assert_eq!(f.shape_count(), 0);

    // Time limit.
    f.rt.set_limits(Limits { timeout_ms: 150, ..Limits::default() });
    let t = Instant::now();
    let r = f.run("let x = 0; loop { x += 1; }");
    assert!(!r.ok);
    assert!(r.error.contains("time limit"), "{}", r.error);
    assert!(t.elapsed().as_millis() < 5000);
    let r = f.run("loop { try { loop {} } catch {} }");
    assert!(r.error.contains("time limit"), "{}", r.error);

    // Memory: bounded through the size of strings, arrays and maps.
    f.rt.set_limits(Limits { max_array_size: 10_000, ..Limits::default() });
    let t = Instant::now();
    let r = f.run("let t = []; for i in 0..100000 { t.push(`x${i}`); }");
    println!("memory: {} {:?}", r.message, t.elapsed());
    assert!(!r.ok);

    // Stop from outside (another thread in the app; here set before the loop checks it).
    f.rt.set_limits(Limits::default());
    let stop = f.rt.stop_flag();
    let handle = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    let r = f.run("app.page.add_shape(); loop {}");
    handle.join().unwrap();
    assert!(!r.ok);
    assert_eq!(r.message, "script stopped");
    assert_eq!(f.shape_count(), 0);

    // The runtime is still usable afterwards.
    assert_eq!(f.eval("1 + 1"), "2");
}
