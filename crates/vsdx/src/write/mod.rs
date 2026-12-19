//! Writing VSDX packages (the port of lDiagrams `io/vsdx/VsdxWriter`, plus the `.vssx` stencil
//! writer lDiagrams lacked).
//!
//! Conversion: mm -> inches, y down -> y up (page and shape-local), the model's pin is the box
//! centre -> `LocPin = Width*0.5 / Height*0.5`, angle (degrees clockwise on screen) -> -radians.
//!
//! Parts kept from an imported file are written back from the document's pass-through data
//! (the keys and value layout of lDiagrams' VsdxReader / VsdxWriter; binary values are base64):
//!
//! - document: `vsdx.documentXml` (bytes), `vsdx.parts` (part name -> bytes), `vsdx.contentTypes`
//!   (part name -> content type), `vsdx.docRels` / `vsdx.packageRels` (lists of `{type, target}`);
//! - page: `vsdx.pageSheet` (the `<PageSheet>` XML);
//! - shape: `vsdx.cells` (comma-separated ShapeSheet cell names held as model cells), `vsdx.sections`
//!   (`<Sections>` XML of the sections the model does not represent), `vsdx.styles`
//!   (`line,fill,text` style ids), `vsdx.text` / `vsdx.textXml` (the plain text and the `<Text>`
//!   markup it came from), `ld.picture` (bytes) / `ld.pictureFormat`.
//!
//! The output is deterministic: the same document always gives the same bytes.

mod connector;
mod geometry;
mod package;
mod page;
mod picture;
mod sections;
mod shape;
mod shape2d;
mod sheet;
mod stencil;
mod templates;
mod util;

pub use stencil::write_stencil;

use crate::Result;
use diagcraft_model::scale::scale_page;
use diagcraft_model::{Document, Page};
use package::{app_xml, core_xml, relative_target, rels_xml};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;
use util::{bytes_of, pt_bytes};

const REL_DOCUMENT: &str = "http://schemas.microsoft.com/visio/2010/relationships/document";
const REL_PAGES: &str = "http://schemas.microsoft.com/visio/2010/relationships/pages";
const REL_WINDOWS: &str = "http://schemas.microsoft.com/visio/2010/relationships/windows";
const REL_CORE: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const REL_APP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
const CT_DRAWING: &str = "application/vnd.ms-visio.drawing.main+xml";
const CT_TEMPLATE: &str = "application/vnd.ms-visio.template.main+xml";
const CT_PAGES: &str = "application/vnd.ms-visio.pages+xml";
const CT_PAGE: &str = "application/vnd.ms-visio.page+xml";
const CT_WINDOWS: &str = "application/vnd.ms-visio.windows+xml";
const CT_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const CT_APP: &str = "application/vnd.openxmlformats-officedocument.extended-properties+xml";
const DOC_PART: &str = "visio/document.xml";
const PAGES_PART: &str = "visio/pages/pages.xml";

/// `doc` as a `.vsdx` drawing, with the features that could not be represented.
pub fn write(doc: &Document) -> Result<(Vec<u8>, Vec<String>)> {
    write_titled(doc, "", CT_DRAWING)
}

/// `doc` as a `.vstx` template: the drawing a VSDX editor opens as a new, untitled one.
pub fn write_template(doc: &Document) -> Result<(Vec<u8>, Vec<String>)> {
    write_titled(doc, "", CT_TEMPLATE)
}

/// Writes `doc` as a `.vsdx` drawing at `path`, atomically (a failed write leaves the file as it
/// was). Returns the features that could not be represented.
pub fn write_file(doc: &Document, path: &Path) -> Result<Vec<String>> {
    let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let template = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("vstx"));
    let (bytes, warnings) = write_titled(doc, title, if template { CT_TEMPLATE } else { CT_DRAWING })?;
    craft::atomic::atomic_write(path, &bytes)?;
    Ok(warnings)
}

fn write_titled(doc: &Document, title: &str, main: &'static str) -> Result<(Vec<u8>, Vec<String>)> {
    let mut w = Writer::new(doc);
    w.write_drawing(title, main);
    let bytes = w.finish()?;
    Ok((bytes, w.warnings))
}

