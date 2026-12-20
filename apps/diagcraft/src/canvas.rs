//! The diagram canvas: the page on a pasteboard, the grid, the scene drawn in page millimetres, the
//! tools on the canvas's tool host, and the selection.
//!
//! The editing behaviour lives in `diagcraft_engine::Editor` and `diagcraft_model::drawing`;
//! [`PointerTool`] and [`DrawTool`] only map the host's pointer and keys onto them, so they are
//! rebuilt every pass around the editor and the [`Draft`].
//!
//! Drawing tools (ported from lDiagrams ui/CanvasDraw.cpp):
//!  * Rectangle, Ellipse, Diamond, Text: a click places a shape of the default size, a drag draws one.
//!  * Line: press-drag-release; Shift constrains to 45° steps.
//!  * Polyline: click the points; double-click or Enter finishes, Backspace removes the last point,
//!    clicking the first point again closes a filled polygon.
//!  * Arc: drag from one end to the other: a quarter circle (Ctrl bulges to the other side).
//!  * Freeform: press and draw; the stroke is smoothed and simplified into a polyline.
//!
//! A drawing tool stays active after a shape is drawn; Escape returns to the Pointer.
//!
//! With the Pointer, a selected drawn shape shows its vertices: drag one to move it, Ctrl+click a
//! segment to add one, Delete over one to remove it; arcs have a bow handle (`diagcraft_engine`'s
//! vertex editing). An open line shows no transform box.
//!
//! The one selected shape with a Controls section shows its control handles (yellow diamonds):
//! dragging one moves the row and reshapes the geometry that follows it; the row's prompt is the
//! handle's tip. They are reached before the transform box's handles.
//!
//! A double click on a waveform with the Pointer edits it in place (`crate::waveedit`): the
//! waveform editor's tool takes the Pointer's place until Escape, Done or a click outside.

use crate::commands::{DiagCommand, Tool};
use crate::connectors::{Arrows, ConnectTool, paint_feedback, paint_segment_handles, pointer_at};
use crate::i18n::{tr, tr_str};
use crate::shapes::SymbolDrag;
use crate::waveedit::{WaveEditing, WaveTool};
use craft::behavior::DropOperation;
use craft::behavior::geometry::quad::{BoxAllow, BoxHandles, BoxRules, BoxState, ScaleRule};
use craft::behavior::geometry::snap::{SnapOptions, SnapSuspend, SnapTargets};
use craft::behavior::kurbo::{Affine, BezPath, Ellipse, Line, Point, Rect, Shape as _, Vec2};
use craft::behavior::{CancelReason, CanvasView, Cursor, CursorIcon, EditEvent, Mixed, RulerUnits, Ticks};
use craft::draw::ui::transform::{RotateZone, TransformBox};
use craft::theme::variant::Tone;
use craft::ui::canvas::{
    Canvas, CanvasScrollbars, CanvasTool, ContextRequest, ContextSource, Momentary, NavigationOptions, PageFrame,
    Pasteboard, RulerText, Rulers, Snap, ToolAction, ToolClaims, ToolContext, ToolHost, ToolHostResponse, ToolKey,
    ToolPath, ToolPointer, ViewTarget, canvas_space, tool_pass,
};
use craft::ui::canvas_controls::{SelectionOutline, line_run, path_runs};
use craft::ui::contract::overlay::Anchor;
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Divider;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::primitives::{Draw, HandleShape, PaintShape, StrokeWidth, fill_polygon};
use craft::ui::runtime::commands::EditCommands;
use craft::ui::runtime::drag::{self, DropMark, DropTarget, DropZone};
use craft::ui::runtime::env::UnitKind;
use craft::ui::runtime::focus::FocusRequest;
use craft::ui::style::{DataColor, Flags, State, StateMix, StateSet};
use craft::ui::text::TextField;
use diagcraft_engine::transform::grid_box;
use diagcraft_engine::{Editor, PointerAt, VertexHandle};
use diagcraft_model::protection::Lock;
use diagcraft_model::text::{HAlign, PT_TO_MM, VAlign};
use diagcraft_model::{Color, Page, Shape, ShapeId, Unit, drawing, names};
use diagcraft_scene::gradient::{Gradient, GradientKind};
use diagcraft_scene::{Options, Prim, Scene, Stroke, TextBlock};
use egui::epaint::TextShape;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Pos2, Ui};
use std::sync::Arc;

/// The largest zoom Fit may reach, as device pixels per millimetre.
const FIT_CEILING: f64 = 20.0;
/// Text smaller than this on screen (points) is not drawn.
const MIN_TEXT_POINTS: f32 = 3.0;
/// Grid lines closer than this on screen (points) are thinned out.
const GRID_MIN_PX: f64 = 8.0;
/// A polyline click this close (points) to the first point closes it.
const CLOSE_PX: f64 = 8.0;
/// Points closer than this on screen (points) are not added to a polyline or a stroke.
const POINT_PX: f64 = 2.0;
/// A press and release closer than this (points) is a click, not a drag.
const CLICK_PX: f64 = 3.0;
/// The transform box steps aside with the pointer this close (points) to a vertex handle, so the
/// press reaches the handle (a polygon's vertices sit on the box's own handles).
const VERTEX_PX: f32 = 8.0;
/// The width of the page grid's lines, points.
const GRID_LINE_PX: f32 = 1.0;
/// The smallest in-place text editor, points: room for a word on two lines.
const TEXT_EDITOR_MIN: [f32; 2] = [120.0, 28.0];
/// The side of the text handle, points.
const TEXT_HANDLE_PX: f32 = 8.0;
/// The text handle's yellow, a VSDX editor's control handle.
const TEXT_HANDLE_FILL: Color = Color::rgb(255, 214, 0);
/// The edge of the text handle and of the box of the text it moves.
const TEXT_HANDLE_EDGE: Color = Color::rgb(90, 70, 0);
/// The half diagonal of a control handle (a yellow diamond), points; a little more when hot.
const CONTROL_HANDLE_PX: f32 = 5.5;
const CONTROL_HANDLE_HOT_PX: f32 = 7.0;

/// A drawing tool's gesture in progress, in page millimetres.
#[derive(Debug, Default)]
pub struct Draft {
    /// The points so far: the press point, a polyline's clicked points, a freeform stroke.
    points: Vec<Point>,
    /// Where the next point would go.
    cursor: Point,
    /// Ctrl is down: an arc bulges to the other side.
    flip: bool,
}

impl Draft {
    pub fn is_active(&self) -> bool {
        !self.points.is_empty()
    }

    pub fn clear(&mut self) {
        self.points.clear();
        self.flip = false;
    }
}

/// A shape's text being edited in place.
#[derive(Debug)]
pub struct TextEdit {
    pub id: ShapeId,
    text: String,
    /// The field has not been shown yet: it takes the focus in its first pass.
    fresh: bool,
    /// The egui id of the field, once it had the focus.
    field: Option<egui::Id>,
    /// A style bit (bold 1, italic 2, underline 4) to toggle on the selected characters.
    pub style: Option<u8>,
}

impl TextEdit {
    /// An edit of `id`'s text (a connector's label), or `None` for a group, which has no text, and
    /// for a shape whose text is locked.
    pub fn open(editor: &Editor, id: ShapeId) -> Option<TextEdit> {
        let s = editor.page()?.shape(id)?;
        (!s.is_group() && editor.can_edit_text(id)).then(|| TextEdit {
            id,
            text: s.text.clone(),
            fresh: true,
            field: None,
            style: None,
        })
    }
}

/// What the canvas keeps between passes.
pub struct CanvasState {
    pub view: CanvasView,
    momentary: Momentary,
    /// The scene of the shown page and the session generation and page it was built for.
    scene: Option<(u64, usize, Scene)>,
    /// The drawing tool's gesture.
    pub draft: Draft,
    /// The transform box while one of its drags runs: the box at the press and the box now.
    held_box: Option<(BoxState, BoxState)>,
    /// The text edit in place.
    pub text_edit: Option<TextEdit>,
    /// The scene's shape whose text is hidden (the one being edited).
    scene_hides: Option<ShapeId>,
    /// The rulers' zero point, page millimetres.
    ruler_zero: Point,
    /// AutoConnect's arrows.
    arrows: Arrows,
    /// A symbol dropped from the Shapes panel this pass, and where (page mm).
    pub dropped: Option<(String, Point)>,
    /// The Wire or Bus tool's wire.
    pub wire: crate::wire::WireDraft,
    /// The waveform edited in place (the Pointer's double click on a waveform).
    pub wave: Option<WaveEditing>,
    /// The pointer was over the scroll bars, or dragging one, last pass.
    bars_over: bool,
    /// The press now held began on the scroll bars: the tools leave it alone.
    bars_grab: bool,
    /// The pointer is over the selected shape's text handle.
    text_hot: bool,
    /// The row of the control handle under the pointer.
    control_hot: Option<String>,
    /// The canvas menu, open at this point on screen.
    menu: Option<Pos2>,
}

