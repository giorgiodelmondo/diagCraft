//! PNG export.

use crate::{BLACK, connector, doc_with, page, rect, set, text};
use diagcraft_export::{PngOptions, page_png, page_rgba};
use diagcraft_model::kurbo::Size;
use diagcraft_model::{Color, names};

struct Image {
    width: u32,
    height: u32,
    channels: usize,
    data: Vec<u8>,
}

impl Image {
    fn pixel(&self, x: u32, y: u32) -> &[u8] {
        let i = (y as usize * self.width as usize + x as usize) * self.channels;
        &self.data[i..i + self.channels]
    }

    /// The pixel at page millimetres (x, y) for `dpi`.
    fn at_mm(&self, x: f64, y: f64, dpi: f64) -> &[u8] {
        let k = dpi / 25.4;
        self.pixel((x * k) as u32, (y * k) as u32)
    }
}

fn decode(bytes: &[u8]) -> Image {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    data.truncate(info.buffer_size());
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => panic!("unexpected colour type {other:?}"),
    };
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    Image { width: info.width, height: info.height, channels, data }
}

fn dark(p: &[u8]) -> bool {
    p[..3].iter().all(|&c| c < 100) && p.get(3).is_none_or(|&a| a > 200)
}

#[test]
fn size_follows_the_resolution() {
    let mut p = page();
    p.size = Size::new(297.0, 210.0);
    let doc = doc_with(p);
    let img = decode(&page_png(&doc, 0, &PngOptions { dpi: 96.0, ..PngOptions::default() }).unwrap());
    assert_eq!((img.width, img.height), (1123, 794)); // ceil(297 / 25.4 × 96), ceil(210 / 25.4 × 96)
    assert_eq!(img.channels, 3, "an opaque page is RGB");
    let img = decode(&page_png(&doc, 0, &PngOptions::default()).unwrap());
    assert_eq!((img.width, img.height), (2339, 1654)); // 200 dpi, lDiagrams' default
    // huge pages are scaled to 12000 px
    let mut p = page();
    p.size = Size::new(5000.0, 1000.0);
    let img = decode(&page_png(&doc_with(p), 0, &PngOptions { dpi: 300.0, ..PngOptions::default() }).unwrap());
    assert_eq!((img.width, img.height), (12000, 2400));
    assert!(page_png(&doc, 7, &PngOptions::default()).is_err());
}

#[test]
fn strokes_text_and_background() {
    let mut p = page();
    p.size = Size::new(200.0, 100.0);
    let a = rect(&mut p, (50.0, 50.0), (40.0, 20.0));
    set(&mut p, a, names::LINE_COLOR, BLACK);
    set(&mut p, a, names::LINE_WEIGHT, 0.5);
    set(&mut p, a, names::FILL_FOREGND, "#ff0000");
    text(&mut p, a, "Hello");
    set(&mut p, a, names::CHAR_COLOR, BLACK);
    set(&mut p, a, names::CHAR_SIZE, 20.0);
    let b = rect(&mut p, (150.0, 50.0), (40.0, 20.0));
    let c = connector(&mut p, a, b);
    set(&mut p, c, names::LINE_COLOR, BLACK);
    set(&mut p, c, names::LINE_WEIGHT, 0.5);
    let doc = doc_with(p);
    let dpi = 200.0;
    let img = decode(&page_png(&doc, 0, &PngOptions { dpi, ..PngOptions::default() }).unwrap());
    // the left edge of the rectangle (x = 30 mm) is black
    assert!(dark(img.at_mm(30.0, 45.0, dpi)), "{:?}", img.at_mm(30.0, 45.0, dpi));
    // inside: the red fill; outside: the white page
    assert_eq!(img.at_mm(35.0, 45.0, dpi), &[255, 0, 0]);
    assert_eq!(img.at_mm(10.0, 10.0, dpi), &[255, 255, 255]);
    // the connector between the boxes (y = 50 mm)
    assert!(dark(img.at_mm(100.0, 50.0, dpi)), "{:?}", img.at_mm(100.0, 50.0, dpi));
    // text: some dark pixels in the middle of the box (if the system has fonts)
    let k = dpi / 25.4;
    let mut ink = 0;
    for y in (44.0 * k) as u32..(56.0 * k) as u32 {
        for x in (40.0 * k) as u32..(60.0 * k) as u32 {
            ink += usize::from(dark(img.pixel(x, y)));
        }
    }
    assert!(ink > 100, "text drawn: {ink} dark pixels");

    // another background, transparent
    let img = decode(
        &page_png(&doc, 0, &PngOptions { dpi: 50.0, background: Color::rgb(0, 0, 255), ..PngOptions::default() })
            .unwrap(),
    );
    assert_eq!(img.at_mm(10.0, 10.0, 50.0), &[0, 0, 255]);
    let img =
        decode(&page_png(&doc, 0, &PngOptions { dpi: 50.0, transparent: true, ..PngOptions::default() }).unwrap());
    assert_eq!(img.channels, 4);
    assert_eq!(img.at_mm(10.0, 10.0, 50.0)[3], 0);
    assert_eq!(img.at_mm(35.0, 45.0, 50.0), &[255, 0, 0, 255]);
}