/// A relationship being written.
#[derive(Clone, Debug)]
struct Rel {
    id: String,
    ty: String,
    target: String,
}

struct Part {
    name: String,
    data: Vec<u8>,
    content_type: String,
}

struct Writer<'d> {
    doc: &'d Document,
    warnings: Vec<String>,
    /// The document came from a VSDX file (its document part is kept): style ids and page sheets are
    /// written back.
    preserved: bool,
    parts: Vec<Part>,
    /// Media part names taken (kept parts included).
    part_names: HashSet<String>,
    /// NameU values used on the current page.
    page_names: HashSet<String>,
    /// Relationships of the current page (pictures).
    page_rels: Vec<Rel>,
}

/// A `{type, target}` relationship of the pass-through lists.
fn kept_rel(v: &Value) -> (String, String) {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    (s("type"), s("target"))
}

impl<'d> Writer<'d> {
    fn new(doc: &'d Document) -> Self {
        Writer {
            doc,
            warnings: Vec::new(),
            preserved: !pt_bytes(&doc.pass_through, "vsdx.documentXml").is_empty(),
            parts: Vec::new(),
            part_names: HashSet::new(),
            page_names: HashSet::new(),
            page_rels: Vec::new(),
        }
    }

    fn warn(&mut self, w: &str) {
        if !self.warnings.iter().any(|x| x == w) {
            self.warnings.push(w.to_owned());
        }
    }

    fn add_part(&mut self, name: &str, data: Vec<u8>, content_type: &str) {
        self.parts.push(Part { name: name.to_owned(), data, content_type: content_type.to_owned() });
    }

