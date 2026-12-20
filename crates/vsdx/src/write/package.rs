//! Package-level parts: `document.xml`, `pages.xml`, `windows.xml`, relationships and the package
//! properties.

use super::page::{NS_MAIN, NS_REL};
use super::sheet::{RawCell, RawRow, RawSection, RawSheet, sheet_from_xml, write_cells, write_section};
use super::templates::{DOCUMENT_SHEET, FACE_NAMES, NO_STYLE_SHEET};
use super::util::{MM_PER_INCH, esc_attr_single, num, pt_bytes, pt_str, quoted};
use super::{Rel, Writer};
use crate::tags;
use craft::xml::Writer as Xml;
use diagcraft_model::kurbo::Size;
use diagcraft_model::text::CHAR_FONT;
use diagcraft_model::{A4_LANDSCAPE, Document, Layer, Page, Unit};

pub(super) const REL_PAGE: &str = "http://schemas.microsoft.com/visio/2010/relationships/page";

/// The `_rels/*.rels` part for `rels`.
pub(super) fn rels_xml(rels: &[Rel]) -> Vec<u8> {
    let mut w = Xml::document();
    w.open("Relationships", &[("xmlns", craft::opc::NS_RELATIONSHIPS)]);
    for r in rels {
        w.empty("Relationship", &[("Id", &r.id), ("Type", &r.ty), ("Target", &r.target)]);
    }
    w.into_bytes()
}

/// The relative path from the directory of part `source` to part `target`.
pub(super) fn relative_target(source: &str, target: &str) -> String {
    let mut from: Vec<&str> = source.split('/').filter(|p| !p.is_empty()).collect();
    from.pop();
    let to: Vec<&str> = target.split('/').filter(|p| !p.is_empty()).collect();
    let mut common = 0;
    while common < from.len() && common + 1 < to.len() && from[common] == to[common] {
        common += 1;
    }
    let mut parts: Vec<&str> = vec![".."; from.len() - common];
    parts.extend(&to[common..]);
    parts.join("/")
}

/// The fonts chosen in DiagCraft (`CharFont`), in first-use order.
fn used_fonts(doc: &Document) -> Vec<String> {
    let mut fonts: Vec<String> = Vec::new();
    for s in doc.pages.iter().flat_map(|p| &p.shapes) {
        let f = s.text_value(CHAR_FONT).trim().to_owned();
        if !f.is_empty() && !fonts.contains(&f) {
            fonts.push(f);
        }
    }
    fonts
}

/// Adds FaceNames entries for the fonts used (Char.Font holds the name; the table lists them).
fn with_face_names(mut xml: String, doc: &Document) -> String {
    let fonts = used_fonts(doc);
    let Some(end) = xml.find("</FaceNames>") else { return xml };
    let mut add = String::new();
    for f in fonts {
        let esc = esc_attr_single(&f);
        if xml.contains(&format!("NameU='{esc}'")) || xml.contains(&format!("NameU=\"{esc}\"")) {
            continue;
        }
        add.push_str(&format!("<FaceName NameU='{esc}'/>"));
    }
    xml.insert_str(end, &add);
    xml
}

/// `TopPage='N'` / `TopPage="N"` -> `TopPage='0'` (pages are renumbered from 0).
fn reset_top_page(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(i) = rest.find("TopPage=") {
        let (head, tail) = rest.split_at(i + "TopPage=".len());
        out.push_str(head);
        let mut chars = tail.chars();
        let quote = chars.next();
        let digits: String = chars.clone().take_while(char::is_ascii_digit).collect();
        let close = chars.nth(digits.len());
        match quote {
            Some(q @ ('\'' | '"')) if !digits.is_empty() && close == Some(q) => {
                out.push_str("'0'");
                rest = &tail[digits.len() + 2..];
            }
            _ => rest = tail,
        }
    }
    out.push_str(rest);
    out
}

