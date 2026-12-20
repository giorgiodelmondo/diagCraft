//! The ribbon: tabs of titled command groups in place of the toolbar and the format bar. The
//! tabs are data ([`TABS`]): each group lists its controls, most of them commands, so a control
//! runs, shows its state and takes its shortcut as the menus do. Two tabs are contextual: Connector
//! while a connector is selected, Waveform while a waveform is edited. The File commands stay in the
//! File menu, and Save, Undo and Redo also sit in the quick access bar of the title bar.

use crate::commands::{DiagCommand, Tool};
use crate::formatbar::{self, Action, Fonts};
use crate::i18n::tr;
use craft::behavior::IconId;
use craft::keymap::{CommandKind, CommandRef};
use craft::menu::{Ribbon, RibbonGroup, RibbonMenuRequest, RibbonRow, RibbonTab};
use craft::ui::buttons::{Arrangement, Button, IconButton, SplitButton, SplitMenu, ToggleButton};
use craft::ui::canvas::ViewCommands;
use craft::ui::contract::{Bind, BodyCx, Gap, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Stack;
use craft::ui::menu::MenuItem;
use craft::ui::runtime::commands::{CommandSet, EditCommands};
use craft::ui::tabs::StripEnd;
use diagcraft_engine::Editor;
use egui::Ui;
use std::sync::OnceLock;

/// A ribbon tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabId {
    #[default]
    Home,
    Insert,
    Design,
    Arrange,
    Schematic,
    View,
    Tools,
    /// Contextual: one or more connectors selected.
    Connector,
    /// Contextual: a waveform being edited.
    Waveform,
}

impl TabId {
    /// The tab's key in the preferences.
    pub fn key(self) -> &'static str {
        match self {
            TabId::Home => "home",
            TabId::Insert => "insert",
            TabId::Design => "design",
            TabId::Arrange => "arrange",
            TabId::Schematic => "schematic",
            TabId::View => "view",
            TabId::Tools => "tools",
            TabId::Connector => "connector",
            TabId::Waveform => "waveform",
        }
    }

    /// The fixed tab whose key is `key`; Home for any other.
    pub fn from_key(key: &str) -> TabId {
        TabDef::FIXED.iter().map(|t| t.id).find(|id| id.key() == key).unwrap_or_default()
    }

    /// Whether the tab shows only in its context.
    pub fn contextual(self) -> bool {
        matches!(self, TabId::Connector | TabId::Waveform)
    }
}

/// A command of any of the app's command sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    D(DiagCommand),
    T(Tool),
    E(EditCommands),
    V(ViewCommands),
}

impl From<Cmd> for CommandRef {
    fn from(c: Cmd) -> CommandRef {
        match c {
            Cmd::D(c) => c.into(),
            Cmd::T(c) => c.into(),
            Cmd::E(c) => c.into(),
            Cmd::V(c) => c.into(),
        }
    }
}

/// A control the app draws itself (not one command).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Custom {
    /// Font, size, bold, italic, underline, text colour.
    Font,
    /// Fill, line colour, weight and pattern.
    ShapeStyle,
    /// Line colour, weight and pattern (connectors).
    LineStyle,
    /// Begin and end arrows.
    Arrows,
}

/// One control of a group.
#[derive(Clone, Copy, Debug)]
pub enum Item {
    /// A large button: the icon over the label.
    Big(Cmd),
    /// Small buttons stacked three high, icon beside the label.
    Column(&'static [Cmd]),
    /// Small icon-only buttons, three rows.
    Icons(&'static [Cmd]),
    /// Small buttons stacked, each with an arrow that opens more commands.
    Splits(&'static [(Cmd, &'static [Cmd])]),
    /// A control the app draws.
    Custom(Custom),
}

/// A titled group of controls.
#[derive(Clone, Copy, Debug)]
pub struct GroupDef {
    pub key: &'static str,
    pub title: &'static str,
    /// The icon of the group's button when it is collapsed.
    pub icon: &'static str,
    pub items: &'static [Item],
}