/// How the canvas is shown this pass.
#[derive(Clone, Debug)]
pub struct Look {
    pub tool: Tool,
    /// The grid's step (mm), when it is shown.
    pub grid: Option<f64>,
    /// Whether the rulers show.
    pub rulers: bool,
    /// AutoConnect's arrows show around the shape under the pointer.
    pub auto_connect: bool,
    /// The shapes the agent's last message added and changed, marked until kept or undone.
    pub marks: Option<AgentMarks>,
}

/// The shapes an agent's message added and changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentMarks {
    pub added: Vec<ShapeId>,
    pub changed: Vec<ShapeId>,
}

impl Default for CanvasState {
    fn default() -> Self {
        CanvasState {
            // a view never shown: the canvas fits the page on the first pass
            view: CanvasView::new(egui::Rect::NOTHING, Point::new(148.5, 105.0), 1.0),
            momentary: Momentary::new(NavigationOptions::default()),
            scene: None,
            draft: Draft::default(),
            held_box: None,
            text_edit: None,
            bars_over: false,
            bars_grab: false,
            text_hot: false,
            control_hot: None,
            scene_hides: None,
            ruler_zero: Point::ZERO,
            arrows: Arrows::default(),
            dropped: None,
            wire: crate::wire::WireDraft::default(),
            wave: None,
            menu: None,
        }
    }
}

impl CanvasState {
    /// Leaves the waveform edited in place, if any.
    pub fn finish_wave(&mut self, editor: &mut Editor) {
        if let Some(mut w) = self.wave.take() {
            w.finish(editor);
        }
    }

    /// Builds the scene again on the next pass (the router's options changed).
    pub fn invalidate_scene(&mut self) {
        self.scene = None;
    }

    /// Shows the whole page again on the next pass (its size changed).
    pub fn fit_next(&mut self) {
        self.view = CanvasView::new(egui::Rect::NOTHING, self.view.center, self.view.zoom);
    }

    /// Zooms the view to `zoom`: `actual` is the zoom (screen points per millimetre) of 100 %.
    pub fn zoom(&mut self, editor: &Editor, zoom: Zoom, actual: f64) {
        let rect = self.view.rect;
        let Some(page) = editor.page().map(Page::rect) else { return };
        if !rect.is_positive() {
            return;
        }
        let room = Vec2::new(f64::from(rect.width()), f64::from(rect.height())) - Vec2::new(2.0, 2.0) * FRAME_PX;
        let clamp = |z: f64| z.clamp(ZOOM_FLOOR, FIT_CEILING);
        match zoom {
            Zoom::ActualSize => self.view.zoom = actual,
            Zoom::PageWidth => {
                let z = clamp(room.x / page.width().max(f64::EPSILON));
                self.view.zoom = z;
                // the page's top edge just below the window's
                let below_top = (f64::from(rect.height()) / 2.0 - FRAME_PX) / z;
                self.view.center = Point::new(page.center().x, page.y0 + below_top.min(page.height() / 2.0));
            }
            Zoom::Selection => {
                let Some(b) = editor.selection_bounds() else { return };
                let z = (room.x / b.width().max(f64::EPSILON)).min(room.y / b.height().max(f64::EPSILON));
                self.view.zoom = clamp(z);
                self.view.center = b.center();
            }
        }
    }
}

/// What [`CanvasState::zoom`] shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    ActualSize,
    PageWidth,
    Selection,
}

/// The room Page Width and Zoom to Selection leave around what they show, points.
const FRAME_PX: f64 = 16.0;
/// The smallest zoom Page Width and Zoom to Selection set, points per millimetre.
const ZOOM_FLOOR: f64 = 0.05;

/// A model colour as an egui colour.
pub fn color32(c: Color) -> Color32 {
    let f = |v: u8| f32::from(v) / 255.0;
    Color32::from(craft::theme::Srgba::new(f(c.r), f(c.g), f(c.b), f(c.a)))
}