impl Writer<'_> {
    pub(super) fn document_xml(&self) -> Vec<u8> {
        let doc = self.doc;
        let preserved = pt_bytes(&doc.pass_through, "vsdx.documentXml");
        if !preserved.is_empty() {
            let s = reset_top_page(&String::from_utf8_lossy(&preserved));
            return with_face_names(s, doc).into_bytes();
        }
        let mut out = String::from("<?xml version='1.0' encoding='utf-8' ?>\n");
        out.push_str(&format!("<VisioDocument xmlns='{NS_MAIN}' xmlns:r='{NS_REL}' xml:space='preserve'>"));
        out.push_str(
            "<DocumentSettings TopPage='0' DefaultTextStyle='0' DefaultLineStyle='0' DefaultFillStyle='0' \
             DefaultGuideStyle='0'><GlueSettings>9</GlueSettings><SnapSettings>65847</SnapSettings>\
             <SnapExtensions>34</SnapExtensions><SnapAngles/><DynamicGridEnabled>1</DynamicGridEnabled>\
             <ProtectStyles>0</ProtectStyles><ProtectShapes>0</ProtectShapes><ProtectMasters>0</ProtectMasters>\
             <ProtectBkgnds>0</ProtectBkgnds></DocumentSettings>",
        );
        out.push_str(&with_face_names(FACE_NAMES.to_owned(), doc));
        out.push_str("<StyleSheets>");
        out.push_str(NO_STYLE_SHEET);
        out.push_str("</StyleSheets>");
        out.push_str(DOCUMENT_SHEET);
        out.push_str("</VisioDocument>");
        out.into_bytes()
    }

    /// `pages.xml`, with the page relationships (`pageN.xml`) added to `rels`.
    pub(super) fn pages_xml(&self, pages: &[&Page], rels: &mut Vec<Rel>) -> Vec<u8> {
        let mut w = Xml::document();
        w.tag("Pages").attr("xmlns", NS_MAIN).attr("xmlns:r", NS_REL).attr("xml:space", "preserve").open();
        for (i, p) in pages.iter().enumerate() {
            let rid = format!("rId{}", i + 1);
            rels.push(Rel { id: rid.clone(), ty: REL_PAGE.into(), target: format!("page{}.xml", i + 1) });
            let name = if p.name.is_empty() { format!("Page-{}", i + 1) } else { p.name.clone() };
            let back = p.back_page.and_then(|id| pages.iter().position(|q| q.id == id && q.background));
            w.tag("Page")
                .attr("ID", i)
                .attr("NameU", &name)
                .attr("Name", &name)
                .attr_opt("Background", p.background.then_some("1"))
                .attr_opt("BackPage", back)
                .attr("ViewScale", "-1")
                .attr("ViewCenterX", num(p.size.width / MM_PER_INCH / 2.0))
                .attr("ViewCenterY", num(p.size.height / MM_PER_INCH / 2.0))
                .open();
            let sheet = self.page_sheet(p);
            write_sheet(&mut w, "PageSheet", &sheet);
            w.tag("Rel").attr("r:id", &rid).empty();
            w.close();
        }
        w.into_bytes()
    }

    /// The PageSheet: the imported one (when the document was imported), else the format's defaults;
    /// size, Auto Size and its base tile from the model.
    fn page_sheet(&self, p: &Page) -> RawSheet {
        let raw = pt_str(&p.pass_through, "vsdx.pageSheet");
        let imported = if self.preserved && !raw.is_empty() { sheet_from_xml(raw) } else { None };
        let mut sheet = imported.unwrap_or_else(default_page_sheet);
        // Auto Size (1 = automatic, 2 = fixed) and its base tile (User rows VSDX editors ignore).
        let resize = if p.auto_size { "1" } else { "2" };
        sheet.cells.insert("DrawingResizeType".into(), RawCell::value(resize));
        set_tile_rows(&mut sheet, p.tile_size());
        set_layer_rows(&mut sheet, &p.layers);
        set_data_rows(&mut sheet, p);
        // drawing scale: one paper millimetre is `scale` millimetres of drawing (left as it is on
        // unscaled pages, unless an imported sheet still holds another scale)
        let ratio = |n: &str| sheet.cells.get(n).and_then(RawCell::number).unwrap_or(1.0);
        let stale = (ratio("DrawingScale") - ratio("PageScale")).abs() > 1e-12;
        let unit = sheet.cells.get("DrawingScale").and_then(|c| Unit::from_vsdx(&c.u));
        let other_unit = p.units != Unit::Millimetre && unit != Some(p.units);
        if (p.scale - 1.0).abs() > 1e-12 || stale || other_unit {
            let mm = num(1.0 / MM_PER_INCH);
            sheet.cells.insert("PageScale".into(), RawCell::new(mm, "", "MM"));
            sheet.cells.insert("DrawingScale".into(), RawCell::new(num(p.scale / MM_PER_INCH), "", p.units.vsdx()));
            let custom = if (p.scale - 1.0).abs() > 1e-12 { "3" } else { "0" };
            sheet.cells.insert("DrawingScaleType".into(), RawCell::value(custom));
        }
        // the page size, keeping the display unit of an imported page
        for (n, v) in [("PageWidth", p.size.width), ("PageHeight", p.size.height)] {
            let unit = sheet.cells.get(n).map_or_else(|| "MM".to_owned(), |c| c.u.clone());
            sheet.cells.insert(n.into(), RawCell::new(num(v / MM_PER_INCH), "", unit));
        }
        sheet
    }

    /// `windows.xml`: one drawing window on the first page (VSDX editors refuse packages without one).
    pub(super) fn windows_xml(&self, first: Option<&Page>) -> Vec<u8> {
        let size = first.map_or(A4_LANDSCAPE, |p| p.size);
        windows_xml(size)
    }
}