/// A tab with its groups. The Waveform tab's groups are the waveform editor's own.
#[derive(Clone, Copy, Debug)]
pub struct TabDef {
    pub id: TabId,
    pub title: &'static str,
    pub groups: &'static [GroupDef],
}

use Cmd::{D, E, T, V};
use DiagCommand as Dc;

const fn group(key: &'static str, title: &'static str, icon: &'static str, items: &'static [Item]) -> GroupDef {
    GroupDef { key, title, icon, items }
}

impl TabDef {
    /// The tabs that always show, in order.
    pub const FIXED: [TabDef; 7] = [
        TabDef {
            id: TabId::Home,
            title: "Home",
            groups: &[
                group(
                    "clipboard",
                    "Clipboard",
                    "copy",
                    &[
                        Item::Big(E(EditCommands::Paste)),
                        Item::Column(&[E(EditCommands::Cut), E(EditCommands::Copy), D(Dc::FormatPainter)]),
                    ],
                ),
                group(
                    "tools",
                    "Tools",
                    "pointer",
                    &[
                        Item::Big(T(Tool::Pointer)),
                        Item::Big(T(Tool::Connector)),
                        Item::Big(T(Tool::Text)),
                        Item::Icons(&[
                            T(Tool::Rectangle),
                            T(Tool::Ellipse),
                            T(Tool::Diamond),
                            T(Tool::Line),
                            T(Tool::Polyline),
                            T(Tool::Arc),
                            T(Tool::Freeform),
                        ]),
                    ],
                ),
                group("font", "Font", "text", &[Item::Custom(Custom::Font)]),
                group(
                    "paragraph",
                    "Paragraph",
                    "align_left",
                    &[Item::Icons(&[
                        D(Dc::TextLeft),
                        D(Dc::TextCenter),
                        D(Dc::TextRight),
                        D(Dc::TextJustify),
                        D(Dc::TextTop),
                        D(Dc::TextMiddle),
                        D(Dc::TextBottom),
                        D(Dc::Bullets),
                    ])],
                ),
                group("shapestyle", "Shape Style", "palette", &[Item::Custom(Custom::ShapeStyle)]),
                group(
                    "editing",
                    "Editing",
                    "selection_arrow",
                    &[
                        Item::Column(&[D(Dc::Duplicate), E(EditCommands::Delete), E(EditCommands::SelectAll)]),
                        Item::Column(&[D(Dc::Find), D(Dc::Replace)]),
                    ],
                ),
            ],
        },
        TabDef {
            id: TabId::Insert,
            title: "Insert",
            groups: &[
                group("pages", "Pages", "square_plus", &[Item::Big(D(Dc::InsertPage))]),
                group("illustrations", "Illustrations", "image", &[Item::Big(D(Dc::InsertPicture))]),
                group(
                    "diagram parts",
                    "Diagram Parts",
                    "frame_placeholder",
                    &[Item::Big(D(Dc::InsertContainer)), Item::Big(D(Dc::InsertCallout))],
                ),
                group(
                    "data",
                    "Data",
                    "link",
                    &[
                        Item::Big(D(Dc::LinkData)),
                        Item::Column(&[D(Dc::RefreshLinkedData), D(Dc::DataGraphics), D(Dc::ShowDataGraphics)]),
                    ],
                ),
                group("diagrams", "Diagrams", "audio", &[Item::Big(D(Dc::InsertWaveform))]),
                group(
                    "symbols",
                    "Symbols",
                    "swatch_book",
                    &[
                        Item::Big(D(Dc::ShapesPanel)),
                        Item::Column(&[D(Dc::OpenStencil), D(Dc::ImportKicad), D(Dc::ReloadLibraries)]),
                        Item::Column(&[D(Dc::AddToMyShapes)]),
                    ],
                ),
            ],
        },
        TabDef {
            id: TabId::Design,
            title: "Design",
            groups: &[
                group(
                    "pages",
                    "Pages",
                    "copy",
                    &[
                        Item::Big(D(Dc::PageSetup)),
                        Item::Column(&[D(Dc::DuplicatePage), D(Dc::DeletePage), D(Dc::BackgroundPage)]),
                        Item::Column(&[D(Dc::MovePageLeft), D(Dc::MovePageRight)]),
                        Item::Column(&[D(Dc::PreviousPage), D(Dc::NextPage)]),
                    ],
                ),
                group(
                    "themes",
                    "Themes",
                    "swatch_book",
                    &[
                        Item::Column(&[D(Dc::ThemeClassic), D(Dc::ThemeSlate), D(Dc::ThemeForest)]),
                        Item::Column(&[D(Dc::ThemeSunset), D(Dc::ThemeOcean), D(Dc::ThemeMono)]),
                    ],
                ),
                group(
                    "quickstyles",
                    "Quick Styles",
                    "paint_bucket",
                    &[
                        Item::Column(&[D(Dc::QuickSubtle1), D(Dc::QuickModerate1), D(Dc::QuickIntense1)]),
                        Item::Column(&[D(Dc::QuickSubtle2), D(Dc::QuickModerate2), D(Dc::QuickIntense2)]),
                    ],
                ),
                group(
                    "symbolstyle",
                    "Symbol Style",
                    "square",
                    &[Item::Column(&[D(Dc::SymbolStyleIec), D(Dc::SymbolStyleAnsi)])],
                ),
            ],
        },
        TabDef {
            id: TabId::Arrange,
            title: "Arrange",
            groups: &[
                group("group", "Group", "link_layers", &[Item::Big(D(Dc::Group)), Item::Big(D(Dc::Ungroup))]),
                group(
                    "layout",
                    "Layout",
                    "network",
                    &[Item::Column(&[D(Dc::LayoutTopToBottom), D(Dc::LayoutLeftToRight)])],
                ),
                group(
                    "operations",
                    "Operations",
                    "square_plus",
                    &[
                        Item::Column(&[D(Dc::Union), D(Dc::Combine), D(Dc::Fragment)]),
                        Item::Column(&[D(Dc::Intersect), D(Dc::Subtract)]),
                    ],
                ),
                group(
                    "order",
                    "Order",
                    "layers",
                    &[Item::Splits(&[
                        (D(Dc::BringToFront), &[D(Dc::BringForward)]),
                        (D(Dc::SendToBack), &[D(Dc::SendBackward)]),
                    ])],
                ),
                group(
                    "align",
                    "Align",
                    "align_edge_left",
                    &[Item::Icons(&[
                        D(Dc::AlignLeft),
                        D(Dc::AlignCenter),
                        D(Dc::AlignRight),
                        D(Dc::AlignTop),
                        D(Dc::AlignMiddle),
                        D(Dc::AlignBottom),
                    ])],
                ),
                group(
                    "distribute",
                    "Distribute",
                    "distribute_horizontal",
                    &[Item::Column(&[D(Dc::DistributeHorizontally), D(Dc::DistributeVertically)])],
                ),
                group(
                    "rotate",
                    "Rotate and Flip",
                    "rotate_cw",
                    &[
                        Item::Column(&[D(Dc::RotateRight), D(Dc::RotateLeft)]),
                        Item::Column(&[D(Dc::FlipHorizontal), D(Dc::FlipVertical)]),
                    ],
                ),
            ],
        },
        TabDef {
            id: TabId::Schematic,
            title: "Schematic",
            groups: &[
                group("wiring", "Wiring", "stroke_join_miter", &[Item::Big(T(Tool::Wire)), Item::Big(T(Tool::Bus))]),
                group(
                    "netsymbols",
                    "Net Symbols",
                    "bookmark",
                    &[
                        Item::Column(&[D(Dc::PlaceNetLabel), D(Dc::PlaceGround), D(Dc::PlaceVcc)]),
                        Item::Column(&[D(Dc::PlaceNoConnect), D(Dc::PlaceBusEntry), D(Dc::PlaceJunction)]),
                    ],
                ),
                group(
                    "check",
                    "Check",
                    "bug",
                    &[
                        Item::Big(D(Dc::Erc)),
                        Item::Splits(&[(D(Dc::Annotate), &[D(Dc::AnnotateAll)])]),
                        Item::Column(&[D(Dc::CleanUpJunctions), D(Dc::LineJumps), D(Dc::SchematicPanel)]),
                    ],
                ),
                group(
                    "export",
                    "Export",
                    "export",
                    &[
                        Item::Splits(&[(D(Dc::NetlistKicad), &[D(Dc::NetlistSpice), D(Dc::NetlistCsv)])]),
                        Item::Column(&[D(Dc::ExportBom)]),
                    ],
                ),
            ],
        },
        TabDef {
            id: TabId::View,
            title: "View",
            groups: &[
                group(
                    "zoom",
                    "Zoom",
                    "zoom_in",
                    &[
                        Item::Big(V(ViewCommands::FitOnScreen)),
                        Item::Column(&[V(ViewCommands::ZoomIn), V(ViewCommands::ZoomOut)]),
                        Item::Column(&[
                            D(DiagCommand::ZoomActualSize),
                            D(DiagCommand::ZoomPageWidth),
                            D(DiagCommand::ZoomToSelection),
                        ]),
                    ],
                ),
                group(
                    "show",
                    "Show",
                    "grid",
                    &[
                        Item::Splits(&[(
                            D(Dc::Grid),
                            &[D(Dc::GridSpacing1), D(Dc::GridSpacing2), D(Dc::GridSpacing5), D(Dc::GridSpacing10)],
                        )]),
                        Item::Column(&[D(Dc::Rulers)]),
                    ],
                ),
                group(
                    "aids",
                    "Drawing Aids",
                    "snap",
                    &[
                        Item::Column(&[D(Dc::SnapToGrid), D(Dc::SnapToShapes), D(Dc::Glue)]),
                        Item::Column(&[D(Dc::AutoAnchors), D(Dc::AutoConnect)]),
                    ],
                ),
                group(
                    "panels",
                    "Panels",
                    "panel_right",
                    &[
                        Item::Column(&[D(Dc::ShapesPanel), D(Dc::Inspector), D(Dc::SchematicPanel)]),
                        Item::Column(&[D(Dc::WaveSource), D(Dc::ScriptConsole), D(Dc::AssistantPanel)]),
                    ],
                ),
                group(
                    "drawings",
                    "Drawings",
                    "app_window",
                    &[Item::Column(&[D(Dc::NextDrawing), D(Dc::PreviousDrawing), D(Dc::CloseDrawing)])],
                ),
                group(
                    "window",
                    "Window",
                    "app_window",
                    &[Item::Column(&[D(Dc::Palette), D(Dc::ToggleRibbon), D(Dc::ClassicToolbars)])],
                ),
                group("help", "Help", "question_mark", &[Item::Column(&[D(Dc::UserManual), D(Dc::About)])]),
            ],
        },
        TabDef {
            id: TabId::Tools,
            title: "Tools",
            groups: &[
                group(
                    "scripts",
                    "Scripts",
                    "keyboard",
                    &[Item::Big(D(Dc::ScriptConsole)), Item::Column(&[D(Dc::RunScript), D(Dc::ReloadScripts)])],
                ),
                group("ai", "AI", "sparkles", &[Item::Big(D(Dc::AssistantPanel)), Item::Column(&[D(Dc::AgentAccess)])]),
            ],
        },
    ];

