//! One `<Shape>`: pass-through cells and sections, the model's cells, sections, text and picture,
//! then 2-D or 1-D specifics, then the group's members.

use super::Writer;
use super::page::PageCtx;
use super::sections::{
    apply_section_cells, apply_text_format, is_section_cell, keeps_text_markup, run_formats, set_user_string,
    write_chunked_user_rows,
};
use super::sheet::{
    Cells, RawCell, RawSection, SectionSet, fragment_nodes, sections_from_xml, write_cell, write_section,
};
use super::util::{MM_PER_INCH, color_name, num, pt_str, value_text, writable_formula};
use crate::tags;
use craft::xml::{Node, Writer as Xml};
use diagcraft_model::text::{
    BOTTOM_MARGIN, BULLET, CHAR_FONT, HORZ_ALIGN, LEFT_MARGIN, LINE_SPACING, RIGHT_MARGIN, TOP_MARGIN, VERTICAL_ALIGN,
};
use diagcraft_model::{Shape, ShapeKind, names};
use std::collections::HashSet;

/// The WaveJSON source of a waveform.
const WAVE_JSON_CELL: &str = diagcraft_wave::WAVE_JSON_CELL;

/// Cells the writer always sets itself (pass-through copies are replaced).
const OWN_CELLS: [&str; 20] = [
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
];

/// Model cells written as ShapeSheet cells of the same name, as they are.
const PLAIN_CELLS: [&str; 19] = [
    names::LOCK_ASPECT,
    names::LOCK_MOVE_X,
    names::LOCK_MOVE_Y,
    names::LOCK_WIDTH,
    names::LOCK_HEIGHT,
    names::LOCK_ROTATE,
    names::LOCK_DELETE,
    names::LOCK_SELECT,
    names::LOCK_TEXT_EDIT,
    names::LOCK_FORMAT,
    names::COMMENT,
    names::LAYER_MEMBER,
    names::FILL_TRANS,
    names::LINE_TRANS,
    names::SHADOW_PATTERN,
    names::SHADOW_TRANS,
    "ShapeShdwType",
    names::FILL_GRADIENT,
    names::FILL_GRADIENT_DIR,
];

/// Model cells written elsewhere (Character / Paragraph rows, glue, groups) or not at all.
const SKIPPED_CELLS: [&str; 14] = [
    names::GROUP_ID,
    names::FILL_BKGND,
    names::FILL_GRADIENT_ANGLE,
    names::SHADOW_COLOR,
    names::SHADOW_OFFSET_X,
    names::SHADOW_OFFSET_Y,
    names::ROUTE_STYLE,
    names::CHAR_SIZE,
    names::CHAR_COLOR,
    names::CHAR_STYLE,
    CHAR_FONT,
    HORZ_ALIGN,
    LINE_SPACING,
    BULLET,
];

/// Text block cells kept as ShapeSheet cells although the importer did not list them.
fn is_text_cell(s: &Shape, key: &str) -> bool {
    (!s.is_connector() && (key == "TxtPinX" || key == "TxtPinY"))
        || [VERTICAL_ALIGN, LEFT_MARGIN, RIGHT_MARGIN, TOP_MARGIN, BOTTOM_MARGIN].contains(&key)
}

