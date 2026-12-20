//! Data graphics: a shape's data drawn around it (labels and data bars under it, icons at its top
//! right corner), from the page's [`DataGraphics`]. The colour-by-value items change the fill the
//! shape is drawn with ([`DataGraphics::fill_of`]); the shape itself is never changed.

use crate::{Cap, Join, Prim, Stroke, TextBlock};
use diagcraft_model::data::{DataGraphicKind, DataGraphics};
use diagcraft_model::kurbo::{BezPath, Circle, Point, Rect, Shape as _, Size};
use diagcraft_model::text::{self, Format, HAlign, Margins, VAlign};
use diagcraft_model::{Color, Shape};

/// The labels' size, points.
pub const LABEL_PT: f64 = 7.0;
/// The gap between the shape and what is drawn under it, mm.
const GAP: f64 = 0.8;
/// A data bar's height and its least and greatest width, mm.
const BAR_HEIGHT: f64 = 2.0;
const BAR_WIDTH: (f64, f64) = (10.0, 30.0);
/// An icon's radius, mm.
const ICON_RADIUS: f64 = 1.6;

const LABEL_COLOR: Color = Color::rgb(0x40, 0x40, 0x40);
const TRACK_COLOR: Color = Color::rgb(0xe8, 0xe8, 0xe8);
const EDGE_COLOR: Color = Color::rgb(0x80, 0x80, 0x80);

fn thin(color: Color) -> Stroke {
    Stroke { color, width: 0.15, dash: &[], join: Join::Miter, cap: Cap::Flat }
}

fn rect_path(r: Rect) -> BezPath {
    r.to_path(0.01)
}

/// A label's format: the shape's font, small, centred, without margins.
fn label_format(s: &Shape) -> Format {
    Format {
        size_pt: LABEL_PT,
        bold: false,
        italic: false,
        underline: false,
        h_align: HAlign::Center,
        v_align: VAlign::Middle,
        line_spacing: 1.0,
        bullet: false,
        margins_mm: Margins { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 },
        ..text::format(s)
    }
}

/// What the data graphics draw for `s`, whose drawing covers `around`: labels and bars stacked
/// under it, icons along its top edge from the right corner. Nothing when hidden or when `s` has
/// none of the fields.
pub fn prims(graphics: &DataGraphics, s: &Shape, around: Rect) -> Vec<Prim> {
    let mut out = Vec::new();
    if !graphics.is_active() {
        return out;
    }
    let cx = around.center().x;
    let mut y = around.y1 + GAP;
    let mut icon_x = around.x1;
    for item in &graphics.items {
        let Some(value) = item.value_of(s) else { continue };
        match item.kind {
            DataGraphicKind::Color => {}
            DataGraphicKind::Text => {
                let label = item.label(value);
                if label.trim().is_empty() {
                    continue;
                }
                let est = diagcraft_labels::estimate_text_size(&label, LABEL_PT);
                // widened so renderers whose font runs wider do not wrap
                let size = Size::new((est.width * 1.3 + 1.0).max(around.width()), est.height * 1.25);
                out.push(Prim::Text(TextBlock {
                    center: Point::new(cx, y + size.height / 2.0),
                    angle_deg: 0.0,
                    size,
                    text: label,
                    format: label_format(s),
                    color: LABEL_COLOR,
                    knockout: None,
                    runs: Vec::new(),
                }));
                y += size.height;
            }
            DataGraphicKind::Bar => {
                let Some(t) = item.fraction(value) else { continue };
                let w = around.width().clamp(BAR_WIDTH.0, BAR_WIDTH.1);
                let track = Rect::new(cx - w / 2.0, y + GAP / 2.0, cx + w / 2.0, y + GAP / 2.0 + BAR_HEIGHT);
                out.push(Prim::Fill { path: rect_path(track), color: TRACK_COLOR });
                if t > 0.0 {
                    let filled = Rect::new(track.x0, track.y0, track.x0 + track.width() * t, track.y1);
                    out.push(Prim::Fill { path: rect_path(filled), color: item.high });
                }
                out.push(Prim::Stroke { path: rect_path(track), stroke: thin(EDGE_COLOR) });
                y = track.y1 + GAP;
            }
            DataGraphicKind::Icon => {
                let Some(color) = item.icon_color(value) else { continue };
                let dot = Circle::new(Point::new(icon_x, around.y0), ICON_RADIUS).to_path(0.01);
                out.push(Prim::Fill { path: dot.clone(), color });
                out.push(Prim::Stroke { path: dot, stroke: thin(Color::WHITE) });
                icon_x -= ICON_RADIUS * 2.0 + 0.6;
            }
        }
    }
    out
}
