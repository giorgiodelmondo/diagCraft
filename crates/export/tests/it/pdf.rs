//! PDF export.

use crate::{BLACK, connector, doc_with, page, rect, set, text};
use craft::pdf::cos::{Dict, Document, Object};
use diagcraft_export::{PdfOptions, pages_pdf, tiled_pdf, tiles};
use diagcraft_model::kurbo::Size;
use diagcraft_model::{Page, names};
use std::sync::Arc;

const PT: f64 = 72.0 / 25.4;

struct Read {
    doc: Document,
    pages: Vec<Dict>,
}

fn dict(doc: &Document, o: &Object) -> Dict {
    doc.resolve(o).as_dict().cloned().unwrap()
}

fn read(bytes: Vec<u8>) -> Read {
    assert!(bytes.starts_with(b"%PDF-"));
    let doc = Document::open(Arc::new(bytes)).unwrap();
    let root = dict(&doc, &Object::Ref(doc.root().unwrap()));
    let tree = dict(&doc, root.get(b"Pages").unwrap());
    let kids = doc.resolve(tree.get(b"Kids").unwrap()).as_array().cloned().unwrap();
    assert_eq!(tree.int(b"Count"), Some(kids.len() as i64));
    let pages = kids.iter().map(|k| dict(&doc, k)).collect();
    Read { doc, pages }
}

impl Read {
    fn media_box(&self, page: usize) -> Vec<f64> {
        let mb = self.doc.resolve(self.pages[page].get(b"MediaBox").unwrap());
        mb.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect()
    }

    fn content(&self, page: usize) -> String {
        let c = self.doc.resolve(self.pages[page].get(b"Contents").unwrap());
        let Object::Stream(s) = &*c else { panic!("contents: not a stream") };
        String::from_utf8(s.decoded().unwrap()).unwrap()
    }

