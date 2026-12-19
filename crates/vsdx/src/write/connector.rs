//! 1-D shapes (connectors): begin / end cells with glue formulas, the route as geometry, the
//! text block where DiagCraft draws the connector text.

use super::Writer;
use super::page::{EndGlue, GlueKind, PageCtx};
use super::sections::set_user_number;
use super::sheet::{Cells, RawCell, RawRow, RawSection, SectionSet};
use super::util::{MM_PER_INCH, num};
use crate::tags;
use diagcraft_labels::layout_connector_label;
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Shape, names, resolve_endpoint};

fn put(cells: &mut Cells, n: &str, v: f64, f: &str) {
    cells.insert(n.to_owned(), RawCell::new(num(v), f, ""));
}

/// BeginX/Y or EndX/Y with the glue formulas and trigger, and the DiagCraft glue tags.
fn write_end(cells: &mut Cells, secs: &mut SectionSet, which: usize, g: &EndGlue, v: Point) {
    let begin = which == 0;
    let (cx, cy, trigger) = if begin { ("BeginX", "BeginY", "BegTrigger") } else { ("EndX", "EndY", "EndTrigger") };
    cells.remove(trigger);
    let f = match g.kind {
        GlueKind::Dynamic if begin => "_WALKGLUE(BegTrigger,EndTrigger,WalkPreference)".to_owned(),
        GlueKind::Dynamic => "_WALKGLUE(EndTrigger,BegTrigger,WalkPreference)".to_owned(),
        GlueKind::Point => {
            format!("PAR(PNT(Sheet.{0}!Connections.X{1},Sheet.{0}!Connections.Y{1}))", g.target_id, g.row + 1)
        }
        GlueKind::None => String::new(),
    };
    if g.kind != GlueKind::None {
        cells.insert(trigger.into(), RawCell::new("2", format!("_XFTRIGGER(Sheet.{}!EventXFMod)", g.target_id), ""));
    }
    put(cells, cx, v.x, &f);
    put(cells, cy, v.y, &f);
    if g.perimeter_tag {
        set_user_number(secs, if begin { tags::PERIMETER_BEGIN } else { tags::PERIMETER_END }, num(g.t));
    }
    if g.pinned_tag {
        set_user_number(secs, if begin { tags::PINNED_BEGIN } else { tags::PINNED_END }, (g.row + 1).to_string());
    }
}

/// The route as geometry, local to the begin point (inches).
fn route_section(ctx: &PageCtx<'_>, pts: &[Point], b: Point) -> RawSection {
    let mut sec = RawSection::new("Geometry", 0);
    for (n, v) in [("NoFill", "1"), ("NoLine", "0"), ("NoShow", "0"), ("NoSnap", "0"), ("NoQuickDrag", "0")] {
        sec.cells.insert(n.into(), RawCell::value(v));
    }
    for (i, p) in pts.iter().enumerate() {
        let pv = ctx.visio(*p);
        let mut r = RawRow::indexed(i as i64 + 1);
        r.t = if i == 0 { "MoveTo" } else { "LineTo" }.into();
        r.cells.insert("X".into(), RawCell::value(num(pv.x - b.x)));
        r.cells.insert("Y".into(), RawCell::value(num(pv.y - b.y)));
        sec.rows.push(r);
    }
    sec
}

/// The text block where DiagCraft draws the connector text (on the path), local to the begin point
/// (inches, y up), with an opaque background.
fn label_block(ctx: &PageCtx<'_>, s: &Shape, pts: &[Point], b: Point, cells: &mut Cells) {
    let Some(lab) = ctx.labels.get(&s.id).copied().or_else(|| layout_connector_label(s, pts, Some(ctx.page))) else {
        return;
    };
    let (tw, th) = (lab.rect.width() / MM_PER_INCH, lab.rect.height() / MM_PER_INCH);
    let c = ctx.visio(lab.center);
    put(cells, "TxtPinX", c.x - b.x, "");
    put(cells, "TxtPinY", c.y - b.y, "");
    put(cells, "TxtWidth", tw, "");
    put(cells, "TxtHeight", th, "");
    put(cells, "TxtLocPinX", tw / 2.0, "TxtWidth*0.5");
    put(cells, "TxtLocPinY", th / 2.0, "TxtHeight*0.5");
    put(cells, "TxtAngle", 0.0, "");
    cells.insert("TextBkgnd".into(), RawCell::new("#ffffff", "RGB(255,255,255)", ""));
}

impl Writer<'_> {
    pub(super) fn write_connector(&mut self, ctx: &PageCtx<'_>, s: &Shape, cells: &mut Cells, secs: &mut SectionSet) {
        let page = ctx.page;
        let route = ctx.routes.get(&s.id).cloned().unwrap_or_default();
        let b = route.first().copied().unwrap_or_else(|| resolve_endpoint(page, s, 0));
        let e = route.last().copied().unwrap_or_else(|| resolve_endpoint(page, s, 1));
        // in the parent group's frame for group members
        let (bv, ev) = (ctx.visio(b), ctx.visio(e));
        put(cells, "PinX", (bv.x + ev.x) / 2.0, "(BeginX+EndX)/2");
        put(cells, "PinY", (bv.y + ev.y) / 2.0, "(BeginY+EndY)/2");
        put(cells, "Width", ev.x - bv.x, "EndX-BeginX");
        put(cells, "Height", ev.y - bv.y, "EndY-BeginY");
        put(cells, "LocPinX", (ev.x - bv.x) / 2.0, "Width*0.5");
        put(cells, "LocPinY", (ev.y - bv.y) / 2.0, "Height*0.5");
        put(cells, "Angle", 0.0, "");
        put(cells, "ObjType", 2.0, "");
        let straight = s.text_value(names::ROUTE_STYLE) == "straight";
        let curved = diagcraft_routing::is_curved(s);
        put(cells, "ShapeRouteStyle", if straight { 2.0 } else { 1.0 }, "");
        put(
            cells,
            "ConLineRouteExt",
            if straight {
                1.0
            } else if curved {
                2.0
            } else {
                0.0
            },
            "",
        );

        let glue = ctx.glue.get(&s.id).copied().unwrap_or_default();
        write_end(cells, secs, 0, &glue[0], bv);
        write_end(cells, secs, 1, &glue[1], ev);

        let pts = if route.len() < 2 { vec![b, e] } else { route };
        // A curved connector's geometry is its curve, flattened to lines.
        let drawn = if curved { diagcraft_routing::curved_points(&pts, 0.05) } else { pts.clone() };
        secs.sections.push(route_section(ctx, &drawn, bv));
        label_block(ctx, s, &pts, bv, cells);
    }
}