/// Shows the canvas of the editor's current page. Returns true when a drawing tool asks to go back
/// to the Pointer (Escape with no gesture in progress).
pub fn show(
    ui: &mut Ui,
    editor: &mut Editor,
    state: &mut CanvasState,
    schematic: &mut crate::schematic::Schematic,
    look: Look,
) -> bool {
    let mut to_pointer = false;
    let Some(page) = editor.page() else { return false };
    let page_rect = page.rect();
    let (per_mm, units) = (page.to_drawing(1.0), page.units);
    let extent = editor.selection_bounds().map_or(page_rect, |b| b.union(page_rect));
    let view = state.view;
    let canvas_id = ui.scope_id().with("diagram canvas");
    let mut reported: Option<ToolHostResponse> = None;
    if state.wave.as_ref().is_some_and(|w| look.tool != Tool::Pointer || !w.edit.is_alive(editor)) {
        state.finish_wave(editor);
    }
    if let Some(w) = state.wave.as_mut() {
        w.edit.validate(editor);
    }
    let editing_wave = state.wave.is_some();
    let pages = [PageFrame::new(page_rect).fill(DataColor(color32(Color::WHITE)))];
    let target = ViewTarget::over(extent).fit_ceiling(FIT_CEILING);
    // the rulers read drawing lengths in the page's units
    let kind = match units {
        Unit::Millimetre => UnitKind::Millimetres,
        Unit::Centimetre => UnitKind::Centimetres,
        Unit::Metre => UnitKind::Metres,
        Unit::Inch => UnitKind::Inches,
        Unit::Foot => UnitKind::Feet,
    };
    let mm = || RulerText::new(RulerUnits::new(per_mm, Ticks::decimal(false)), kind);
    let rulers = look.rulers.then(|| Rulers::new(tr("Rulers"), Bind::bound(&mut state.ruler_zero)));
    let canvas =
        Canvas::new(tr("Diagram")).id(canvas_id).view(view).document(target).rulers(mm(), mm()).with_rulers(rulers);
    let canvas = match editor.grid {
        Some(step) => canvas.snap(grid_snap(page_rect, step)),
        None => canvas,
    };
    // the scroll bars are shown after the canvas, so their pointer is last pass's
    let (pressed, down) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.any_down()));
    if pressed {
        state.bars_grab = state.bars_over;
    } else if !down {
        state.bars_grab = false;
    }
    let bars_take = state.bars_grab || (state.bars_over && !down);
    let mut shown_view = None;
    canvas.show(ui, |ui, body| {
        let _ = Pasteboard::new(tr("Pasteboard"), &pages).show_at(ui, body.rect);
        // (not while the box's own drag runs: that would cancel it); control handles come first too
        let over_vertex = state.held_box.is_none()
            && ui.input(|i| i.pointer.hover_pos()).is_some_and(|pos| {
                let (p, reach) = (view.to_doc(pos), view.doc_len(VERTEX_PX));
                editor.vertex_handle_at(p, reach).is_some() || editor.control_handle_near(p, reach).is_some()
            });
        let boxed =
            !editor.is_dragging() && state.text_edit.is_none() && !editor.hides_box() && !over_vertex && !editing_wave;
        if look.tool == Tool::Pointer && boxed {
            transform_box(ui, body.rect, editor, &mut state.held_box);
        } else if state.held_box.take().is_some() {
            editor.cancel_preview();
        }
        if let Some(pass) = tool_pass(&body.env).filter(|_| !bars_take) {
            let host = ToolHost::new().momentary(&mut state.momentary);
            if look.tool != Tool::Pointer || !look.auto_connect {
                state.arrows.clear();
            }
            reported = Some(if look.tool == Tool::Pointer && editing_wave {
                host.run(ui, &pass, &mut WaveTool { editor: &mut *editor, wave: &mut state.wave })
            } else if look.tool == Tool::Pointer {
                let mut tool = PointerTool {
                    editor: &mut *editor,
                    text_edit: &mut state.text_edit,
                    text_hot: &mut state.text_hot,
                    control_hot: &mut state.control_hot,
                    wave: &mut state.wave,
                    arrows: &mut state.arrows,
                    auto_connect: look.auto_connect,
                };
                host.run(ui, &pass, &mut tool)
            } else if look.tool == Tool::Connector {
                host.run(ui, &pass, &mut ConnectTool { editor: &mut *editor, to_pointer: &mut to_pointer })
            } else if matches!(look.tool, Tool::Wire | Tool::Bus) {
                schematic.sync(editor);
                let mut tool = crate::wire::WireTool {
                    editor: &mut *editor,
                    nets: &schematic.nets,
                    draft: &mut state.wire,
                    bus: look.tool == Tool::Bus,
                    to_pointer: &mut to_pointer,
                };
                host.run(ui, &pass, &mut tool)
            } else {
                let mut tool = DrawTool {
                    editor: &mut *editor,
                    tool: look.tool,
                    draft: &mut state.draft,
                    to_pointer: &mut to_pointer,
                    text_edit: &mut state.text_edit,
                };
                host.run(ui, &pass, &mut tool)
            });
        }
        let Some(space) = canvas_space(&body.env) else { return };
        shown_view = Some(space.view);
        let context = reported.as_ref().and_then(|r| r.context);
        let menu_tool = (!editing_wave && state.text_edit.is_none()).then_some(look.tool);
        let target = (&space.view, canvas_id.with("canvas menu"), body.rect);
        context_menu(ui, editor, (&mut state.wave, &mut state.menu), context, menu_tool, target);
        let zone = DropZone::new(ui.layer_id(), body.rect);
        if let Some((id, at)) = drag::zone_target(ui, canvas_id.with("symbol drop"), zone, &TakesSymbols(body.rect)) {
            state.dropped = Some((id, space.view.to_doc(at)));
        }
        let generation = editor.session.generation();
        let index = editor.page_index();
        let hides = state.text_edit.as_ref().map(|t| t.id);
        let stale =
            state.scene_hides != hides || !matches!(&state.scene, Some((g, i, _)) if *g == generation && *i == index);
        if stale && let Some(page) = editor.page() {
            let routes = editor.routes();
            let jumps = |id| editor.route_jumps(id);
            let options = Options {
                hide_text_of: hides,
                routes: &routes,
                jumps: &jumps,
                jump_radius: editor.router_options().jump_radius,
                ..Options::default()
            };
            let mut scene = diagcraft_scene::build(page, &options);
            // the background pages' shapes, behind the page's own (not editable here)
            let behind = diagcraft_scene::background_items(
                editor.session.document(),
                index,
                editor.router_options(),
                Color::WHITE,
                false,
            );
            scene.items.splice(0..0, behind);
            state.scene = Some((generation, index, scene));
            state.scene_hides = hides;
        }
        let mut shapes = Vec::new();
        if let Some(step) = look.grid {
            grid(&space.view, page_rect, step, &mut shapes);
        }
        if let Some((_, _, scene)) = &state.scene {
            shapes.extend(paint_scene(ui, &space.view, scene));
        }
        schematic.sync(editor);
        let hovered = (look.tool == Tool::Pointer && !editor.is_dragging())
            .then(|| ui.input(|i| i.pointer.hover_pos()))
            .flatten()
            .filter(|pos| body.rect.contains(*pos))
            .map(|pos| space.view.to_doc(pos));
        schematic.hover_at(editor, hovered, space.view.doc_len(1.0));
        schematic.overlay(&space.view, editor, &mut shapes);
        space.paint_picture(ui.ctx(), shapes);
        if state.text_edit.is_some() {
            text_field(ui, &space.view, editor, &mut state.text_edit);
        }
        if state.wave.is_some() {
            crate::waveedit::inline_field(ui, &space.view, editor, &mut state.wave);
            let opener = ui.interact(body.rect, canvas_id.with("waveform menu"), egui::Sense::hover());
            crate::waveedit::context_menu(ui, &opener, editor, &mut state.wave);
        }
        if let Some(page) = editor.page() {
            if let Some(marks) = &look.marks {
                for (ids, tone, label) in [
                    (&marks.added, Tone::Good, tr("Added by the agent")),
                    (&marks.changed, Tone::Warn, tr("Changed by the agent")),
                ] {
                    let outlines = outlines_of(editor, page, ids);
                    if !outlines.is_empty() {
                        let _ = SelectionOutline::dashed(label, &outlines).color(tone).show_at(ui, body.rect);
                    }
                }
            }
            let outlines = selection_outlines(editor, page);
            if !outlines.is_empty() {
                let _ = SelectionOutline::solid(tr("Selection"), &outlines).show_at(ui, body.rect);
            }
        }
    });
    if let Some(next) = reported.and_then(|r| r.view) {
        state.view = next;
    }
    if let Some(shown) = shown_view {
        let mut moved = shown;
        let bars = CanvasScrollbars::new(tr("Scroll bars"), Bind::bound(&mut moved), extent)
            .overscroll(true)
            .show_at(ui, shown.rect);
        state.bars_over = bars.over;
        if moved != shown {
            state.view = moved;
        }
    }
    to_pointer
}

/// Opens the canvas menu a right click or the Menu key asked for (the waveform's while one is
/// edited), and shows it while it is open.
/// `tool` is none while a waveform or a text is edited; `target` is the view, the menu's id and
/// the canvas's rect.
fn context_menu(
    ui: &mut Ui,
    editor: &mut Editor,
    (wave, menu): (&mut Option<WaveEditing>, &mut Option<Pos2>),
    request: Option<ContextRequest>,
    tool: Option<Tool>,
    (view, id, rect): (&CanvasView, egui::Id, egui::Rect),
) {
    if let Some(request) = request {
        if wave.is_some() {
            crate::waveedit::open_menu(editor, wave, request.at, view);
        } else if tool == Some(Tool::Pointer) {
            // a right click on a shape outside the selection selects it, one on the page clears it
            if request.source == ContextSource::Pointer {
                let at = view.to_doc(request.at);
                let picked = editor.pick_at(at, view.doc_len(VERTEX_PX)).or_else(|| editor.connector_label_at(at));
                match picked {
                    Some(id) if !editor.selection().contains(&id) => editor.set_selection(&[id]),
                    None => editor.clear_selection(),
                    Some(_) => {}
                }
            }
            *menu = Some(request.at);
        }
    }
    if let Some(at) = *menu {
        let link = match editor.selection()[..] {
            [id] => editor.page().and_then(|p| p.shape(id)).and_then(crate::inspector::hyperlink).map(|(_, a, _)| a),
            _ => None,
        }
        .filter(|a| !a.is_empty());
        let opener = ui.interact(rect, id, egui::Sense::hover());
        let mut open = true;
        let shown = Menu::context(tr("Diagram"), &opener)
            .open(Bind::bound(&mut open))
            .anchor(Anchor::Point(at))
            .show(ui, |ui, _| canvas_menu(ui, editor.selection().len(), link.as_deref()));
        if shown.output.closed.is_some() || !open {
            *menu = None;
        }
    }
}

/// The canvas menu's rows: what applies to the selection, else to the page; `link` is the
/// selected shape's hyperlink.
fn canvas_menu(ui: &mut Ui, selected: usize, link: Option<&str>) {
    if selected == 0 {
        MenuItem::command(EditCommands::Paste).show(ui);
        MenuItem::command(EditCommands::SelectAll).show(ui);
        Divider::horizontal().show(ui);
        for command in [DiagCommand::ZoomActualSize, DiagCommand::ZoomPageWidth] {
            MenuItem::command(command).show(ui);
        }
        Divider::horizontal().show(ui);
        MenuItem::command(DiagCommand::Grid).show(ui);
        MenuItem::command(DiagCommand::SnapToGrid).show(ui);
        return;
    }
    if let Some(address) = link {
        if MenuItem::new(tr("Open Hyperlink")).show(ui).ran
            && let Err(error) = craft::platform::open::open_external(address)
        {
            log::warn!("{address}: {error}");
        }
        Divider::horizontal().show(ui);
    }
    for command in [EditCommands::Cut, EditCommands::Copy, EditCommands::Paste] {
        MenuItem::command(command).show(ui);
    }
    MenuItem::command(DiagCommand::Duplicate).show(ui);
    MenuItem::command(EditCommands::Delete).show(ui);
    Divider::horizontal().show(ui);
    MenuItem::command(DiagCommand::FormatPainter).show(ui);
    MenuItem::command(DiagCommand::AddToMyShapes).show(ui);
    Divider::horizontal().show(ui);
    for command in [DiagCommand::Group, DiagCommand::Ungroup] {
        MenuItem::command(command).show(ui);
    }
    for command in [DiagCommand::BringToFront, DiagCommand::SendToBack] {
        MenuItem::command(command).show(ui);
    }
    Divider::horizontal().show(ui);
    for command in [DiagCommand::RotateRight, DiagCommand::FlipHorizontal, DiagCommand::FlipVertical] {
        MenuItem::command(command).show(ui);
    }
    Divider::horizontal().show(ui);
    MenuItem::command(DiagCommand::ZoomToSelection).show(ui);
}

