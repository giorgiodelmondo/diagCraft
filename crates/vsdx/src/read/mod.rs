//! Reading VSDX packages: `.vsdx`/`.vsdm` drawings, `.vssx`/`.vssm` stencils and `.vstx`/`.vstm`
//! templates. Ported from lDiagrams `io/vsdx/VsdxReader.cpp`.
//!
//! - Pages (background pages as ordinary pages), Auto Size, the PageSheet kept as pass-through.
//! - Masters with inheritance (instance over master shape, sub-shapes of master groups), style
//!   sheets (line / fill / text chains) and the document theme (`Themed` values resolved, the cell
//!   then carries `THEMEVAL()`).
//! - Geometry rows of every type (relative rows, NURBS and polylines flattened, legacy splines as
//!   segments), connection points, groups (members point to the group through `GroupId`), text
//!   and text block formatting, connects as glue, pictures (`Foreign` shapes, EMF and WMF
//!   included).
//! - Everything the model does not represent travels as pass-through (`vsdx.*` keys, the same as
//!   lDiagrams) so that the writer can put it back.
//!
//! Formulas are kept in ShapeSheet syntax and evaluated once after import (`diagcraft-formula`).
//! Every part, count and nesting level is bounded: files are untrusted.

mod geometry;
mod glue;
mod shape;
mod style;

use crate::opc::{MAX_PART, Pkg};
use crate::sheet::{RawPageContents, RawShape, parse_contents, parse_shape, sheet_to_xml, xml_options};
use crate::units::{MM_PER_INCH, base64_decode, binary_value, clean, parse_int};
use crate::{Error, Imported, Result};
use craft::xml::El;
use diagcraft_formula::{Engine, Theme};
use diagcraft_model::kurbo::{Affine, Size};
use diagcraft_model::layer::format_layer_members;
use diagcraft_model::scale::scale_page;
use diagcraft_model::{Document, Layer, Page, PassThrough, Unit, names};
use serde_json::Value;
use shape::PageCtx;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::rc::Rc;

/// Largest XML part parsed (bytes).
const MAX_XML: usize = MAX_PART as usize;
/// Most masters read from one package.
const MAX_MASTERS: usize = 10_000;
/// Most pages read from one drawing.
const MAX_PAGES: usize = 1_000;

/// A master of a stencil, template or drawing: its shapes on a page of the master's size
/// (mm, y down).
#[derive(Clone, Debug)]
pub struct StencilMaster {
    pub id: i32,
    /// The universal (locale-independent) name.
    pub name_u: String,
    /// The localized name.
    pub name: String,
    pub prompt: String,
    /// The raw `.ico` bytes of the `<Icon>` element (may be empty).
    pub icon: Vec<u8>,
    pub page: Page,
}

/// Reads a VSDX drawing, stencil or template from its bytes. The document holds the pages
/// (stencils and templates have none of their own: the document then has one empty page).
pub fn read(bytes: &[u8]) -> Result<Imported> {
    let mut r = Reader::open(bytes)?;
    r.read_document()?;
    let mut doc = r.read_pages()?;
    // Evaluate formulas (stored values are kept where they cannot be evaluated), then let Auto
    // Size pages cover their content (shapes may lie beyond the stored size).
    Engine::attach(&mut doc);
    doc.update_auto_size(&|_| None);
    Ok(Imported { document: doc, warnings: r.warnings.into_inner() })
}

/// Reads the VSDX file at `path`.
pub fn read_file(path: &Path) -> Result<Imported> {
    read(&std::fs::read(path)?)
}

/// The masters of a stencil (or of a drawing or template) with the warnings of the import.
pub fn read_stencil(bytes: &[u8]) -> Result<(Vec<StencilMaster>, Vec<String>)> {
    let mut r = Reader::open(bytes)?;
    r.read_document()?;
    let masters = r.read_stencil();
    Ok((masters, r.warnings.into_inner()))
}

