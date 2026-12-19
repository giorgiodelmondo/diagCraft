//! 2-D shapes: the box (pin, size, angle, flips), fill, the text block of symbol labels, geometry
//! and connection points (with the rows generated for perimeter glue).

use super::Writer;
use super::geometry::{Frame, geometry_section, model_sections};
use super::page::{PageCtx, flip};
use super::sections::set_user_string;
use super::sheet::{Cells, RawCell, RawRow, RawSection, SectionSet};
use super::util::{MM_PER_INCH, color_name, num, writable_formula};
use crate::tags;
use diagcraft_labels::{has_symbol_label, shape_text_block};
use diagcraft_model::kurbo::{Affine, Vec2};
use diagcraft_model::{Shape, ShapeKind, names};
use std::f64::consts::PI;

fn put(cells: &mut Cells, n: &str, v: f64, f: &str) {
    cells.insert(n.to_owned(), RawCell::new(num(v), f, ""));
}

fn formula_of(s: &Shape, name: &str) -> String {
    s.cell(name).map(|c| writable_formula(&c.formula)).unwrap_or_default()
}

/// IEEE remainder of `a` by 2π (the angle in (-π, π]).
fn remainder_2pi(a: f64) -> f64 {
    let tau = 2.0 * PI;
    a - (a / tau).round() * tau
}

/// Angle (radians, VSDX) and flips of `s` in the frame of its parent.
fn orientation(ctx: &PageCtx<'_>, s: &Shape) -> (f64, bool, bool) {
    let mut a = -s.angle().to_radians();
    let (mut fx, mut fy) = (s.flip_x(), s.flip_y());
    if ctx.nested {
        // Relative to the parent group: M = parent^-1 * (rotation * flip).
        let own = Affine::rotate(a) * Affine::scale_non_uniform(flip(fx), flip(fy));
        let mut m = ctx.parent_linear.inverse() * own;
        fy = false;
        fx = m.determinant() < 0.0;
        if fx {
            m *= Affine::scale_non_uniform(-1.0, 1.0);
        }
        let c = m.as_coeffs();
        a = c[1].atan2(c[0]);
    }
    (remainder_2pi(a), fx, fy)
}

/// A symbol label (library text block, `User.ldTxt*`) becomes the ShapeSheet text block: TxtPin in
/// shape-local inches (y up from the bottom left), text box = label box.
fn symbol_text_block(s: &Shape, cells: &mut Cells) {
    if !has_symbol_label(s) {
        return;
    }
    let Some(tb) = shape_text_block(s) else { return };
    let size = s.size();
    let frame = Affine::translate(s.pin().to_vec2())
        * Affine::rotate(s.angle().to_radians())
        * Affine::scale_non_uniform(flip(s.flip_x()), flip(s.flip_y()))
        * Affine::translate(Vec2::new(-size.width / 2.0, -size.height / 2.0));
    if frame.determinant().abs() < 1e-300 {
        return;
    }
    let local = frame.inverse() * tb.center; // mm, y down
    let (tw, th) = (tb.size.width / MM_PER_INCH, tb.size.height / MM_PER_INCH);
    put(cells, "TxtPinX", local.x / MM_PER_INCH, "");
    put(cells, "TxtPinY", size.height / MM_PER_INCH - local.y / MM_PER_INCH, "");
    put(cells, "TxtWidth", tw, "");
    put(cells, "TxtHeight", th, "");
    put(cells, "TxtLocPinX", tw / 2.0, "TxtWidth*0.5");
    put(cells, "TxtLocPinY", th / 2.0, "TxtHeight*0.5");
}

/// The background colour of a fill pattern or a gradient; for a gradient turned on with
/// FillGradientEnabled, its angle (radians) and a FillGradient section with the two stops,
/// replacing any imported one.
fn gradient_cells(s: &Shape, cells: &mut Cells, secs: &mut SectionSet) {
    let end = s.color_or(names::FILL_BKGND, diagcraft_model::Color::WHITE);
    if s.fill_pattern() >= 2 || s.fill_gradient().is_some() {
        cells.insert("FillBkgnd".into(), RawCell::new(color_name(end), formula_of(s, names::FILL_BKGND), ""));
    }
    let Some(g) = s.fill_gradient().filter(|_| s.number_or(names::FILL_GRADIENT, 0.0) != 0.0) else { return };
    put(cells, "FillGradientAngle", g.angle_deg.to_radians(), "");
    let trans = s.number_or(names::FILL_TRANS, 0.0);
    let mut sec = RawSection::new("FillGradient", -1);
    for (ix, color) in [(0, s.fill_color()), (1, end)] {
        let mut r = RawRow::indexed(ix);
        r.cells.insert("GradientStopColor".into(), RawCell::value(color_name(color)));
        r.cells.insert("GradientStopColorTrans".into(), RawCell::value(num(trans)));
        r.cells.insert("GradientStopPosition".into(), RawCell::value(num(ix as f64)));
        sec.rows.push(r);
    }
    secs.sections.retain(|x| x.n != "FillGradient");
    secs.sections.push(sec);
}