    /// The Connector tab, while a connector is selected.
    pub const CONNECTOR: TabDef = TabDef {
        id: TabId::Connector,
        title: "Connector",
        groups: &[
            group(
                "routing",
                "Routing",
                "route_elbow",
                &[
                    Item::Big(D(Dc::RightAngleConnector)),
                    Item::Big(D(Dc::StraightConnector)),
                    Item::Big(D(Dc::CurvedConnector)),
                    Item::Column(&[D(Dc::ResetRoute), D(Dc::LineJumps)]),
                ],
            ),
            group("line", "Line", "pen_tool", &[Item::Custom(Custom::LineStyle)]),
            group("ends", "Ends", "arrow_left_fixed", &[Item::Custom(Custom::Arrows)]),
        ],
    };

    /// The Waveform tab, while a waveform is edited; its groups are the editor's.
    pub const WAVEFORM: TabDef = TabDef { id: TabId::Waveform, title: "Waveform", groups: &[] };
}

/// The File commands: in the File menu only (and Save in the quick access bar).
pub const FILE_COMMANDS: [DiagCommand; 10] = [
    Dc::New,
    Dc::Open,
    Dc::Save,
    Dc::SaveAs,
    Dc::SaveAsTemplate,
    Dc::SaveAsStencil,
    Dc::Export,
    Dc::Print,
    Dc::PrintPreview,
    Dc::CloseDrawing,
];