/// [`read_stencil`] of the file at `path`.
pub fn read_stencil_file(path: &Path) -> Result<(Vec<StencilMaster>, Vec<String>)> {
    read_stencil(&std::fs::read(path)?)
}

/// A master: its contents and what instances need from it.
#[derive(Default)]
struct MasterDef {
    id: i32,
    name_u: String,
    name: String,
    prompt: String,
    icon: Vec<u8>,
    page_size_in: Size,
    contents: RawPageContents,
    /// The master's contents part (relationships of pictures in the master).
    part: String,
    /// Shape id -> path of child indices into `contents.shapes` (sub-shapes of groups).
    by_id: HashMap<i32, Vec<usize>>,
}

impl MasterDef {
    fn index(&mut self) {
        fn walk(shapes: &[RawShape], path: &mut Vec<usize>, out: &mut HashMap<i32, Vec<usize>>) {
            for (i, s) in shapes.iter().enumerate() {
                path.push(i);
                out.insert(s.id, path.clone());
                walk(&s.children, path, out);
                path.pop();
            }
        }
        let mut out = HashMap::new();
        walk(&self.contents.shapes, &mut Vec::new(), &mut out);
        self.by_id = out;
    }

    /// The master shape with VSDX id `id`.
    fn shape(&self, id: i32) -> Option<&RawShape> {
        let path = self.by_id.get(&id)?;
        let (first, rest) = path.split_first()?;
        let mut s = self.contents.shapes.get(*first)?;
        for i in rest {
            s = s.children.get(*i)?;
        }
        Some(s)
    }
}

/// Reading state shared by every page.
pub(super) struct Reader {
    pkg: Pkg,
    doc_part: String,
    styles: BTreeMap<i32, RawShape>,
    colors: HashMap<i32, String>,
    face_names: HashMap<i32, String>,
    masters: BTreeMap<i32, Rc<MasterDef>>,
    has_theme: bool,
    theme_part: String,
    theme: Theme,
    themed_fallback: Cell<bool>,
    /// The shape being converted uses the connector theme styles.
    connector_ctx: Cell<bool>,
    warnings: RefCell<Vec<String>>,
}

/// The value of the relationship id attribute (`r:id`, read by local name).
fn rel_id(el: &El) -> &str {
    el.attr("id").unwrap_or_default()
}

impl Reader {
    fn open(bytes: &[u8]) -> Result<Reader> {
        let pkg = Pkg::open(bytes)?;
        let doc_part = pkg.target("", "document");
        if !pkg.has_part(&doc_part) {
            return Err(Error::NotVisio("The package has no Visio document part.".into()));
        }
        Ok(Reader {
            pkg,
            doc_part,
            styles: BTreeMap::new(),
            colors: HashMap::new(),
            face_names: HashMap::new(),
            masters: BTreeMap::new(),
            has_theme: false,
            theme_part: String::new(),
            theme: Theme::default(),
            themed_fallback: Cell::new(false),
            connector_ctx: Cell::new(false),
            warnings: RefCell::new(Vec::new()),
        })
    }

    /// Adds a warning once.
    pub(super) fn warn(&self, w: impl Into<String>) {
        let w = w.into();
        let mut list = self.warnings.borrow_mut();
        if !list.contains(&w) {
            list.push(w);
        }
    }

    fn xml(&self, part: &str) -> std::result::Result<El, String> {
        xml_options(MAX_XML).parse(self.pkg.part(part)).map_err(|e| e.to_string())
    }

