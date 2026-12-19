//! Shapes: master inheritance, the VSDX transform chain, kinds, formatting cells, pass-through,
//! groups and pictures.

use super::geometry::{convert_connections, is_ellipse, is_rectangle, only_straight};
use super::style::{StyleKind, num_of};
use super::{MasterDef, Reader};
use crate::sheet::{RawCell, RawRow, RawSection, RawShape, merge_shape, sections_to_xml};
use crate::tags;
use crate::units::{MM_PER_INCH, binary_value, clean, parse_number};
use diagcraft_model::kurbo::{Affine, Point, Size, Vec2};
use diagcraft_model::runs::{self, CharFormat};
use diagcraft_model::{Cell, CellValue, Color, Page, Shape, ShapeId, ShapeKind, names};
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;

/// The page being filled.
pub(super) struct PageCtx<'p> {
    pub page: &'p mut Page,
    /// The contents part (page or master) the shapes come from (picture media relationships).
    pub part: String,
    /// VSDX page inches (y up) -> page mm (y down).
    pub to_page: Affine,
    /// VSDX id -> index in `page.shapes`.
    pub by_visio_id: HashMap<i32, usize>,
    /// Shapes that are the FromSheet of a begin/end Connect.
    pub glued: HashSet<i32>,
    /// VSDX id -> Connection row names (row order).
    pub connection_names: HashMap<i32, Vec<String>>,
}

impl<'p> PageCtx<'p> {
    pub(super) fn new(page: &'p mut Page, part: String, page_height_in: f64) -> Self {
        PageCtx {
            page,
            part,
            to_page: Affine::new([MM_PER_INCH, 0.0, 0.0, -MM_PER_INCH, 0.0, page_height_in * MM_PER_INCH]),
            by_visio_id: HashMap::new(),
            glued: HashSet::new(),
            connection_names: HashMap::new(),
        }
    }
}

/// Cells consumed by the transform and the formatting cells (not passed through).
const CONSUMED: [&str; 31] = [
    "PinX",
    "PinY",
    "Width",
    "Height",
    "LocPinX",
    "LocPinY",
    "Angle",
    "FlipX",
    "FlipY",
    "BeginX",
    "BeginY",
    "EndX",
    "EndY",
    "FillForegnd",
    "FillPattern",
    "LineColor",
    "LinePattern",
    "LineWeight",
    "BeginArrow",
    "EndArrow",
    "FillForegndTrans",
    "LineColorTrans",
    "ShdwPattern",
    "ShdwForegnd",
    "ShdwForegndTrans",
    "ShapeShdwOffsetX",
    "ShapeShdwOffsetY",
    "FillGradientEnabled",
    "FillGradientDir",
    "FillGradientAngle",
    "FillBkgnd",
];

/// A raw value as a cell value: a finite number, else the text.
fn raw_value(c: &RawCell) -> CellValue {
    match parse_number(&c.v) {
        Some(d) => CellValue::Number(d),
        None => CellValue::Text(c.v.clone()),
    }
}

/// A cell holding `value` with the formula of `src` when it is a real formula.
fn styled(value: impl Into<CellValue>, src: Option<&RawCell>) -> Cell {
    let f = src.filter(|c| !diagcraft_formula::is_literal_formula(&c.f)).map(|c| c.f.clone()).unwrap_or_default();
    Cell::with_formula(value, f)
}

/// The VSDX local -> parent transform of a sheet (inches, y up).
fn visio_local_to_parent(s: &RawShape) -> Affine {
    let w = s.number("Width", 0.0);
    let h = s.number("Height", 0.0);
    let sign = |name: &str| if s.number(name, 0.0) != 0.0 { -1.0 } else { 1.0 };
    Affine::translate(Vec2::new(s.number("PinX", 0.0), s.number("PinY", 0.0)))
        * Affine::rotate(s.number("Angle", 0.0))
        * Affine::scale_non_uniform(sign("FlipX"), sign("FlipY"))
        * Affine::translate(Vec2::new(-s.number("LocPinX", w / 2.0), -s.number("LocPinY", h / 2.0)))
}

/// The model kind recorded by the writer (`User.ldKind`) for kinds the format has no geometry for.
fn kind_tag(eff: &RawShape) -> Option<ShapeKind> {
    let user = eff.section("User")?;
    user.rows
        .iter()
        .filter(|r| r.n == tags::KIND)
        .filter_map(|r| r.cell("Value"))
        .filter_map(|v| ShapeKind::from_name(&v.v))
        .rfind(|k| !matches!(k, ShapeKind::Connector | ShapeKind::Path))
}