/// What a command's surfaces need: its icon and whether it toggles.
struct Def {
    command: CommandRef,
    icon: Option<IconId>,
    toggles: bool,
}

fn defs() -> &'static [Def] {
    static DEFS: OnceLock<Vec<Def>> = OnceLock::new();
    DEFS.get_or_init(|| {
        fn of<C: CommandSet>(out: &mut Vec<Def>) {
            for def in C::defs().unwrap_or_default() {
                let toggles = !matches!(def.kind, CommandKind::Command);
                // the derive's names are static; the cache is built once, so an owned one is kept for good
                let icon = def.icon.map(|name| match name {
                    std::borrow::Cow::Borrowed(name) => IconId::new(name),
                    std::borrow::Cow::Owned(name) => IconId::new(Box::leak(name.into_boxed_str())),
                });
                out.push(Def { icon, command: def.command, toggles });
            }
        }
        let mut out = Vec::new();
        of::<DiagCommand>(&mut out);
        of::<Tool>(&mut out);
        of::<EditCommands>(&mut out);
        of::<ViewCommands>(&mut out);
        out
    })
}

fn def_of(command: &CommandRef) -> Option<&'static Def> {
    defs().iter().find(|d| d.command == *command)
}

/// The icon of the framework's commands that have none of their own.
fn own_icon(cmd: Cmd) -> Option<IconId> {
    Some(IconId::new(match cmd {
        E(EditCommands::Paste) => "import",
        E(EditCommands::SelectAll) => "selection_arrow",
        V(ViewCommands::FitOnScreen) => "maximize_2",
        V(ViewCommands::ZoomIn) => "zoom_in",
        V(ViewCommands::ZoomOut) => "zoom_out",
        _ => return None,
    }))
}