/// The canvas's snapping, which its controls (the transform box's handles) read: to the grid lines
/// over the page, suspended by Alt as the drawing tools' is.
/// The canvas as the target of a symbol dragged out of the Shapes panel: the drop carries the
/// symbol and where it landed.
struct TakesSymbols(egui::Rect);

impl DropTarget<SymbolDrag> for TakesSymbols {
    type Drop = (String, egui::Pos2);

    fn accept(&self, payload: &SymbolDrag, at: egui::Pos2, _: DropOperation) -> Option<Self::Drop> {
        Some((payload.0.clone(), at))
    }

    fn mark(&self, _: &Self::Drop) -> DropMark {
        DropMark::Into(self.0)
    }
}

fn grid_snap(page: Rect, step: f64) -> Snap {
    let mut options = SnapOptions::default();
    options.guides = false;
    options.layers = false;
    options.document_bounds = false;
    options.selection = false;
    options.smart_guides = false;
    options.suspend = SnapSuspend::Alt;
    let targets = SnapTargets::new().with_document(
        &options,
        page,
        std::iter::empty(),
        Some((page.origin(), Vec2::new(step, step))),
    );
    Snap::new(Arc::new(targets), options)
}

/// The grid over the page: lines every `step` mm, every second line dropped until they are at least
/// [`GRID_MIN_PX`] apart, every fifth one darker.
fn grid(view: &CanvasView, page: Rect, step: f64, out: &mut Vec<egui::Shape>) {
    if step <= 0.0 {
        return;
    }
    let mut step = step;
    while step * view.zoom < GRID_MIN_PX {
        step *= 2.0;
    }
    let Some(area) = Some(view.visible().intersect(page)).filter(|r| r.width() > 0.0 && r.height() > 0.0) else {
        return;
    };
    let minor = egui::Stroke::new(GRID_LINE_PX, color32(Color::rgb(0xe5, 0xe7, 0xeb)));
    let major = egui::Stroke::new(GRID_LINE_PX, color32(Color::rgb(0xd1, 0xd5, 0xdb)));
    let mut line = |a: Point, b: Point, i: i64| {
        let stroke = if i % 5 == 0 { major } else { minor };
        out.push(egui::Shape::line_segment([view.to_screen(a), view.to_screen(b)], stroke));
    };
    let first = ((area.x0 - page.x0) / step).ceil() as i64;
    let last = ((area.x1 - page.x0) / step).floor() as i64;
    for i in first..=last {
        let x = page.x0 + i as f64 * step;
        line(Point::new(x, area.y0), Point::new(x, area.y1), i);
    }
    let first = ((area.y0 - page.y0) / step).ceil() as i64;
    let last = ((area.y1 - page.y0) / step).floor() as i64;
    for i in first..=last {
        let y = page.y0 + i as f64 * step;
        line(Point::new(area.x0, y), Point::new(area.x1, y), i);
    }
}

/// The field of the text edit, over the shape's box: Ctrl+Enter or a click elsewhere keeps the
/// text, Escape drops it.
fn text_field(ui: &mut Ui, view: &CanvasView, editor: &mut Editor, edit: &mut Option<TextEdit>) {
    let Some(t) = edit.as_mut() else { return };
    let Some(b) = editor.text_edit_box(t.id) else {
        *edit = None;
        return;
    };
    let (a, c) = (view.to_screen(Point::new(b.x0, b.y0)), view.to_screen(Point::new(b.x1, b.y1)));
    let block = egui::Rect::from_two_pos(a, c);
    // centred on the text, as wide as its block and as tall as its lines
    let lines = t.text.lines().count().clamp(1, 12);
    let row = ui.text_style_height(&egui::TextStyle::Body) + 2.0;
    let size = egui::vec2(block.width().max(TEXT_EDITOR_MIN[0]), (lines as f32 * row + 10.0).max(TEXT_EDITOR_MIN[1]));
    let rect = egui::Rect::from_center_size(block.center(), size);
    let mut field = TextField::new(tr("Shape text"), Bind::bound(&mut t.text)).lines(lines).wraps().centred().submits();
    if std::mem::take(&mut t.fresh) {
        field = field.request_focus(FocusRequest::Take).select_all(true);
    }
    // the app ran Ctrl+B / I / U as Bold, Italic and Underline (the field would read Ctrl+U as
    // "delete to the start of the line")
    ui.input_mut(|i| {
        for key in [egui::Key::B, egui::Key::I, egui::Key::U] {
            i.consume_key(egui::Modifiers::COMMAND, key);
        }
    });
    let out = field.show_at(ui, rect);
    // the field takes the focus in its first pass
    if t.field.is_none() {
        t.field = ui.ctx().memory(|m| m.focused());
    }
    // Bold, Italic and Underline while the field is open format its selected characters
    if let Some(bit) = t.style.take()
        && let Some((start, end)) = t.field.and_then(|id| field_selection(ui.ctx(), id))
    {
        editor.set_text(t.id, &t.text);
        editor.toggle_text_style(t.id, start, end, bit);
    }
    if out.escaped {
        *edit = None;
    } else if out.submitted || out.text_lost_focus {
        let (id, text) = (t.id, std::mem::take(&mut t.text));
        *edit = None;
        // the Enter that ended the edit leaves no empty last line
        editor.set_text(id, text.trim_end_matches(['\n', '\r']));
    }
}

/// The selected characters of text field `id`, `start..end`, when some are.
fn field_selection(ctx: &egui::Context, id: egui::Id) -> Option<(usize, usize)> {
    let range = egui::text_edit::TextEditState::load(ctx, id)?.cursor.char_range()?;
    let (a, b) = (range.primary.index.0, range.secondary.index.0);
    (a != b).then_some((a.min(b), a.max(b)))
}

/// The handles the selection's protection leaves: no rotate handle when a shape may not turn,
/// corners keeping the proportions when its aspect is locked, only the left and right sides when its
/// height is locked; `None` when nothing may be resized or turned. (A locked width leaves the
/// handles, and the engine refuses what would change it.)
fn box_rules(editor: &Editor) -> Option<BoxRules> {
    let locked = |lock| editor.selection_locked(lock);
    let rotate = !locked(Lock::Rotate);
    let (width, height) = (!locked(Lock::Width), !locked(Lock::Height));
    if !rotate && !width && !height {
        return None;
    }
    let mut rules = BoxRules::default()
        .with_scale(ScaleRule::Free)
        .with_aspect_linked(false)
        .with_allow(BoxAllow::new(rotate, false, false).with_warp(false))
        .with_min_side(1.0);
    if locked(Lock::Aspect) {
        rules = rules.with_scale(ScaleRule::Proportional).with_aspect_linked(true).with_handles(BoxHandles::Corners);
    } else if !height {
        rules = rules.with_handles(BoxHandles::Sides);
    }
    Some(rules)
}

/// The selection's resize and rotate handles. A press inside the box is the Pointer tool's (moves,
/// copies, group clicks), a press on a handle the box's.
fn transform_box(ui: &mut Ui, rect: egui::Rect, editor: &mut Editor, held: &mut Option<(BoxState, BoxState)>) {
    let Some(rules) = box_rules(editor) else { return };
    let mut now = match *held {
        Some((_, now)) => now,
        None => {
            let Some(quad) = editor.selection_box() else { return };
            let mut b = BoxState::from_rect(Rect::from_points(quad[0], quad[2]));
            b.quad = quad;
            b.pivot = quad[0].midpoint(quad[2]);
            b
        }
    };
    let shown = now;
    let start = Rect::from_points(now.quad[0], now.quad[2]).union_pt(now.quad[1]).union_pt(now.quad[3]);
    let out = TransformBox::new(tr("Selection"), Bind::bound(&mut now), start, 0.0)
        .rules(rules)
        .reference_point(false)
        .inside_moves(false)
        .rotate_zone(RotateZone::Handle)
        .session_arrows(false)
        .session_commit(false)
        .show_at(ui, rect);
    let label = if out.turn.is_some() { "Rotate" } else { "Resize" };
    // The box snaps the pointer, a fraction of a millimetre from the handle it holds: a resize puts
    // the sides it moved on the grid itself. Alt suspends it, as it does the drawing tools' snap.
    let grid = editor.grid.filter(|_| !ui.input(|i| i.modifiers.alt));
    let snapped = |from: &BoxState, to: &BoxState| grid.map_or(to.quad, |step| grid_box(&from.quad, &to.quad, step));
    for event in out.edit.events.iter() {
        match event {
            EditEvent::Begin { before: Mixed::Same(from), .. } => *held = Some((*from, *from)),
            EditEvent::Update { value, .. } => {
                if let Some((from, _)) = *held {
                    editor.preview_transform(&from.quad, &snapped(&from, value));
                    *held = Some((from, *value));
                }
            }
            EditEvent::Commit { before, after, .. } => {
                let from = match before {
                    Mixed::Same(from) => *from,
                    Mixed::Mixed => held.map_or(shown, |(from, _)| from),
                };
                editor.preview_transform(&from.quad, &snapped(&from, after));
                editor.commit_preview(label);
                *held = None;
            }
            EditEvent::Cancel { .. } => {
                editor.cancel_preview();
                *held = None;
            }
            EditEvent::Set { after, .. } => {
                editor.transform_selection(label, &shown.quad, &snapped(&shown, after));
            }
            _ => {}
        }
    }
}