/// Joins chunked text payloads of DiagCraft's own User cells (`User.ldWaveJSON`, `ldWaveJSON_2`,
/// ...) back into one cell each.
fn join_chunked_cells(s: &mut Shape) {
    static PART: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^(User\.ld[A-Za-z0-9]+)_(\d+)$").ok());
    let Some(re) = PART.as_ref() else { return };
    // base cell -> part number -> (cell name, text)
    let mut parts: BTreeMap<String, BTreeMap<u64, (String, String)>> = BTreeMap::new();
    for (key, cell) in &s.cells {
        let Some(m) = re.captures(key) else { continue };
        let (Some(base), Some(n)) = (m.get(1), m.get(2).and_then(|n| n.as_str().parse::<u64>().ok())) else {
            continue;
        };
        if s.cells.contains_key(base.as_str()) {
            parts.entry(base.as_str().to_owned()).or_default().insert(n, (key.clone(), cell.value.to_text()));
        }
    }
    for (base, chunks) in parts {
        let mut text = s.text_value(&base);
        for (key, chunk) in chunks.into_values() {
            text.push_str(&chunk);
            s.cells.remove(&key);
        }
        s.set_value(base, text);
    }
}

/// Format of picture bytes from their magic, falling back to the media part's extension.
fn sniff_format(b: &[u8], suffix: &str) -> String {
    let starts = |m: &[u8], at: usize| b.get(at..at + m.len()) == Some(m);
    let f = if starts(b"\x89PNG", 0) {
        "png"
    } else if starts(b"\xFF\xD8\xFF", 0) {
        "jpeg"
    } else if starts(b"GIF8", 0) {
        "gif"
    } else if starts(b"BM", 0) {
        "bmp"
    } else if starts(b"RIFF", 0) && starts(b"WEBP", 8) {
        "webp"
    } else if starts(b" EMF", 40) {
        "emf"
    } else if starts(b"\xD7\xCD\xC6\x9A", 0) || starts(b"\x01\x00\x09\x00", 0) {
        "wmf"
    } else if starts(b"II*\x00", 0) || starts(b"MM\x00*", 0) {
        "tiff"
    } else {
        ""
    };
    if !f.is_empty() {
        return f.to_owned();
    }
    let head = String::from_utf8_lossy(&b[..b.len().min(1024)]).trim().to_lowercase();
    let head4k = String::from_utf8_lossy(&b[..b.len().min(4096)]).to_lowercase();
    if head.contains("<svg") || (head.starts_with("<?xml") && head4k.contains("<svg")) {
        return "svg".into();
    }
    match suffix.to_lowercase().as_str() {
        "jpg" => "jpeg".into(),
        "tif" => "tiff".into(),
        "svgz" => "svg".into(),
        s => s.to_owned(),
    }
}

/// What a shape is converted from.
struct Source<'a> {
    eff: &'a RawShape,
    master: Option<&'a MasterDef>,
}

impl Reader {
    /// The bytes of a `Foreign` shape's picture (from the instance, else its master), with the
    /// media part's extension.
    fn foreign_bytes(&self, r: &RawShape, part: &str) -> Option<(Vec<u8>, String)> {
        if r.foreign_type == "Object" || r.foreign_type == "Ink" {
            return None;
        }
        if !r.foreign_inline.is_empty() {
            return Some((r.foreign_inline.clone(), String::new()));
        }
        if r.foreign_rel.is_empty() || part.is_empty() {
            return None;
        }
        let target = self.pkg.target_by_id(part, &r.foreign_rel);
        let ext = target.rsplit_once('.').map(|(_, e)| e.to_owned()).unwrap_or_default();
        let bytes = self.pkg.part(&target);
        (!bytes.is_empty()).then(|| (bytes.to_vec(), ext))
    }