    fn read_document(&mut self) -> Result<()> {
        let root = self.xml(&self.doc_part).map_err(|e| Error::Format(format!("Invalid Visio document part: {e}")))?;
        if root.name != "VisioDocument" {
            return Err(Error::Format("Invalid Visio document part: not a VisioDocument.".into()));
        }
        for el in root.elements() {
            match el.name.as_str() {
                "Colors" => {
                    for c in el.children("ColorEntry") {
                        let ix = c.attr("IX").and_then(parse_int).unwrap_or(0);
                        self.colors.insert(ix, c.attr("RGB").unwrap_or_default().to_lowercase());
                    }
                }
                "FaceNames" => {
                    for f in el.children("FaceName") {
                        let name = f.attr("NameU").unwrap_or_default();
                        if let Some(id) = f.attr("ID").and_then(parse_int)
                            && !name.is_empty()
                        {
                            self.face_names.insert(id, name.to_owned());
                        }
                    }
                }
                "StyleSheets" => {
                    for s in el.children("StyleSheet") {
                        let st = parse_shape(s, 0, &mut false);
                        self.styles.insert(st.id, st);
                    }
                }
                _ => {}
            }
        }
        self.theme_part = self.pkg.target(&self.doc_part, "theme");
        self.has_theme = !self.theme_part.is_empty();
        if self.has_theme {
            match Theme::parse(self.pkg.part(&self.theme_part)) {
                Ok(t) => self.theme = t,
                Err(e) => {
                    self.warn(format!("The document theme could not be read ({e}); themed formatting uses defaults."));
                }
            }
        }
        self.read_masters();
        Ok(())
    }

    fn read_masters(&mut self) {
        let masters_part = self.pkg.target(&self.doc_part, "masters");
        if masters_part.is_empty() {
            return;
        }
        let Ok(root) = self.xml(&masters_part) else { return };
        for m in root.children("Master").take(MAX_MASTERS) {
            let md = self.read_master(m, &masters_part);
            self.masters.insert(md.id, Rc::new(md));
        }
    }

    fn read_master(&self, m: &El, masters_part: &str) -> MasterDef {
        let mut md = MasterDef {
            id: m.attr("ID").and_then(parse_int).unwrap_or(0),
            name_u: m.attr("NameU").unwrap_or_default().to_owned(),
            name: m.attr("Name").unwrap_or_default().to_owned(),
            prompt: m.attr("Prompt").unwrap_or_default().to_owned(),
            ..MasterDef::default()
        };
        for el in m.elements() {
            match el.name.as_str() {
                "PageSheet" => {
                    let ps = parse_shape(el, 0, &mut false);
                    md.page_size_in = Size::new(ps.number("PageWidth", 0.0), ps.number("PageHeight", 0.0));
                }
                "Icon" => md.icon = base64_decode(&el.text()),
                "Rel" => md.part = self.pkg.target_by_id(masters_part, rel_id(el)),
                _ => {}
            }
        }
        if !md.part.is_empty() {
            match parse_contents(self.pkg.part(&md.part), MAX_XML) {
                Ok(c) => md.contents = c,
                Err(e) => self.warn(format!("Master \"{}\" could not be read: {e}", md.name_u)),
            }
        }
        md.index();
        md
    }

    fn read_pages(&mut self) -> Result<Document> {
        let pages_part = self.pkg.target(&self.doc_part, "pages");
        if pages_part.is_empty() {
            return Err(Error::Format("The drawing has no pages.".into()));
        }
        let root = self.xml(&pages_part).map_err(|e| Error::Format(format!("Invalid pages part: {e}")))?;
        let mut doc = Document::empty();
        // background pages: (page, its ID, the ID of the page behind it)
        let mut backs: Vec<(usize, Option<&str>, Option<&str>)> = Vec::new();
        for p in root.children("Page").take(MAX_PAGES) {
            let mut page = self.read_page(p, &pages_part);
            page.background = p.attr("Background").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            backs.push((doc.pages.len(), p.attr("ID"), p.attr("BackPage")));
            doc.pages.push(page);
        }
        for &(i, _, back) in &backs {
            let found = back.and_then(|b| backs.iter().find(|(j, id, _)| *j != i && *id == Some(b)));
            if let Some(&(j, _, _)) = found {
                doc.pages[i].back_page = Some(doc.pages[j].id);
            }
        }
        if doc.pages.is_empty() {
            doc.add_page();
        }
        if self.has_theme && self.themed_fallback.get() {
            self.warn("Some themed formatting could not be resolved from the theme and uses defaults.");
        }
        self.store_document_pass_through(&mut doc);
        Ok(doc)
    }