/// The outlines of the selected shapes (connector routes for connectors).
fn selection_outlines(editor: &Editor, page: &Page) -> Vec<BezPath> {
    outlines_of(editor, page, &editor.selection())
}

/// The outlines of the shapes `ids` on `page`: connectors along their routes.
fn outlines_of(editor: &Editor, page: &Page, ids: &[ShapeId]) -> Vec<BezPath> {
    let routes = editor.routes();
    ids.iter()
        .filter_map(|id| page.shape(*id))
        .map(|s| {
            if s.is_connector() {
                let mut p = BezPath::new();
                for (i, pt) in routes(page, s).into_iter().enumerate() {
                    if i == 0 { p.move_to(pt) } else { p.line_to(pt) }
                }
                p
            } else {
                s.outline()
            }
        })
        .collect()
}

// --- painting ----------------------------------------------------------------------------------

fn paint_scene(ui: &Ui, view: &CanvasView, scene: &Scene) -> Vec<egui::Shape> {
    let visible = view.visible();
    let mut out = Vec::new();
    for item in scene.items_in(visible) {
        for prim in &item.prims {
            match prim {
                Prim::Fill { path, color } => fill(view, path, color32(*color), &mut out),
                Prim::GradientFill { path, gradient } => gradient_fill(view, path, gradient, &mut out),
                Prim::Stroke { path, stroke } => stroke_path(view, path, stroke, &mut out),
                Prim::Text(block) => text(ui, view, block, &mut out),
                Prim::Image(block) => image(ui, view, block, &mut out),
            }
        }
    }
    out
}

/// A picture: a textured quad over its box (turned and flipped with the shape). Each picture is
/// uploaded once and kept while the app runs.
fn image(ui: &Ui, view: &CanvasView, block: &diagcraft_scene::picture::ImageBlock, out: &mut Vec<egui::Shape>) {
    let p = &block.picture;
    let id = egui::Id::NULL.with(("diagcraft picture", p.key));
    let texture = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let pixels = egui::ColorImage::from_rgba_unmultiplied([p.width as usize, p.height as usize], &p.rgba);
        let texture = ui.ctx().load_texture(format!("picture-{}", p.key), pixels, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let at = view.to_screen(block.transform * Point::new(x, y));
        mesh.vertices.push(egui::epaint::Vertex { pos: at, uv: egui::pos2(x as f32, y as f32), color: Color32::WHITE });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    out.push(egui::Shape::mesh(mesh));
}

fn fill(view: &CanvasView, path: &BezPath, color: Color32, out: &mut Vec<egui::Shape>) {
    // Each closed subpath is filled on its own (no holes yet).
    for (points, closed) in path_runs(view, path) {
        if closed && points.len() >= 3 {
            out.push(egui::Shape::mesh(fill_polygon(&points, color, 1.0)));
        }
    }
}

/// A fill painted with a gradient: the fill's mesh coloured per vertex. A linear ramp is exact on
/// any triangles; a radial one is sampled on triangles cut down to a few pixels.
fn gradient_fill(view: &CanvasView, path: &BezPath, g: &Gradient, out: &mut Vec<egui::Shape>) {
    for (points, closed) in path_runs(view, path) {
        if !closed || points.len() < 3 {
            continue;
        }
        let mut mesh = fill_polygon(&points, Color32::WHITE, 1.0);
        if matches!(g.kind, GradientKind::Radial { .. }) {
            mesh = subdivided(mesh, GRADIENT_STEP_PX);
        }
        for v in &mut mesh.vertices {
            let coverage = f32::from(v.color.a()) / 255.0;
            v.color = color32(g.at(view.to_doc(v.pos))).gamma_multiply(coverage);
        }
        out.push(egui::Shape::mesh(mesh));
    }
}

/// The longest triangle side (px) a radial gradient is sampled over.
const GRADIENT_STEP_PX: f32 = 12.0;

/// `mesh` with every triangle cut into four, as many times as it takes to bring the longest side
/// near `step` (at most four times); shared sides are cut once, so no cracks open.
fn subdivided(mut mesh: egui::Mesh, step: f32) -> egui::Mesh {
    let longest = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)])
        .map(|(a, b)| mesh.vertices[a as usize].pos.distance(mesh.vertices[b as usize].pos))
        .fold(0.0_f32, f32::max);
    let levels = (longest / step).log2().ceil().clamp(0.0, 4.0) as u32;
    for _ in 0..levels {
        let mut mids: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
        let mut indices = Vec::with_capacity(mesh.indices.len() * 4);
        let triangles: Vec<[u32; 3]> = mesh.indices.as_chunks::<3>().0.to_vec();
        for [a, b, c] in triangles {
            let mut mid = |p: u32, q: u32| {
                *mids.entry((p.min(q), p.max(q))).or_insert_with(|| {
                    let (u, v) = (mesh.vertices[p as usize], mesh.vertices[q as usize]);
                    // only the coverage (alpha) counts: the gradient colours the vertex later
                    let color = u.color.lerp_to_gamma(v.color, 0.5);
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: u.pos.lerp(v.pos, 0.5),
                        uv: u.uv.lerp(v.uv, 0.5),
                        color,
                    });
                    (mesh.vertices.len() - 1) as u32
                })
            };
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            indices.extend([a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
        }
        mesh.indices = indices;
    }
    mesh
}

fn stroke_path(view: &CanvasView, path: &BezPath, stroke: &Stroke, out: &mut Vec<egui::Shape>) {
    let width = ((stroke.width * view.zoom) as f32).max(1.0);
    let egui_stroke = egui::Stroke::new(width, color32(stroke.color));
    for (points, closed) in path_runs(view, path) {
        let (mut points, closed) = line_run(points, closed);
        if stroke.dash.is_empty() {
            out.push(if closed {
                egui::Shape::closed_line(points, egui_stroke)
            } else {
                egui::Shape::line(points, egui_stroke)
            });
            continue;
        }
        if closed && let Some(first) = points.first().copied() {
            points.push(first);
        }
        let dashes: Vec<f32> = stroke.dash.iter().step_by(2).map(|d| (*d as f32) * width).collect();
        let gaps: Vec<f32> = stroke.dash.iter().skip(1).step_by(2).map(|d| (*d as f32) * width).collect();
        out.extend(egui::Shape::dashed_line_with_offset(&points, egui_stroke, &dashes, &gaps, 0.0));
    }
}

