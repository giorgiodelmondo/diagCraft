//! The side panels: a column at the window's start or end edge whose inner edge drags to make it
//! wider or narrower, and whose content scrolls when it is taller than the window. The widths the
//! user chose are kept by panel key in `ui.json`; the panels shown together share what the drawing
//! leaves them ([`fit_widths`]).

use craft::ui::contract::{LeastWidth, Props as _, Scroll, ShowContainer as _, Sizing};
use craft::ui::layout_components::Stack;
use egui::{CursorIcon, Rect, Sense, Ui, vec2};

/// The narrowest a side panel goes, points.
pub const MIN_WIDTH: f32 = 160.0;
/// The room the drawing keeps between the side panels, points.
const MIN_BODY: f32 = 240.0;
/// How wide the band at the inner edge that takes the drag is, points.
const GRIP_WIDTH: f32 = 6.0;
/// The width of the line the band shows under the pointer, points.
const GRIP_LINE_PX: f32 = 2.0;

/// Which window edge a panel is docked at.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// The start (left) edge: the panel's inner edge is its right one.
    Start,
    /// The end (right) edge: the panel's inner edge is its left one.
    End,
}

/// What a panel's frame did this pass.
#[derive(Default)]
pub struct Resized {
    /// The width the user dragged the inner edge to, points.
    pub width: Option<f32>,
    /// The user let go of the inner edge after dragging it, or double-clicked it: the widths are
    /// worth keeping.
    pub released: bool,
    /// A double click on the inner edge: back to the default width.
    pub reset: bool,
}

/// The widths the panels `wanted` (points, in the order they show) are shown at in a window
/// `window` points wide: as asked when they fit beside [`MIN_BODY`] of drawing, else all narrowed
/// by one factor, none below [`MIN_WIDTH`].
pub fn fit_widths(wanted: &[f32], window: f32) -> Vec<f32> {
    let wanted: Vec<f32> = wanted.iter().map(|w| w.max(MIN_WIDTH)).collect();
    let total: f32 = wanted.iter().sum();
    let room = (window - MIN_BODY).max(0.0);
    if total <= room || total <= 0.0 {
        return wanted;
    }
    let k = room / total;
    wanted.iter().map(|w| (w * k).max(MIN_WIDTH)).collect()
}

/// Shows the panel `key` `width` points wide, with its inner edge as a resize grip. With `scroll`,
/// `add` runs in a vertical scroll area; without it `add` gets the panel's whole room and scrolls
/// on its own (a list, a panel).
pub fn panel(ui: &mut Ui, key: &str, width: f32, edge: Edge, scroll: bool, add: impl FnOnce(&mut Ui)) -> Resized {
    let mut out = Resized::default();
    let full = ui.max_rect();
    let rect = Rect::from_min_size(full.min, vec2(width, full.height()));
    let grip = match edge {
        Edge::Start => Rect::from_min_max(rect.right_top() - vec2(GRIP_WIDTH, 0.0), rect.right_bottom()),
        Edge::End => Rect::from_min_max(rect.left_top(), rect.left_bottom() + vec2(GRIP_WIDTH, 0.0)),
    };
    let room = match edge {
        Edge::Start => Rect::from_min_max(rect.min, grip.left_bottom()),
        Edge::End => Rect::from_min_max(grip.right_top(), rect.max),
    };
    // a craft column exactly the room's width: what fills inside it takes the panel's width
    let inner = LeastWidth::Points(room.width().round().clamp(0.0, f32::from(u16::MAX)) as u16);
    let stack = Stack::new().sizing(Sizing::RoleWidth(inner));
    let stack = if scroll { stack.scroll(Scroll::vertical()) } else { stack };
    let mut add = Some(add);
    let _ = ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
        ui.set_clip_rect(room.intersect(ui.clip_rect()));
        let _ = stack.show(ui, |ui, _| {
            if let Some(add) = add.take() {
                add(ui);
            }
        });
    });
    // the slot measures the panel at its whole width, the grip's band too
    ui.advance_cursor_after_rect(rect);
    // the shell measures the slot first in a sizing pass, where the panel stands elsewhere: the
    // grip takes the pointer only in the pass that shows
    if ui.is_sizing_pass() {
        return out;
    }
    let response = ui.interact(grip, egui::Id::unique(("diagcraft side panel grip", key)), Sense::drag());
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        let x = match edge {
            Edge::Start => rect.right() - GRIP_LINE_PX / 2.0,
            Edge::End => rect.left() + GRIP_LINE_PX / 2.0,
        };
        let accent = ui.visuals().selection.stroke.color;
        ui.painter().vline(x, rect.y_range(), egui::Stroke::new(GRIP_LINE_PX, accent));
    }
    if response.dragged() {
        let dx = response.drag_delta().x;
        let next = match edge {
            Edge::Start => width + dx,
            Edge::End => width - dx,
        };
        out.width = Some(next.max(MIN_WIDTH));
    }
    if response.double_clicked() {
        out.reset = true;
        out.released = true;
    }
    out.released |= response.drag_stopped();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_that_fit_keep_their_widths() {
        assert_eq!(fit_widths(&[280.0, 300.0], 1280.0), vec![280.0, 300.0]);
        // none narrower than the least
        assert_eq!(fit_widths(&[100.0], 1280.0), vec![MIN_WIDTH]);
    }

    #[test]
    fn panels_that_do_not_fit_share_what_the_drawing_leaves() {
        let shown = fit_widths(&[420.0, 280.0, 280.0, 280.0], 1280.0);
        let total: f32 = shown.iter().sum();
        assert!((total - (1280.0 - MIN_BODY)).abs() < 0.5, "{shown:?}");
        assert!(shown[0] > shown[1]);
        // a window too small for every panel at its least keeps them at their least
        assert_eq!(fit_widths(&[280.0, 280.0], 300.0), vec![MIN_WIDTH, MIN_WIDTH]);
    }
}
