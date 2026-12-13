//! S-expression parser tests.

use diagcraft_kicad::KicadError;
use diagcraft_kicad::sexpr::{MAX_DEPTH, parse};

#[test]
fn nesting() {
    let n = parse("(a (b 1 2) (c (d x)) atom (b 3))").unwrap();
    assert!(n.is_list);
    assert_eq!(n.head, "a");
    assert_eq!(n.items.len(), 4);
    assert_eq!(n.arg(0), "atom");
    assert_eq!(n.arg(1), "");
    assert_eq!(n.child("b").unwrap().num(1, 0.0), 2.0);
    assert_eq!(n.children("b").count(), 2);
    assert_eq!(n.child("c").unwrap().child("d").unwrap().arg(0), "x");
    assert!(n.child("z").is_none());
    assert_eq!(n.child("b").unwrap().num(5, 7.5), 7.5);
}

#[test]
fn strings_with_escapes() {
    let n = parse(r#"(p "a \"quoted\" \\ back\nslash" "(not a list)" "")"#).unwrap();
    assert_eq!(n.arg(0), "a \"quoted\" \\ back\nslash");
    assert_eq!(n.arg(1), "(not a list)");
    assert_eq!(n.arg(2), "");
    let n = parse("(\"quoted head\" \"ünï\u{2003}code\")").unwrap();
    assert_eq!(n.head, "quoted head");
    assert_eq!(n.arg(0), "ünï\u{2003}code");
}

#[test]
fn comments_whitespace_and_flags() {
    let n = parse("# comment (\n\t(x\r\n  hide (hide2 yes) (off no) ((anon)))\ntrailing junk").unwrap();
    assert_eq!(n.head, "x");
    assert!(n.has_flag("hide"));
    assert!(n.has_flag("hide2"));
    assert!(!n.has_flag("off"));
    assert!(!n.has_flag("missing"));
    assert_eq!(n.items[3].head, "");
    assert_eq!(n.items[3].items[0].head, "anon");
    let n = parse("(n inf nan 1e3 abc)").unwrap();
    assert_eq!(n.num(0, -1.0), -1.0);
    assert_eq!(n.num(1, -1.0), -1.0);
    assert_eq!(n.num(2, -1.0), 1000.0);
    assert_eq!(n.num(3, -1.0), -1.0);
}

#[allow(clippy::panic, reason = "test helper fails loudly")]
fn parse_error(text: &str) -> (usize, String) {
    match parse(text) {
        Err(KicadError::Parse { line, message }) => (line, message),
        other => panic!("expected a parse error for {text:?}, got {other:?}"),
    }
}

#[test]
fn malformed_input() {
    assert_eq!(parse_error("").1, "expected '('");
    assert_eq!(parse_error("   atom").1, "expected '('");
    assert_eq!(parse_error(")").1, "expected '('");
    assert_eq!(parse_error("(a (b)"), (1, "unexpected end of file".to_owned()));
    assert_eq!(parse_error("(a\n(b\n\"open"), (3, "unterminated string".to_owned()));
    assert_eq!(parse_error("(a \"x\\"), (1, "unterminated string".to_owned()));
    assert_eq!(parse_error("(").1, "unexpected end of file");
    // nesting bound, without overflowing the stack
    let deep = "(".repeat(MAX_DEPTH + 2) + &")".repeat(MAX_DEPTH + 2);
    assert_eq!(parse_error(&deep).1, "nesting too deep");
    let very_deep = "(".repeat(1_000_000);
    assert_eq!(parse_error(&very_deep).1, "nesting too deep");
    let ok = "(".repeat(MAX_DEPTH + 1) + &")".repeat(MAX_DEPTH + 1);
    assert!(parse(&ok).is_ok());
}

#[test]
fn garbage_does_not_panic() {
    let samples = ["(((", ")))", "(a \"", "(\u{feff})", "(a ) )", "(é(ü\"", "(\\", "(#x)", "#only comment"];
    for s in samples {
        let _ = parse(s);
        let _ = diagcraft_kicad::convert_kicad_sym(s, "x", "x");
    }
    let lib_like = "(kicad_symbol_lib (symbol \"s\" (pin) (arc) (circle) (polyline (pts)) (bezier (pts (xy 0 0) \
                    (xy 1 1) (xy 2 2))) (text) (rectangle) (arc (start 0 0) (mid 0 0) (end 0 0))))";
    let lib = diagcraft_kicad::convert_kicad_sym(lib_like, "x", "x").unwrap();
    assert_eq!(lib.symbol_count(), 1);
}
