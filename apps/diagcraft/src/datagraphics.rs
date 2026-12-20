//! Insert > Data Graphics…: the shown page's data graphics listed (Add, Edit, Delete), each item
//! edited in its own dialog: the shape data field and how it shows (a label, the fill coloured by
//! value, a data bar, an icon).

use crate::i18n::{tr, trf};
use craft::ui::contract::Bind;
use craft::ui::patterns::form_dialogs::{
    ActionEnabled, DialogFields, ListManager, ListManagerAction, ListManagerEntry, ListManagerWords, Param,
    ParamDialog, ParamKind,
};
use craft::ui::runtime::env::{Env, Label};
use diagcraft_model::data::{DATA_PREFIX, DataGraphicItem, DataGraphicKind, DataGraphics, ValueColor};
use diagcraft_model::{Color, Page};
use egui::Ui;

/// The id of the Add action.
const ADD: &str = "create";
/// The id of the Edit action.
const EDIT: &str = "edit";
/// The id of the Delete action.
const DELETE: &str = "delete";

/// The Data Graphics dialogs while they are open.
#[derive(Default)]
pub struct DataGraphicsDialog {
    /// The list shows.
    listing: bool,
    /// The item being edited: its place in the list (`None` for a new one) and its values.
    editing: Option<(Option<usize>, DataGraphicItem)>,
}

/// A kind's name in the dialogs.
fn kind_label(kind: DataGraphicKind) -> &'static str {
    match kind {
        DataGraphicKind::Text => tr("Text"),
        DataGraphicKind::Color => tr("Color by value"),
        DataGraphicKind::Bar => tr("Data bar"),
        DataGraphicKind::Icon => tr("Icon"),
    }
}

/// What a kind draws, under the list.
fn kind_description(kind: DataGraphicKind) -> &'static str {
    match kind {
        DataGraphicKind::Text => tr("The value as a label under the shape."),
        DataGraphicKind::Color => tr("The shape's fill coloured by the value (the shape keeps its own fill)."),
        DataGraphicKind::Bar => tr("A bar under the shape showing the number between the minimum and the maximum."),
        DataGraphicKind::Icon => tr("A coloured dot at the shape's top right corner, chosen by the thresholds."),
    }
}

/// The shape data fields of `page`'s shapes, in name order.
pub fn page_fields(page: &Page) -> Vec<String> {
    let mut fields: Vec<String> = page
        .shapes
        .iter()
        .flat_map(|s| s.cells.keys())
        .filter_map(|k| k.strip_prefix(DATA_PREFIX))
        .filter(|f| !f.is_empty() && !f.contains('.'))
        .map(str::to_owned)
        .collect();
    fields.sort_by_key(|f| f.to_lowercase());
    fields.dedup();
    fields
}

/// A value → colour table as text: `Up=#2e9e44; Down=#d93025`.
pub fn colors_text(colors: &[ValueColor]) -> String {
    colors.iter().map(|c| format!("{}={}", c.value, c.color)).collect::<Vec<_>>().join("; ")
}

/// A value → colour table from its text (`;` or new lines between entries, the last `=` before
/// the colour); entries without a colour are left out.
pub fn parse_colors(text: &str) -> Vec<ValueColor> {
    text.split([';', '\n'])
        .filter_map(|entry| {
            let (value, color) = entry.rsplit_once('=')?;
            let value = value.trim();
            let color = Color::parse(color)?;
            (!value.is_empty()).then(|| ValueColor { value: value.to_owned(), color })
        })
        .collect()
}

impl DataGraphicsDialog {
    /// Opens the list.
    pub fn open(&mut self) {
        self.listing = true;
        self.editing = None;
    }

