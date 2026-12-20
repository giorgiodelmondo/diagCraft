//! The command palette (Cmd+K): a search over the commands of the menus; the one picked fires as
//! its menu row's would.

use crate::commands::{DiagCommand, Tool};
use crate::script_keys::ScriptKeys;
use crate::scripting::SCRIPT_ACTION;
use craft::keymap::CommandRef;
use craft::ui::canvas::ViewCommands;
use craft::ui::contract::Bind;
use craft::ui::menu::search::{HelpEntry, SearchIndex, SearchWords, Synonyms};
use craft::ui::patterns::panels::CommandPalette;
use craft::ui::runtime::commands::{CommandSet, EditCommands};
use craft::ui::runtime::env::Env;
use diagcraft_engine::CommandSpec;
use egui::Ui;

/// The palette and the index of its entries.
pub struct Palette {
    /// The palette shows; it closes itself when a command is picked or it is dismissed.
    pub open: bool,
    entries: Vec<HelpEntry>,
    /// The entries of the script actions, after the commands'.
    scripts: usize,
    /// Built in the first pass that shows the palette, in the interface's language.
    index: Option<SearchIndex>,
    /// The script actions' shortcuts.
    keys: ScriptKeys,
}

impl Palette {
    pub fn new() -> Self {
        Palette { open: false, entries: entries(), scripts: 0, index: None, keys: ScriptKeys::default() }
    }

    /// Lists the actions scripts registered, under "Scripts".
    /// Their shortcuts work from now on; the notes say which were left out.
    pub fn set_script_actions(&mut self, actions: &[CommandSpec]) -> Vec<String> {
        let (keys, notes) = ScriptKeys::new(actions);
        self.keys = keys;
        self.entries.truncate(self.entries.len() - self.scripts);
        self.scripts = actions.len();
        self.entries.extend(actions.iter().map(|a| {
            let command = CommandRef::with_params(SCRIPT_ACTION, serde_json::json!({ "id": a.id }));
            let path = if a.category.is_empty() || a.category == "Script" {
                crate::i18n::tr("Scripts").to_owned()
            } else {
                crate::i18n::trf("Scripts: {category}", &[("category", &a.category)])
            };
            HelpEntry::new(command, a.title.clone()).with_path([path])
        }));
        self.index = None;
        notes
    }

    /// Relabels the commands in the interface's new language.
    pub fn language_changed(&mut self) {
        let scripts = self.entries.split_off(self.entries.len() - self.scripts);
        self.entries = entries();
        self.entries.extend(scripts);
        self.index = None;
    }

    /// The script action whose shortcut was pressed this frame ([`ScriptKeys::pressed`]).
    pub fn pressed_script_key(&self, ctx: &egui::Context) -> Option<String> {
        self.keys.pressed(ctx)
    }

    /// Shows the palette while it is open; the script action picked in this pass.
    pub fn show(&mut self, ui: &mut Ui) -> Option<String> {
        if !self.open {
            return None;
        }
        let env = Env::of(ui);
        let view = env.view();
        let entries = &self.entries;
        let index = self
            .index
            .get_or_insert_with(|| SearchIndex::new(&view, entries, &Synonyms::of(&view.words::<SearchWords>())));
        let picked =
            CommandPalette::new(crate::i18n::tr("Command Palette"), entries, index, Bind::bound(&mut self.open))
                .show(ui)
                .picked?;
        if picked.id != SCRIPT_ACTION {
            return None;
        }
        picked.params.get("id").and_then(|id| id.as_str()).map(str::to_owned)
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
            let label = crate::i18n::tr_str(&def.label);
            out.push(HelpEntry::new(def.command, label).with_path([crate::i18n::tr(name)]));
        }
    }
}

/// The menu that shows `command`.
pub fn menu_of(command: DiagCommand) -> &'static str {
    use DiagCommand::*;
    match command {
        New | Open | Save | SaveAs | SaveAsTemplate | SaveAsStencil | Export | Print | PrintPreview | CloseDrawing
        | NextDrawing | PreviousDrawing => "File",
        Duplicate | FormatPainter | Find | Replace => "Edit",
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
        | StraightConnector
        | CurvedConnector
        | LayoutTopToBottom
        | LayoutLeftToRight
        | Union
        | Combine
        | Fragment
        | Intersect
        | Subtract => "Arrange",
        InsertPage | PageSetup | DuplicatePage | DeletePage | BackgroundPage | MovePageLeft | MovePageRight
        | PreviousPage | NextPage => "Page",
        Grid | Rulers | SnapToGrid | SnapToShapes | GridSpacing1 | GridSpacing2 | GridSpacing5 | GridSpacing10
        | Glue | AutoAnchors | AutoConnect | Inspector | ShapesPanel | Palette | ToggleRibbon | ClassicToolbars
        | ZoomActualSize | ZoomPageWidth | ZoomToSelection => "View",
        ThemeClassic | ThemeSlate | ThemeForest | ThemeSunset | ThemeOcean | ThemeMono | QuickSubtle1
        | QuickModerate1 | QuickIntense1 | QuickSubtle2 | QuickModerate2 | QuickIntense2 => "Design",
        SymbolStyleIec | SymbolStyleAnsi | ImportKicad | OpenStencil | AddToMyShapes | ReloadLibraries
        | ScriptConsole | AssistantPanel | RunScript | ReloadScripts | AgentAccess => "Tools",
        UserManual | About => "Help",
        Annotate | AnnotateAll | Erc | SchematicPanel | CleanUpJunctions | LineJumps | PlaceNetLabel | PlaceGround
        | PlaceVcc | PlaceNoConnect | PlaceBusEntry | PlaceJunction | NetlistKicad | NetlistSpice | NetlistCsv
        | ExportBom | InsertWaveform | WaveSource => "Schematic",
        InsertPicture | LinkData | RefreshLinkedData | DataGraphics | ShowDataGraphics | InsertContainer
        | InsertCallout => "Insert",
    }
}