    /// Converts `shapes` (and the members of groups) onto the page. `parent` maps the parent's
    /// VSDX local frame to VSDX page inches; `group` is the model group they belong to.
    pub(super) fn convert_shapes(
        &self,
        shapes: &[RawShape],
        parent: Affine,
        master_ctx: Option<&Rc<MasterDef>>,
        group: Option<ShapeId>,
        ctx: &mut super::shape::PageCtx<'_>,
        depth: usize,
    ) {
        if depth > crate::sheet::MAX_GROUP_DEPTH {
            return;
        }
        for inst in shapes {
            let mut md: Option<Rc<MasterDef>> = master_ctx.cloned();
            if inst.master >= 0 {
                md = self.masters.get(&inst.master).cloned();
                if md.is_none() {
                    self.warn("A shape references a missing master; it was imported without inheritance.");
                }
            }
            let base: Option<&RawShape> = md.as_deref().and_then(|m| {
                if inst.master_shape >= 0 {
                    m.shape(inst.master_shape)
                } else if inst.master >= 0 {
                    m.contents.shapes.first()
                } else {
                    None
                }
            });
            let merged;
            let eff: &RawShape = match base {
                Some(b) => {
                    merged = merge_shape(b, inst);
                    &merged
                }
                None => inst,
            };
            if eff.kind == "Guide" {
                continue;
            }
            let mut picture = None;
            if eff.kind == "Foreign" {
                picture = self.foreign_bytes(inst, &ctx.part).or_else(|| {
                    let m = md.as_deref()?;
                    self.foreign_bytes(base?, &m.part)
                });
                if picture.is_none() {
                    self.warn("Embedded OLE objects and ink are not supported yet and were skipped.");
                    continue;
                }
            }
            let local = parent * visio_local_to_parent(eff);
            let mut shape = self.convert_shape(&Source { eff, master: md.as_deref() }, local, parent, ctx);
            if let Some(g) = group {
                shape.set_value(names::GROUP_ID, g.to_string());
            }
            join_chunked_cells(&mut shape);
            if let Some((bytes, ext)) = picture {
                self.set_picture(&mut shape, &bytes, &ext);
            }
            let id = shape.id;
            let waveform = shape.kind == ShapeKind::Waveform;
            if waveform {
                restore_waveform(&mut shape);
            }
            ctx.page.shapes.push(shape);
            ctx.by_visio_id.insert(eff.id, ctx.page.shapes.len() - 1);
            if waveform || eff.kind != "Group" {
                // Waveforms written by the writer: the WaveJSON is the source of truth; the
                // group's sub-shapes are only its rendition for VSDX.
                continue;
            }
            if inst.has_children {
                self.convert_shapes(&inst.children, local, md.as_ref(), Some(id), ctx, depth + 1);
            } else if let Some(b) = base.filter(|b| b.has_children) {
                self.convert_shapes(&b.children, local, None, Some(id), ctx, depth + 1);
            }
        }
    }

    /// A picture: the encoded bytes travel with the shape (`ld.picture`, `ld.pictureFormat`).
    /// Metafiles (EMF, WMF) are checked with `craft::metafile`, which draws them as vectors.
    fn set_picture(&self, shape: &mut Shape, bytes: &[u8], ext: &str) {
        let format = sniff_format(bytes, ext);
        if matches!(format.as_str(), "emf" | "wmf") {
            match craft::metafile::parse(bytes) {
                Ok(p) if p.truncated || p.skipped_records > 0 => {
                    self.warn("Parts of a metafile picture (EMF/WMF) could not be read and are not drawn.");
                }
                Ok(_) => {}
                Err(_) => self.warn("A metafile picture (EMF/WMF) could not be read and is drawn as a placeholder."),
            }
        }
        shape.pass_through.insert("ld.picture".into(), binary_value(bytes));
        shape.pass_through.insert("ld.pictureFormat".into(), Value::String(format));
    }

    /// One shape. `local` maps the shape's VSDX local frame, `parent` its parent's frame, to
    /// VSDX page inches.
    fn convert_shape(&self, src: &Source<'_>, local: Affine, parent: Affine, ctx: &mut PageCtx<'_>) -> Shape {
        let eff = src.eff;
        let is_group = eff.kind == "Group";
        let one_d = eff.cell("BeginX").is_some() && eff.cell("EndX").is_some() && !is_group;
        let obj_type = eff.number("ObjType", 0.0) as i64;
        let connector_master = src.master.is_some_and(|m| m.name_u.to_lowercase().contains("connector"));
        let as_connector =
            one_d && (ctx.glued.contains(&eff.id) || (obj_type & 2) != 0 || connector_master || only_straight(eff));
        self.connector_ctx.set(one_d);

        let mut shape = if as_connector {
            self.connector_shape(eff, parent, ctx, (obj_type & 2) != 0 || connector_master)
        } else {
            self.box_shape(eff, local, ctx, one_d)
        };
        self.line_and_text(&mut shape, eff);
        if eff.has_text {
            shape.text.clone_from(&eff.text);
        }
        self.identity_and_pass_through(&mut shape, src);
        shape.remove_cell(&format!("User.{}", tags::KIND));
        shape
    }