fn text(ui: &Ui, view: &CanvasView, block: &TextBlock, out: &mut Vec<egui::Shape>) {
    let zoom = view.zoom as f32;
    let size = (block.format.size_pt * PT_TO_MM) as f32 * zoom;
    if size < MIN_TEXT_POINTS || block.text.is_empty() {
        return;
    }
    let m = block.format.margins_mm;
    let bounded = block.size.width > 0.0 && block.size.height > 0.0;
    let (half_w, half_h) = if bounded {
        (
            ((block.size.width - m.left - m.right).max(0.0) / 2.0) as f32 * zoom,
            ((block.size.height - m.top - m.bottom).max(0.0) / 2.0) as f32 * zoom,
        )
    } else {
        (0.0, 0.0)
    };
    let color = color32(block.color);
    // egui has one weight per family: bold takes the semibold face when the app installed one,
    // else it is drawn twice, a hair apart
    let semibold = egui::FontFamily::Name(craft::ui::fonts::SEMIBOLD.into());
    let has_semibold = block.format.bold && ui.ctx().fonts(|f| f.families().contains(&semibold));
    let family = if has_semibold { semibold } else { egui::FontFamily::Proportional };
    let mut format = TextFormat::simple(FontId::new(size, family), color);
    format.italics = block.format.italic;
    if block.format.underline {
        format.underline = egui::Stroke::new((size / 14.0).max(1.0), color);
    }
    format.line_height = Some(size * 1.2 * block.format.line_spacing as f32);
    let mut job = if block.runs.is_empty() {
        LayoutJob::single_section(block.text.clone(), format)
    } else {
        run_sections(ui, block, &format, zoom)
    };
    job.halign = match block.format.h_align {
        HAlign::Left | HAlign::Justify | HAlign::Distributed => egui::Align::LEFT,
        HAlign::Center => egui::Align::Center,
        HAlign::Right => egui::Align::RIGHT,
    };
    if bounded {
        job.wrap.max_width = (2.0 * half_w).max(size);
    }
    let galley = ui.painter().layout_job(job);
    let r = galley.rect;
    let left = match block.format.h_align {
        _ if !bounded => -r.width() / 2.0,
        HAlign::Left | HAlign::Justify | HAlign::Distributed => -half_w,
        HAlign::Center => -r.width() / 2.0,
        HAlign::Right => half_w - r.width(),
    };
    let top = match block.format.v_align {
        _ if !bounded => -r.height() / 2.0,
        VAlign::Top => -half_h,
        VAlign::Middle => -r.height() / 2.0,
        VAlign::Bottom => half_h - r.height(),
    };
    // the block's centre after margins (asymmetric margins shift it)
    let shift = Vec2::new((m.left - m.right) / 2.0, (m.top - m.bottom) / 2.0);
    let center_doc = block.center + if bounded { rotate(shift, block.angle_deg) } else { Vec2::ZERO };
    let center = view.to_screen(center_doc);
    let angle = (block.angle_deg + view.rotation).to_radians() as f32;
    let local = egui::vec2(left - r.min.x, top - r.min.y);
    let rotated = egui::emath::Rot2::from_angle(angle) * local;
    let pos = center + rotated;
    if let Some(knockout) = block.knockout {
        let rect = egui::Rect::from_min_size(Pos2::new(center.x + left, center.y + top), r.size()).expand(1.0);
        out.push(egui::Shape::rect_filled(rect, 0.0, color32(knockout)));
    }
    if block.format.bold && !has_semibold {
        let nudge = egui::emath::Rot2::from_angle(angle) * egui::vec2((size / 24.0).max(0.4), 0.0);
        out.push(egui::Shape::Text(TextShape::new(pos + nudge, galley.clone(), color).with_angle(angle)));
    }
    out.push(egui::Shape::Text(TextShape::new(pos, galley, color).with_angle(angle)));
}

/// A layout job with the block's runs in their own sections.
fn run_sections(ui: &Ui, block: &TextBlock, base: &TextFormat, zoom: f32) -> LayoutJob {
    use diagcraft_model::runs::{BOLD, ITALIC, UNDERLINE};
    let semibold = egui::FontFamily::Name(craft::ui::fonts::SEMIBOLD.into());
    let has_semibold = ui.ctx().fonts(|f| f.families().contains(&semibold));
    let line_height = base.line_height;
    let section = |run: Option<&diagcraft_model::runs::Run>| -> TextFormat {
        let Some(run) = run else { return base.clone() };
        let f = run.format;
        let size = f.size_pt.map_or(base.font_id.size, |pt| (pt * PT_TO_MM) as f32 * zoom);
        let family =
            if f.style & BOLD != 0 && has_semibold { semibold.clone() } else { egui::FontFamily::Proportional };
        let color = f.color.map_or(base.color, color32);
        let mut format = TextFormat::simple(FontId::new(size, family), color);
        format.italics = f.style & ITALIC != 0;
        if f.style & UNDERLINE != 0 {
            format.underline = egui::Stroke::new((size / 14.0).max(1.0), color);
        }
        format.line_height = line_height;
        format
    };
    // character index -> byte offset
    let bytes: Vec<usize> = block.text.char_indices().map(|(b, _)| b).chain([block.text.len()]).collect();
    let chars = bytes.len() - 1;
    let byte = |c: usize| bytes[c.min(chars)];
    let mut job = LayoutJob::default();
    let mut at = 0;
    for run in &block.runs {
        let (start, end) = (run.start.min(chars), run.end.min(chars));
        if start < at || start >= end {
            continue;
        }
        if at < start {
            job.append(&block.text[byte(at)..byte(start)], 0.0, section(None));
        }
        job.append(&block.text[byte(start)..byte(end)], 0.0, section(Some(run)));
        at = end;
    }
    if at < chars {
        job.append(&block.text[byte(at)..], 0.0, section(None));
    }
    job
}

fn rotate(v: Vec2, degrees: f64) -> Vec2 {
    let (s, c) = degrees.to_radians().sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

// --- the Pointer tool --------------------------------------------------------------------------

/// The Pointer tool over the editor.
struct PointerTool<'a> {
    editor: &'a mut Editor,
    text_edit: &'a mut Option<TextEdit>,
    /// The pointer is over the text handle.
    text_hot: &'a mut bool,
    /// The row of the control handle under the pointer.
    control_hot: &'a mut Option<String>,
    wave: &'a mut Option<WaveEditing>,
    arrows: &'a mut Arrows,
    auto_connect: bool,
}

impl PointerTool<'_> {
    fn at(pointer: &ToolPointer, cx: &ToolContext<'_>) -> Option<PointerAt> {
        pointer_at(pointer, cx)
    }

    /// The tip of the shape under the pointer: its comment, then its hyperlink.
    fn shape_tip(&self, at: &PointerAt) -> Option<String> {
        let id = self.editor.pick_at(at.point, at.tolerance)?;
        let s = self.editor.page()?.shape(id)?;
        let comment = s.text_value(names::COMMENT);
        let link = crate::inspector::hyperlink(s).map(|(_, address, _)| address).unwrap_or_default();
        let parts: Vec<&str> = [comment.trim(), link.trim()].into_iter().filter(|p| !p.is_empty()).collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }
}