    fn read_page(&self, p: &El, pages_part: &str) -> Page {
        let mut name = p.attr("Name").unwrap_or_default();
        if name.is_empty() {
            name = p.attr("NameU").unwrap_or_default();
        }
        let mut page = Page::new(name);
        let (mut w_in, mut h_in) = (11.0, 8.5);
        let mut auto_size = false;
        let mut tile_in = Size::ZERO;
        let mut part = String::new();
        let mut layer_ix: Vec<i32> = Vec::new();
        let mut drawing_per_paper = 1.0;
        for el in p.elements() {
            match el.name.as_str() {
                "PageSheet" => {
                    let ps = parse_shape(el, 0, &mut false);
                    layer_ix = read_layers(&ps, &mut page);
                    page.pass_through.insert("vsdx.pageSheet".into(), Value::String(sheet_to_xml(&ps, "PageSheet")));
                    let size = |n: &str| ps.cell(n).and_then(|c| c.number()).filter(|v| *v > 0.0);
                    w_in = size("PageWidth").unwrap_or(w_in);
                    h_in = size("PageHeight").unwrap_or(h_in);
                    // Auto Size: DrawingResizeType 1 = automatic (0 = template default, 2 = fixed);
                    // the base tile comes from lDiagrams' own User rows, else the page is one tile.
                    if let Some(c) = ps.cell("DrawingResizeType") {
                        auto_size = c.number() == Some(1.0);
                    }
                    for r in ps.sections.iter().filter(|s| s.n == "User").flat_map(|s| &s.rows) {
                        match r.n.as_str() {
                            "ldTileWidth" => tile_in.width = r.number("Value", 0.0),
                            "ldTileHeight" => tile_in.height = r.number("Value", 0.0),
                            _ => {}
                        }
                    }
                    read_page_data(&ps, &mut page);
                    // Drawing scale: coordinates are in drawing units, DrawingScale of them per
                    // PageScale of paper; DrawingScale's unit is the one lengths are shown in.
                    if let (Some(a), Some(b)) = (ps.cell("PageScale"), ps.cell("DrawingScale")) {
                        let (paper, drawing) = (a.number().unwrap_or(0.0), b.number().unwrap_or(0.0));
                        if paper > 0.0 && drawing > 0.0 {
                            drawing_per_paper = clean(drawing / paper);
                        }
                        page.units = Unit::from_vsdx(&b.u).unwrap_or_default();
                    }
                }
                "Rel" => part = self.pkg.target_by_id(pages_part, rel_id(el)),
                _ => {}
            }
        }
        page.set_size(Size::new(clean(w_in * MM_PER_INCH), clean(h_in * MM_PER_INCH)));
        page.auto_size = auto_size;
        if tile_in.width > 0.0 && tile_in.height > 0.0 {
            page.tile = Size::new(clean(tile_in.width * MM_PER_INCH), clean(tile_in.height * MM_PER_INCH));
        }
        if part.is_empty() {
            to_paper(&mut page, drawing_per_paper);
            return page;
        }
        match parse_contents(self.pkg.part(&part), MAX_XML) {
            Ok(contents) => {
                let mut ctx = PageCtx::new(&mut page, part, h_in);
                self.convert_contents(&contents, &mut ctx);
                renumber_layer_members(&mut page, &layer_ix);
            }
            Err(e) => self.warn(format!("Page \"{name}\" could not be read: {e}")),
        }
        to_paper(&mut page, drawing_per_paper);
        page
    }