    fn base_fonts(&self, page: usize) -> Vec<String> {
        let res = dict(&self.doc, self.pages[page].get(b"Resources").unwrap());
        let Some(fonts) = res.get(b"Font") else { return Vec::new() };
        let fonts = dict(&self.doc, fonts);
        fonts
            .iter()
            .map(|(_, f)| String::from_utf8(dict(&self.doc, f).name(b"BaseFont").unwrap().to_vec()).unwrap())
            .collect()
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

fn two_pages() -> diagcraft_model::Document {
    let mut p = page();
    p.size = Size::new(297.0, 210.0);
    let a = rect(&mut p, (50.0, 50.0), (40.0, 20.0));
    text(&mut p, a, "Hello (PDF)");
    set(&mut p, a, names::CHAR_STYLE, 1);
    let b = rect(&mut p, (150.0, 50.0), (40.0, 20.0));
    let c = connector(&mut p, a, b);
    set(&mut p, c, names::LINE_PATTERN, 2);
    set(&mut p, c, names::LINE_COLOR, BLACK);
    text(&mut p, c, "bus");
    let mut q = Page::new("Second");
    q.auto_size = false;
    q.size = Size::new(100.0, 50.0);
    let t = rect(&mut q, (50.0, 25.0), (60.0, 20.0));
    text(&mut q, t, "Ωμέγα café");
    set(&mut q, t, "CharFont", "Courier New");
    let mut doc = doc_with(p);
    doc.pages.push(q);
    doc
}

#[test]
fn pages_at_their_size() {
    let doc = two_pages();
    let pdf = read(pages_pdf(&doc, &[0, 1], &PdfOptions::default()).unwrap());
    assert_eq!(pdf.pages.len(), 2);
    let mb = pdf.media_box(0);
    assert!(near(mb[2], 297.0 * PT) && near(mb[3], 210.0 * PT), "{mb:?}");
    let mb = pdf.media_box(1);
    assert!(near(mb[2], 100.0 * PT) && near(mb[3], 50.0 * PT), "{mb:?}");
    // order and subsets
    let pdf = read(pages_pdf(&doc, &[1], &PdfOptions::default()).unwrap());
    assert_eq!(pdf.pages.len(), 1);
    assert!(near(pdf.media_box(0)[2], 100.0 * PT));
    assert!(pages_pdf(&doc, &[], &PdfOptions::default()).is_err());
    assert!(pages_pdf(&doc, &[0, 5], &PdfOptions::default()).is_err());
}

#[test]
fn vector_content_and_real_text() {
    let doc = two_pages();
    let options = PdfOptions { title: Some("My drawing".into()), ..PdfOptions::default() };
    let bytes = pages_pdf(&doc, &[0, 1], &options).unwrap();
    if let Some(dir) = std::env::var_os("DIAGCRAFT_EXPORT_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("two.pdf"), &bytes).unwrap();
    }
    let pdf = read(bytes);
    let c = pdf.content(0);
    // page mapping, background, fills (even-odd), strokes with a dash
    assert!(c.starts_with(&format!("{} 0 0 -{} 0 {} cm", fmt(PT), fmt(PT), fmt(210.0 * PT))), "{}", &c[..80]);
    assert!(c.contains("f*") && c.contains("\nS\n"));
    assert!(c.contains("1.4 1.05] 0 d"), "dashed connector");
    // text: real text in a standard font, selectable
    assert!(c.contains("(Hello \\(PDF\\)) Tj"), "{c}");
    assert!(c.contains("(bus) Tj"));
    let fonts = pdf.base_fonts(0);
    assert!(fonts.contains(&"Helvetica-Bold".to_owned()) && fonts.contains(&"Helvetica".to_owned()), "{fonts:?}");
    // a line WinAnsi cannot encode is drawn as outlines (no text operator for it)
    let c = pdf.content(1);
    assert!(!c.contains("Tj"), "{c}");
    assert!(c.matches(" c\n").count() > 20 || c.matches(" l\n").count() > 20, "glyph outlines expected");
    assert!(pdf.base_fonts(1).is_empty());
    // information
    let info = pdf.doc.trailer().get(b"Info").map(|i| dict(&pdf.doc, i)).unwrap();
    let Some(Object::String(title)) = info.get(b"Title") else { panic!("no title") };
    assert_eq!(title.to_text(), "My drawing");
}

#[test]
fn courier_and_times_faces() {
    let mut p = page();
    let a = rect(&mut p, (50.0, 50.0), (60.0, 20.0));
    text(&mut p, a, "mono");
    set(&mut p, a, "CharFont", "Courier New");
    set(&mut p, a, names::CHAR_STYLE, 2);
    let b = rect(&mut p, (150.0, 50.0), (60.0, 20.0));
    text(&mut p, b, "serif");
    set(&mut p, b, "CharFont", "Times New Roman");
    set(&mut p, b, names::CHAR_STYLE, 3);
    let pdf = read(pages_pdf(&doc_with(p), &[0], &PdfOptions::default()).unwrap());
    let mut fonts = pdf.base_fonts(0);
    fonts.sort();
    assert_eq!(fonts, vec!["Courier-Oblique", "Times-BoldItalic"]);
}

fn fmt(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[test]
fn large_pages_tile_onto_sheets() {
    let a4 = Size::new(210.0, 297.0);
    // 297 mm wide on 210 mm sheets sharing 10 mm: two columns, one row
    let t = tiles(Size::new(297.0, 210.0), a4, 10.0);
    assert_eq!(t.len(), 2);
    assert!(near(t[1].x0, 200.0) && near(t[1].width(), 210.0) && near(t[1].height(), 297.0), "{t:?}");
    assert_eq!(tiles(Size::new(100.0, 50.0), a4, 10.0).len(), 1);
    assert_eq!(tiles(Size::new(840.0, 1188.0), a4, 0.0).len(), 4 * 4);
    assert_eq!(tiles(Size::new(841.0, 1189.0), a4, 0.0).len(), 5 * 5);
    let doc = two_pages();
    let pdf = read(tiled_pdf(&doc, &[0, 1], a4, 10.0, &PdfOptions::default()).unwrap());
    assert_eq!(pdf.pages.len(), 3);
    for page in 0..3 {
        let mb = pdf.media_box(page);
        assert!(near(mb[2], 210.0 * PT) && near(mb[3], 297.0 * PT), "{mb:?}");
    }
    // the second sheet shows the right part of the page: its origin is moved 200 mm left
    assert!(pdf.content(1).contains(&format!("{} ", fmt(-200.0 * PT))), "{}", pdf.content(1));
    assert!(tiled_pdf(&doc, &[], a4, 10.0, &PdfOptions::default()).is_err());
}
