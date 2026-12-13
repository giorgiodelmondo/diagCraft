//! Parser and evaluator cases of test_formula.cpp.

use crate::{MapContext, eval, eval_in, near};
use diagcraft_formula::color::lightness;
use diagcraft_formula::{Dim, ErrorCode, PI, Sheet, Value, collect_refs, is_literal_formula, parse};
use diagcraft_model::Color;

#[test]
fn parsing() {
    let r = parse("GUARD(Width*0.5)+Sheet.5!PinX-ThePage!PageWidth").unwrap();
    let mut refs = Vec::new();
    collect_refs(&r, &mut refs);
    assert_eq!(refs.len(), 3);
    assert_eq!(refs[0].cell, "Width");
    assert_eq!(refs[0].sheet, Sheet::Local);
    assert_eq!(refs[1].sheet, Sheet::Id);
    assert_eq!(refs[1].id, 5);
    assert_eq!(refs[1].cell, "PinX");
    assert_eq!(refs[2].sheet, Sheet::Page);

    let r = parse("'My shape'!Geometry1.X2 + User.Gain.Value + Prop.Part + Connections.X1 + Char.Size").unwrap();
    refs.clear();
    collect_refs(&r, &mut refs);
    assert_eq!(refs.len(), 5);
    assert_eq!(refs[0].sheet, Sheet::Name);
    assert_eq!(refs[0].sheet_name, "My shape");
    assert_eq!(refs[0].cell, "Geometry1.X2");
    assert_eq!(refs[4].cell, "Char.Size");

    // leading '=' and literal formulas
    assert!(parse("=1+2").is_ok());
    assert!(is_literal_formula("Inh"));
    assert!(is_literal_formula("No Formula"));
    assert!(!is_literal_formula("Width"));
    // Visio-internal functions parse even if not evaluated
    assert!(parse("_WALKGLUE(BegTrigger,EndTrigger,WalkPreference)").is_ok());
    assert!(parse("PAR(PNT(Sheet.1!Connections.X1,Sheet.1!Connections.Y1))").is_ok());
    assert!(parse("SETF(GetRef(User.A),\"5\")").is_ok());
    assert!(parse("IF(a,,3)").is_ok()); // omitted argument
}

#[test]
fn parse_errors() {
    assert!(parse("1+").is_err());
    assert!(parse("(1+2").is_err());
    assert!(parse("\"open").is_err());
    assert!(parse("Sheet.1!").is_err());
    assert!(parse("1 2").is_err());
    let v = eval("1+*2");
    assert!(v.is_error());
    assert_eq!(v.error, ErrorCode::Name);
}

#[test]
fn numbers_and_units() {
    assert_eq!(eval("1.5").num, 1.5);
    assert_eq!(eval(".25").num, 0.25);
    assert_eq!(eval("1.5E2").num, 150.0);
    let v = eval("1 in");
    assert!(v.is_length() && near(v.num, 25.4));
    assert!(near(eval("1IN").num, 25.4));
    assert!(near(eval("0.25DL").num, 6.35));
    assert!(near(eval("10 mm").num, 10.0));
    assert!(near(eval("2 cm").num, 20.0));
    assert!(near(eval("72 pt").num, 25.4));
    assert!(near(eval("1 ft").num, 304.8));
    assert!(near(eval("2 in.").num, 50.8));
    let v = eval("90 deg");
    assert!(v.dim == Dim::Angle && near(v.num, 90.0));
    assert!(near(eval("1 rad").num, 180.0 / PI));
    assert!(near(eval("50%").num, 0.5));
    // mixed units add up in mm; dimensionless numbers next to lengths are inches
    assert!(near(eval("1 in + 10 mm").num, 35.4));
    assert!(near(eval("1 in + 1").num, 50.8));
    assert!(near(eval("90 deg + 0").num, 90.0));
    // internal units
    assert!(near(eval("2 cm").internal(), 20.0 / 25.4));
    assert!(near(eval("180 deg").internal(), PI));
    // area and back
    let v = eval("SQRT((3 in)^2 + (4 in)^2)");
    assert!(v.is_length() && v.power == 1 && near(v.num, 127.0));
    let v = eval("2 in / 1 in");
    assert!(v.dim == Dim::Scalar && near(v.num, 2.0));
}

