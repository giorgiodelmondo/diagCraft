//! Connects as glue: dynamic (to the shape), perimeter (anywhere on the outline) or pinned (to a
//! connection point), restoring what the writer recorded in its User rows (`tags`).

use super::Reader;
use super::shape::PageCtx;
use crate::sheet::RawConnect;
use crate::tags;
use crate::units::clean;
use diagcraft_model::geom::Outline;
use diagcraft_model::kurbo::Point;
use diagcraft_model::{GlueMode, Shape, names};

/// The 0-based connection row a `ToCell` names: `Connections.X<n>` or `Connections.<name>.X`.
enum ToCell<'a> {
    Shape,
    Row(usize),
    Named(&'a str),
    Other,
}

fn parse_to_cell(cell: &str) -> ToCell<'_> {
    if cell == "PinX" {
        return ToCell::Shape;
    }
    let Some(rest) = cell.strip_prefix("Connections.") else { return ToCell::Other };
    if let Some(n) = rest.strip_prefix('X')
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
    {
        return match n.parse::<usize>() {
            Ok(n) if n >= 1 => ToCell::Row(n - 1),
            _ => ToCell::Other,
        };
    }
    match rest.strip_suffix(".X") {
        Some(name) if !name.is_empty() && !name.contains('.') => ToCell::Named(name),
        _ => ToCell::Other,
    }
}

fn user(tag: &str) -> String {
    format!("User.{tag}")
}

/// The 1-based row numbers in a `;`-separated list.
fn row_list(s: &Shape, cell: &str) -> Vec<String> {
    s.text_value(cell).split(';').filter(|p| !p.is_empty()).map(str::to_owned).collect()
}

impl Reader {
    pub(super) fn apply_connects(&self, connects: &[RawConnect], ctx: &mut PageCtx<'_>) {
        for c in connects {
            self.apply_connect(c, ctx);
        }
        self.drop_glue_tags(ctx);
    }

    fn apply_connect(&self, c: &RawConnect, ctx: &mut PageCtx<'_>) {
        let which = match c.from_cell.as_str() {
            "BeginX" => 0,
            "EndX" => 1,
            _ => return, // shape-to-shape glue: not modelled
        };
        let Some(&ci) = ctx.by_visio_id.get(&c.from_sheet) else { return };
        if !ctx.page.shapes.get(ci).is_some_and(Shape::is_connector) {
            return;
        }
        let target = ctx.by_visio_id.get(&c.to_sheet).and_then(|&ti| ctx.page.shapes.get(ti));
        let Some(target) = target.filter(|t| !t.is_connector()).cloned() else {
            self.warn("Glue to connectors or missing shapes was imported as unglued ends.");
            return;
        };
        let to = parse_to_cell(&c.to_cell);
        let idx = match to {
            ToCell::Shape => {
                if let Some(conn) = ctx.page.shapes.get_mut(ci) {
                    let ep = &mut conn.ends[which];
                    ep.target = Some(target.id);
                    ep.mode = GlueMode::Dynamic;
                    ep.t = 0.0;
                }
                return;
            }
            ToCell::Row(i) => Some(i),
            ToCell::Named(name) => {
                ctx.connection_names.get(&c.to_sheet).and_then(|names| names.iter().position(|n| n == name))
            }
            ToCell::Other => {
                self.warn(format!("Glue to \"{}\" is approximated by glue to the nearest outline point.", c.to_cell));
                None
            }
        };
        let Some(conn) = ctx.page.shapes.get_mut(ci) else { return };
        glue_end(conn, which, &target, idx);
    }

    /// Drops the glue tags and the Connection rows generated for perimeter glue; pinned glue to
    /// rows after a dropped row follows its row.
    fn drop_glue_tags(&self, ctx: &mut PageCtx<'_>) {
        let indices: Vec<usize> = ctx.by_visio_id.values().copied().collect();
        let gen_key = user(tags::GENERATED_ROWS);
        for &i in &indices {
            let Some(s) = ctx.page.shapes.get_mut(i) else { continue };
            for tag in [tags::PERIMETER_BEGIN, tags::PERIMETER_END, tags::PINNED_BEGIN, tags::PINNED_END] {
                s.remove_cell(&user(tag));
            }
            if !s.has_cell(&gen_key) {
                continue;
            }
            let mut drop: Vec<usize> = row_list(s, &gen_key)
                .iter()
                .filter_map(|r| r.trim().parse::<i64>().ok())
                .filter_map(|r| usize::try_from(r - 1).ok())
                .collect();
            s.remove_cell(&gen_key);
            drop.sort_unstable_by(|a, b| b.cmp(a));
            drop.dedup();
            for &d in &drop {
                if d < s.connections.len() {
                    s.connections.remove(d);
                }
            }
            let id = s.id;
            for &j in &indices {
                let Some(c) = ctx.page.shapes.get_mut(j).filter(|c| c.is_connector()) else { continue };
                for ep in &mut c.ends {
                    if ep.mode != GlueMode::Pinned || ep.target != Some(id) {
                        continue;
                    }
                    if let Some(pin) = ep.pin {
                        ep.pin = Some(pin - drop.iter().filter(|d| **d < pin).count());
                    }
                }
            }
        }
    }
}

/// Glues end `which` of `conn` to `target`, at connection row `idx` when the Connect names one.
fn glue_end(conn: &mut Shape, which: usize, target: &Shape, idx: Option<usize>) {
    let mut p = conn.ends[which].point;
    if let Some(idx) = idx.filter(|i| *i < target.connections.len()) {
        p = target.connection_point_on_page(idx);
        // A real (not generated-for-perimeter-glue) connection point becomes Pinned glue when the
        // writer wrote the end as Pinned (tag on the connector) or the target only accepts pin
        // glue (library symbols). Other Visio glue to connection points stays perimeter glue.
        let generated = row_list(target, &user(tags::GENERATED_ROWS)).contains(&(idx + 1).to_string());
        if !generated {
            let pin_tag = user(if which == 0 { tags::PINNED_BEGIN } else { tags::PINNED_END });
            let tagged = conn.value(&pin_tag).and_then(|v| v.to_number()).is_some_and(|v| v as i64 == idx as i64 + 1);
            if tagged || target.number(names::PINS_ONLY) != 0.0 {
                let ep = &mut conn.ends[which];
                ep.target = Some(target.id);
                ep.mode = GlueMode::Pinned;
                ep.pin = Some(idx);
                ep.t = 0.0;
                ep.point = p;
                return;
            }
        }
    }
    let outline = Outline::new(target.outline());
    let mut t = clean(outline.nearest_t(p).0);
    // Attach-anywhere glue written by the writer: restore the exact t if the point still matches.
    let tag = user(if which == 0 { tags::PERIMETER_BEGIN } else { tags::PERIMETER_END });
    if let Some(saved) = conn.value(&tag).and_then(|v| v.to_number())
        && idx.is_some()
    {
        let q: Point = outline.point_at(saved);
        if (q - p).hypot() < 0.5 {
            t = saved;
        }
    }
    let ep = &mut conn.ends[which];
    ep.target = Some(target.id);
    ep.mode = GlueMode::Perimeter;
    ep.t = t;
}
