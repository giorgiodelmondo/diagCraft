//! export and screenshot_page (lDiagrams `waveformAndExportAndScreenshot`), and the file access
//! policies.

use crate::{catalog, fails, ok, temp_dir, tools};
use diagcraft_engine::Editor;
use diagcraft_tools::{Block, ErrorCode, FileAccess, Roots, ToolOptions, ToolSet};
use serde_json::json;

fn drawing(set: &ToolSet) -> Editor {
    let mut ed = Editor::default();
    let wave = r#"{"signal":[{"name":"clk","wave":"p......"}]}"#;
    ok(set, &mut ed, "add_shape", json!({"kind": "waveform", "x": 100, "y": 60, "wavejson": wave}));
    ok(set, &mut ed, "place_symbol", json!({"symbol_id": "electronics:regulator", "x": 60, "y": 140}));
    ed
}

#[test]
fn export_writes_every_format() {
    let set = tools();
    let mut ed = drawing(&set);
    let dir = temp_dir("export");
    for ext in ["diagcraft", "vsdx", "svg", "png", "pdf"] {
        let path = dir.join(format!("out.{ext}"));
        let r = ok(&set, &mut ed, "export", json!({"path": path.to_string_lossy()}));
        assert!(r["path"].is_string(), "{ext}");
        let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        assert!(len > 100, "{ext}: {len} bytes");
    }
    let back = diagcraft_io::file::open(&dir.join("out.diagcraft")).unwrap();
    assert_eq!(back.pages[0].shapes.len(), 2);
    assert_eq!(ed.session.undo_count(), 2, "export changes nothing");

    let relative = fails(&set, &mut ed, "export", json!({"path": "relative.vsdx"}));
    assert_eq!(relative.code, ErrorCode::InvalidInput);
    let ldgt = fails(&set, &mut ed, "export", json!({"path": dir.join("x.ldgt").to_string_lossy()}));
    assert_eq!(ldgt.code, ErrorCode::InvalidInput);
    assert!(ldgt.message.contains(".diagcraft"), "{}", ldgt.message);
    assert!(!dir.join("x.ldgt").exists());
}

#[test]
fn export_stays_inside_the_write_roots() {
    let base = temp_dir("roots");
    let (read, write, outside) = (base.join("read"), base.join("write"), base.join("outside"));
    for d in [&read, &write, &outside] {
        std::fs::create_dir_all(d).unwrap();
    }
    let roots = Roots::required(std::slice::from_ref(&read), std::slice::from_ref(&write)).unwrap();
    let set =
        ToolSet::with_options(catalog(), ToolOptions { files: FileAccess::Roots(roots), ..ToolOptions::default() });
    let mut ed = drawing(&set);
    ok(&set, &mut ed, "export", json!({"path": write.join("ok.svg").to_string_lossy()}));
    assert!(write.join("ok.svg").exists());
    for target in [outside.join("no.svg"), read.join("no.svg"), write.join("..").join("outside").join("no.svg")] {
        let e = fails(&set, &mut ed, "export", json!({"path": target.to_string_lossy()}));
        assert_eq!(e.code, ErrorCode::Forbidden, "{}", target.display());
        assert!(e.message.contains("outside the write roots"), "{}", e.message);
    }
    assert!(!outside.join("no.svg").exists() && !read.join("no.svg").exists());

    let denied = ToolSet::new(catalog());
    let e = fails(&denied, &mut ed, "export", json!({"path": write.join("no.pdf").to_string_lossy()}));
    assert_eq!(e.code, ErrorCode::Disabled);
}

#[test]
fn screenshot_returns_a_png_of_the_page() {
    let set = tools();
    let mut ed = drawing(&set);
    let shot = set.call(&mut ed, "screenshot_page", &json!({"max_pixels": 600})).unwrap();
    let image = shot.image.clone().unwrap();
    let decoder = png::Decoder::new(std::io::Cursor::new(image.png.clone()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (image.width, image.height));
    assert_eq!(info.width, 600, "the longer side of a landscape page");
    assert!(info.height < info.width);
    assert_eq!(shot.data["width_px"], 600);
    let channels = info.color_type.samples();
    let ink = pixels[..info.buffer_size()].chunks(channels).any(|p| p[..3].iter().any(|&c| c < 200));
    assert!(ink, "something besides white was drawn");
    let blocks = shot.content();
    assert!(matches!(&blocks[0], Block::Text(t) if t.contains("\"ok\":true")));
    assert!(matches!(&blocks[1], Block::Image { mime_type: "image/png", .. }));
    assert_eq!(shot.mcp_result()["content"][1]["type"], "image");
    assert_eq!(blocks[1].to_anthropic()["source"]["media_type"], "image/png");
}