impl Writer<'_> {
    /// The model's cells that are plain ShapeSheet cells: those the importer listed (`vsdx.cells`), the
    /// text block cells and the Protection cells (`LockAspect`, `LockMoveX`, ...). Others are reported.
    fn plain_cells(&mut self, s: &Shape) -> Cells {
        let listed: HashSet<&str> =
            pt_str(&s.pass_through, "vsdx.cells").split(',').filter(|c| !c.is_empty()).collect();
        let mut cells = Cells::new();
        for (key, c) in &s.cells {
            if key.starts_with("Visio.")
                || is_section_cell(key)
                || OWN_CELLS.contains(&key.as_str())
                || SKIPPED_CELLS.contains(&key.as_str())
            {
                continue;
            }
            let plain = PLAIN_CELLS.contains(&key.as_str());
            if !plain && !listed.contains(key.as_str()) && !is_text_cell(s, key) {
                self.warn(&format!("Cells without a Visio equivalent (e.g. \"{key}\") were not exported."));
                continue;
            }
            cells.insert(key.clone(), RawCell::new(value_text(&c.value), writable_formula(&c.formula), ""));
        }
        cells
    }

    pub(super) fn write_shape(&mut self, w: &mut Xml, ctx: &mut PageCtx<'_>, s: &Shape) {
        let id = ctx.id(s);
        let mut secs = SectionSet { sections: sections_from_xml(pt_str(&s.pass_through, "vsdx.sections")) };
        let mut cells = self.plain_cells(s);
        apply_section_cells(s, &mut secs);
        apply_text_format(s, &mut secs);
        let waveform = s.kind == ShapeKind::Waveform;
        self.write_payload_rows(s, &mut secs);
        if matches!(s.kind, ShapeKind::Diamond | ShapeKind::Text | ShapeKind::Waveform) {
            set_user_string(&mut secs, tags::KIND, s.kind.name());
        }
        if s.is_connector() {
            self.write_connector(ctx, s, &mut cells, &mut secs);
        } else {
            self.write_2d(ctx, s, &mut cells, &mut secs);
        }
        if waveform {
            // The frame stays selectable but invisible.
            for sec in secs.sections.iter_mut().filter(|sec| sec.n == "Geometry") {
                sec.cells.insert("NoFill".into(), RawCell::value("1"));
                sec.cells.insert("NoLine".into(), RawCell::value("1"));
            }
        }
        line_cells(s, &mut cells);
        let foreign = if s.is_connector() { None } else { self.picture(s) };
        let foreign_rel = foreign.as_ref().map(|f| {
            picture_cells(s, &mut cells);
            self.add_media(f)
        });

        let name_u = self.unique_name(s, id);
        // A waveform is a group: its sub-shapes draw it with native geometry and text.
        let kind = if s.is_group() || waveform {
            "Group"
        } else if foreign.is_some() {
            "Foreign"
        } else {
            "Shape"
        };
        let styles = self.styles(s);
        w.tag("Shape")
            .attr("ID", id)
            .attr_opt("NameU", name_u.as_deref())
            .attr_opt("Name", name_u.as_deref())
            .attr("Type", kind)
            .attr("LineStyle", styles[0])
            .attr("FillStyle", styles[1])
            .attr("TextStyle", styles[2])
            .open();
        for (n, c) in &cells {
            write_cell(w, n, c);
        }
        // pass-through and model sections, then Connection, then Geometry
        let rank = |sec: &RawSection| match sec.n.as_str() {
            "Geometry" => 2,
            "Connection" => 1,
            _ => 0,
        };
        secs.sections.sort_by_key(rank);
        for sec in &secs.sections {
            write_section(w, sec);
        }
        write_text(w, s);
        if let (Some(f), Some(rid)) = (&foreign, &foreign_rel) {
            w.tag("ForeignData").attr("ForeignType", f.foreign_type).attr_opt("CompressionType", f.compression).open();
            w.tag("Rel").attr("r:id", rid).empty();
            w.close();
        }
        if waveform {
            self.write_waveform_children(w, ctx, s);
        }
        if s.is_group() {
            self.write_group_members(w, ctx, s);
        }
        w.close();
    }

    /// The drawn waveform (lDiagrams `writeWaveformChildren`): Path shapes for runs of equally
    /// styled paths and Text shapes for the labels, in the waveform's local frame, ids after the
    /// page's. The reader skips them (the WaveJSON is the source of truth).
    fn write_waveform_children(&mut self, w: &mut Xml, ctx: &mut PageCtx<'_>, s: &Shape) {
        let kids = diagcraft_wave::waveform_export_shapes(s);
        if kids.is_empty() {
            return;
        }
        let mut child = PageCtx::waveform_children(ctx.page, s.size().height);
        for k in &kids {
            child.ids.insert(k.shape.id, ctx.next_id);
            ctx.next_id += 1;
        }
        w.open("Shapes", &[]);
        for k in kids {
            let mut c = k.shape;
            if c.kind == ShapeKind::Text {
                for m in [LEFT_MARGIN, RIGHT_MARGIN, TOP_MARGIN, BOTTOM_MARGIN] {
                    c.set_value(m, 0);
                }
                let sections = format!(
                    "<Sections><Section N=\"Paragraph\"><Row IX=\"0\"><Cell N=\"HorzAlign\" V=\"{}\"/></Row></Section>\
                     <Section N=\"Character\"><Row IX=\"0\"><Cell N=\"Style\" V=\"{}\"/></Row></Section></Sections>",
                    diagcraft_wave::export_horz_align(k.h_align),
                    i32::from(k.bold)
                );
                c.pass_through.insert("vsdx.sections".into(), sections.into());
            }
            self.write_shape(w, &mut child, &c);
        }
        w.close();
    }

    /// Long `User.ld*` text payloads (WaveJSON, embedded data) as chunked rows.
    fn write_payload_rows(&mut self, s: &Shape, secs: &mut SectionSet) {
        if s.kind == ShapeKind::Waveform {
            write_chunked_user_rows(&WAVE_JSON_CELL[5..], &s.text_value(WAVE_JSON_CELL), secs);
        }
        for (key, c) in &s.cells {
            let Some(row) = key.strip_prefix("User.") else { continue };
            if !row.starts_with("ld") || row.contains('.') || (s.kind == ShapeKind::Waveform && key == WAVE_JSON_CELL) {
                continue;
            }
            let diagcraft_model::CellValue::Text(text) = &c.value else { continue };
            if c.formula.is_empty() && text.encode_utf16().count() > 2000 {
                write_chunked_user_rows(row, text, secs);
            }
        }
    }

    /// The imported NameU, made unique on the page (`Name.7`).
    fn unique_name(&mut self, s: &Shape, id: u32) -> Option<String> {
        let mut name = s.text_value("Visio.NameU");
        if name.is_empty() {
            return None;
        }
        if self.page_names.contains(&name) {
            name = format!("{name}.{id}");
        }
        self.page_names.insert(name.clone());
        Some(name)
    }

    /// Line / fill / text style ids: those of an imported shape when the style sheets were kept.
    fn styles(&self, s: &Shape) -> [i64; 3] {
        let mut styles = [0; 3];
        if self.preserved {
            for (slot, v) in styles.iter_mut().zip(pt_str(&s.pass_through, "vsdx.styles").split(',')) {
                *slot = v.trim().parse::<i64>().unwrap_or(0).max(0);
            }
        }
        styles
    }
}

