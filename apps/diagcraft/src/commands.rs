//! The app's commands: menu rows, shortcuts and command palette entries, one place each.

use craft::ui::contract::CommandSet;

/// File, Edit, Arrange and Page commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, CommandSet)]
#[command(prefix = "diag")]
#[non_exhaustive]
pub enum DiagCommand {
    #[command(icon = "new_file", label = "New Drawing", default = "Cmd+N")]
    New,
    #[command(icon = "folder_open", label = "Open…", default = "Cmd+O")]
    Open,
    #[command(icon = "save", label = "Save", default = "Cmd+S")]
    Save,
    #[command(icon = "save", label = "Save As…", default = "Cmd+Shift+S")]
    SaveAs,
    #[command(icon = "layer_template", label = "Save as Template…")]
    SaveAsTemplate,
    /// Closes the shown drawing (asking about its unsaved changes).
    #[command(icon = "close", label = "Close Drawing", default = "Cmd+W")]
    CloseDrawing,
    #[command(icon = "chevron_right", label = "Next Drawing", default = "Ctrl+Tab")]
    NextDrawing,
    #[command(icon = "chevron_left", label = "Previous Drawing", default = "Ctrl+Shift+Tab")]
    PreviousDrawing,
    /// Writes the shapes of the shown page as the masters of a VSDX stencil.
    #[command(icon = "swatch_book", label = "Save as Stencil…")]
    SaveAsStencil,
    #[command(icon = "export", label = "Export…", default = "Cmd+E")]
    Export,
    #[command(icon = "file", label = "Print…", default = "Cmd+P")]
    Print,
    #[command(icon = "eye", label = "Print Preview…")]
    PrintPreview,
    #[command(icon = "copy", label = "Duplicate", default = "Cmd+D")]
    Duplicate,
    /// Selects the shapes whose text holds what is looked for.
    #[command(icon = "search", label = "Find…", default = "Cmd+F")]
    Find,
    /// Replaces a text in the shapes' text and shape data.
    #[command(icon = "swap_horizontal", label = "Replace…")]
    Replace,
    #[command(icon = "link_layers", label = "Group", default = "Cmd+G")]
    Group,
    #[command(icon = "unlink", label = "Ungroup", default = "Cmd+Shift+G")]
    Ungroup,
    #[command(icon = "network", label = "Layout Top to Bottom")]
    LayoutTopToBottom,
    #[command(icon = "layout_grid", label = "Layout Left to Right")]
    LayoutLeftToRight,
    #[command(icon = "square_plus", label = "Union")]
    Union,
    #[command(icon = "blend", label = "Combine")]
    Combine,
    #[command(icon = "scissors", label = "Fragment")]
    Fragment,
    #[command(icon = "squares_subtract", label = "Intersect")]
    Intersect,
    #[command(icon = "minus", label = "Subtract")]
    Subtract,
    #[command(icon = "arrow_up", label = "Bring to Front", default = "Cmd+Shift+F")]
    BringToFront,
    #[command(icon = "arrow_down", label = "Send to Back", default = "Cmd+Shift+B")]
    SendToBack,
    #[command(icon = "arrow_up", label = "Bring Forward")]
    BringForward,
    #[command(icon = "arrow_down", label = "Send Backward")]
    SendBackward,
    #[command(icon = "align_edge_left", label = "Align Left")]
    AlignLeft,
    #[command(icon = "align_edge_hcenter", label = "Align Center")]
    AlignCenter,
    #[command(icon = "align_edge_right", label = "Align Right")]
    AlignRight,
    #[command(icon = "align_edge_top", label = "Align Top")]
    AlignTop,
    #[command(icon = "align_edge_vcenter", label = "Align Middle")]
    AlignMiddle,
    #[command(icon = "align_edge_bottom", label = "Align Bottom")]
    AlignBottom,
    #[command(icon = "distribute_horizontal", label = "Distribute Horizontally")]
    DistributeHorizontally,
    #[command(icon = "distribute_vertical", label = "Distribute Vertically")]
    DistributeVertically,
    #[command(icon = "rotate_cw", label = "Rotate Right 90°", default = "Cmd+R")]
    RotateRight,
    #[command(icon = "rotate_ccw", label = "Rotate Left 90°", default = "Cmd+L")]
    RotateLeft,
    #[command(icon = "flip_horizontal", label = "Flip Horizontal", default = "Cmd+H")]
    FlipHorizontal,
    #[command(icon = "flip_vertical", label = "Flip Vertical", default = "Cmd+J")]
    FlipVertical,
    #[command(icon = "reset", label = "Reset Route")]
    ResetRoute,
    #[command(icon = "route_elbow", label = "Right-Angle Connector")]
    RightAngleConnector,
    #[command(icon = "route_straight", label = "Straight Connector")]
    StraightConnector,
    #[command(icon = "route_curved", label = "Curved Connector")]
    CurvedConnector,
    #[command(icon = "link", label = "Glue", kind = "toggle")]
    Glue,
    #[command(icon = "target", label = "Auto Anchor Points", kind = "toggle")]
    AutoAnchors,
    #[command(icon = "sparkles", label = "AutoConnect", kind = "toggle")]
    AutoConnect,
    #[command(icon = "text_bold", label = "Bold", kind = "toggle", default = "Cmd+B")]
    Bold,
    #[command(icon = "text_italic", label = "Italic", kind = "toggle", default = "Cmd+I")]
    Italic,
    #[command(icon = "text_underline", label = "Underline", kind = "toggle", default = "Cmd+U")]
    Underline,
    #[command(icon = "align_left", label = "Align Text Left", kind = "toggle")]
    TextLeft,
    #[command(icon = "align_center", label = "Center Text", kind = "toggle")]
    TextCenter,
    #[command(icon = "align_right", label = "Align Text Right", kind = "toggle")]
    TextRight,
    #[command(icon = "align_justify", label = "Justify Text", kind = "toggle")]
    TextJustify,
    #[command(icon = "text_align_top", label = "Align Text Top", kind = "toggle")]
    TextTop,
    #[command(icon = "text_align_middle", label = "Align Text Middle", kind = "toggle")]
    TextMiddle,
    #[command(icon = "text_align_bottom", label = "Align Text Bottom", kind = "toggle")]
    TextBottom,
    #[command(icon = "list", label = "Bullets", kind = "toggle")]
    Bullets,
    #[command(icon = "brush", label = "Format Painter", default = "Cmd+Shift+P")]
    FormatPainter,
    #[command(icon = "square_plus", label = "Insert Page")]
    InsertPage,
    /// The page's size, orientation and Auto Size.
    #[command(icon = "orientation_landscape", label = "Page Setup…")]
    PageSetup,
    #[command(icon = "copy", label = "Duplicate Page")]
    DuplicatePage,
    #[command(icon = "trash", label = "Delete Page")]
    DeletePage,
    /// The shown page becomes a background: drawn behind the pages that name it.
    #[command(icon = "layers", label = "Background Page", kind = "toggle")]
    BackgroundPage,
    #[command(icon = "chevron_left", label = "Move Page Left")]
    MovePageLeft,
    #[command(icon = "chevron_right", label = "Move Page Right")]
    MovePageRight,
    #[command(icon = "chevrons_left", label = "Previous Page", default = "Cmd+PageUp")]
    PreviousPage,
    #[command(icon = "chevrons_right", label = "Next Page", default = "Cmd+PageDown")]
    NextPage,
    #[command(icon = "grid", label = "Grid", kind = "toggle")]
    Grid,
    #[command(icon = "ruler", label = "Rulers", kind = "toggle", default = "Cmd+Shift+R")]
    Rulers,
    #[command(icon = "snap", label = "Snap to Grid", kind = "toggle")]
    SnapToGrid,
    /// Moves line up with the edges and centres of the other shapes, showing guides.
    #[command(icon = "layout_grid", label = "Snap to Shapes", kind = "toggle")]
    SnapToShapes,
    #[command(icon = "grid_small", label = "Grid Spacing: 1 mm", kind = "toggle")]
    GridSpacing1,
    #[command(icon = "grid_small", label = "Grid Spacing: 2 mm", kind = "toggle")]
    GridSpacing2,
    #[command(icon = "grid", label = "Grid Spacing: 5 mm", kind = "toggle")]
    GridSpacing5,
    #[command(icon = "grid", label = "Grid Spacing: 10 mm", kind = "toggle")]
    GridSpacing10,
    #[command(icon = "panel_right", label = "Inspector", kind = "toggle", default = "F3")]
    Inspector,
    #[command(icon = "panel_left", label = "Shapes", kind = "toggle", default = "F2")]
    ShapesPanel,
    #[command(icon = "swatch_book", label = "Classic Theme", kind = "toggle")]
    ThemeClassic,
    #[command(icon = "swatch_book", label = "Slate Theme", kind = "toggle")]
    ThemeSlate,
    #[command(icon = "swatch_book", label = "Forest Theme", kind = "toggle")]
    ThemeForest,
    #[command(icon = "swatch_book", label = "Sunset Theme", kind = "toggle")]
    ThemeSunset,
    #[command(icon = "swatch_book", label = "Ocean Theme", kind = "toggle")]
    ThemeOcean,
    #[command(icon = "swatch_book", label = "Mono Theme", kind = "toggle")]
    ThemeMono,
    #[command(icon = "paint_bucket", label = "Subtle, Accent 1")]
    QuickSubtle1,
    #[command(icon = "paint_bucket", label = "Moderate, Accent 1")]
    QuickModerate1,
    #[command(icon = "paint_bucket", label = "Intense, Accent 1")]
    QuickIntense1,
    #[command(icon = "paint_bucket", label = "Subtle, Accent 2")]
    QuickSubtle2,
    #[command(icon = "paint_bucket", label = "Moderate, Accent 2")]
    QuickModerate2,
    #[command(icon = "paint_bucket", label = "Intense, Accent 2")]
    QuickIntense2,
    #[command(icon = "square", label = "Symbol Style: IEC 60617", kind = "toggle")]
    SymbolStyleIec,
    #[command(icon = "triangle", label = "Symbol Style: ANSI / IEEE 315", kind = "toggle")]
    SymbolStyleAnsi,
    #[command(icon = "import", label = "Import KiCad Symbol Library…")]
    ImportKicad,
    #[command(icon = "swatch_book", label = "Open Stencil…")]
    OpenStencil,
    /// Saves copies of the selected shapes in My Shapes, under a name asked for.
    #[command(icon = "star", label = "Add to My Shapes…")]
    AddToMyShapes,
    #[command(icon = "refresh", label = "Reload Symbol Libraries")]
    ReloadLibraries,
    #[command(icon = "keyboard", label = "Script Console", kind = "toggle", default = "Cmd+Shift+J")]
    ScriptConsole,
    #[command(icon = "sparkles", label = "Assistant", kind = "toggle", default = "Cmd+Shift+A")]
    AssistantPanel,
    #[command(icon = "play", label = "Run Script…")]
    RunScript,
    #[command(icon = "refresh", label = "Reload Startup Scripts")]
    ReloadScripts,
    /// The app-wide consent to AI agents (attach mode) and the Assistant.
    #[command(icon = "sparkles", label = "Let AI Agents Use DiagCraft", kind = "toggle")]
    AgentAccess,
    #[command(icon = "search", label = "Command Palette…", default = "Cmd+K")]
    Palette,
    /// Opens the user manual in the browser.
    #[command(icon = "question_mark", label = "User Manual", default = "F1")]
    UserManual,
    /// The version and the licences.
    #[command(icon = "info", label = "About DiagCraft")]
    About,
    #[command(icon = "list_numbered", label = "Annotate (Keep Existing)")]
    Annotate,
    #[command(icon = "list_numbered", label = "Annotate (Renumber All)")]
    AnnotateAll,
    #[command(icon = "bug", label = "Electrical Rules Check")]
    Erc,
    #[command(icon = "network", label = "Schematic Panel", kind = "toggle")]
    SchematicPanel,
    #[command(icon = "brush_cleaning", label = "Clean Up Junctions")]
    CleanUpJunctions,
    #[command(icon = "route_curved", label = "Line Jumps", kind = "toggle")]
    LineJumps,
    #[command(icon = "bookmark", label = "Place Net Label")]
    PlaceNetLabel,
    #[command(icon = "chevron_down", label = "Place Ground")]
    PlaceGround,
    #[command(icon = "chevron_up", label = "Place VCC")]
    PlaceVcc,
    #[command(icon = "close", label = "Place No-Connect")]
    PlaceNoConnect,
    #[command(icon = "slash", label = "Place Bus Entry")]
    PlaceBusEntry,
    #[command(icon = "circle_filled", label = "Place Junction")]
    PlaceJunction,
    #[command(icon = "network", label = "Export Netlist (KiCad)…")]
    NetlistKicad,
    #[command(icon = "export", label = "Export Netlist (SPICE)…")]
    NetlistSpice,
    #[command(icon = "export", label = "Export Netlist (CSV)…")]
    NetlistCsv,
    #[command(icon = "list", label = "Export Bill of Materials…")]
    ExportBom,
    #[command(icon = "audio", label = "Insert Waveform")]
    InsertWaveform,
    #[command(icon = "image", label = "Insert Picture…")]
    InsertPicture,
    #[command(icon = "frame_placeholder", label = "Container")]
    InsertContainer,
    #[command(icon = "chat", label = "Callout")]
    InsertCallout,
    #[command(icon = "link", label = "Link Data to Shapes…")]
    LinkData,
    /// Reads the linked tables again into the shapes they were linked to.
    #[command(icon = "refresh", label = "Refresh Linked Data")]
    RefreshLinkedData,
    /// Edits the page's data graphics: labels, colours, bars and icons from the shapes' data.
    #[command(icon = "gauge", label = "Data Graphics…")]
    DataGraphics,
    #[command(icon = "eye", label = "Show Data Graphics", kind = "toggle")]
    ShowDataGraphics,
    #[command(icon = "code", label = "WaveJSON Source", kind = "toggle")]
    WaveSource,
    /// Shows or hides the ribbon's command groups (the tabs stay).
    #[command(icon = "panels_top_left", label = "Collapse the Ribbon", kind = "toggle", default = "Cmd+F1")]
    ToggleRibbon,
    /// The toolbar and format bar of earlier versions in the ribbon's place.
    #[command(icon = "app_window", label = "Classic Toolbars", kind = "toggle")]
    ClassicToolbars,
    /// Shows the page at its printed size: 100 %.
    #[command(icon = "scaling", label = "Actual Size", default = "Cmd+Shift+1")]
    ZoomActualSize,
    /// Fits the page's width in the window.
    #[command(icon = "scale_horizontal", label = "Page Width", default = "Cmd+Shift+2")]
    ZoomPageWidth,
    /// Fits the selection in the window.
    #[command(icon = "scan", label = "Zoom to Selection", default = "Cmd+Shift+3")]
    ZoomToSelection,
}

