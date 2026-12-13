//! The diagram canvas: the page on a pasteboard, the scene drawn in page millimetres, the Pointer
//! tool on the canvas's tool host, and the selection.
//!
//! The editing behaviour lives in `diagcraft_engine::Editor`; [`PointerTool`] only maps the host's
//! pointer and keys onto it, so it can be rebuilt every pass around the editor.

use craft::behavior::kurbo::{BezPath, Point, Vec2};
use craft::behavior::{CancelReason, CanvasView, Cursor, CursorIcon};
use craft::ui::canvas::{
    Canvas, CanvasTool, Momentary, NavigationOptions, PageFrame, Pasteboard, ToolAction, ToolClaims, ToolContext,
    ToolHost, ToolHostResponse, ToolKey, ToolPath, ToolPointer, ViewTarget, canvas_space, tool_pass,
};
use craft::ui::canvas_controls::{SelectionOutline, line_run, path_runs};
use craft::ui::contract::{Props as _, Show as _, ShowContainer as _};
use craft::ui::primitives::{Draw, fill_polygon};
use craft::ui::style::DataColor;
use diagcraft_engine::{Editor, Mods, PointerAt};
use diagcraft_model::text::{HAlign, PT_TO_MM, VAlign};
use diagcraft_model::{Color, Page};
use diagcraft_scene::{Options, Prim, Scene, Stroke, TextBlock};
use egui::epaint::TextShape;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Pos2, Ui};

/// The largest zoom Fit may reach, as device pixels per millimetre.
const FIT_CEILING: f64 = 20.0;
/// Text smaller than this on screen (points) is not drawn.
const MIN_TEXT_POINTS: f32 = 3.0;

/// What the canvas keeps between passes.
pub struct CanvasState {
    pub view: CanvasView,
    momentary: Momentary,
    /// The scene of the shown page and the session generation and page it was built for.
    scene: Option<(u64, usize, Scene)>,
}

impl Default for CanvasState {
    fn default() -> Self {
        CanvasState {
            // a view never shown: the canvas fits the page on the first pass
            view: CanvasView::new(egui::Rect::NOTHING, Point::new(148.5, 105.0), 1.0),
            momentary: Momentary::new(NavigationOptions::default()),
            scene: None,
        }
    }
}

/// A model colour as an egui colour.
pub fn color32(c: Color) -> Color32 {
    let f = |v: u8| f32::from(v) / 255.0;
    Color32::from(craft::theme::Srgba::new(f(c.r), f(c.g), f(c.b), f(c.a)))
}

/// Shows the canvas of the editor's current page.
pub fn show(ui: &mut Ui, editor: &mut Editor, state: &mut CanvasState) {
    let Some(page) = editor.page() else { return };
    let page_rect = page.rect();
    let extent = editor.selection_bounds().map_or(page_rect, |b| b.union(page_rect));
    let view = state.view;
    let canvas_id = ui.scope_id().with("diagram canvas");
    let mut reported: Option<ToolHostResponse> = None;
    let pages = [PageFrame::new(page_rect).fill(DataColor(color32(Color::WHITE)))];
    let target = ViewTarget::over(extent).fit_ceiling(FIT_CEILING);
    Canvas::new("Diagram").id(canvas_id).view(view).document(target).show(ui, |ui, body| {
        let _ = Pasteboard::new("Pasteboard", &pages).show_at(ui, body.rect);
        if let Some(pass) = tool_pass(&body.env) {
            let host = ToolHost::new().momentary(&mut state.momentary);
            reported = Some(host.run(ui, &pass, &mut PointerTool { editor: &mut *editor }));
        }
        let Some(space) = canvas_space(&body.env) else { return };
        let generation = editor.session.generation();
        let index = editor.page_index();
        let stale = !matches!(&state.scene, Some((g, i, _)) if *g == generation && *i == index);
        if stale && let Some(page) = editor.page() {
            state.scene = Some((generation, index, diagcraft_scene::build(page, &Options::default())));
        }
        if let Some((_, _, scene)) = &state.scene {
            let shapes = paint_scene(ui, &space.view, scene);
            space.paint_picture(ui.ctx(), shapes);
        }
        if let Some(page) = editor.page() {
            let outlines = selection_outlines(editor, page);
            if !outlines.is_empty() {
                let _ = SelectionOutline::solid("Selection", &outlines).show_at(ui, body.rect);
            }
        }
    });
    if let Some(next) = reported.and_then(|r| r.view) {
        state.view = next;
    }
}