pub(super) fn windows_xml(size: Size) -> Vec<u8> {
    let mut w = Xml::document();
    w.tag("Windows")
        .attr("xmlns", NS_MAIN)
        .attr("xmlns:r", NS_REL)
        .attr("ClientWidth", "1600")
        .attr("ClientHeight", "900")
        .attr("xml:space", "preserve")
        .open();
    w.tag("Window")
        .attr("ID", "0")
        .attr("WindowType", "Drawing")
        .attr("WindowState", "1073741824")
        .attr("ContainerType", "Page")
        .attr("Page", "0")
        .attr("ViewScale", "-1")
        .attr("ViewCenterX", num(size.width / MM_PER_INCH / 2.0))
        .attr("ViewCenterY", num(size.height / MM_PER_INCH / 2.0))
        .open();
    for (n, v) in [
        ("ShowRulers", "1"),
        ("ShowGrid", "1"),
        ("ShowPageBreaks", "0"),
        ("ShowGuides", "1"),
        ("ShowConnectionPoints", "1"),
        ("GlueSettings", "9"),
        ("SnapSettings", "65847"),
        ("SnapExtensions", "34"),
    ] {
        w.leaf(n, &[], v);
    }
    w.empty("SnapAngles", &[]);
    w.leaf("DynamicGridEnabled", &[], "1");
    w.leaf("TabSplitterPos", &[], "0.5");
    w.into_bytes()
}

pub(super) fn default_page_sheet() -> RawSheet {
    let mut sheet = RawSheet { line_style: Some(0), fill_style: Some(0), text_style: Some(0), ..RawSheet::default() };
    for (n, v, u) in [
        ("ShdwOffsetX", "0.125", ""),
        ("ShdwOffsetY", "-0.125", ""),
        ("PageScale", "1", "IN_F"),
        ("DrawingScale", "1", "IN_F"),
        ("DrawingSizeType", "0", ""),
        ("DrawingScaleType", "0", ""),
        ("InhibitSnap", "0", ""),
        ("UIVisibility", "0", ""),
        ("ShdwType", "0", ""),
        ("ShdwObliqueAngle", "0", ""),
        ("ShdwScaleFactor", "1", ""),
        ("PageShapeSplit", "1", ""),
    ] {
        sheet.cells.insert(n.into(), RawCell::new(v, "", u));
    }
    sheet
}

/// User rows `ldTileWidth` / `ldTileHeight` (inches, shown in mm).
fn set_tile_rows(sheet: &mut RawSheet, tile: Size) {
    let i = match sheet.sections.iter().rposition(|s| s.n == "User") {
        Some(i) => i,
        None => {
            sheet.sections.push(RawSection::new("User", -1));
            sheet.sections.len() - 1
        }
    };
    let user = &mut sheet.sections[i];
    user.rows.retain(|r| r.n != "ldTileWidth" && r.n != "ldTileHeight");
    for (n, v) in [("ldTileWidth", tile.width), ("ldTileHeight", tile.height)] {
        let mut r = RawRow { n: n.into(), ..RawRow::default() };
        r.cells.insert("Value".into(), RawCell::new(num(v / MM_PER_INCH), "", "MM"));
        r.cells.insert("Prompt".into(), RawCell::default());
        user.rows.push(r);
    }
}