    /// Parts kept from an imported file (theme, masters, custom properties...), by name.
    fn kept_parts(&self) -> Vec<(String, Vec<u8>, String)> {
        let pt = &self.doc.pass_through;
        let Some(parts) = pt.get("vsdx.parts").and_then(Value::as_object) else { return Vec::new() };
        let types = pt.get("vsdx.contentTypes").and_then(Value::as_object);
        let mut out: Vec<_> = parts
            .iter()
            .map(|(name, v)| {
                let ty = types.and_then(|t| t.get(name)).and_then(Value::as_str).unwrap_or_default();
                (name.clone(), bytes_of(v), ty.to_owned())
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// The document part's relationships: kept ones (a VBA project is dropped and reported), pages,
    /// windows. Returns them and the kept part names not to write.
    fn document_rels(&mut self, kept: &HashSet<String>) -> (Vec<Rel>, HashSet<String>) {
        let mut rels = Vec::new();
        let mut skipped = HashSet::new();
        let list = self.doc.pass_through.get("vsdx.docRels").and_then(Value::as_array).cloned().unwrap_or_default();
        for v in &list {
            let (ty, target) = kept_rel(v);
            if ty.to_ascii_lowercase().ends_with("/vbaproject") {
                self.warn("Macros (VBA project) cannot be stored in a .vsdx drawing and were not saved.");
                skipped.insert(target);
                continue;
            }
            if kept.contains(&target) {
                let id = format!("rId{}", rels.len() + 1);
                rels.push(Rel { id, ty, target: relative_target(DOC_PART, &target) });
            }
        }
        for (ty, target) in
            [(REL_PAGES, relative_target(DOC_PART, PAGES_PART)), (REL_WINDOWS, "windows.xml".to_owned())]
        {
            let id = format!("rId{}", rels.len() + 1);
            rels.push(Rel { id, ty: ty.to_owned(), target });
        }
        (rels, skipped)
    }

    /// The drawing's parts, its document part of content type `main` (a drawing or a template).
    fn write_drawing(&mut self, title: &str, main: &'static str) {
        let doc = self.doc;
        let kept = self.kept_parts();
        let kept_names: HashSet<String> = kept.iter().map(|k| k.0.clone()).collect();
        self.part_names.extend(kept_names.iter().cloned());
        let (doc_rels, skipped) = self.document_rels(&kept_names);
        let windows = self.windows_xml(doc.pages.first());
        self.add_part("visio/windows.xml", windows, CT_WINDOWS);
        let document = self.document_xml();
        self.add_part(DOC_PART, document, main);
        self.add_part("visio/_rels/document.xml.rels", rels_xml(&doc_rels), "");

        // VSDX stores a scaled page in drawing units.
        let drawn: Vec<Cow<Page>> = doc
            .pages
            .iter()
            .map(|p| {
                if (p.scale - 1.0).abs() < 1e-12 {
                    return Cow::Borrowed(p);
                }
                let mut p = p.clone();
                let factor = p.scale;
                scale_page(&mut p, factor);
                Cow::Owned(p)
            })
            .collect();
        let pages: Vec<&Page> = drawn.iter().map(|p| p.as_ref()).collect();
        let mut page_rels = Vec::new();
        let pages_xml = self.pages_xml(&pages, &mut page_rels);
        self.add_part(PAGES_PART, pages_xml, CT_PAGES);
        self.add_part("visio/pages/_rels/pages.xml.rels", rels_xml(&page_rels), "");
        for (i, page) in pages.iter().enumerate() {
            self.page_names.clear();
            self.page_rels.clear();
            let xml = self.contents_xml(page, "PageContents");
            self.add_part(&format!("visio/pages/page{}.xml", i + 1), xml, CT_PAGE);
            if !self.page_rels.is_empty() {
                let rels = rels_xml(&self.page_rels);
                self.add_part(&format!("visio/pages/_rels/page{}.xml.rels", i + 1), rels, "");
            }
        }
        for (name, data, ty) in kept {
            if skipped.contains(&name) || name == DOC_PART || name.starts_with("visio/pages/") {
                continue;
            }
            self.add_part(&name, data, &ty);
        }
        self.add_package_parts(title, &kept_names);
    }

    /// Package properties and the package relationships (kept custom properties included).
    fn add_package_parts(&mut self, title: &str, kept: &HashSet<String>) {
        self.add_part("docProps/core.xml", core_xml(title), CT_CORE);
        self.add_part("docProps/app.xml", app_xml(), CT_APP);
        let mut rels = vec![
            Rel { id: "rId1".into(), ty: REL_DOCUMENT.into(), target: DOC_PART.into() },
            Rel { id: "rId2".into(), ty: REL_CORE.into(), target: "docProps/core.xml".into() },
            Rel { id: "rId3".into(), ty: REL_APP.into(), target: "docProps/app.xml".into() },
        ];
        let list = self.doc.pass_through.get("vsdx.packageRels").and_then(Value::as_array).cloned().unwrap_or_default();
        for v in &list {
            let (ty, target) = kept_rel(v);
            if kept.contains(&target) {
                let id = format!("rId{}", rels.len() + 1);
                rels.push(Rel { id, ty, target });
            }
        }
        self.add_part("_rels/.rels", rels_xml(&rels), "");
    }

    /// `[Content_Types].xml`: Defaults for rels and xml, an Override per typed part.
    fn content_types(&self) -> Vec<u8> {
        let mut w = craft::xml::Writer::document();
        w.open("Types", &[("xmlns", craft::opc::NS_CONTENT_TYPES)]);
        w.empty("Default", &[("Extension", "rels"), ("ContentType", craft::opc::CT_RELATIONSHIPS)]);
        w.empty("Default", &[("Extension", "xml"), ("ContentType", "application/xml")]);
        for p in self.parts.iter().filter(|p| !p.name.ends_with(".rels") && !p.content_type.is_empty()) {
            w.empty("Override", &[("PartName", &format!("/{}", p.name)), ("ContentType", &p.content_type)]);
        }
        w.into_bytes()
    }

    /// The package: `[Content_Types].xml` first, then the parts in the order added.
    fn finish(&self) -> Result<Vec<u8>> {
        let mut zip = craft::opc::ZipOut::new();
        let mut written = HashSet::new();
        let ct = self.content_types();
        zip.add("[Content_Types].xml", &ct, craft::opc::Compression::Deflate).map_err(opc_error)?;
        for p in &self.parts {
            if written.insert(p.name.to_ascii_lowercase()) {
                zip.add(&p.name, &p.data, craft::opc::compression_for(&p.name)).map_err(opc_error)?;
            }
        }
        zip.finish().map_err(opc_error)
    }
}

fn opc_error(e: craft::opc::Error) -> crate::Error {
    crate::Error::Format(format!("cannot write the package: {e}"))
}