    fn connector_shape(&self, eff: &RawShape, parent: Affine, ctx: &PageCtx<'_>, dynamic: bool) -> Shape {
        let mut shape = Shape::new(ShapeKind::Connector);
        let n = |name: &str| eff.number(name, 0.0);
        for (i, (x, y)) in [("BeginX", "BeginY"), ("EndX", "EndY")].into_iter().enumerate() {
            let p = ctx.to_page * (parent * Point::new(n(x), n(y)));
            shape.ends[i].point = Point::new(clean(p.x), clean(p.y));
        }
        let straight = n("ConLineRouteExt") == 1.0 || n("ShapeRouteStyle") == 16.0;
        let style = match () {
            _ if !dynamic || straight => "straight",
            _ if n("ConLineRouteExt") == 2.0 => diagcraft_routing::CURVED,
            _ => "orthogonal",
        };
        shape.set_value(names::ROUTE_STYLE, style);
        shape
    }

    /// A 2-D shape (or a 1-D shape that is not a connector): box, kind, geometry, fill.
    fn box_shape(&self, eff: &RawShape, local: Affine, ctx: &mut PageCtx<'_>, one_d: bool) -> Shape {
        let (w_in, h_in) = (eff.number("Width", 0.0), eff.number("Height", 0.0));
        // The model's local frame: mm, y down, origin top-left of the box. T = ours -> page mm.
        let from_ours = Affine::new([1.0 / MM_PER_INCH, 0.0, 0.0, -1.0 / MM_PER_INCH, 0.0, h_in]);
        let t = ctx.to_page * local * from_ours;
        let [m11, m12, m21, m22, _, _] = t.as_coeffs();
        let (mut fx, fy) = (eff.number("FlipX", 0.0) != 0.0, eff.number("FlipY", 0.0) != 0.0);
        let sx = if fx { -1.0 } else { 1.0 };
        let sy = if fy { -1.0 } else { 1.0 };
        let mut ax = Vec2::new(m11 * sx, m12 * sx);
        let ay = Vec2::new(m21 * sy, m22 * sy);
        if ax.x * ay.y - ax.y * ay.x < 0.0 {
            // Flip parity inherited from a flipped group.
            fx = !fx;
            ax = -ax;
        }
        let mut angle = ax.y.atan2(ax.x).to_degrees();
        if angle <= -180.0 {
            angle += 360.0;
        }
        let (w_mm, h_mm) = (w_in * MM_PER_INCH, h_in * MM_PER_INCH);
        let centre = t * Point::new(w_mm / 2.0, h_mm / 2.0);

        let geom = self.convert_geometry(eff, w_in, h_in);
        let is_group = eff.kind == "Group";
        let mut kind = if is_group { ShapeKind::Group } else { ShapeKind::Path };
        if !is_group && is_rectangle(&geom, w_mm, h_mm) {
            kind = ShapeKind::Rectangle;
        } else if !is_group && is_ellipse(&geom, w_mm, h_mm) {
            kind = ShapeKind::Ellipse;
        }
        if let Some(k) = kind_tag(eff) {
            kind = k;
        }
        let mut shape = Shape::new(kind);
        shape.set_pin(Point::new(clean(centre.x), clean(centre.y)));
        shape.set_size(Size::new(clean(w_mm.abs()), clean(h_mm.abs())));
        shape.set_value(names::ANGLE, clean(angle));
        if fx {
            shape.set_value(names::FLIP_X, 1);
        }
        if fy {
            shape.set_value(names::FLIP_Y, 1);
        }
        if matches!(kind, ShapeKind::Path | ShapeKind::Group) {
            shape.geometry = geom;
        }
        shape.ref_size = shape.size();
        shape.connections = convert_connections(eff, h_in);
        if let Some(cs) = eff.section("Connection") {
            ctx.connection_names.insert(eff.id, cs.rows.iter().filter(|r| !r.del).map(|r| r.n.clone()).collect());
        }
        if !one_d {
            // Size formulas of 1-D shapes reference Begin/End cells that are not kept.
            for c in [names::WIDTH, names::HEIGHT] {
                if let Some(rc) = eff.cell(c)
                    && !diagcraft_formula::is_literal_formula(&rc.f)
                {
                    let v = shape.number(c);
                    shape.set_cell(c, Cell::with_formula(v, rc.f.clone()));
                }
            }
        }
        let fill = self.lookup(eff, "FillForegnd", StyleKind::Fill);
        shape.set_cell(names::FILL_FOREGND, styled(self.color(fill.as_ref(), "#ffffff"), fill.as_ref()));
        let pattern = self.lookup(eff, "FillPattern", StyleKind::Fill);
        shape.set_cell(names::FILL_PATTERN, styled(num_of(pattern.as_ref(), 1.0), pattern.as_ref()));
        self.effects(&mut shape, eff);
        shape
    }