/// The icon of `cmd`.
fn icon_of(cmd: Cmd) -> IconId {
    own_icon(cmd).or_else(|| def_of(&cmd.into()).and_then(|d| d.icon.clone())).unwrap_or_else(|| IconId::new("square"))
}

fn toggles(cmd: Cmd) -> bool {
    def_of(&cmd.into()).is_some_and(|d| d.toggles)
}

/// A button for `cmd`: a toggle for toggles and tools.
fn button(ui: &mut Ui, cmd: Cmd, arrangement: Arrangement, icon_only: bool) {
    let icon = icon_of(cmd);
    if toggles(cmd) {
        let b = ToggleButton::command(cmd).icon(icon).arrangement(arrangement);
        let _ = if icon_only { b.icon_only().show(ui) } else { b.show(ui) };
    } else if icon_only {
        let _ = IconButton::command(icon, cmd).show(ui);
    } else {
        let _ = Button::command(cmd).icon(icon).arrangement(arrangement).show(ui);
    }
}

/// A small button whose arrow opens the menu of `more`.
fn split(ui: &mut Ui, main: Cmd, more: &'static [Cmd]) {
    let menu = SplitMenu::<u8>::Body(Box::new(move |ui: &mut Ui, _: &mut BodyCx<'_>| {
        for cmd in more {
            MenuItem::command(*cmd).show(ui);
        }
    }));
    let _ = SplitButton::command(main, menu).icon(icon_of(main)).show(ui);
}

/// What the custom controls work on.
pub struct Format<'a> {
    pub shape: &'a diagcraft_model::Shape,
    pub on: bool,
    pub fonts: &'a Fonts,
    pub actions: &'a mut Vec<Action>,
}

