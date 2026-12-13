//! Theme case of test_formula.cpp.

use crate::near;
use diagcraft_formula::{Theme, ThemeContext};
use diagcraft_model::Color;

#[test]
fn theme_parsing() {
    let xml = concat!(
        "<a:theme xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main' name='T'><a:themeElements>",
        "<a:clrScheme name='T'><a:dk1><a:srgbClr val='000000'/></a:dk1><a:lt1><a:srgbClr ",
        "val='FFFFFF'/></a:lt1>",
        "<a:accent1><a:srgbClr val='BDD365'/></a:accent1><a:accent2><a:srgbClr ",
        "val='B5A690'/></a:accent2></a:clrScheme>",
        "<a:fontScheme name='T'><a:majorFont><a:latin ",
        "typeface='Verdana'/></a:majorFont><a:minorFont><a:latin ",
        "typeface='Calibri'/></a:minorFont></a:fontScheme>",
        "<a:fmtScheme name='T'><a:fillStyleLst><a:solidFill><a:schemeClr ",
        "val='phClr'/></a:solidFill></a:fillStyleLst>",
        "<a:lnStyleLst><a:ln w='9525'><a:solidFill><a:schemeClr val='phClr'><a:shade ",
        "val='50000'/></a:schemeClr>",
        "</a:solidFill><a:prstDash ",
        "val='dash'/></a:ln></a:lnStyleLst></a:fmtScheme></a:themeElements></a:theme>",
    );
    let t = Theme::parse(xml.as_bytes()).unwrap();
    assert_eq!(t.name, "T");
    assert_eq!(t.scheme_color("accent1"), Some(Color::rgb(0xBD, 0xD3, 0x65)));
    assert_eq!(t.minor_font, "Calibri");
    let mut ctx = ThemeContext::default(); // QuickStyle* = 100: variation colour 1 (accent1), style 1
    assert_eq!(t.value("FillForegnd", &ctx).unwrap().to_text(), "#bdd365");
    // shade 50% in linear light: (189,211,101) -> (138,155,72) as a VSDX editor computes it
    let line = Color::parse(&t.value("LineColor", &ctx).unwrap().to_text()).unwrap();
    assert!(
        (i32::from(line.r) - 138).abs() <= 1
            && (i32::from(line.g) - 155).abs() <= 1
            && (i32::from(line.b) - 72).abs() <= 1,
        "{line}"
    );
    assert!(near(t.value("LineWeight", &ctx).unwrap().to_number().unwrap(), 9525.0 / 914400.0));
    assert_eq!(t.value("LinePattern", &ctx).unwrap().to_number(), Some(2.0));
    ctx.fill_color = 3; // accent2
    assert_eq!(t.value("FillForegnd", &ctx).unwrap().to_text(), "#b5a690");
    assert!(t.value("NoSuchCell", &ctx).is_none());
    assert!(Theme::parse(b"<notatheme/>").is_err());
}