    /// Fill transparency and the drop shadow (offsets from inches, y up, to mm, y down); cells at
    /// their defaults are left out.
    fn effects(&self, shape: &mut Shape, eff: &RawShape) {
        let fill = |name: &str| self.lookup(eff, name, StyleKind::Fill);
        for (vsdx, model) in [
            ("FillForegndTrans", names::FILL_TRANS),
            ("ShdwPattern", names::SHADOW_PATTERN),
            ("ShdwForegndTrans", names::SHADOW_TRANS),
        ] {
            let c = fill(vsdx);
            let v = num_of(c.as_ref(), 0.0);
            if v != 0.0 {
                shape.set_cell(model, styled(v, c.as_ref()));
            }
        }
        self.gradient(shape, eff);
        if shape.number_or(names::SHADOW_PATTERN, 0.0) == 0.0 {
            return;
        }
        let c = fill("ShdwForegnd");
        shape.set_cell(names::SHADOW_COLOR, styled(self.color(c.as_ref(), "#808080"), c.as_ref()));
        let (x, y) = (fill("ShapeShdwOffsetX"), fill("ShapeShdwOffsetY"));
        let (x_in, y_in) = (num_of(x.as_ref(), 0.0), num_of(y.as_ref(), 0.0));
        if x_in != 0.0 || y_in != 0.0 {
            shape.set_value(names::SHADOW_OFFSET_X, clean(x_in * MM_PER_INCH));
            shape.set_value(names::SHADOW_OFFSET_Y, clean(-y_in * MM_PER_INCH));
        }
    }

    /// A gradient fill the shape (or its master) turns on itself: its colours from the first and
    /// last FillGradient stops, else from FillForegnd and FillBkgnd; its angle in degrees.
    /// Gradients that come only from styles or the theme are left out.
    fn gradient(&self, shape: &mut Shape, eff: &RawShape) {
        let on = eff.cell("FillGradientEnabled").filter(|c| !c.is_themed()).and_then(RawCell::number);
        if on.unwrap_or(0.0) == 0.0 {
            // a fill pattern draws over the background colour
            if shape.fill_pattern() >= 2 {
                let c = self.lookup(eff, "FillBkgnd", StyleKind::Fill);
                shape.set_value(names::FILL_BKGND, self.color(c.as_ref(), "#ffffff"));
            }
            return;
        }
        shape.set_value(names::FILL_GRADIENT, 1.0);
        let dir = eff.cell("FillGradientDir").and_then(RawCell::number).unwrap_or(0.0);
        if dir != 0.0 {
            shape.set_value(names::FILL_GRADIENT_DIR, dir);
        }
        if let Some(rad) = eff.cell("FillGradientAngle").and_then(RawCell::number) {
            shape.set_value(names::FILL_GRADIENT_ANGLE, clean(rad.to_degrees()));
        }
        let stops: Vec<&RawRow> = eff
            .sections
            .iter()
            .filter(|s| s.n == "FillGradient" && !s.del)
            .flat_map(|s| s.rows.iter().filter(|r| !r.del))
            .collect();
        let stop = |r: &RawRow| self.color(r.cells.get("GradientStopColor"), "#ffffff");
        match (stops.first(), stops.last()) {
            (Some(first), Some(last)) if stops.len() >= 2 => {
                shape.set_value(names::FILL_FOREGND, stop(first));
                shape.set_value(names::FILL_BKGND, stop(last));
            }
            _ => {
                let c = self.lookup(eff, "FillBkgnd", StyleKind::Fill);
                shape.set_value(names::FILL_BKGND, self.color(c.as_ref(), "#ffffff"));
            }
        }
    }