fn item(ui: &mut Ui, item: &Item, format: &mut Format<'_>) {
    match item {
        Item::Big(cmd) => button(ui, *cmd, Arrangement::Stacked, false),
        Item::Column(cmds) => {
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for cmd in *cmds {
                    button(ui, *cmd, Arrangement::Inline, false);
                }
            });
        }
        Item::Icons(cmds) => {
            let per_row = cmds.len().div_ceil(3).max(1);
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for row in cmds.chunks(per_row) {
                    ui.horizontal(|ui| {
                        for cmd in row {
                            button(ui, *cmd, Arrangement::Inline, true);
                        }
                    });
                }
            });
        }
        Item::Splits(splits) => {
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for (main, more) in *splits {
                    split(ui, *main, more);
                }
            });
        }
        Item::Custom(custom) => {
            let Format { shape, on, fonts, actions } = format;
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| match custom {
                Custom::Font => {
                    formatbar::font_pickers(ui, shape, *on, fonts, actions);
                    ui.horizontal(|ui| formatbar::text_style_controls(ui, shape, *on, actions));
                }
                Custom::ShapeStyle => {
                    // the wells are named, as their tooltips are
                    ui.horizontal(|ui| {
                        Text::new(tr("Fill")).show(ui);
                        formatbar::fill_control(ui, shape, *on, actions);
                        Text::new(tr("Line")).show(ui);
                        formatbar::line_color_control(ui, shape, *on, actions);
                    });
                    formatbar::line_shape_controls(ui, shape, *on, actions);
                }
                Custom::LineStyle => formatbar::line_controls(ui, shape, *on, actions),
                Custom::Arrows => formatbar::arrow_controls(ui, shape, *on, actions),
            });
        }
    }
}

/// Shows `tab`'s groups in `row`.
fn groups(row: &mut RibbonRow<'_>, tab: &TabDef, format: &mut Format<'_>) {
    for g in tab.groups {
        row.group(RibbonGroup::new((tab.id, g.key), tr(g.title), IconId::new(g.icon).into()), |ui| {
            for i in g.items {
                item(ui, i, format);
            }
        });
    }
}

/// The ribbon's state the app keeps.
#[derive(Default)]
pub struct RibbonState {
    /// The tab shown.
    pub shown: TabId,
    /// A waveform was being edited last pass.
    was_wave: bool,
}

impl RibbonState {
    /// The ribbon showing `shown`.
    pub fn new(shown: TabId) -> Self {
        RibbonState { shown, was_wave: false }
    }
}

/// What the ribbon asked for this pass.
pub struct Shown {
    /// The fixed tab the user picked, to keep.
    pub picked_fixed: Option<TabId>,
    /// The minimised state changed.
    pub minimised_changed: bool,
}

/// What the ribbon is shown over.
pub struct Context<'a> {
    pub editor: &'a mut Editor,
    pub fonts: &'a Fonts,
    pub wave: &'a mut Option<crate::waveedit::WaveEditing>,
    /// The fixed tab kept in the preferences.
    pub kept: TabId,
    pub minimised: &'a mut bool,
    /// Connectors selected.
    pub connectors: usize,
}