impl CanvasTool for PointerTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        let Some(at) = Self::at(pointer, cx) else { return ToolAction::Ignored };
        // an AutoConnect arrow: a click connects or duplicates, a drag draws a connector
        if let (Some(space), Some(source)) = (cx.space(), self.arrows.shape)
            && let Some(dir) = self.arrows.at(&space.view, self.editor, pointer.pos)
            && self.editor.arrow_press(source, dir, at)
        {
            self.arrows.clear();
            return ToolAction::Claimed;
        }
        if pointer.clicks == 2 {
            if self.editor.double_click(at) {
                return ToolAction::Done;
            }
            let picked = self.editor.pick_at(at.point, at.tolerance);
            // a double click on a waveform edits it in place
            if let Some(editing) = picked.and_then(|id| WaveEditing::open(self.editor, id)) {
                *self.wave = Some(editing);
                return ToolAction::Done;
            }
            // a double click on a shape, or on a connector's label, edits its text
            let picked = picked.or_else(|| self.editor.connector_label_at(at.point));
            if let Some(id) = picked
                && let Some(edit) = TextEdit::open(self.editor, id)
            {
                self.editor.set_selection(&[id]);
                *self.text_edit = Some(edit);
                return ToolAction::Done;
            }
        }
        self.editor.press(at);
        ToolAction::Claimed
    }

    fn drag(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = Self::at(pointer, cx) {
            self.editor.drag(at);
            if let Some(r) = self.editor.marquee() {
                cx.readout(vec![
                    (tr("W").into(), format!("{:.1}", r.width())),
                    (tr("H").into(), format!("{:.1}", r.height())),
                ]);
            }
        }
    }

    fn release(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = Self::at(pointer, cx) {
            self.editor.release(at);
        }
    }

    fn hover(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = Self::at(pointer, cx) {
            self.editor.hover(at);
            let control = self.editor.control_handle_at(&at).filter(|_| self.text_edit.is_none());
            if let Some(h) = &control {
                if !h.prompt.is_empty() {
                    cx.tip(tr_str(&h.prompt));
                }
            } else if let Some(tip) = self.shape_tip(&at) {
                cx.tip(tip);
            }
            let control = control.map(|h| h.row);
            if control != *self.control_hot {
                *self.control_hot = control;
                cx.request_repaint();
            }
            let hot =
                self.text_edit.is_none() && (self.editor.text_handle_at(&at) || self.editor.on_selected_text(&at));
            if hot != *self.text_hot {
                *self.text_hot = hot;
                cx.request_repaint();
            }
            if let Some(space) = cx.space().filter(|_| self.auto_connect) {
                let before = (self.arrows.shape, self.arrows.hot);
                self.arrows.hover(&space.view, self.editor, &at, pointer.pos);
                if before != (self.arrows.shape, self.arrows.hot) {
                    cx.request_repaint();
                }
            }
        }
    }

    fn cancel(&mut self, _: CancelReason, _: &mut ToolContext<'_>) {
        self.editor.cancel();
    }

    fn claims(&self) -> ToolClaims {
        ToolClaims::NONE.deletes().nudges()
    }

    fn key(&mut self, key: &ToolKey, _: &mut ToolContext<'_>) -> bool {
        match key {
            ToolKey::Nudge { direction, mods, .. } => {
                if self.editor.selection().is_empty() {
                    return false;
                }
                let step = if mods.shift { 0.1 } else { 1.0 };
                self.editor.nudge(Vec2::new(f64::from(direction.x), f64::from(direction.y)) * step);
                true
            }
            ToolKey::Delete { .. } => {
                if self.editor.delete_hovered_vertex() {
                    return true;
                }
                let any = !self.editor.selection().is_empty();
                self.editor.delete_selection();
                any
            }
            ToolKey::Cancel => self.editor.escape(),
            _ => false,
        }
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let Some(space) = cx.space() else { return };
        if let Some(r) = self.editor.marquee() {
            let corners = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)]
                .map(|(x, y)| space.view.to_screen(Point::new(x, y)));
            cx.marching_ants(&corners, true);
        }
        vertex_handles(draw, cx, &space.view, self.editor);
        if self.text_edit.is_none() {
            text_handle(draw, &space.view, self.editor);
            control_handles(draw, &space.view, self.editor, self.control_hot.as_deref());
        }
        paint_feedback(draw, &space.view, self.editor);
        snap_guides(draw, &space.view, self.editor);
        comment_marks(draw, &space.view, self.editor);
        paint_segment_handles(draw, cx, &space.view, self.editor);
        self.arrows.paint(draw, &space.view, self.editor);
    }

    fn cursor(&self, _: &ToolContext<'_>) -> Cursor {
        if let Some((_, horizontal)) = self.editor.segment_drag() {
            Cursor::System(if horizontal { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal })
        } else if self.arrows.hot.is_some() {
            Cursor::System(CursorIcon::PointingHand)
        } else if self.editor.control_drag().is_some() || self.control_hot.is_some() {
            Cursor::System(CursorIcon::Crosshair)
        } else if self.editor.is_moving_text() || *self.text_hot {
            Cursor::System(CursorIcon::Move)
        } else if self.editor.vertex_drag().is_some() || self.editor.hovered_vertex().is_some() {
            Cursor::System(CursorIcon::Crosshair)
        } else if self.editor.is_copying() {
            Cursor::System(CursorIcon::Copy)
        } else if self.editor.is_dragging() && self.editor.marquee().is_none() {
            Cursor::System(CursorIcon::Move)
        } else {
            Cursor::System(CursorIcon::Default)
        }
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command(tr("the Arrange and Edit menu commands"))
    }
}

/// The side of the mark on shapes with a comment, px.
const COMMENT_MARK_PX: f32 = 9.0;

/// A small note at the top right corner of every shape with a comment.
fn comment_marks(draw: &Draw<'_>, view: &CanvasView, editor: &Editor) {
    let Some(page) = editor.page() else { return };
    let edge = DataColor(color32(TEXT_HANDLE_EDGE));
    for s in page.shapes.iter().filter(|s| !s.text_value(names::COMMENT).trim().is_empty()) {
        let Some(b) = diagcraft_model::group::shapes_bounds(page, &[s.id]) else { continue };
        let corner = view.to_screen(Point::new(b.x1, b.y0));
        let at = corner + egui::vec2(2.0, -COMMENT_MARK_PX - 2.0);
        let note = egui::Rect::from_min_size(at, egui::vec2(COMMENT_MARK_PX, COMMENT_MARK_PX));
        let shape = PaintShape::Rect(note, egui::CornerRadius::same(2));
        draw.data_fill(&shape, DataColor(color32(TEXT_HANDLE_FILL)));
        draw.stroke(&shape, StrokeWidth::Thin, edge);
    }
}

/// The lines a move is lined up on (snap to shapes), dashed in the accent colour.
fn snap_guides(draw: &Draw<'_>, view: &CanvasView, editor: &Editor) {
    let accent = draw.role(|c| c.accent.solid);
    for line in editor.snap_guides() {
        draw.dashed(&[view.to_screen(line.p0), view.to_screen(line.p1)], draw.dashes(), StrokeWidth::Thin, accent);
    }
}

/// The text handle of the selected shape (a VSDX editor's yellow control handle), and the box of
/// the text while the handle moves it.
fn text_handle(draw: &Draw<'_>, view: &CanvasView, editor: &Editor) {
    let edge = DataColor(color32(TEXT_HANDLE_EDGE));
    if let Some((rect, angle)) = editor.text_drag_box() {
        let turn = Affine::rotate_about(angle.to_radians(), rect.center());
        let corners = [(rect.x0, rect.y0), (rect.x1, rect.y0), (rect.x1, rect.y1), (rect.x0, rect.y1)]
            .map(|(x, y)| view.to_screen(turn * Point::new(x, y)));
        draw.stroke(&PaintShape::Polygon(corners.to_vec()), StrokeWidth::Thin, edge);
    }
    let Some((_, at)) = editor.text_handle() else { return };
    let side = egui::vec2(TEXT_HANDLE_PX, TEXT_HANDLE_PX);
    let square = PaintShape::Rect(egui::Rect::from_center_size(view.to_screen(at), side), egui::CornerRadius::ZERO);
    draw.data_fill(&square, DataColor(color32(TEXT_HANDLE_FILL)));
    draw.stroke(&square, StrokeWidth::Thin, edge);
}

/// The control handles of the selected shape: yellow diamonds, the one under the pointer or being
/// dragged a little larger.
fn control_handles(draw: &Draw<'_>, view: &CanvasView, editor: &Editor, hot: Option<&str>) {
    let edge = DataColor(color32(TEXT_HANDLE_EDGE));
    let dragged = editor.control_drag().map(|(_, row)| row);
    for h in editor.control_handles() {
        let lit = dragged.or(hot) == Some(h.row.as_str());
        let r = if lit { CONTROL_HANDLE_HOT_PX } else { CONTROL_HANDLE_PX };
        let c = view.to_screen(h.point);
        let diamond = PaintShape::Polygon(vec![
            c + egui::vec2(0.0, -r),
            c + egui::vec2(r, 0.0),
            c + egui::vec2(0.0, r),
            c + egui::vec2(-r, 0.0),
        ]);
        draw.data_fill(&diamond, DataColor(color32(TEXT_HANDLE_FILL)));
        draw.stroke(&diamond, StrokeWidth::Thin, edge);
    }
}

/// The vertices (squares) and arc bow handles (diamonds) of the vertex-edited shape; the one under
/// the pointer or being dragged lit.
fn vertex_handles(draw: &Draw<'_>, cx: &ToolContext<'_>, view: &CanvasView, editor: &Editor) {
    let (Some(style), Some(s)) = (cx.style(), editor.vertex_shape()) else { return };
    let look = style.handle();
    let lit = StateSet::new(State::Hover, Flags::empty(), StateMix::new(1.0, 0.0, 0.0));
    let rest = StateSet::default();
    let hot = editor.vertex_drag().or(editor.hovered_vertex().map(VertexHandle::Vertex));
    for (i, p) in drawing::vertices(s).into_iter().enumerate() {
        let state = if hot == Some(VertexHandle::Vertex(i)) { &lit } else { &rest };
        draw.handle(&look, HandleShape::Square, view.to_screen(p), state);
    }
    let (points, segments) = drawing::bow_handles(s);
    for (p, segment) in points.into_iter().zip(segments) {
        let state = if hot == Some(VertexHandle::Bow(segment)) { &lit } else { &rest };
        draw.handle(&look, HandleShape::Diamond, view.to_screen(p), state);
    }
}

// --- the drawing tools -------------------------------------------------------------------------

/// The shape, line, polyline, arc and freeform tools over the editor and the [`Draft`].
struct DrawTool<'a> {
    editor: &'a mut Editor,
    tool: Tool,
    draft: &'a mut Draft,
    to_pointer: &'a mut bool,
    text_edit: &'a mut Option<TextEdit>,
}