#[test]
fn operators() {
    assert_eq!(eval("1+2*3").num, 7.0);
    assert_eq!(eval("(1+2)*3").num, 9.0);
    assert_eq!(eval("2^3^2").num, 64.0); // left associative like Excel
    assert_eq!(eval("-2^2").num, 4.0); // unary minus binds tighter
    assert_eq!(eval("10/4").num, 2.5);
    assert_eq!(eval("-(3-5)").num, 2.0);
    assert_eq!(eval("1/0").error, ErrorCode::Div0);
    assert_eq!(eval("\"a\"&\"b\"&1").str, "ab1");
    assert_eq!(eval("3=3").num, 1.0);
    assert_eq!(eval("3<>3").num, 0.0);
    assert_eq!(eval("2<3").num, 1.0);
    assert_eq!(eval("2>=3").num, 0.0);
    assert_eq!(eval("3<=3").num, 1.0);
    assert_eq!(eval("1 in > 20 mm").num, 1.0);
    assert_eq!(eval("\"abc\"=\"ABC\"").num, 1.0);
    assert_eq!(eval("TRUE+TRUE").num, 2.0);
    assert_eq!(eval("\"2\"*3").num, 6.0);
    assert_eq!(eval("\"x\"*3").error, ErrorCode::Value);
}

#[test]
fn functions_math() {
    math_basic();
    math_rounding();
}

fn math_basic() {
    assert_eq!(eval("MIN(3,1,2)").num, 1.0);
    assert_eq!(eval("MAX(3,1,2)").num, 3.0);
    assert!(near(eval("MAX(1 in, 30 mm)").num, 30.0));
    assert_eq!(eval("SUM(1,2,3)").num, 6.0);
    assert_eq!(eval("ABS(-4)").num, 4.0);
    assert_eq!(eval("SQRT(16)").num, 4.0);
    assert_eq!(eval("SQRT(-1)").error, ErrorCode::Num);
    assert!(near(eval("SIN(90 deg)").num, 1.0));
    assert!(near(eval("COS(PI())").num, -1.0));
    assert!(near(eval("TAN(45 deg)").num, 1.0));
    let a = eval("ATAN2(1,1)");
    assert!(a.dim == Dim::Angle && near(a.num, 45.0));
    assert!(near(eval("ATAN2(1 in, 1 in)").num, 45.0));
}

fn math_rounding() {
    assert_eq!(eval("INT(2.7)").num, 2.0);
    assert_eq!(eval("INT(-2.5)").num, -3.0);
    assert_eq!(eval("ROUND(2.345,2)").num, 2.35);
    assert_eq!(eval("ROUND(1234,-2)").num, 1200.0);
    assert_eq!(eval("TRUNC(-2.7)").num, -2.0);
    assert_eq!(eval("CEILING(2.1)").num, 3.0);
    assert_eq!(eval("CEILING(7,5)").num, 10.0);
    assert_eq!(eval("FLOOR(7,5)").num, 5.0);
    assert_eq!(eval("MODULUS(7,3)").num, 1.0);
    assert_eq!(eval("MODULUS(-7,3)").num, 2.0);
    // rounding a length works in inches
    assert!(crate::near_eps(eval("ROUND(1.26 in,1)").num, 1.3 * 25.4, 1e-9));
    assert_eq!(eval("PI()").num, PI);
    assert!(near(eval("ANG360(-90 deg)").num, 270.0));
    assert_eq!(eval("BITAND(6,3)").num, 2.0);
}

#[test]
fn functions_logic_strings() {
    logic();
    strings();
    misc();
}

fn logic() {
    assert_eq!(eval("IF(1>2,\"a\",\"b\")").str, "b");
    assert_eq!(eval("IF(TRUE,1/0+0,5)").error, ErrorCode::Div0);
    assert_eq!(eval("IF(FALSE,1/0,5)").num, 5.0); // lazy
    assert_eq!(eval("AND(1,1,0)").num, 0.0);
    assert_eq!(eval("OR(0,0,1)").num, 1.0);
    assert_eq!(eval("NOT(0)").num, 1.0);
    assert_eq!(eval("GUARD(7)").num, 7.0);
    assert_eq!(eval("THEMEGUARD(8)").num, 8.0);
}