    /// Keeps the document part, the theme, masters, custom properties and any other part reachable
    /// from the document (except pages and windows, which are regenerated) for lossless export.
    fn store_document_pass_through(&self, doc: &mut Document) {
        let mut queue: VecDeque<String> = VecDeque::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut keep = |part: &str, queue: &mut VecDeque<String>| {
            if part.is_empty() || seen.contains(part) || !self.pkg.has_part(part) {
                return;
            }
            seen.insert(part.to_owned());
            queue.push_back(part.to_owned());
        };
        let rel_entry = |ty: &str, target: &str| {
            let mut o = serde_json::Map::new();
            o.insert("target".into(), Value::String(target.to_owned()));
            o.insert("type".into(), Value::String(ty.to_owned()));
            Value::Object(o)
        };
        let mut doc_rels = Vec::new();
        for r in self.pkg.rel_list(&self.doc_part) {
            if r.external || r.kind() == "pages" || r.kind() == "windows" {
                continue;
            }
            doc_rels.push(rel_entry(&r.ty, &r.target));
            keep(&r.target, &mut queue);
        }
        let mut package_rels = Vec::new();
        for r in self.pkg.rel_list("") {
            if r.external || r.kind() != "custom-properties" {
                continue;
            }
            package_rels.push(rel_entry(&r.ty, &r.target));
            keep(&r.target, &mut queue);
        }
        let (mut parts, mut types) = (serde_json::Map::new(), serde_json::Map::new());
        while let Some(part) = queue.pop_front() {
            parts.insert(part.clone(), binary_value(self.pkg.part(&part)));
            types.insert(part.clone(), Value::String(self.pkg.content_type(&part)));
            let rels = craft::opc::rels_path(&part);
            if self.pkg.has_part(&rels) {
                parts.insert(rels.clone(), binary_value(self.pkg.part(&rels)));
                types.insert(rels.clone(), Value::String(self.pkg.content_type(&rels)));
            }
            for r in self.pkg.rel_list(&part) {
                if !r.external {
                    keep(&r.target, &mut queue);
                }
            }
        }
        let mut pt = PassThrough::new();
        pt.insert("vsdx.document".into(), Value::String(self.doc_part.clone()));
        pt.insert("vsdx.documentXml".into(), binary_value(self.pkg.part(&self.doc_part)));
        pt.insert("vsdx.parts".into(), Value::Object(parts));
        pt.insert("vsdx.contentTypes".into(), Value::Object(types));
        pt.insert("vsdx.docRels".into(), Value::Array(doc_rels));
        pt.insert("vsdx.packageRels".into(), Value::Array(package_rels));
        if !self.theme_part.is_empty() {
            pt.insert("vsdx.theme".into(), Value::String(self.theme_part.clone()));
        }
        doc.pass_through = pt;
    }

    fn read_stencil(&mut self) -> Vec<StencilMaster> {
        let masters: Vec<Rc<MasterDef>> = self.masters.values().cloned().collect();
        let mut out = Vec::with_capacity(masters.len());
        for md in masters {
            let name = if md.name.is_empty() { &md.name_u } else { &md.name };
            let mut page = Page::new(name.as_str());
            let size = md.page_size_in;
            let size = if size.width <= 0.0 || size.height <= 0.0 { Size::new(4.0, 4.0) } else { size };
            page.set_size(Size::new(clean(size.width * MM_PER_INCH), clean(size.height * MM_PER_INCH)));
            {
                let mut ctx = PageCtx::new(&mut page, md.part.clone(), size.height);
                self.convert_contents(&md.contents, &mut ctx);
            }
            out.push(StencilMaster {
                id: md.id,
                name_u: md.name_u.clone(),
                name: md.name.clone(),
                prompt: md.prompt.clone(),
                icon: md.icon.clone(),
                page,
            });
        }
        if self.has_theme && self.themed_fallback.get() {
            self.warn("Some themed formatting could not be resolved from the theme and uses defaults.");
        }
        out
    }

    /// Converts the shapes of a page or master and applies its connects.
    fn convert_contents(&self, contents: &RawPageContents, ctx: &mut PageCtx<'_>) {
        if contents.too_deep {
            self.warn("Groups nested too deeply were cut; their innermost shapes are missing.");
        }
        for c in &contents.connects {
            if c.from_cell == "BeginX" || c.from_cell == "EndX" {
                ctx.glued.insert(c.from_sheet);
            }
        }
        self.convert_shapes(&contents.shapes, Affine::IDENTITY, None, None, ctx, 0);
        self.apply_connects(&contents.connects, ctx);
    }
}