/// DiagCraft's own page data VSDX files have no place for: the linked tables and the data graphics,
/// as JSON in User rows (chunked like other long `ld*` payloads); no rows when there is none.
fn set_data_rows(sheet: &mut RawSheet, p: &Page) {
    const CHUNK: usize = 2000;
    let payloads = [
        (tags::DATA_LINKS, (!p.data_links.is_empty()).then(|| serde_json::to_string(&p.data_links).ok()).flatten()),
        (
            tags::DATA_GRAPHICS,
            (!p.data_graphics.is_default()).then(|| serde_json::to_string(&p.data_graphics).ok()).flatten(),
        ),
    ];
    let is_part = |name: &str, base: &str| {
        name == base
            || name
                .strip_prefix(base)
                .and_then(|rest| rest.strip_prefix('_'))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    for section in sheet.sections.iter_mut().filter(|s| s.n == "User") {
        section.rows.retain(|r| !payloads.iter().any(|(base, _)| is_part(&r.n, base)));
    }
    for (base, json) in payloads {
        let Some(json) = json else { continue };
        let i = match sheet.sections.iter().rposition(|s| s.n == "User") {
            Some(i) => i,
            None => {
                sheet.sections.push(RawSection::new("User", -1));
                sheet.sections.len() - 1
            }
        };
        let chars: Vec<char> = json.chars().collect();
        for (k, chunk) in chars.chunks(CHUNK).enumerate() {
            let chunk: String = chunk.iter().collect();
            let name = if k == 0 { base.to_owned() } else { format!("{base}_{}", k + 1) };
            let mut r = RawRow { n: name, ..RawRow::default() };
            r.cells.insert("Value".into(), RawCell::new(chunk.clone(), quoted(&chunk), "STR"));
            r.cells.insert("Prompt".into(), RawCell::default());
            sheet.sections[i].rows.push(r);
        }
    }
}

/// The PageSheet's Layer section from the page's layers: an imported row keeps its other cells
/// (colour, snap, glue...); no layers, no section.
fn set_layer_rows(sheet: &mut RawSheet, layers: &[Layer]) {
    let at = sheet.sections.iter().position(|s| s.n == "Layer");
    let old = at.map(|i| sheet.sections.remove(i));
    if layers.is_empty() {
        return;
    }
    let mut section = RawSection::new("Layer", -1);
    for (i, layer) in layers.iter().enumerate() {
        let kept = old.as_ref().and_then(|s| s.rows.iter().find(|r| r.ix == i as i64));
        let mut r = kept.cloned().unwrap_or_else(|| RawRow::indexed(i as i64));
        r.ix = i as i64;
        let flag = |on: bool| RawCell::value(if on { "1" } else { "0" });
        for (n, c) in [
            ("Name", RawCell::value(layer.name.as_str())),
            ("NameUniv", RawCell::value(layer.name.as_str())),
            ("Visible", flag(layer.visible)),
            ("Print", flag(layer.print)),
            ("Lock", flag(layer.lock)),
        ] {
            r.cells.insert(n.into(), c);
        }
        for (n, v) in
            [("Color", "255"), ("Status", "0"), ("Active", "0"), ("Snap", "1"), ("Glue", "1"), ("ColorTrans", "0")]
        {
            r.cells.entry(n.into()).or_insert_with(|| RawCell::value(v));
        }
        section.rows.push(r);
    }
    // where the imported section was, so the sheet keeps its order
    let at = at.unwrap_or(sheet.sections.len()).min(sheet.sections.len());
    sheet.sections.insert(at, section);
}

/// A sheet element (`PageSheet`) with style ids, cells and sections.
pub(super) fn write_sheet(w: &mut Xml, element: &str, sheet: &RawSheet) {
    w.tag(element)
        .attr_opt("LineStyle", sheet.line_style.filter(|v| *v >= 0))
        .attr_opt("FillStyle", sheet.fill_style.filter(|v| *v >= 0))
        .attr_opt("TextStyle", sheet.text_style.filter(|v| *v >= 0))
        .open();
    write_cells(w, &sheet.cells);
    for s in &sheet.sections {
        write_section(w, s);
    }
    w.close();
}

/// `docProps/core.xml`. No dates: the output depends on the document only.
pub(super) fn core_xml(title: &str) -> Vec<u8> {
    let mut w = Xml::document();
    w.tag("cp:coreProperties")
        .attr("xmlns:cp", "http://schemas.openxmlformats.org/package/2006/metadata/core-properties")
        .attr("xmlns:dc", "http://purl.org/dc/elements/1.1/")
        .attr("xmlns:dcterms", "http://purl.org/dc/terms/")
        .attr("xmlns:dcmitype", "http://purl.org/dc/dcmitype/")
        .attr("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance")
        .open();
    if !title.is_empty() {
        w.leaf("dc:title", &[], title);
    }
    w.leaf("dc:creator", &[], "DiagCraft");
    w.into_bytes()
}

/// `docProps/app.xml`.
pub(super) fn app_xml() -> Vec<u8> {
    let mut w = Xml::document();
    w.tag("Properties")
        .attr("xmlns", "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties")
        .attr("xmlns:vt", "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes")
        .open();
    w.leaf("Application", &[], "DiagCraft");
    w.leaf("AppVersion", &[], "16.0000");
    w.into_bytes()
}
