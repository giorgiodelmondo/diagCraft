//! Offscreen page rendering for the screenshot_page tool: the page drawn by the export pipeline
//! (the same scene as the canvas: shapes, connector routes with line jumps, text), white
//! background, no grid, its longer side `max_pixels` long. Ported from lDiagrams
//! `src/ai/Render.cpp` (`renderPage`); file export is [`diagcraft_ops::export_document`].

use crate::result::Image;
use diagcraft_export::{PngOptions, page_png};
use diagcraft_model::Document;

/// The default longer side of a screenshot, pixels.
pub const DEFAULT_MAX_PIXELS: u32 = 1200;

/// The width and height a PNG's header gives.
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let word = |at: usize| png.get(at..at + 4).and_then(|b| <[u8; 4]>::try_from(b).ok()).map(u32::from_be_bytes);
    (png.get(12..16) == Some(b"IHDR")).then_some(())?;
    Some((word(16)?, word(20)?))
}

/// Page `page_index` of `doc` as a PNG whose longer side is `max_pixels` (64..=8000) long.
pub fn render_page(doc: &Document, page_index: usize, max_pixels: u32) -> Result<Image, String> {
    let page = doc.pages.get(page_index).ok_or_else(|| format!("no page {}", page_index + 1))?;
    let rect = page.rect();
    let longest = rect.width().max(rect.height()).max(1.0);
    // A hair under the target so rounding up never adds a pixel.
    let px = f64::from(max_pixels.clamp(64, 8000)) - 1e-3;
    let options = PngOptions { dpi: px / longest * 25.4, ..PngOptions::default() };
    let png = page_png(doc, page_index, &options).map_err(|e| e.to_string())?;
    let (width, height) = png_size(&png).ok_or("the PNG writer gave no image header")?;
    Ok(Image { png, width, height })
}