/// The canvas tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, CommandSet)]
#[command(prefix = "diagTool")]
#[non_exhaustive]
pub enum Tool {
    #[command(icon = "pointer", label = "Pointer", kind = "tool", group = "tools", default = "V")]
    Pointer,
    #[command(icon = "rectangle", label = "Rectangle", kind = "tool", group = "tools", default = "R")]
    Rectangle,
    #[command(icon = "circle", label = "Ellipse", kind = "tool", group = "tools", default = "E")]
    Ellipse,
    #[command(icon = "diamond", label = "Diamond", kind = "tool", group = "tools", default = "D")]
    Diamond,
    #[command(icon = "text", label = "Text", kind = "tool", group = "tools", default = "T")]
    Text,
    #[command(icon = "route_elbow", label = "Connector", kind = "tool", group = "tools", default = "C")]
    Connector,
    #[command(icon = "slash", label = "Line", kind = "tool", group = "tools", default = "Cmd+6")]
    Line,
    #[command(icon = "zigzag", label = "Polyline", kind = "tool", group = "tools", default = "Cmd+4")]
    Polyline,
    #[command(icon = "spline", label = "Arc", kind = "tool", group = "tools", default = "Cmd+7")]
    Arc,
    #[command(icon = "pencil", label = "Freeform", kind = "tool", group = "tools", default = "Cmd+5")]
    Freeform,
    #[command(icon = "stroke_join_miter", label = "Wire", kind = "tool", group = "tools", default = "Shift+W")]
    Wire,
    #[command(icon = "split", label = "Bus", kind = "tool", group = "tools", default = "Shift+B")]
    Bus,
}

impl Tool {
    /// The tool's name for the status bar.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Pointer => "Pointer",
            Tool::Rectangle => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Diamond => "Diamond",
            Tool::Text => "Text",
            Tool::Connector => "Connector",
            Tool::Line => "Line",
            Tool::Polyline => "Polyline",
            Tool::Arc => "Arc",
            Tool::Freeform => "Freeform",
            Tool::Wire => "Wire",
            Tool::Bus => "Bus",
        }
    }

    /// The shape kind a box tool places.
    pub fn shape_kind(self) -> Option<diagcraft_model::ShapeKind> {
        use diagcraft_model::ShapeKind;
        match self {
            Tool::Rectangle => Some(ShapeKind::Rectangle),
            Tool::Ellipse => Some(ShapeKind::Ellipse),
            Tool::Diamond => Some(ShapeKind::Diamond),
            Tool::Text => Some(ShapeKind::Text),
            _ => None,
        }
    }

    pub const ALL: [Tool; 12] = [
        Tool::Pointer,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Diamond,
        Tool::Text,
        Tool::Connector,
        Tool::Line,
        Tool::Polyline,
        Tool::Arc,
        Tool::Freeform,
        Tool::Wire,
        Tool::Bus,
    ];
}
