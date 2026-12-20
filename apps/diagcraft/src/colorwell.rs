//! Colour wells over shape cells, shared by the format controls and the Inspector.
//!
//! A shape keeps its colours as 8-bit `#rrggbb`. The picker reads a value handed back a little off
//! from the one it emitted as a change made under its gesture, and cancels the drag. So while the
//! shape still holds the colour the well's picker last emitted, the well hands the picker that
//! colour back exactly, with the model values it was edited in.

use craft::behavior::EditEvent;
use craft::color_ui::ui::{ColorPopover, PickedColor};
use craft::theme::Srgba;
use craft::ui::choice::Swatch;
use craft::ui::contract::{Bind, Props as _, Remember as _, Show as _, ShowContainer as _};
use craft::ui::layout_components::Stack;
use diagcraft_model::{CellValue, Color};
use egui::{Id, Ui};

/// A model colour as the picker's.
pub fn srgba(c: Color) -> Srgba {
    let f = |v: u8| f32::from(v) / 255.0;
    Srgba::new(f(c.r), f(c.g), f(c.b), f(c.a))
}

/// A picked colour as the shape stores it (alpha is a cell of its own).
pub fn color(c: Srgba) -> Color {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgb(b(c.r), b(c.g), b(c.b))
}

/// A picked colour as a cell value.
pub fn hex(c: Srgba) -> CellValue {
    CellValue::from(color(c).to_string())
}

/// Whether a well's popover is open.
#[derive(Clone, Default)]
struct Opened(bool);

/// The colour well titled `title` (unique in its panel) over a cell holding `now`; the picker's
/// edits this pass.
pub fn show(ui: &mut Ui, title: &'static str, now: Color, on: bool) -> Vec<EditEvent<PickedColor>> {
    let key = Id::NULL.with(("colour well", title));
    let mine: Option<PickedColor> = ui.data(|d| d.get_temp(key));
    let same = |p: &PickedColor| {
        let c = color(p.color);
        (c.r, c.g, c.b) == (now.r, now.g, now.b)
    };
    let shown = mine.filter(same).unwrap_or_else(|| PickedColor::rgb(srgba(now)));
    // The well is drawn here, to carry its name as a tooltip, and the popover hangs from it.
    let out = ui
        .add_enabled_ui(on, |ui| {
            Stack::new()
                .show(ui, |ui, cx| {
                    let well = Swatch::new(title, shown.color).tooltip(title).show(ui);
                    let state = cx.memory::<Opened>();
                    if well.clicked {
                        state.0 = !state.0;
                    }
                    ColorPopover::new(title, Bind::given(shown))
                        .anchor(&well.response, Bind::bound(&mut state.0))
                        .show(ui)
                })
                .inner
        })
        .inner;
    let Some(out) = out else { return Vec::new() };
    let events: Vec<EditEvent<PickedColor>> = out.events.iter().cloned().collect();
    for event in &events {
        let last = match event {
            EditEvent::Update { value, .. } => Some(*value),
            EditEvent::Commit { after, .. } | EditEvent::Set { after, .. } => Some(*after),
            _ => None,
        };
        if let Some(last) = last {
            ui.data_mut(|d| d.insert_temp(key, last));
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked_colours_round_to_the_cells_bytes() {
        let c = Color::rgb(0x1c, 0x65, 0xb8);
        assert_eq!(color(srgba(c)), c);
        // a float a fraction of a step off is still the same stored colour
        let off = Srgba::new(0x1c as f32 / 255.0 + 0.001, 0x65 as f32 / 255.0, 0xb8 as f32 / 255.0, 1.0);
        assert_eq!(color(off), c);
        assert_eq!(hex(off), CellValue::from("#1c65b8".to_owned()));
    }
}