fn connection_row(
    ix: i64,
    name: Option<&str>,
    (x, fx): (f64, String),
    (y, fy): (f64, String),
    dir: Vec2,
    kind: i32,
) -> RawRow {
    let mut r = RawRow { t: "Connection".into(), ix, ..RawRow::default() };
    if let Some(n) = name {
        r.n = n.to_owned();
    }
    r.cells.insert("X".into(), RawCell::new(num(x), fx, ""));
    r.cells.insert("Y".into(), RawCell::new(num(y), fy, ""));
    r.cells.insert("DirX".into(), RawCell::value(num(dir.x)));
    r.cells.insert("DirY".into(), RawCell::value(num(dir.y)));
    r.cells.insert("Type".into(), RawCell::value(kind.to_string()));
    r.cells.insert("AutoGen".into(), RawCell::value("0"));
    r.cells.insert("Prompt".into(), RawCell::new("", "No Formula", ""));
    r
}

/// The Connection section: the shape's points, then the rows generated for perimeter glue (their
/// 1-based indices go to the `ldGenConnRows` User row).
fn connection_section(ctx: &PageCtx<'_>, s: &Shape, frame: &Frame, secs: &mut SectionSet) {
    let gen_rows = ctx.gen_rows.get(&s.id).map(Vec::as_slice).unwrap_or_default();
    if s.connections.is_empty() && gen_rows.is_empty() {
        return;
    }
    // Waveform point names are not VSDX row names.
    let all_named =
        gen_rows.is_empty() && s.kind != ShapeKind::Waveform && s.connections.iter().all(|cp| !cp.name.is_empty());
    let mut sec = RawSection::new("Connection", -1);
    for cp in &s.connections {
        let (xi, yi) = (frame.x(cp.pos.x), frame.y(cp.pos.y));
        let fx = cp.formulas.get("X").cloned().unwrap_or_else(|| frame.rel_x(xi));
        let fy = cp.formulas.get("Y").cloned().unwrap_or_else(|| frame.rel_y(yi));
        let ix = sec.rows.len() as i64;
        let name = all_named.then_some(cp.name.as_str());
        sec.rows.push(connection_row(ix, name, (xi, fx), (yi, fy), Vec2::new(cp.dir.x, -cp.dir.y), cp.kind));
    }
    let mut generated = Vec::new();
    for g in gen_rows {
        let ix = sec.rows.len() as i64;
        generated.push((ix + 1).to_string());
        let x = (g.u * frame.w_in, format!("Width*{}", num(g.u)));
        let y = (g.v * frame.h_in, format!("Height*{}", num(g.v)));
        sec.rows.push(connection_row(ix, None, x, y, Vec2::ZERO, 0));
    }
    secs.sections.push(sec);
    if !generated.is_empty() {
        set_user_string(secs, tags::GENERATED_ROWS, &generated.join(";"));
    }
}

impl Writer<'_> {
    pub(super) fn write_2d(&mut self, ctx: &PageCtx<'_>, s: &Shape, cells: &mut Cells, secs: &mut SectionSet) {
        let size = s.size();
        let (w_in, h_in) = (size.width / MM_PER_INCH, size.height / MM_PER_INCH);
        let pin = ctx.visio(s.pin());
        put(cells, "PinX", pin.x, "");
        put(cells, "PinY", pin.y, "");
        put(cells, "Width", w_in, &formula_of(s, names::WIDTH));
        put(cells, "Height", h_in, &formula_of(s, names::HEIGHT));
        put(cells, "LocPinX", w_in / 2.0, "Width*0.5");
        put(cells, "LocPinY", h_in / 2.0, "Height*0.5");
        let (a, fx, fy) = orientation(ctx, s);
        put(cells, "Angle", a, "");
        put(cells, "FlipX", if fx { 1.0 } else { 0.0 }, "");
        put(cells, "FlipY", if fy { 1.0 } else { 0.0 }, "");
        cells.insert(
            "FillForegnd".into(),
            RawCell::new(color_name(s.fill_color()), formula_of(s, names::FILL_FOREGND), ""),
        );
        put(cells, "FillPattern", s.number_or(names::FILL_PATTERN, 1.0), &formula_of(s, names::FILL_PATTERN));
        gradient_cells(s, cells, secs);
        if let Some((_, offset)) = s.shadow() {
            let color = s.text_value(names::SHADOW_COLOR);
            let color = diagcraft_model::Color::parse(&color).unwrap_or(diagcraft_model::Color::rgb(128, 128, 128));
            cells.insert("ShdwForegnd".into(), RawCell::new(color_name(color), formula_of(s, names::SHADOW_COLOR), ""));
            put(cells, "ShapeShdwOffsetX", offset.x / MM_PER_INCH, "");
            put(cells, "ShapeShdwOffsetY", -offset.y / MM_PER_INCH, "");
            cells.entry("ShapeShdwType".into()).or_insert_with(|| RawCell::new("1", "", ""));
        }
        symbol_text_block(s, cells);

        // geometry, in VSDX shape-local inches (y up) at the current size
        let (frame, reference) = Frame::of(s);
        for (i, g) in model_sections(s, reference).iter().enumerate() {
            secs.sections.push(geometry_section(g, i, &frame));
        }
        connection_section(ctx, s, &frame, secs);
    }
}