    /// Line and text formatting (shared by 1-D and 2-D shapes).
    fn line_and_text(&self, shape: &mut Shape, eff: &RawShape) {
        let line = |name: &str| self.lookup(eff, name, StyleKind::Line);
        let c = line("LineColor");
        shape.set_cell(names::LINE_COLOR, styled(self.color(c.as_ref(), "#000000"), c.as_ref()));
        let c = line("LinePattern");
        shape.set_cell(names::LINE_PATTERN, styled(num_of(c.as_ref(), 1.0), c.as_ref()));
        let c = line("LineColorTrans");
        if num_of(c.as_ref(), 0.0) != 0.0 {
            shape.set_cell(names::LINE_TRANS, styled(num_of(c.as_ref(), 0.0), c.as_ref()));
        }
        let c = line("LineWeight");
        shape.set_cell(names::LINE_WEIGHT, styled(clean(num_of(c.as_ref(), 0.01) * MM_PER_INCH), c.as_ref()));
        let c = line("BeginArrow");
        shape.set_cell(names::BEGIN_ARROW, styled(num_of(c.as_ref(), 0.0), c.as_ref()));
        let c = line("EndArrow");
        shape.set_cell(names::END_ARROW, styled(num_of(c.as_ref(), 0.0), c.as_ref()));

        let size = self.lookup_char(eff, "Size", "Character");
        let inches = num_of(size.as_ref(), 0.0);
        let inches = if inches > 0.0 { inches } else { 12.0 / 72.0 };
        shape.set_cell(names::CHAR_SIZE, styled(clean(inches * 72.0), size.as_ref()));
        let color = self.lookup_char(eff, "Color", "Character");
        shape.set_cell(names::CHAR_COLOR, styled(self.color(color.as_ref(), "#000000"), color.as_ref()));
        let style = self.lookup_char(eff, "Style", "Character"); // bold / italic / underline bits
        let bits = (num_of(style.as_ref(), 0.0) as i64 & 7) as i32;
        if bits != 0 {
            shape.set_cell(names::CHAR_STYLE, styled(bits, style.as_ref()));
        }
        self.read_text_format(shape, eff);
    }

    /// Identity cells, ShapeSheet cells and sections as cells, raw pass-through and diagnostics.
    fn identity_and_pass_through(&self, shape: &mut Shape, src: &Source<'_>) {
        let eff = src.eff;
        shape.set_value("Visio.ID", eff.id);
        if !eff.name_u.is_empty() {
            shape.set_value("Visio.NameU", eff.name_u.as_str());
        }
        if let Some(m) = src.master {
            shape.set_value("Visio.Master", m.name_u.as_str());
        }
        if eff.kind == "Group" {
            shape.set_value("Visio.Type", "Group");
        }
        let mut visio_cells = Vec::new();
        for (k, c) in &eff.cells {
            if CONSUMED.contains(&k.as_str()) {
                continue;
            }
            shape.set_cell(k.as_str(), Cell::with_formula(raw_value(c), c.f.clone()));
            visio_cells.push(k.as_str());
        }
        if !visio_cells.is_empty() {
            shape.pass_through.insert("vsdx.cells".into(), Value::String(visio_cells.join(",")));
        }
        for sec in eff.sections.iter().filter(|s| !s.del) {
            section_cells(shape, sec);
        }
        // Raw data for lossless export: sections not modelled (merged with the master), style
        // ids and the text markup.
        let keep: Vec<RawSection> =
            eff.sections.iter().filter(|s| !s.del && s.n != "Geometry" && s.n != "Connection").cloned().collect();
        if !keep.is_empty() {
            shape.pass_through.insert("vsdx.sections".into(), Value::String(sections_to_xml(&keep)));
        }
        shape.pass_through.insert(
            "vsdx.styles".into(),
            Value::String(format!("{},{},{}", eff.line_style, eff.fill_style, eff.text_style)),
        );
        if eff.has_text && !eff.text_xml.is_empty() {
            shape.pass_through.insert("vsdx.text".into(), Value::String(eff.text.clone()));
            shape.pass_through.insert("vsdx.textXml".into(), Value::String(eff.text_xml.clone()));
        }
        self.read_runs(shape, eff);
        if eff.cell("TxtAngle").and_then(RawCell::number).is_some_and(|a| a != 0.0) {
            self.warn("Rotated text blocks are drawn with the shape's rotation.");
        }
        if self.num(eff, "FillPattern", 1.0, StyleKind::Fill) > 40.0 {
            self.warn("Unknown fill patterns are drawn as solid fills.");
        }
    }
}