fn strings() {
    assert_eq!(eval("INDEX(1,\"a;b;c\")").str, "b");
    assert_eq!(eval("INDEX(5,\"a;b;c\",\";\",\"none\")").str, "none");
    assert_eq!(eval("INDEX(2,\"a|b|c\",\"|\")").str, "c");
    assert_eq!(eval("LOOKUP(\"b\",\"a;b;c\")").num, 1.0);
    assert_eq!(eval("LOOKUP(\"z\",\"a;b;c\")").num, -1.0);
    assert_eq!(eval("STRSAME(\"Ab\",\"ab\")").num, 0.0);
    assert_eq!(eval("STRSAME(\"Ab\",\"ab\",TRUE)").num, 1.0);
    assert_eq!(eval("LEN(\"hello\")").num, 5.0);
    assert_eq!(eval("CONCATENATE(\"a\",1,\"b\")").str, "a1b");
    assert_eq!(eval("UPPER(\"rf\")&LOWER(\"LNA\")").str, "RFlna");
    assert_eq!(eval("FORMAT(1.5 in,\"0.00\")").str, "1.50");
    assert_eq!(eval("FORMAT(3.14159,\"0.0\")").str, "3.1");
    assert_eq!(eval("FORMAT(1234567.891,\"#,##0.00\")").str, "1,234,567.89");
    assert_eq!(eval("FORMAT(2 in,\"0.0 u\")").str, "2.0 in.");
    assert_eq!(eval("FORMAT(\"x\",\"[@]\")").str, "[x]");
}

fn misc() {
    assert_eq!(eval("DEPENDSON(1,2)").num, 0.0);
    assert_eq!(eval("SETF(1,2)").num, 0.0);
    assert_eq!(eval("USE(\"x\")").num, 0.0);
    assert_eq!(eval("LISTSEP()").str, ",");
    assert_eq!(eval("NOW()").num, eval("NOW()").num); // fixed
    assert_eq!(eval("ISERROR(1/0)").num, 1.0);
    assert_eq!(eval("ISERROR(1)").num, 0.0);
    assert_eq!(eval("BOUND(5,0,FALSE,0,3)").num, 3.0);
    assert_eq!(eval("BOUND(2,0,FALSE,0,3)").num, 2.0);
    assert_eq!(eval("BOUND(5,0,TRUE,0,3)").num, 5.0);
    assert_eq!(eval("NOSUCHFN(1)").error, ErrorCode::Name);
    assert_eq!(eval("_WALKGLUE(1,2,3)").error, ErrorCode::Cached);
    assert_eq!(eval("THEMEVAL()").error, ErrorCode::Cached);
    assert_eq!(eval("THEMEVAL(\"LineWeight\",0.24 pt)").num, eval("0.24 pt").num);
}

#[test]
fn functions_color() {
    let c = eval("RGB(255,128,0)");
    assert_eq!(c.dim, Dim::Color);
    assert_eq!(c.to_color(), Some(Color::rgb(255, 128, 0)));
    assert_eq!(c.to_string(), "#ff8000");
    assert_eq!(eval("RED(RGB(10,20,30))").num, 10.0);
    assert_eq!(eval("BLUE(RGB(10,20,30))").num, 30.0);
    let h = eval("HSL(0,240,120)").to_color().unwrap();
    assert!(h.r > 250 && h.g < 5 && h.b < 5);
    let t = eval("TINT(RGB(0,0,128),60)").to_color().unwrap();
    assert!(lightness(t) > lightness(Color::rgb(0, 0, 128)));
    let sh = eval("SHADE(RGB(0,0,255),60)").to_color().unwrap();
    assert!(lightness(sh) < lightness(Color::rgb(0, 0, 255)));
    assert_eq!(eval("BLEND(RGB(0,0,0),RGB(255,255,255),0.5)").to_color(), Some(Color::rgb(128, 128, 128)));
    assert_eq!(eval("RGB(1,2,3)=RGB(1,2,3)").num, 1.0);
}

#[test]
fn references() {
    let mut ctx = MapContext::default();
    ctx.cells.insert("Width".into(), Value::length_in(2.0));
    ctx.cells.insert("Sheet.5!PinX".into(), Value::length_mm(10.0));
    ctx.cells.insert("ThePage!PageWidth".into(), Value::length_in(11.0));
    assert!(near(eval_in("Width*0.5", &mut ctx).num, 25.4));
    assert!(near(eval_in("Sheet.5!PinX+Width", &mut ctx).num, 60.8));
    assert!(near(eval_in("ThePage!PageWidth/2", &mut ctx).internal(), 5.5));
    assert_eq!(eval_in("Height", &mut ctx).error, ErrorCode::Ref);
    assert_eq!(eval_in("IF(ISERROR(Height),Width,0)", &mut ctx).num, 50.8);
}
