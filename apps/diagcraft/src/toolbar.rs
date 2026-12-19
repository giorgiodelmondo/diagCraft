//! The main toolbar (file, edit, tools, shapes, arrange; the command search in the middle) and the
//! drawing-aid toggles of the status bar. Every button is a command: it runs, shows its state and
//! takes its shortcut as the menus do.

use crate::commands::{DiagCommand, Tool};
use crate::i18n::tr;
use craft::behavior::IconId;
use craft::ui::bars::{Bar, BarGroup, BarItem, BarItems, BarKind, ItemDisplay};
use craft::ui::contract::Show as _;
use craft::ui::runtime::commands::EditCommands;

/// The toolbar's groups, as lDiagrams' main toolbar.
fn main_items() -> Vec<BarItem> {
    let section = |n: u16, items: Vec<BarItem>| items.into_iter().map(move |i| i.section(n)).collect::<Vec<_>>();
    let mut items = Vec::new();
    items.extend(section(
        0,
        vec![BarItem::new(DiagCommand::New), BarItem::new(DiagCommand::Open), BarItem::new(DiagCommand::Save)],
    ));
    items.extend(section(
        1,
        vec![
            BarItem::new(EditCommands::Undo),
            BarItem::new(EditCommands::Redo),
            BarItem::new(EditCommands::Cut),
            BarItem::new(EditCommands::Copy),
            BarItem::new(EditCommands::Paste).icon(IconId::new("import")),
            BarItem::new(EditCommands::Delete),
        ],
    ));
    items
        .extend(section(2, vec![BarItem::new(Tool::Pointer), BarItem::new(Tool::Connector), BarItem::new(Tool::Text)]));
    items.extend(section(
        3,
        [Tool::Rectangle, Tool::Ellipse, Tool::Diamond, Tool::Line, Tool::Polyline, Tool::Arc, Tool::Freeform]
            .into_iter()
            .map(BarItem::new)
            .collect(),
    ));
    items.extend(section(
        4,
        [
            DiagCommand::Group,
            DiagCommand::Ungroup,
            DiagCommand::BringToFront,
            DiagCommand::SendToBack,
            DiagCommand::RotateRight,
            DiagCommand::FlipHorizontal,
        ]
        .into_iter()
        .map(BarItem::new)
        .collect(),
    ));
    items
}

/// The main toolbar.
pub fn main_toolbar(ui: &mut egui::Ui) {
    let _ = Bar::new(tr("Main toolbar"), BarKind::Tool).show_middle_drops(ui, |ui, group| match group {
        BarGroup::Start => {
            let _ = BarItems::new(main_items()).show(ui);
        }
        BarGroup::Middle => {
            let search =
                BarItem::new(DiagCommand::Palette).label(tr("Search commands…")).display(ItemDisplay::IconText);
            let _ = BarItems::new(vec![search]).show(ui);
        }
        _ => {}
    });
}

/// The drawing-aid toggles of the status bar.
pub fn drawing_aids(ui: &mut egui::Ui) {
    let items = [
        DiagCommand::Grid,
        DiagCommand::SnapToGrid,
        DiagCommand::SnapToShapes,
        DiagCommand::Rulers,
        DiagCommand::Glue,
        DiagCommand::AutoAnchors,
        DiagCommand::AutoConnect,
    ]
    .into_iter()
    .map(BarItem::new)
    .collect();
    let _ = BarItems::new(items).show(ui);
}