impl Reader {
    /// The text's character runs: the `<cp IX>` markers of the text and the Character rows they
    /// name (only what differs from the shape's own format: row 0).
    fn read_runs(&self, shape: &mut Shape, eff: &RawShape) {
        shape.remove_cell(runs::RUNS);
        let Some(section) = eff.section("Character").filter(|c| c.rows.len() > 1) else { return };
        if !eff.has_text {
            return;
        }
        let marks = crate::sheet::char_marks(&eff.text_xml);
        if marks.iter().all(|(_, ix)| *ix == 0) {
            return;
        }
        let base = runs::base_format(shape);
        let (base_color, base_size) = (shape.text_color(), shape.char_size());
        let format = |ix: i32| -> CharFormat {
            let Some(row) = section.row(ix).filter(|_| ix > 0) else { return base };
            let style = row.cells.get("Style").and_then(RawCell::number).map_or(base.style, |v| (v as i64 & 7) as u8);
            let color = row
                .cells
                .get("Color")
                .and_then(|c| Color::parse(&self.color(Some(c), "")))
                .filter(|c| *c != base_color);
            let size_pt = row
                .cells
                .get("Size")
                .and_then(RawCell::number)
                .map(|inches| clean(inches * 72.0))
                .filter(|pt| *pt > 0.0 && (pt - base_size).abs() > 1e-6);
            CharFormat { style, color, size_pt }
        };
        let len = shape.text.chars().count();
        let mut formats = vec![base; len];
        for (i, &(start, ix)) in marks.iter().enumerate() {
            let end = marks.get(i + 1).map_or(len, |m| m.0).min(len);
            let f = format(ix);
            for slot in formats.iter_mut().take(end).skip(start) {
                *slot = f;
            }
        }
        runs::set_char_formats(shape, &formats);
        shape.pass_through.insert("vsdx.runs".into(), Value::String(shape.text_value(runs::RUNS).to_owned()));
    }
}

/// User and Property rows as `User.<name>` / `Prop.<name>` cells (with `Prop.<name>.Label`);
/// Hyperlink, Actions, Control and Scratch rows as `<Section>.<row>.<cell>` cells.
fn section_cells(shape: &mut Shape, sec: &RawSection) {
    let user = sec.n == "User";
    let prop = sec.n == "Property";
    if user || prop {
        let prefix = if user { "User." } else { "Prop." };
        for r in sec.rows.iter().filter(|r| !r.del && !r.n.is_empty()) {
            if let Some(v) = r.cell("Value") {
                shape.set_cell(format!("{prefix}{}", r.n), Cell::with_formula(raw_value(v), v.f.clone()));
            }
            if prop && let Some(l) = r.cell("Label").filter(|l| !l.v.is_empty()) {
                shape.set_cell(format!("{prefix}{}.Label", r.n), Cell::with_formula(l.v.as_str(), l.f.clone()));
            }
        }
    } else if matches!(sec.n.as_str(), "Hyperlink" | "Actions" | "Control" | "Scratch") {
        for r in sec.rows.iter().filter(|r| !r.del) {
            let row_key = if r.n.is_empty() { r.ix.to_string() } else { r.n.clone() };
            for (k, c) in &r.cells {
                shape.set_cell(format!("{}.{row_key}.{k}", sec.n), Cell::with_formula(raw_value(c), c.f.clone()));
            }
        }
    }
}

/// A waveform written by the writer: its WaveJSON (in `User.ldWaveJSON`) is what it draws; the
/// transition connection points are recomputed from it (lDiagrams `restoreWaveform`).
fn restore_waveform(s: &mut Shape) {
    if !s.has_cell(diagcraft_wave::WAVE_JSON_CELL) {
        s.set_value(diagcraft_wave::WAVE_JSON_CELL, "");
    }
    s.remove_cell("Visio.Type");
    s.ref_size = s.size();
    diagcraft_wave::sync_waveform_shape(s);
}