/// The outlines of the selected shapes (connector routes for connectors).
fn selection_outlines(editor: &Editor, page: &Page) -> Vec<BezPath> {
    let routes = editor.routes();
    editor
        .selection()
        .into_iter()
        .filter_map(|id| page.shape(id))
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
                Prim::Stroke { path, stroke } => stroke_path(view, path, stroke, &mut out),
                Prim::Text(block) => text(ui, view, block, &mut out),
            }
        }
    }
    out
}

fn fill(view: &CanvasView, path: &BezPath, color: Color32, out: &mut Vec<egui::Shape>) {
    // Each closed subpath is filled on its own (no holes yet).
    for (points, closed) in path_runs(view, path) {
        if closed && points.len() >= 3 {
            out.push(egui::Shape::mesh(fill_polygon(&points, color, 1.0)));
        }
    }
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
    let mut format = TextFormat::simple(FontId::proportional(size), color);
    if block.format.underline {
        format.underline = egui::Stroke::new((size / 14.0).max(1.0), color);
    }
    format.line_height = Some(size * 1.2 * block.format.line_spacing as f32);
    let mut job = LayoutJob::single_section(block.text.clone(), format);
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
    out.push(egui::Shape::Text(TextShape::new(pos, galley, color).with_angle(angle)));
}

fn rotate(v: Vec2, degrees: f64) -> Vec2 {
    let (s, c) = degrees.to_radians().sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

// --- the Pointer tool --------------------------------------------------------------------------

/// The Pointer tool over the editor.
struct PointerTool<'a> {
    editor: &'a mut Editor,
}

impl PointerTool<'_> {
    fn at(pointer: &ToolPointer, cx: &ToolContext<'_>) -> Option<PointerAt> {
        let space = cx.space()?;
        let m = pointer.mods;
        Some(PointerAt {
            point: space.view.to_doc(pointer.pos),
            mods: Mods { shift: m.shift, ctrl: m.cmd || m.ctrl, alt: m.alt },
            tolerance: space.view.doc_len(cx.reach()),
            // the host already waited for its slop before calling drag
            drag_threshold: 0.0,
        })
    }
}

impl CanvasTool for PointerTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        let Some(at) = Self::at(pointer, cx) else { return ToolAction::Ignored };
        if pointer.clicks == 2 && self.editor.double_click(at) {
            return ToolAction::Done;
        }
        self.editor.press(at);
        ToolAction::Claimed
    }

    fn drag(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = Self::at(pointer, cx) {
            self.editor.drag(at);
            if let Some(r) = self.editor.marquee() {
                cx.readout(vec![("W".into(), format!("{:.1}", r.width())), ("H".into(), format!("{:.1}", r.height()))]);
            }
        }
    }

    fn release(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = Self::at(pointer, cx) {
            self.editor.release(at);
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
                let any = !self.editor.selection().is_empty();
                self.editor.delete_selection();
                any
            }
            ToolKey::Cancel => self.editor.escape(),
            _ => false,
        }
    }

    fn paint(&self, _: &Draw<'_>, cx: &ToolContext<'_>) {
        let (Some(space), Some(r)) = (cx.space(), self.editor.marquee()) else { return };
        let corners = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)]
            .map(|(x, y)| space.view.to_screen(Point::new(x, y)));
        cx.marching_ants(&corners, true);
    }

    fn cursor(&self, _: &ToolContext<'_>) -> Cursor {
        if self.editor.is_copying() {
            Cursor::System(CursorIcon::Copy)
        } else if self.editor.is_dragging() && self.editor.marquee().is_none() {
            Cursor::System(CursorIcon::Move)
        } else {
            Cursor::System(CursorIcon::Default)
        }
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command("the Arrange and Edit menu commands")
    }
}