#[test]
fn rgba_pixels_match_the_png() {
    let mut p = page();
    p.size = Size::new(100.0, 50.0);
    let a = rect(&mut p, (50.0, 25.0), (40.0, 20.0));
    set(&mut p, a, names::FILL_FOREGND, "#ff0000");
    let doc = doc_with(p);
    let options = PngOptions { dpi: 96.0, ..PngOptions::default() };
    let (w, h, rgba) = page_rgba(&doc, 0, &options).unwrap();
    let img = decode(&page_png(&doc, 0, &options).unwrap());
    assert_eq!((w, h), (img.width, img.height));
    assert_eq!(rgba.len(), (w * h * 4) as usize);
    let at = |x: u32, y: u32| &rgba[((y * w + x) * 4) as usize..((y * w + x) * 4 + 4) as usize];
    let k = 96.0 / 25.4;
    let (cx, cy) = ((50.0 * k) as u32, (25.0 * k) as u32);
    assert_eq!(at(cx, cy), &[255, 0, 0, 255]);
    assert_eq!(&at(cx, cy)[..3], img.pixel(cx, cy));
    assert_eq!(at(1, 1), &[255, 255, 255, 255]);
    assert!(page_rgba(&doc, 3, &options).is_err());
}

/// A page with a 40 × 20 mm picture of red pixels at (50, 50).
fn picture_doc() -> diagcraft_model::Document {
    let mut red = Vec::new();
    craft::png::write_8bit(&mut red, 2, 2, craft::png::Layout::Rgba, &[255, 0, 0, 255].repeat(4)).unwrap();
    let mut p = page();
    let mut s = diagcraft_scene::picture::picture_shape(&red, "png", Size::new(40.0, 20.0));
    s.set_pin(diagcraft_model::kurbo::Point::new(50.0, 50.0));
    p.insert(s, None);
    doc_with(p)
}

#[test]
fn pictures_are_drawn_in_every_format() {
    let doc = picture_doc();
    let dpi = 96.0;
    let (w, h, rgba) = page_rgba(&doc, 0, &PngOptions { dpi, ..PngOptions::default() }).unwrap();
    let img = Image { width: w, height: h, channels: 4, data: rgba };
    let inside = img.at_mm(50.0, 50.0, dpi);
    assert!(inside[0] > 200 && inside[1] < 60 && inside[2] < 60, "{inside:?}");
    let outside = img.at_mm(20.0, 20.0, dpi);
    assert!(outside[1] > 200, "{outside:?}");
    let svg = diagcraft_export::page_svg(&doc, 0, &diagcraft_export::SvgOptions::default());
    assert!(svg.contains("<image") && svg.contains("data:image/png;base64,"), "{svg}");
    let pdf = diagcraft_export::pages_pdf(&doc, &[0], &diagcraft_export::PdfOptions::default()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/Subtype /Image") || text.contains("/Subtype/Image"), "no image XObject");
}

#[test]
fn gradient_fills_are_drawn_in_every_format() {
    use diagcraft_model::{ShapeKind, names};
    let mut p = page();
    let mut s = diagcraft_model::Shape::create(
        ShapeKind::Rectangle,
        diagcraft_model::kurbo::Point::new(50.0, 50.0),
        Size::new(40.0, 20.0),
    );
    s.set_value(names::FILL_FOREGND, "#ff0000");
    s.set_value(names::FILL_BKGND, "#0000ff");
    s.set_value(names::FILL_GRADIENT, 1.0);
    s.set_value(names::FILL_GRADIENT_ANGLE, 0.0);
    p.insert(s, None);
    let doc = doc_with(p);
    let dpi = 96.0;
    let (w, h, rgba) = page_rgba(&doc, 0, &PngOptions { dpi, ..PngOptions::default() }).unwrap();
    let img = Image { width: w, height: h, channels: 4, data: rgba };
    let left = img.at_mm(32.0, 50.0, dpi);
    let right = img.at_mm(68.0, 50.0, dpi);
    assert!(left[0] > 200 && left[2] < 60, "{left:?}");
    assert!(right[2] > 200 && right[0] < 60, "{right:?}");
    let svg = diagcraft_export::page_svg(&doc, 0, &diagcraft_export::SvgOptions::default());
    assert!(svg.contains("<linearGradient") && svg.contains("url(#gradient-1)"), "{svg}");
    // (the PDF shading is checked by the writer's own test: its objects are compressed)
    assert!(diagcraft_export::pages_pdf(&doc, &[0], &diagcraft_export::PdfOptions::default()).is_ok());
}
