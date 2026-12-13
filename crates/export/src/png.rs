//! The PNG writer: the page SVG drawn by resvg (through craft's bounded entry points), encoded by
//! craft's PNG writer.

use crate::Error;
use crate::fonts::svg_options;
use craft::png::{Layout, write_8bit};
use craft::svg::tree::{self, draw};
use draw::tiny_skia::Transform;

/// The largest image side, pixels (as lDiagrams).
pub(crate) const MAX_SIDE: u32 = 12_000;
/// Memory the drawing may hold, bytes.
const BUDGET: u64 = 2 << 30;

/// The pixel size of `width_mm × height_mm` at `px_per_mm`, each side within 1..=[`MAX_SIDE`].
pub(crate) fn pixel_size(width_mm: f64, height_mm: f64, px_per_mm: f64) -> (u32, u32) {
    let side = |mm: f64| (mm * px_per_mm).ceil().clamp(1.0, f64::from(MAX_SIDE)) as u32;
    (side(width_mm), side(height_mm))
}

/// Draws `svg` into a `px.0 × px.1` image: premultiplied RGBA, row by row.
pub(crate) fn draw_premultiplied(svg: &str, px: (u32, u32)) -> Result<Vec<u8>, Error> {
    let limits = tree::Limits { xml_nodes: 5_000_000, bytes: 512 << 20, ..tree::Limits::default() };
    let parsed = tree::parse(svg.as_bytes(), &limits, &svg_options()).map_err(|e| Error::Render(e.to_string()))?;
    let size = parsed.size();
    let ts = Transform::from_scale(px.0 as f32 / size.width(), px.1 as f32 / size.height());
    let pixmap = draw::render(&parsed, ts, px.0, px.1, 0, BUDGET).map_err(|e| Error::Render(e.message))?;
    Ok(pixmap.data().to_vec())
}

/// Draws `svg` into a `px.0 × px.1` image: straight (not premultiplied) RGBA, row by row.
pub(crate) fn draw_rgba(svg: &str, px: (u32, u32)) -> Result<Vec<u8>, Error> {
    let data = draw_premultiplied(svg, px)?;
    Ok(data.as_chunks::<4>().0.iter().flat_map(demultiply).collect())
}

/// Draws `svg` (a page SVG of `width_mm × height_mm`) into a `px.0 × px.1` image and encodes it.
pub(crate) fn render(svg: &str, px: (u32, u32), opaque: bool) -> Result<Vec<u8>, Error> {
    let data = draw_premultiplied(svg, px)?;
    let data = data.as_slice();
    let (layout, samples) = if opaque {
        (Layout::Rgb, data.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<u8>>())
    } else {
        (Layout::Rgba, data.as_chunks::<4>().0.iter().flat_map(demultiply).collect())
    };
    let mut out = Vec::new();
    write_8bit(&mut out, px.0, px.1, layout, &samples).map_err(|e| Error::Png(e.to_string()))?;
    Ok(out)
}

fn demultiply(p: &[u8; 4]) -> [u8; 4] {
    let a = u16::from(p[3]);
    if a == 0 {
        return [0; 4];
    }
    let c = |v: u8| ((u16::from(v) * 255 + a / 2) / a).min(255) as u8;
    [c(p[0]), c(p[1]), c(p[2]), p[3]]
}
