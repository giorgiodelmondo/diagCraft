//! Pictures (lDiagrams `core/Picture`): a shape whose encoded image travels in the pass-through
//! data `ld.picture` (format in `ld.pictureFormat`), written as `Type="Foreign"` with
//! `<ForeignData>` pointing at a `/visio/media/imageN.*` part related from the page.

use super::Rel;
use super::Writer;
use super::util::pt_bytes;
use diagcraft_model::Shape;

/// The pass-through key of the picture bytes.
pub(super) const DATA_KEY: &str = "ld.picture";
/// The pass-through key of the picture format (png, jpeg, gif, bmp, svg, emf, wmf).
pub(super) const FORMAT_KEY: &str = "ld.pictureFormat";

const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// A picture as Visio foreign data.
#[derive(Clone, Debug)]
pub(super) struct Foreign {
    pub bytes: Vec<u8>,
    /// Bitmap, EnhMetaFile, MetaFile.
    pub foreign_type: &'static str,
    /// PNG, JPEG, GIF (bitmaps only; none for BMP).
    pub compression: Option<&'static str>,
    /// The media part extension.
    pub extension: &'static str,
    pub content_type: &'static str,
}

/// The format of encoded image bytes from their magic numbers; empty when unknown.
pub(super) fn sniff_format(b: &[u8]) -> &'static str {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpeg"
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        "gif"
    } else if b.starts_with(b"BM") {
        "bmp"
    } else if b.len() > 44 && b.starts_with(&[1, 0, 0, 0]) && &b[40..44] == b" EMF" {
        "emf"
    } else if b.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) || b.starts_with(&[1, 0, 9, 0]) || b.starts_with(&[2, 0, 9, 0]) {
        "wmf"
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        "webp"
    } else if String::from_utf8_lossy(&b[..b.len().min(4096)]).contains("<svg") {
        "svg"
    } else {
        ""
    }
}

fn foreign(bytes: Vec<u8>, format: &str) -> Option<Foreign> {
    let (foreign_type, compression, extension, content_type) = match format {
        "png" => ("Bitmap", Some("PNG"), "png", "image/png"),
        "jpeg" | "jpg" => ("Bitmap", Some("JPEG"), "jpeg", "image/jpeg"),
        "gif" => ("Bitmap", Some("GIF"), "gif", "image/gif"),
        "bmp" => ("Bitmap", None, "bmp", "image/bmp"),
        "emf" => ("EnhMetaFile", None, "emf", "image/x-emf"),
        "wmf" => ("MetaFile", None, "wmf", "image/x-wmf"),
        _ => return None,
    };
    Some(Foreign { bytes, foreign_type, compression, extension, content_type })
}

impl Writer<'_> {
    /// The picture of `s` as foreign data; `None` when `s` is no picture or its format cannot be
    /// stored in Visio (reported).
    pub(super) fn picture(&mut self, s: &Shape) -> Option<Foreign> {
        if !s.pass_through.contains_key(DATA_KEY) {
            return None;
        }
        let bytes = pt_bytes(&s.pass_through, DATA_KEY);
        if bytes.is_empty() {
            return None;
        }
        let declared = super::util::pt_str(&s.pass_through, FORMAT_KEY).trim().to_ascii_lowercase();
        let format = if declared.is_empty() { sniff_format(&bytes).to_owned() } else { declared };
        let f = foreign(bytes, &format);
        if f.is_none() {
            self.warn("Pictures in formats a Visio drawing cannot hold (SVG, WebP...) were not exported.");
        }
        f
    }

    /// A media part for `f` and its relationship from the current page; returns the
    /// relationship id.
    pub(super) fn add_media(&mut self, f: &Foreign) -> String {
        let mut n = 1;
        let name = loop {
            let name = format!("visio/media/image{n}.{}", f.extension);
            if !self.part_names.contains(&name) {
                break name;
            }
            n += 1;
        };
        self.part_names.insert(name.clone());
        let file = name.rsplit('/').next().unwrap_or_default().to_owned();
        self.add_part(&name, f.bytes.clone(), f.content_type);
        let id = format!("rId{}", self.page_rels.len() + 1);
        self.page_rels.push(Rel { id: id.clone(), ty: REL_IMAGE.into(), target: format!("../media/{file}") });
        id
    }
}
