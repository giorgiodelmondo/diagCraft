//! The command palette (Cmd+K): a search over the commands of the menus; the one picked fires as
//! its menu row's would.

use crate::commands::{DiagCommand, Tool};
use craft::ui::canvas::ViewCommands;
use craft::ui::contract::Bind;
use craft::ui::menu::search::{HelpEntry, SearchIndex, SearchWords, Synonyms};
use craft::ui::patterns::panels::CommandPalette;
use craft::ui::runtime::commands::{CommandSet, EditCommands};
use craft::ui::runtime::env::Env;
use egui::Ui;

/// The palette and the index of its entries.
pub struct Palette {
    /// The palette shows; it closes itself when a command is picked or it is dismissed.
    pub open: bool,
    entries: Vec<HelpEntry>,
    /// Built in the first pass that shows the palette, in the interface's language.
    index: Option<SearchIndex>,
}

impl Palette {
    pub fn new() -> Self {
        Palette { open: false, entries: entries(), index: None }
    }

    /// Shows the palette while it is open.
    pub fn show(&mut self, ui: &mut Ui) {
        if !self.open {
            return;
        }
        let env = Env::of(ui);
        let view = env.view();
        let entries = &self.entries;
        let index = self
            .index
            .get_or_insert_with(|| SearchIndex::new(&view, entries, &Synonyms::of(&view.words::<SearchWords>())));
        let _ = CommandPalette::new("Command Palette", entries, index, Bind::bound(&mut self.open)).show(ui);
    }
}

/// Every command a menu shows, under its menu's name.
fn entries() -> Vec<HelpEntry> {
    let mut out = Vec::new();
    add(&mut out, |c: DiagCommand| Some(menu_of(c)));
    add(&mut out, |c: EditCommands| {
        use EditCommands::*;
        matches!(c, Undo | Redo | Cut | Copy | Paste | Delete | SelectAll).then_some("Edit")
    });
    add(&mut out, |c: ViewCommands| {
        matches!(c, ViewCommands::FitOnScreen | ViewCommands::ZoomIn | ViewCommands::ZoomOut).then_some("View")
    });
    add(&mut out, |_: Tool| Some("Tools"));
    out
}

/// The commands of set `C` that `menu` files under a menu, labelled as their menu rows are.
fn add<C: CommandSet>(out: &mut Vec<HelpEntry>, menu: impl Fn(C) -> Option<&'static str>) {
    let Ok(defs) = C::defs() else { return };
    for def in defs {
        if let Some(name) = C::from_ref(&def.command).and_then(&menu) {
            out.push(HelpEntry::new(def.command, def.label).with_path([name]));
        }
    }
}

/// The menu that shows `command`.
fn menu_of(command: DiagCommand) -> &'static str {
    use DiagCommand::*;
    match command {
        New | Open | Save | SaveAs | Export | Print | PrintPreview => "File",
        Duplicate | FormatPainter => "Edit",
        Bold | Italic | Underline | TextLeft | TextCenter | TextRight | TextJustify | TextTop | TextMiddle
        | TextBottom | Bullets => "Format",
        Group
        | Ungroup
        | BringToFront
        | SendToBack
        | BringForward
        | SendBackward
        | AlignLeft
        | AlignCenter
        | AlignRight
        | AlignTop
        | AlignMiddle
        | AlignBottom
        | DistributeHorizontally
        | DistributeVertically
        | RotateRight
        | RotateLeft
        | FlipHorizontal
        | FlipVertical
        | ResetRoute
        | RightAngleConnector
        | StraightConnector => "Arrange",
        InsertPage | DuplicatePage | DeletePage | MovePageLeft | MovePageRight | PreviousPage | NextPage => "Page",
        Grid | Rulers | SnapToGrid | Glue | AutoAnchors | AutoConnect | Inspector | ShapesPanel | Palette => "View",
        SymbolStyleIec | SymbolStyleAnsi | ImportKicad | OpenStencil | ReloadLibraries => "Tools",
        Annotate | AnnotateAll | Erc | SchematicPanel | CleanUpJunctions | LineJumps | PlaceNetLabel | PlaceGround
        | PlaceVcc | PlaceNoConnect | PlaceBusEntry | PlaceJunction | NetlistKicad | NetlistSpice | NetlistCsv
        | ExportBom | InsertWaveform | WaveSource => "Schematic",
    }
}
