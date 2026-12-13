//! The sandbox (port of lDiagrams `TestLibrary::luaSandbox`) and the script environment.

use diagcraft_symgen::{ScriptError, ScriptHost};
use serde_json::{Map, Value, json};

#[test]
fn sandbox() {
    let mut host = ScriptHost::new();
    // no file / module access, no eval; the helpers are there
    let v = host.run("#{ n: S::G, g: G }", "t").unwrap();
    assert_eq!(v["n"].as_f64(), Some(2.54));
    assert_eq!(v["g"].as_f64(), Some(2.54));
    assert!(host.run("import \"std\" as x; 1", "imp").is_err());
    assert!(host.run("include(\"x\")", "inc").is_err());
    assert!(host.run("eval(\"1\")", "ev").is_err());

    host.set_operation_limit(100_000);
    let err = host.run("loop { }", "loop").unwrap_err();
    assert!(err.to_string().contains("operation limit"), "{err}");

    // still usable afterwards
    host.run("fn f(p) { #{ size: [p.w, 2] } }", "g").unwrap();
    assert!(host.has_generator("f"));
    let mut params = Map::new();
    params.insert("w".into(), json!(4));
    let v = host.call("f", &params).unwrap();
    assert_eq!(v["size"][0].as_f64(), Some(4.0));
    assert!(matches!(host.call("nope", &params), Err(ScriptError::NoGenerator(_))));
}

#[test]
fn limits() {
    let mut host = ScriptHost::new();
    for (name, src) in [
        ("deep", "fn r(n) { r(n + 1) } r(0)"),
        ("str", "let s = \"x\"; loop { s += s; }"),
        ("arr", "let a = [1]; loop { a += a; }"),
    ] {
        let err = host.run(src, name).unwrap_err().to_string();
        assert!(err.contains("overflow") || err.contains("too large"), "{err}");
    }
    // Rhai does not size-check maps grown by index assignment: the operation budget bounds them
    host.set_operation_limit(1_000_000);
    let err = host.run("let m = #{}; let i = 0; loop { m[`k${i}`] = i; i += 1; }", "map").unwrap_err();
    assert!(err.to_string().contains("operation limit"), "{err}");
}

#[test]
fn includes_share_the_budget() {
    let mut host = ScriptHost::new();
    host.set_include_resolver(Box::new(|name: &str| match name {
        "spin" => Ok("let n = 0; loop { n += 1; }".into()),
        "self" => Ok("include(\"self\")".into()),
        "m" => Ok("fn twice(x) { x * 2 } export const K = 3;".into()),
        _ => Err("no such file".into()),
    }));
    host.set_operation_limit(200_000);
    let err = host.run("include(\"spin\")", "a").unwrap_err();
    assert!(err.to_string().contains("operation limit") || err.to_string().contains("terminated"), "{err}");
    assert!(host.run("include(\"self\")", "b").is_err());
    let v = host.run("import \"m\" as m; fn f(x) { m::twice(x) } #{ a: f(2), k: m::K }", "c").unwrap();
    assert_eq!(v, json!({ "a": 4, "k": 3 }));
}

#[test]
fn environment() {
    let mut host = ScriptHost::new();
    let v = host
        .run(
            r#"
            fn twice_g() { 2 * G }
            fn add(sym) { this.symbols.push(sym); sym }
            let c = #{ symbols: [] };
            c.add(1); c.add(2);
            c.symbols[-1] = 5;
            let t = #{ a: 1 };
            let w = 3.0;
            #{
                g2: twice_g(),
                c: c.symbols,
                opt: t.b ?? 4 * G,
                floor: math::floor(2.7), ceil: math::ceil(2.1), mn: math::min(3, 1.5, 2),
                ts: [tostring(4.0), tostring(4), tostring(0.1 + 0.2), "F" + 4],
                tn: [tonumber("12"), tonumber(" 2.5 "), tonumber("x")],
                mapped: S::map([S::line(0, 0, 1, 2)], |x, y| [w - x, y], true),
                nil_field: (),
            }
            "#,
            "env",
        )
        .unwrap();
    assert_eq!(v["g2"].as_f64(), Some(5.08));
    assert_eq!(v["c"], json!([1, 5]));
    assert_eq!(v["opt"].as_f64(), Some(4.0 * 2.54));
    assert_eq!(v["floor"], json!(2));
    assert_eq!(v["ceil"], json!(3));
    assert_eq!(v["mn"], json!(1.5));
    assert_eq!(v["ts"], json!(["4.0", "4", "0.3", "F4"]));
    assert_eq!(v["tn"], json!([12, 2.5, null]));
    assert_eq!(v["mapped"], json!([{ "d": "M3 0 L2 2" }]));
    assert!(v.get("nil_field").is_none());
    let _: &Value = &v;
}

#[test]
fn gear_compiles() {
    let mut host = diagcraft_symgen::host_for_dir(&crate::libs_dir().join("_src"));
    let v = host
        .run(
            r#"import "gear" as K;
            K::device(#{ id: "x", w: 10 * G, h: 5 * G, ports: [["eth0", "b", 2 * G], ["power", "l", G, #{ edge: 1 }], ["CH1", "t", 3 * G, "bnc", #{ label: "CH1", type: "input" }]],
                art: [K::bricks(0, 0, 5, 5, (), ()), K::cloud(0, 0, 5, 3, ()), K::clock(1, 1, 1, ()), K::wifi(1, 1, 0.5, 0.4, 2, ())] })"#,
            "g",
        )
        .unwrap();
    assert_eq!(v["pins"].as_array().unwrap().len(), 3);
}