/// The page's layers from the PageSheet's Layer section, in row order; the rows' IX values (what
/// shapes' `LayerMember` cells name).
/// The JSON payload DiagCraft wrote in the PageSheet's User rows `base`, `base_2`, `base_3`...
fn user_payload(ps: &RawShape, base: &str) -> Option<String> {
    let mut parts: BTreeMap<u64, String> = BTreeMap::new();
    for r in ps.sections.iter().filter(|s| s.n == "User").flat_map(|s| &s.rows) {
        let part = if r.n == base {
            Some(1)
        } else {
            r.n.strip_prefix(base).and_then(|rest| rest.strip_prefix('_')).and_then(|n| n.parse::<u64>().ok())
        };
        if let Some(part) = part {
            parts.insert(part, r.cell("Value").map(|c| c.v.clone()).unwrap_or_default());
        }
    }
    (!parts.is_empty()).then(|| parts.into_values().collect())
}

/// The linked tables and data graphics DiagCraft keeps in the PageSheet (damaged ones are left
/// out).
fn read_page_data(ps: &RawShape, page: &mut Page) {
    if let Some(links) = user_payload(ps, crate::tags::DATA_LINKS).and_then(|j| serde_json::from_str(&j).ok()) {
        page.data_links = links;
    }
    if let Some(graphics) = user_payload(ps, crate::tags::DATA_GRAPHICS).and_then(|j| serde_json::from_str(&j).ok()) {
        page.data_graphics = graphics;
    }
}

fn read_layers(ps: &RawShape, page: &mut Page) -> Vec<i32> {
    let mut rows: Vec<&crate::sheet::RawRow> =
        ps.sections.iter().filter(|s| s.n == "Layer" && !s.del).flat_map(|s| &s.rows).filter(|r| !r.del).collect();
    rows.sort_by_key(|r| r.ix);
    let flag = |r: &crate::sheet::RawRow, name: &str, default: bool| {
        r.cell(name).and_then(|c| c.number()).map_or(default, |v| v != 0.0)
    };
    page.layers = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let name = r.cell("Name").map(|c| c.v.clone()).filter(|n| !n.is_empty());
            Layer {
                name: name.unwrap_or_else(|| format!("Layer {}", i + 1)),
                visible: flag(r, "Visible", true),
                print: flag(r, "Print", true),
                lock: flag(r, "Lock", false),
            }
        })
        .collect();
    rows.iter().enumerate().map(|(i, r)| if r.ix < 0 { i as i32 } else { r.ix }).collect()
}

/// Maps the shapes' `LayerMember` row indexes onto the positions of [`read_layers`] (the same
/// unless the file skips indexes).
/// Brings a page read in drawing units to paper millimetres and records its scale.
fn to_paper(page: &mut Page, drawing_per_paper: f64) {
    if drawing_per_paper > 0.0 && (drawing_per_paper - 1.0).abs() > 1e-12 {
        scale_page(page, 1.0 / drawing_per_paper);
        page.scale = drawing_per_paper;
    }
}

fn renumber_layer_members(page: &mut Page, layer_ix: &[i32]) {
    if layer_ix.iter().enumerate().all(|(i, ix)| *ix == i as i32) {
        return;
    }
    for s in &mut page.shapes {
        let raw = s.text_value(names::LAYER_MEMBER);
        if raw.is_empty() {
            continue;
        }
        let members: Vec<usize> = raw
            .split([';', ','])
            .filter_map(|p| p.trim().parse::<i32>().ok())
            .filter_map(|ix| layer_ix.iter().position(|l| *l == ix))
            .collect();
        match format_layer_members(&members) {
            Some(v) => s.set_value(names::LAYER_MEMBER, v),
            None => {
                s.remove_cell(names::LAYER_MEMBER);
            }
        }
    }
}
