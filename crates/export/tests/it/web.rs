//! JPEG and HTML export, and the shapes' hyperlinks in SVG.

use crate::{doc_with, page, rect, set, text};
use diagcraft_export::{ExportOptions, PngOptions, SvgOptions, export_file, page_jpeg, page_svg, pages_html};
use diagcraft_model::kurbo::Size;

/// The frame size of a baseline JPEG (its SOF0 segment) and the JFIF density.
fn jpeg_facts(bytes: &[u8]) -> ((u16, u16), (u8, u16)) {
    assert_eq!(&bytes[..2], [0xFF, 0xD8], "a JPEG starts with SOI");
    let (mut at, mut size, mut density) = (2, None, None);
    while at + 4 <= bytes.len() && (size.is_none() || density.is_none()) {
        assert_eq!(bytes[at], 0xFF);
        let marker = bytes[at + 1];
        let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        let body = &bytes[at + 4..at + 2 + len];
        match marker {
            0xE0 if body.starts_with(b"JFIF\0") => density = Some((body[7], u16::from_be_bytes([body[8], body[9]]))),
            0xC0 => size = Some((u16::from_be_bytes([body[3], body[4]]), u16::from_be_bytes([body[1], body[2]]))),
            _ => {}
        }
        at += 2 + len;
    }
    (size.expect("a frame"), density.expect("a JFIF header"))
}

#[test]
fn jpeg_has_the_page_size_at_its_resolution() {
    let mut p = page();
    p.size = Size::new(254.0, 127.0); // 10 by 5 inches
    let a = rect(&mut p, (50.0, 40.0), (40.0, 20.0));
    set(&mut p, a, diagcraft_model::names::FILL_FOREGND, "#ff0000");
    let doc = doc_with(p);
    let options = PngOptions { dpi: 50.0, transparent: true, ..PngOptions::default() };
    let jpeg = page_jpeg(&doc, 0, &options, 80).unwrap();
    let (size, density) = jpeg_facts(&jpeg);
    assert_eq!(size, (500, 250));
    assert_eq!(density, (1, 50)); // dots per inch
    assert!(page_jpeg(&doc, 3, &options, 80).is_err());
}

#[test]
fn html_shows_every_page_with_its_links() {
    let mut first = page();
    first.name = "Plan <A> & B".into();
    let a = rect(&mut first, (50.0, 40.0), (40.0, 20.0));
    text(&mut first, a, "Docs");
    set(&mut first, a, "Hyperlink.Row_1.Address", "https://example.com/?a=1&b=2");
    let b = rect(&mut first, (150.0, 40.0), (40.0, 20.0));
    set(&mut first, b, "Hyperlink.Row_1.Address", "javascript:alert(1)");
    let mut doc = doc_with(first);
    let mut second = page();
    second.name = "Second".into();
    doc.pages.push(second);

    let html = pages_html(&doc, &[0, 1], &SvgOptions::default(), "My \"drawing\"").unwrap();
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("<title>My &quot;drawing&quot;</title>"));
    assert!(html.contains("<a href=\"#page-1\">Plan &lt;A&gt; &amp; B</a>") && html.contains("id=\"page-2\""));
    assert_eq!(html.matches("<svg").count(), 2);
    assert!(!html.contains("<?xml"));
    // the safe link only
    assert!(html.contains("href=\"https://example.com/?a=1&amp;b=2\""));
    assert!(!html.contains("javascript"));
    // one page: no list of pages
    let one = pages_html(&doc, &[1], &SvgOptions::default(), "x").unwrap();
    assert!(!one.contains("<nav>"));

    // the SVG export carries the links too
    let svg = page_svg(&doc, 0, &SvgOptions::default());
    assert!(svg.contains("<a href=\"https://example.com/?a=1&amp;b=2\">"));

    // by the file's extension
    let dir = std::env::temp_dir().join(format!("dc-export-web-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let written = export_file(&doc, &[0, 1], &dir.join("out.HTML"), &ExportOptions::default()).unwrap();
    assert_eq!(written.len(), 1);
    assert!(std::fs::read_to_string(&written[0]).unwrap().contains("<title>out</title>"));
    let written = export_file(&doc, &[0, 1], &dir.join("out.jpg"), &ExportOptions::default()).unwrap();
    assert_eq!(
        written.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(),
        ["out-1.jpg", "out-2.jpg"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}