/// LineWeight (mm -> in), LineColor, LinePattern and the arrows.
fn line_cells(s: &Shape, cells: &mut Cells) {
    let f = |n: &str| s.cell(n).map(|c| writable_formula(&c.formula)).unwrap_or_default();
    cells.insert("LineWeight".into(), RawCell::new(num(s.line_weight() / MM_PER_INCH), f(names::LINE_WEIGHT), ""));
    cells.insert("LineColor".into(), RawCell::new(color_name(s.line_color()), f(names::LINE_COLOR), ""));
    for (n, fallback) in [(names::LINE_PATTERN, 1.0), (names::BEGIN_ARROW, 0.0), (names::END_ARROW, 0.0)] {
        cells.insert(n.to_owned(), RawCell::new(num(s.number_or(n, fallback)), f(n), ""));
    }
}

/// The image box of a picture is the shape box.
fn picture_cells(s: &Shape, cells: &mut Cells) {
    let size = s.size();
    cells.insert("ImgOffsetX".into(), RawCell::new("0", "ImgWidth*0", ""));
    cells.insert("ImgOffsetY".into(), RawCell::new("0", "ImgHeight*0", ""));
    cells.insert("ImgWidth".into(), RawCell::new(num(size.width / MM_PER_INCH), "Width*1", ""));
    cells.insert("ImgHeight".into(), RawCell::new(num(size.height / MM_PER_INCH), "Height*1", ""));
}

/// `<Text>`: the imported markup (character / paragraph runs, fields) when the text is unchanged,
/// else the plain text.
fn write_text(w: &mut Xml, s: &Shape) {
    let raw = pt_str(&s.pass_through, "vsdx.textXml");
    let unchanged = keeps_text_markup(s);
    let nodes = if unchanged { fragment_nodes(raw) } else { None };
    if s.text.is_empty() && nodes.is_none() {
        return;
    }
    w.open("Text", &[]);
    match nodes {
        Some(nodes) => {
            for n in &nodes {
                match n {
                    Node::El(el) => w.tree(el),
                    Node::Text(t) | Node::CData(t) => w.text(t),
                    Node::Pi { .. } | Node::Comment(_) => {}
                }
            }
        }
        None => {
            // characters XML 1.0 cannot carry
            let writable = |c: &char| *c >= ' ' || *c == '\n' || *c == '\t';
            let runs = diagcraft_model::runs::runs(s);
            if runs.is_empty() {
                w.text(&s.text.chars().filter(writable).collect::<String>());
            } else {
                // each part after its <cp IX>: 0 for the shape's format, else its Character row
                let formats = run_formats(s);
                let chars: Vec<char> = s.text.chars().collect();
                let mut at = 0;
                let part = |w: &mut Xml, ix: usize, from: usize, to: usize| {
                    if from < to {
                        w.empty("cp", &[("IX", &ix.to_string())]);
                        w.text(&chars[from..to].iter().filter(|c| writable(c)).collect::<String>());
                    }
                };
                for r in &runs {
                    part(w, 0, at, r.start);
                    let ix = formats.iter().position(|f| *f == r.format).map_or(0, |i| i + 1);
                    part(w, ix, r.start, r.end);
                    at = r.end;
                }
                part(w, 0, at, chars.len());
            }
        }
    }
    w.close();
}
