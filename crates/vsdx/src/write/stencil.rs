//! `.vssx` stencils (lDiagrams had no stencil writer): one master per entry, its shapes in master
//! page coordinates, laid out like a stencil a VSDX editor saves (masters part, master parts, one empty
//! drawing page and a drawing window).

use super::package::{default_page_sheet, rels_xml, windows_xml, write_sheet};
use super::page::{NS_MAIN, NS_REL};
use super::sheet::RawCell;
use super::util::{MM_PER_INCH, num};
use super::{CT_PAGE, CT_PAGES, CT_WINDOWS, DOC_PART, PAGES_PART, REL_PAGES, REL_WINDOWS, Rel, Writer};
use crate::Result;
use craft::xml::Writer as Xml;
use diagcraft_model::{Document, Page};
use std::collections::HashSet;

const REL_MASTERS: &str = "http://schemas.microsoft.com/visio/2010/relationships/masters";
const REL_MASTER: &str = "http://schemas.microsoft.com/visio/2010/relationships/master";
const CT_STENCIL: &str = "application/vnd.ms-visio.stencil.main+xml";
const CT_MASTERS: &str = "application/vnd.ms-visio.masters+xml";
const CT_MASTER: &str = "application/vnd.ms-visio.master+xml";
const MASTERS_PART: &str = "visio/masters/masters.xml";

/// A deterministic GUID (`{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`) for `text`.
fn guid(text: &str) -> String {
    let fnv = |seed: u64| text.bytes().fold(seed, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let (a, b) = (fnv(0xcbf2_9ce4_8422_2325), fnv(0x6c62_272e_07bb_0142));
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        a >> 32,
        (a >> 16) & 0xFFFF,
        a & 0xFFFF,
        b >> 48,
        b & 0xFFFF_FFFF_FFFF
    )
}

/// Master names, unique (`Name.2` for a repeated one); empty names become `Master.N`.
fn unique_names(masters: &[(&str, &Page)]) -> Vec<String> {
    let mut used = HashSet::new();
    let mut out = Vec::with_capacity(masters.len());
    for (i, (name, _)) in masters.iter().enumerate() {
        let base = if name.trim().is_empty() { format!("Master.{}", i + 1) } else { name.trim().to_owned() };
        let mut n = base.clone();
        let mut k = 2;
        while !used.insert(n.to_lowercase()) {
            n = format!("{base}.{k}");
            k += 1;
        }
        out.push(n);
    }
    out
}

/// The `masters.xml` part, with its relationships to `masterN.xml` added to `rels`.
fn masters_xml(masters: &[(&str, &Page)], names: &[String], rels: &mut Vec<Rel>) -> Vec<u8> {
    let mut w = Xml::document();
    w.tag("Masters").attr("xmlns", NS_MAIN).attr("xmlns:r", NS_REL).attr("xml:space", "preserve").open();
    for (i, ((_, page), name)) in masters.iter().zip(names).enumerate() {
        let rid = format!("rId{}", i + 1);
        rels.push(Rel { id: rid.clone(), ty: REL_MASTER.into(), target: format!("master{}.xml", i + 1) });
        w.tag("Master")
            .attr("ID", i + 2)
            .attr("NameU", name)
            .attr("IsCustomNameU", "1")
            .attr("Name", name)
            .attr("IsCustomName", "1")
            .attr("Prompt", "")
            .attr("IconSize", "1")
            .attr("AlignName", "2")
            .attr("MatchByName", "0")
            .attr("IconUpdate", "1")
            .attr("UniqueID", guid(&format!("unique:{i}:{name}")))
            .attr("BaseID", guid(&format!("base:{name}")))
            .attr("PatternFlags", "0")
            .attr("Hidden", "0")
            .attr("MasterType", "2")
            .open();
        let mut sheet = default_page_sheet();
        for (n, v) in [("PageWidth", page.size.width), ("PageHeight", page.size.height)] {
            sheet.cells.insert(n.into(), RawCell::new(num(v / MM_PER_INCH), "", "MM"));
        }
        sheet.cells.insert("DrawingResizeType".into(), RawCell::value("1"));
        write_sheet(&mut w, "PageSheet", &sheet);
        w.tag("Rel").attr("r:id", &rid).empty();
        w.close();
    }
    w.into_bytes()
}

/// `masters` (name, shapes in master page coordinates) as a `.vssx` stencil VSDX editors open. The
/// masters have no icons (VSDX editors draw them from the shapes); features a VSDX master cannot
/// hold are dropped as in [`super::write`].
pub fn write_stencil(masters: &[(&str, &Page)]) -> Result<Vec<u8>> {
    // The document the shapes are written from: the master pages (fonts for the font table).
    let doc = Document { pages: masters.iter().map(|(_, p)| (*p).clone()).collect(), ..Document::empty() };
    let mut w = Writer::new(&doc);
    let names = unique_names(masters);
    let blank = Page::new("Page-1");

    w.add_part("visio/windows.xml", windows_xml(blank.size), CT_WINDOWS);
    let document = w.document_xml();
    w.add_part(DOC_PART, document, CT_STENCIL);
    let doc_rels = [
        Rel { id: "rId1".into(), ty: REL_MASTERS.into(), target: "masters/masters.xml".into() },
        Rel { id: "rId2".into(), ty: REL_PAGES.into(), target: "pages/pages.xml".into() },
        Rel { id: "rId3".into(), ty: REL_WINDOWS.into(), target: "windows.xml".into() },
    ];
    w.add_part("visio/_rels/document.xml.rels", rels_xml(&doc_rels), "");

    let mut master_rels = Vec::new();
    w.add_part(MASTERS_PART, masters_xml(masters, &names, &mut master_rels), CT_MASTERS);
    w.add_part("visio/masters/_rels/masters.xml.rels", rels_xml(&master_rels), "");
    for (i, page) in doc.pages.iter().enumerate() {
        w.page_names.clear();
        w.page_rels.clear();
        let xml = w.contents_xml(page, "MasterContents");
        w.add_part(&format!("visio/masters/master{}.xml", i + 1), xml, CT_MASTER);
        if !w.page_rels.is_empty() {
            let rels = rels_xml(&w.page_rels);
            w.add_part(&format!("visio/masters/_rels/master{}.xml.rels", i + 1), rels, "");
        }
    }

    let mut page_rels = Vec::new();
    let pages = w.pages_xml(&[&blank], &mut page_rels);
    w.add_part(PAGES_PART, pages, CT_PAGES);
    w.add_part("visio/pages/_rels/pages.xml.rels", rels_xml(&page_rels), "");
    let contents = w.contents_xml(&blank, "PageContents");
    w.add_part("visio/pages/page1.xml", contents, CT_PAGE);

    w.add_package_parts("", &HashSet::new());
    w.finish()
}
