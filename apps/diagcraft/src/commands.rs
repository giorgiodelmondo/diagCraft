//! The app's commands: menu rows, shortcuts and command palette entries, one place each.

use craft::ui::contract::CommandSet;

/// File, Edit, Arrange and Page commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, CommandSet)]
#[command(prefix = "diag")]
#[non_exhaustive]
pub enum DiagCommand {
    #[command(label = "New Drawing", default = "Cmd+N")]
    New,
    #[command(label = "Open…", default = "Cmd+O")]
    Open,
    #[command(label = "Save", default = "Cmd+S")]
    Save,
    #[command(label = "Save As…", default = "Cmd+Shift+S")]
    SaveAs,
    #[command(label = "Export…", default = "Cmd+E")]
    Export,
    #[command(label = "Print…", default = "Cmd+P")]
    Print,
    #[command(label = "Print Preview…")]
    PrintPreview,
    #[command(label = "Duplicate", default = "Cmd+D")]
    Duplicate,
    #[command(label = "Group", default = "Cmd+G")]
    Group,
    #[command(label = "Ungroup", default = "Cmd+Shift+G")]
    Ungroup,
    #[command(label = "Bring to Front", default = "Cmd+Shift+F")]
    BringToFront,
    #[command(label = "Send to Back", default = "Cmd+Shift+B")]
    SendToBack,
    #[command(label = "Bring Forward")]
    BringForward,
    #[command(label = "Send Backward")]
    SendBackward,
    #[command(label = "Align Left")]
    AlignLeft,
    #[command(label = "Align Center")]
    AlignCenter,
    #[command(label = "Align Right")]
    AlignRight,
    #[command(label = "Align Top")]
    AlignTop,
    #[command(label = "Align Middle")]
    AlignMiddle,
    #[command(label = "Align Bottom")]
    AlignBottom,
    #[command(label = "Distribute Horizontally")]
    DistributeHorizontally,
    #[command(label = "Distribute Vertically")]
    DistributeVertically,
    #[command(label = "Rotate Right 90°", default = "Cmd+R")]
    RotateRight,
    #[command(label = "Rotate Left 90°", default = "Cmd+L")]
    RotateLeft,
    #[command(label = "Flip Horizontal", default = "Cmd+H")]
    FlipHorizontal,
    #[command(label = "Flip Vertical", default = "Cmd+J")]
    FlipVertical,
    #[command(label = "Reset Route")]
    ResetRoute,
    #[command(label = "Right-Angle Connector")]
    RightAngleConnector,
    #[command(label = "Straight Connector")]
    StraightConnector,
    #[command(label = "Glue", kind = "toggle")]
    Glue,
    #[command(label = "Auto Anchor Points", kind = "toggle")]
    AutoAnchors,
    #[command(label = "AutoConnect", kind = "toggle")]
    AutoConnect,
    #[command(label = "Format Painter", default = "Cmd+Shift+P")]
    FormatPainter,
    #[command(label = "Insert Page")]
    InsertPage,
    #[command(label = "Duplicate Page")]
    DuplicatePage,
    #[command(label = "Delete Page")]
    DeletePage,
    #[command(label = "Move Page Left")]
    MovePageLeft,
    #[command(label = "Move Page Right")]
    MovePageRight,
    #[command(label = "Previous Page", default = "Cmd+PageUp")]
    PreviousPage,
    #[command(label = "Next Page", default = "Cmd+PageDown")]
    NextPage,
    #[command(label = "Grid", kind = "toggle")]
    Grid,
    #[command(label = "Rulers", kind = "toggle", default = "Cmd+Shift+R")]
    Rulers,
    #[command(label = "Snap to Grid", kind = "toggle")]
    SnapToGrid,
    #[command(label = "Inspector", kind = "toggle", default = "F3")]
    Inspector,
    #[command(label = "Shapes", kind = "toggle", default = "F2")]
    ShapesPanel,
    #[command(label = "Symbol Style: IEC 60617", kind = "toggle")]
    SymbolStyleIec,
    #[command(label = "Symbol Style: ANSI / IEEE 315", kind = "toggle")]
    SymbolStyleAnsi,
    #[command(label = "Import KiCad Symbol Library…")]
    ImportKicad,
    #[command(label = "Open Stencil…")]
    OpenStencil,
    #[command(label = "Reload Symbol Libraries")]
    ReloadLibraries,
    #[command(label = "Command Palette…", default = "Cmd+K")]
    Palette,
}

/// The canvas tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, CommandSet)]
#[command(prefix = "diagTool")]
#[non_exhaustive]
pub enum Tool {
    #[command(label = "Pointer", kind = "tool", group = "tools", default = "V")]
    Pointer,
    #[command(label = "Rectangle", kind = "tool", group = "tools", default = "R")]
    Rectangle,
    #[command(label = "Ellipse", kind = "tool", group = "tools", default = "E")]
    Ellipse,
    #[command(label = "Diamond", kind = "tool", group = "tools", default = "D")]
    Diamond,
    #[command(label = "Text", kind = "tool", group = "tools", default = "T")]
    Text,
    #[command(label = "Connector", kind = "tool", group = "tools", default = "C")]
    Connector,
    #[command(label = "Line", kind = "tool", group = "tools", default = "Cmd+6")]
    Line,
    #[command(label = "Polyline", kind = "tool", group = "tools", default = "Cmd+4")]
    Polyline,
    #[command(label = "Arc", kind = "tool", group = "tools", default = "Cmd+7")]
    Arc,
    #[command(label = "Freeform", kind = "tool", group = "tools", default = "Cmd+5")]
    Freeform,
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

    pub const ALL: [Tool; 10] = [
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
    ];
}
