//! Pictures: shapes that carry an encoded image (PNG, JPEG, GIF, BMP, ...) in their pass-through
//! data, `ld.picture` (`{"base64": ...}`) with its format in `ld.pictureFormat`, as pictures read
//! from VSDX files do. The picture fills the shape's box, turned and flipped with it.
//!
//! Decoded pictures are kept in a small cache keyed by their encoded data, so a scene built again
//! does not decode them again.

use diagcraft_model::kurbo::{Affine, Point, Size};
use diagcraft_model::{Shape, ShapeKind};
use serde_json::Value;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// The pass-through key of the picture bytes.
pub const DATA_KEY: &str = "ld.picture";
/// The pass-through key of the picture format (`png`, `jpeg`, `gif`, `bmp`, `svg`, `emf`, ...).
pub const FORMAT_KEY: &str = "ld.pictureFormat";
/// Decoded pictures kept at most.
const CACHE_SIZE: usize = 64;

/// A decoded picture.
#[derive(Debug, PartialEq)]
pub struct Picture {
    /// The encoded bytes, as the shape keeps them.
    pub bytes: Vec<u8>,
    /// `png`, `jpeg`, `gif`, ...
    pub format: String,
    pub width: u32,
    pub height: u32,
    /// Straight RGBA pixels, row by row.
    pub rgba: Vec<u8>,
    /// Tells pictures apart (a hash of the encoded data).
    pub key: u64,
}

/// What a picture shape draws: its picture over the unit square, which `transform` maps onto the
/// page (y down, the square's top-left corner at the shape box's top-left corner).
#[derive(Clone, Debug, PartialEq)]
pub struct ImageBlock {
    pub transform: Affine,
    pub picture: Arc<Picture>,
}

/// Whether `s` carries a picture.
pub fn has_picture(s: &Shape) -> bool {
    s.pass_through.contains_key(DATA_KEY)
}

/// The encoded picture of `s` and its format.
pub fn picture_data(s: &Shape) -> Option<(Vec<u8>, String)> {
    let text = s.pass_through.get(DATA_KEY)?.get("base64")?.as_str()?;
    let format = s.pass_through.get(FORMAT_KEY).and_then(Value::as_str).unwrap_or_default().to_owned();
    Some((base64_decode(text), format))
}

/// Makes `s` a picture of `bytes` (format `format`): it draws the picture and nothing else.
pub fn set_picture(s: &mut Shape, bytes: &[u8], format: &str) {
    let mut data = serde_json::Map::new();
    data.insert("base64".into(), Value::String(base64_encode(bytes)));
    s.pass_through.insert(DATA_KEY.into(), Value::Object(data));
    s.pass_through.insert(FORMAT_KEY.into(), Value::String(format.to_owned()));
}

/// The format of encoded image bytes, from their first bytes; `None` when no picture format.
pub fn sniff_format(bytes: &[u8]) -> Option<&'static str> {
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    Some(if starts(b"\x89PNG") {
        "png"
    } else if starts(b"\xFF\xD8\xFF") {
        "jpeg"
    } else if starts(b"GIF8") {
        "gif"
    } else if starts(b"BM") {
        "bmp"
    } else if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "webp"
    } else if starts(b"II*\0") || starts(b"MM\0*") {
        "tiff"
    } else {
        return None;
    })
}

/// The decoded picture of `s`; `None` when it has none or it cannot be decoded (metafiles and
/// SVG pictures among them).
pub fn picture_of(s: &Shape) -> Option<Arc<Picture>> {
    let text = s.pass_through.get(DATA_KEY)?.get("base64")?.as_str()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    let key = hasher.finish();
    static CACHE: Mutex<Option<HashMap<u64, Option<Arc<Picture>>>>> = Mutex::new(None);
    if let Ok(cache) = CACHE.lock()
        && let Some(found) = cache.as_ref().and_then(|c| c.get(&key))
    {
        return found.clone();
    }
    let (bytes, format) = picture_data(s)?;
    let decoded = decode(bytes, format, key).map(Arc::new);
    if let Ok(mut cache) = CACHE.lock() {
        let cache = cache.get_or_insert_with(HashMap::new);
        if cache.len() >= CACHE_SIZE {
            cache.clear();
        }
        cache.insert(key, decoded.clone());
    }
    decoded
}

fn decode(bytes: Vec<u8>, format: String, key: u64) -> Option<Picture> {
    if matches!(format.as_str(), "emf" | "wmf" | "svg") {
        return None;
    }
    let image = craft::image_codecs::decode(&bytes).ok()?;
    let (width, height) = (image.width(), image.height());
    let rgba = image.to_rgba8();
    (width > 0 && height > 0 && rgba.len() == width as usize * height as usize * 4).then_some(Picture {
        bytes,
        format,
        width,
        height,
        rgba,
        key,
    })
}

/// The map from the unit square to the page for the box of `s`.
pub fn unit_square_to_page(s: &Shape) -> Affine {
    let size = if s.ref_size.width > 0.0 && s.ref_size.height > 0.0 { s.ref_size } else { s.size() };
    s.local_to_page() * Affine::scale_non_uniform(size.width, size.height)
}

/// A rectangle shape holding a picture of `width` × `height` mm drawn with no line or fill.
pub fn picture_shape(bytes: &[u8], format: &str, size: Size) -> Shape {
    let mut s = Shape::new(ShapeKind::Rectangle);
    s.set_size(size);
    s.ref_size = size;
    s.set_value(diagcraft_model::names::LINE_PATTERN, 0.0);
    s.set_value(diagcraft_model::names::FILL_PATTERN, 0.0);
    set_picture(&mut s, bytes, format);
    s
}

/// Dots per inch a picture is placed at.
const MM_PER_PX: f64 = 25.4 / 96.0;

/// PNG bytes of straight-alpha RGBA8 pixels (a bitmap from the clipboard).
pub fn png_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    craft::png::write_8bit(&mut out, width, height, craft::png::Layout::Rgba, rgba).ok()?;
    Some(out)
}

/// A picture shape of the encoded picture `bytes` centred on `center`, at 96 dots per inch but no
/// larger than `room`. The error is a message to show (English, to translate).
pub fn placed_picture(bytes: &[u8], room: Size, center: Point) -> Result<Shape, &'static str> {
    let format = sniff_format(bytes).ok_or("Not a picture DiagCraft reads")?;
    let mut s = picture_shape(bytes, format, Size::new(1.0, 1.0));
    let picture = picture_of(&s).ok_or("The picture could not be read")?;
    let natural = Size::new(f64::from(picture.width) * MM_PER_PX, f64::from(picture.height) * MM_PER_PX);
    let scale = (room.width / natural.width).min(room.height / natural.height).min(1.0);
    let size = Size::new((natural.width * scale).max(1.0), (natural.height * scale).max(1.0));
    s.set_size(size);
    s.ref_size = size;
    s.set_pin(center);
    Ok(s)
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Lenient base64 (whitespace skipped, padding optional), as the VSDX reader writes it.
fn base64_decode(text: &str) -> Vec<u8> {
    use base64::Engine;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    );
    let mut clean: Vec<u8> = text.bytes().filter(|c| c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/').collect();
    if clean.len() % 4 == 1 {
        clean.pop();
    }
    LENIENT.decode(&clean).unwrap_or_default()
}