/// The bow of a new arc from `a` to `b`: a quarter circle bulging toward the corner `(b.x, a.y)`, or
/// toward `(a.x, b.y)` when `flip`.
fn default_bow(a: Point, b: Point, flip: bool) -> f64 {
    let d = b - a;
    let len = d.hypot();
    if len < 1e-9 {
        return 0.0;
    }
    let corner = if flip { Point::new(a.x, b.y) } else { Point::new(b.x, a.y) };
    let n = Vec2::new(-d.y / len, d.x / len);
    let m = a.midpoint(b);
    let mut side = (corner - m).dot(n);
    if side.abs() < 1e-9 {
        side = if flip { -1.0 } else { 1.0 };
    }
    side.signum() * len * (1.0 - 0.5_f64.sqrt()) / 2.0_f64.sqrt()
}

impl DrawTool<'_> {
    /// The pointer in page mm and the length of one screen point in mm.
    fn at(pointer: &ToolPointer, cx: &ToolContext<'_>) -> Option<(Point, f64)> {
        let space = cx.space()?;
        Some((space.view.to_doc(pointer.pos), space.view.doc_len(1.0)))
    }

    /// `p` on the grid, unless Alt is down.
    fn snap(&self, p: Point, pointer: &ToolPointer) -> Point {
        if pointer.mods.alt { p } else { self.editor.snap_point(p) }
    }

    fn last(&self) -> Option<Point> {
        self.draft.points.last().copied()
    }

    /// Moves the draft's cursor to the pointer.
    fn track(&mut self, pointer: &ToolPointer, cx: &ToolContext<'_>) {
        let Some((p, px)) = Self::at(pointer, cx) else { return };
        self.draft.flip = pointer.mods.cmd || pointer.mods.ctrl;
        if self.tool == Tool::Freeform {
            if self.last().is_some_and(|l| (p - l).hypot() >= POINT_PX * px) {
                self.draft.points.push(p);
            }
            self.draft.cursor = p;
            return;
        }
        let mut q = self.snap(p, pointer);
        if pointer.mods.shift
            && matches!(self.tool, Tool::Line | Tool::Polyline)
            && let Some(last) = self.last()
        {
            q = drawing::constrain_angle(last, q);
        }
        self.draft.cursor = q;
    }

    fn add(&mut self, label: &str, shape: Option<Shape>) {
        if let Some(shape) = shape {
            self.editor.add_shapes(label, vec![shape]);
        }
    }

    fn finish_polyline(&mut self, closed: bool) {
        let points = std::mem::take(&mut self.draft.points);
        self.draft.clear();
        let label = if closed { "Draw Polygon" } else { "Draw Polyline" };
        self.add(label, drawing::make_polyline(&points, closed));
    }

    /// The outline the draft would draw, in page mm.
    fn preview(&self) -> Option<(BezPath, bool)> {
        let a = *self.draft.points.first()?;
        let b = self.draft.cursor;
        let path = match self.tool {
            Tool::Pointer | Tool::Connector | Tool::Wire | Tool::Bus => return None,
            Tool::Rectangle | Tool::Text => Rect::from_points(a, b).to_path(0.1),
            Tool::Ellipse => Ellipse::from_rect(Rect::from_points(a, b)).to_path(0.1),
            Tool::Diamond => {
                let r = Rect::from_points(a, b);
                let c = r.center();
                let mut p = BezPath::new();
                p.move_to((c.x, r.y0));
                p.line_to((r.x1, c.y));
                p.line_to((c.x, r.y1));
                p.line_to((r.x0, c.y));
                p.close_path();
                p
            }
            Tool::Line => Line::new(a, b).to_path(0.1),
            Tool::Arc => drawing::make_arc(a, b, default_bow(a, b, self.draft.flip))?.outline(),
            Tool::Polyline | Tool::Freeform => {
                let mut p = BezPath::new();
                p.move_to(a);
                for q in self.draft.points.iter().skip(1) {
                    p.line_to(*q);
                }
                p.line_to(b);
                p
            }
        };
        Some((path, !matches!(self.tool, Tool::Line | Tool::Arc | Tool::Polyline | Tool::Freeform)))
    }
}

impl CanvasTool for DrawTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        let Some((p, px)) = Self::at(pointer, cx) else { return ToolAction::Ignored };
        if self.tool == Tool::Polyline {
            if !self.draft.is_active() {
                let q = self.snap(p, pointer);
                self.draft.points = vec![q];
                self.draft.cursor = q;
                return ToolAction::Done;
            }
            if pointer.clicks >= 2 {
                self.finish_polyline(false);
                return ToolAction::Done;
            }
            if self.draft.points.len() >= 3
                && self.draft.points.first().is_some_and(|f| (p - *f).hypot() <= CLOSE_PX * px)
            {
                self.finish_polyline(true);
                return ToolAction::Done;
            }
            self.track(pointer, cx);
            let q = self.draft.cursor;
            if self.last().is_some_and(|l| (q - l).hypot() >= POINT_PX * px) {
                self.draft.points.push(q);
            }
            return ToolAction::Done;
        }
        let start = if self.tool == Tool::Freeform { p } else { self.snap(p, pointer) };
        self.draft.points = vec![start];
        self.draft.cursor = start;
        ToolAction::Claimed
    }

    fn drag(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        self.track(pointer, cx);
        if let Some(a) = self.draft.points.first().copied() {
            let d = self.draft.cursor - a;
            cx.readout(vec![
                (tr("W").into(), format!("{:.1}", d.x.abs())),
                (tr("H").into(), format!("{:.1}", d.y.abs())),
            ]);
        }
    }

    fn hover(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if self.tool == Tool::Polyline && self.draft.is_active() {
            self.track(pointer, cx);
            cx.request_repaint();
        }
    }

    fn release(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if self.tool == Tool::Polyline {
            return;
        }
        self.track(pointer, cx);
        let Some((_, px)) = Self::at(pointer, cx) else { return };
        let points = std::mem::take(&mut self.draft.points);
        let flip = self.draft.flip;
        self.draft.clear();
        let Some(a) = points.first().copied() else { return };
        let b = self.draft.cursor;
        let dragged = (b - a).hypot() >= CLICK_PX * px;
        if let Some(kind) = self.tool.shape_kind() {
            let id = if dragged {
                self.editor.draw_shape(kind, Rect::from_points(a, b))
            } else {
                self.editor.place_shape(kind, a)
            };
            // a new text shape opens for typing
            if self.tool == Tool::Text {
                *self.text_edit = id.and_then(|id| TextEdit::open(self.editor, id));
            }
            return;
        }
        match self.tool {
            Tool::Line if dragged => self.add("Draw Line", Some(drawing::make_line(a, b))),
            Tool::Arc if dragged => self.add("Draw Arc", drawing::make_arc(a, b, default_bow(a, b, flip))),
            Tool::Freeform if points.len() >= 2 => {
                let tolerance = (1.5 * px).max(0.2);
                self.add("Draw Freeform", drawing::make_freeform(&points, tolerance));
            }
            _ => {}
        }
    }

    fn cancel(&mut self, _: CancelReason, _: &mut ToolContext<'_>) {
        self.draft.clear();
    }

    fn claims(&self) -> ToolClaims {
        if self.tool == Tool::Polyline && self.draft.is_active() {
            ToolClaims::NONE.deletes()
        } else {
            ToolClaims::NONE
        }
    }

    fn key(&mut self, key: &ToolKey, _: &mut ToolContext<'_>) -> bool {
        match key {
            ToolKey::Cancel if self.draft.is_active() => {
                self.draft.clear();
                true
            }
            ToolKey::Cancel => {
                *self.to_pointer = true;
                true
            }
            ToolKey::Submit if self.tool == Tool::Polyline && self.draft.is_active() => {
                self.finish_polyline(false);
                true
            }
            ToolKey::Delete { .. } if self.tool == Tool::Polyline && self.draft.is_active() => {
                self.draft.points.pop();
                if self.draft.points.is_empty() {
                    self.draft.clear();
                }
                true
            }
            _ => false,
        }
    }

    fn paint(&self, _: &Draw<'_>, cx: &ToolContext<'_>) {
        let (Some(space), Some((path, _))) = (cx.space(), self.preview()) else { return };
        for (points, closed) in path_runs(&space.view, &path) {
            cx.marching_ants(&points, closed);
        }
    }

    fn cursor(&self, _: &ToolContext<'_>) -> Cursor {
        Cursor::System(CursorIcon::Crosshair)
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command(tr("the Insert menu commands"))
    }
}