/// Shows the ribbon and applies what its custom controls asked for.
pub fn show(ui: &mut Ui, state: &mut RibbonState, cx: Context<'_>) -> Shown {
    let Context { editor, fonts, wave, kept, minimised, connectors } = cx;
    let waving = wave.is_some();
    // the contextual tabs come and go with their context; the Waveform tab shows itself
    if waving && !state.was_wave {
        state.shown = TabId::Waveform;
    }
    state.was_wave = waving;
    let mut tabs: Vec<&TabDef> = TabDef::FIXED.iter().collect();
    if connectors > 0 {
        tabs.push(&TabDef::CONNECTOR);
    }
    if waving {
        tabs.push(&TabDef::WAVEFORM);
    }
    if !tabs.iter().any(|t| t.id == state.shown) {
        state.shown = kept;
    }
    let ribbon_tabs: Vec<RibbonTab<TabId>> = tabs
        .iter()
        .map(|t| {
            let tab = RibbonTab::new(t.id, tr(t.title));
            if t.id.contextual() { tab.contextual() } else { tab }
        })
        .collect();

    // the controls show the first selected shape's format; on the Connector tab, the first connector's
    let (page, selection) = (editor.page(), editor.selection());
    let mut selected = selection.iter().filter_map(|id| page.and_then(|p| p.shape(*id)));
    let first =
        if state.shown == TabId::Connector { selected.find(|s| s.is_connector()) } else { selected.next() }.cloned();
    let on = first.is_some();
    let shape = first.unwrap_or_else(|| diagcraft_model::Shape::new(diagcraft_model::ShapeKind::Rectangle));
    let mut actions = Vec::new();
    let mut wave_action = None;
    let search = [StripEnd::command(tr("Search commands…"), IconId::new("search").into(), DiagCommand::Palette)];
    let mut menu = |ui: &mut Ui, _: &RibbonMenuRequest, _: &mut BodyCx<'_>| {
        MenuItem::command(DiagCommand::ToggleRibbon).show(ui);
        MenuItem::command(DiagCommand::ClassicToolbars).show(ui);
    };
    let was_minimised = *minimised;
    let out = Ribbon::new(tr("Ribbon"), &ribbon_tabs, Bind::given(state.shown))
        .minimised(Bind::bound(minimised))
        .trailing(&search)
        .context_menu(&mut menu)
        .show(ui, |row, id| {
            let mut format = Format { shape: &shape, on, fonts, actions: &mut actions };
            match id {
                TabId::Waveform => crate::waveedit::ribbon_groups(row, wave.as_ref(), &mut wave_action),
                id => {
                    if let Some(tab) = tabs.iter().find(|t| t.id == *id) {
                        groups(row, tab, &mut format);
                    }
                }
            }
        });
    formatbar::apply(editor, actions);
    if let Some(action) = wave_action {
        crate::waveedit::act_ribbon(wave, editor, action);
    }
    let mut picked_fixed = None;
    if let Some(next) = out.shown
        && next != state.shown
    {
        state.shown = next;
        if !next.contextual() {
            picked_fixed = Some(next);
        }
    }
    Shown { picked_fixed, minimised_changed: was_minimised != *minimised }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_items() -> Vec<Cmd> {
        let mut out = Vec::new();
        for tab in TabDef::FIXED.iter().chain([&TabDef::CONNECTOR]) {
            for g in tab.groups {
                for i in g.items {
                    match i {
                        Item::Big(c) => out.push(*c),
                        Item::Column(cs) | Item::Icons(cs) => out.extend(cs.iter().copied()),
                        Item::Splits(splits) => {
                            for (c, more) in *splits {
                                out.push(*c);
                                out.extend(more.iter().copied());
                            }
                        }
                        // the font controls hold bold, italic and underline
                        Item::Custom(Custom::Font) => out.extend([D(Dc::Bold), D(Dc::Italic), D(Dc::Underline)]),
                        Item::Custom(_) => {}
                    }
                }
            }
        }
        out
    }

    /// Every command has a place: a ribbon group or the File menu.
    #[test]
    fn every_command_is_on_the_ribbon_or_in_the_file_menu() {
        let shown: Vec<CommandRef> = all_items().into_iter().map(CommandRef::from).collect();
        let file: Vec<CommandRef> = FILE_COMMANDS.into_iter().map(CommandRef::from).collect();
        let mut missing = Vec::new();
        for def in DiagCommand::defs().unwrap().into_iter().chain(Tool::defs().unwrap()) {
            if !shown.contains(&def.command) && !file.contains(&def.command) {
                missing.push(def.label);
            }
        }
        assert!(missing.is_empty(), "not on the ribbon: {missing:?}");
    }

    /// Every ribbon command has an icon.
    #[test]
    fn every_ribbon_command_has_an_icon() {
        let bare: Vec<_> = all_items()
            .into_iter()
            .filter(|c| own_icon(*c).is_none() && def_of(&(*c).into()).and_then(|d| d.icon.as_ref()).is_none())
            .collect();
        assert!(bare.is_empty(), "no icon: {bare:?}");
    }

    #[test]
    fn tab_keys_read_back() {
        for tab in TabDef::FIXED {
            assert_eq!(TabId::from_key(tab.id.key()), tab.id);
        }
        assert_eq!(TabId::from_key("connector"), TabId::Home);
    }
}