    /// Shows the dialog that is open over the shown page's `graphics`, offering `fields`; the data
    /// graphics to set once one is changed.
    pub fn show(&mut self, ui: &mut Ui, graphics: &DataGraphics, fields: &[String]) -> Option<DataGraphics> {
        if self.editing.is_some() {
            return self.show_item(ui, graphics);
        }
        if !self.listing {
            return None;
        }
        let words = Env::of(ui).view().words::<ListManagerWords>();
        let entries: Vec<ListManagerEntry> = graphics
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                ListManagerEntry::new(i.to_string(), format!("{} ({})", item.field, kind_label(item.kind)))
                    .description(kind_description(item.kind))
            })
            .collect();
        let actions = vec![
            ListManagerAction::new(ADD, tr("Add"), ActionEnabled::OnNewName),
            ListManagerAction::edit(&words),
            ListManagerAction::delete(&words),
        ];
        let note = if fields.is_empty() {
            tr("The shapes of this page have no shape data yet.").to_owned()
        } else {
            trf("Fields on this page: {fields}", &[("fields", &fields.join(", "))])
        };
        let out = ListManager::new(tr("Data Graphics"), tr("Field:"), entries, actions)
            .empty(Label::from(tr("No data graphics yet: type a shape data field and press Add.")))
            .note(Label::from(note))
            .cancel_label(Label::from(tr("Close")))
            .opened(Bind::bound(&mut self.listing))
            .show(ui);
        let choice = out.choice?;
        let at = choice.entry.as_deref().and_then(|e| e.parse::<usize>().ok()).filter(|i| *i < graphics.items.len());
        match (choice.action.as_str(), at) {
            (ADD, _) if !choice.name.is_empty() => {
                let field = choice.name.strip_prefix(DATA_PREFIX).unwrap_or(&choice.name).trim().to_owned();
                self.editing = Some((None, DataGraphicItem::new(field, DataGraphicKind::Text)));
                None
            }
            (EDIT, Some(i)) => {
                self.editing = Some((Some(i), graphics.items[i].clone()));
                None
            }
            (DELETE, Some(i)) => {
                let mut changed = graphics.clone();
                changed.items.remove(i);
                Some(changed)
            }
            _ => None,
        }
    }

    /// The item dialog; back to the list once it closes.
    fn show_item(&mut self, ui: &mut Ui, graphics: &DataGraphics) -> Option<DataGraphics> {
        let (at, item) = self.editing.clone()?;
        let kinds: Vec<(String, Label)> =
            DataGraphicKind::ALL.iter().map(|k| (k.key().to_owned(), Label::from(kind_label(*k)))).collect();
        let color = |c: Color| ParamKind::text(c.to_string());
        let number = |v: f64| ParamKind::number(None, None, v, 1.0, 2);
        let kind = |key: &str| key.to_owned();
        let rows = vec![
            Param::new("field", Label::from(tr("Shape data field")), ParamKind::text(item.field.clone())),
            Param::new("kind", Label::from(tr("Show as")), ParamKind::choice(kinds, Some(item.kind.key().to_owned()))),
            Param::new("show_name", Label::from(tr("Label with the field name")), ParamKind::bool(item.show_name))
                .enabled_when("kind", kind("text")),
            Param::new(
                "colors",
                Label::from(tr("Colours by value (Up=#2e9e44; Down=#d93025; empty: by range)")),
                ParamKind::text(colors_text(&item.colors)),
            )
            .enabled_when("kind", kind("color")),
            Param::new("min", Label::from(tr("Minimum")), number(item.min)).enabled_when_in("kind", ["color", "bar"]),
            Param::new("max", Label::from(tr("Maximum")), number(item.max)).enabled_when_in("kind", ["color", "bar"]),
            Param::new("low", Label::from(tr("Colour at the minimum")), color(item.low))
                .enabled_when("kind", kind("color")),
            Param::new("high", Label::from(tr("Colour at the maximum, bar colour")), color(item.high))
                .enabled_when_in("kind", ["color", "bar"]),
            Param::new("threshold1", Label::from(tr("First threshold")), number(item.thresholds[0]))
                .enabled_when("kind", kind("icon")),
            Param::new("threshold2", Label::from(tr("Second threshold")), number(item.thresholds[1]))
                .enabled_when("kind", kind("icon")),
            Param::new("icon1", Label::from(tr("Icon below the first threshold")), color(item.icons[0]))
                .enabled_when("kind", kind("icon")),
            Param::new("icon2", Label::from(tr("Icon between the thresholds")), color(item.icons[1]))
                .enabled_when("kind", kind("icon")),
            Param::new("icon3", Label::from(tr("Icon above the second threshold")), color(item.icons[2]))
                .enabled_when("kind", kind("icon")),
        ];
        let title = if at.is_some() { tr("Edit Data Graphic") } else { tr("Add Data Graphic") };
        let out = ParamDialog::new("data graphic item", title, rows.as_slice()).show(ui);
        let chosen = out.result.as_ref().map(|r| item_of(&r.fields, &item));
        if out.closed.is_some() || chosen.is_some() {
            self.editing = None;
            self.listing = true;
        }
        let chosen = chosen.filter(|c| !c.field.trim().is_empty())?;
        let mut changed = graphics.clone();
        match at.filter(|i| *i < changed.items.len()) {
            Some(i) => changed.items[i] = chosen,
            None => changed.items.push(chosen),
        }
        Some(changed)
    }
}

/// The item the dialog's fields give, starting from `base` (a colour that does not read keeps
/// its value).
fn item_of(fields: &DialogFields, base: &DataGraphicItem) -> DataGraphicItem {
    let color = |key: &str, old: Color| fields.text(key).and_then(Color::parse).unwrap_or(old);
    let number = |key: &str, old: f64| fields.number(key).filter(|v| v.is_finite()).unwrap_or(old);
    let field = fields.text("field").map_or_else(|| base.field.clone(), |f| f.trim().to_owned());
    DataGraphicItem {
        field: field.strip_prefix(DATA_PREFIX).map(str::to_owned).unwrap_or(field),
        kind: fields.text("kind").and_then(DataGraphicKind::from_key).unwrap_or(base.kind),
        show_name: fields.bool("show_name").unwrap_or(base.show_name),
        colors: fields.text("colors").map_or_else(|| base.colors.clone(), parse_colors),
        min: number("min", base.min),
        max: number("max", base.max),
        low: color("low", base.low),
        high: color("high", base.high),
        thresholds: [number("threshold1", base.thresholds[0]), number("threshold2", base.thresholds[1])],
        icons: [color("icon1", base.icons[0]), color("icon2", base.icons[1]), color("icon3", base.icons[2])],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_tables_read_back_from_their_text() {
        let colors = vec![
            ValueColor { value: "Up".into(), color: Color::rgb(0x2e, 0x9e, 0x44) },
            ValueColor { value: "a=b".into(), color: Color::rgb(255, 0, 0) },
        ];
        assert_eq!(parse_colors(&colors_text(&colors)), colors);
        assert_eq!(
            parse_colors("Down = #f00\nnothing; =#fff; Bad=red"),
            vec![ValueColor { value: "Down".into(), color: Color::rgb(255, 0, 0) }]
        );
    }
}
