//! export_document (lDiagrams `waveformAndExportAndScreenshot`, `luaAdditions` export part).

use crate::{place, temp_dir};
use diagcraft_model::Document;
use diagcraft_ops::{PlaceOptions, ShapeOptions, create_shape, export_document};

fn drawing() -> Document {
    let mut doc = Document::default();
    let o = ShapeOptions {
        wavejson: Some(r#"{"signal":[{"name":"clk","wave":"p......"}]}"#.into()),
        ..ShapeOptions::default()
    };
    let w = create_shape(&doc.pages[0], "waveform", &o).unwrap();
    doc.pages[0].insert(w, None);
    place(&mut doc, "electronics:regulator", 60.0, 140.0, &PlaceOptions::default());
    doc
}

#[test]
fn every_format_writes_a_file() {
    let doc = drawing();
    let dir = temp_dir("formats");
    for ext in ["diagcraft", "vsdx", "svg", "png", "pdf", "PDF"] {
        let path = dir.join(format!("out.{ext}"));
        let warnings = export_document(&doc, &path).unwrap_or_else(|e| panic!("{ext}: {e}"));
        assert!(warnings.is_empty() || ext == "vsdx", "{ext}: {warnings:?}");
        let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        assert!(len > 100, "{ext}: {len} bytes");
    }
    let back = diagcraft_io::file::open(&dir.join("out.diagcraft")).unwrap();
    assert_eq!(back.pages[0].shapes.len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unsupported_and_import_only_formats_are_refused() {
    let doc = drawing();
    let dir = temp_dir("refused");
    let err = export_document(&doc, &dir.join("out.ldgt")).unwrap_err();
    assert!(err.contains("can only be imported"), "{err}");
    let err = export_document(&doc, &dir.join("out.xyz")).unwrap_err();
    assert!(err.starts_with("unsupported format '.xyz'"), "{err}");
    assert!(export_document(&doc, &dir.join("noext")).is_err());
    assert!(!dir.join("out.ldgt").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn several_pages_as_svg_say_where_they_went() {
    let mut doc = drawing();
    doc.add_page();
    let dir = temp_dir("pages");
    let warnings = export_document(&doc, &dir.join("out.svg")).unwrap();
    assert_eq!(warnings, ["2 pages written as out-1.svg, out-2.svg"]);
    assert!(dir.join("out-1.svg").exists() && dir.join("out-2.svg").exists());
    let _ = std::fs::remove_dir_all(dir);
}
