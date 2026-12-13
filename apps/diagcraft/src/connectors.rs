//! Connectors on the canvas: the Connector tool, the glue feedback, the ends of a selected connector,
//! AutoConnect's blue arrows and the highlight of a connector a moved shape would split. The
//! behaviour is the editor's (`diagcraft_engine` connect and autoconnect); this maps the pointer
//! onto it and paints. Ported from lDiagrams ui/Canvas.cpp and ui/CanvasAutoConnect.cpp.

use craft::behavior::kurbo::{BezPath, Point};
use craft::behavior::{CancelReason, CanvasView, Cursor, CursorIcon};
use craft::ui::canvas::{CanvasTool, ToolAction, ToolClaims, ToolContext, ToolKey, ToolPath, ToolPointer};
use craft::ui::canvas_controls::path_runs;
use craft::ui::primitives::{DataWidth, Draw, HandleShape, PaintShape, StrokeWidth};
use craft::ui::style::StateSet;
use diagcraft_engine::autoconnect::{Direction, is_auto_connectable, shape_box};
use diagcraft_engine::{Editor, Mods, PointerAt};
use diagcraft_model::{Shape, ShapeId};
use egui::{Pos2, Rect, pos2, vec2};

/// The arrow's centre outside the shape's box, device points.
const ARROW_OFFSET_PX: f32 = 18.0;
/// Above a selected shape: clear of the rotation handle.
const ARROW_OFFSET_TOP_SELECTED: f32 = 44.0;
/// The side of an AutoConnect arrow, points.
const ARROW_SIZE_PX: f32 = 14.0;
/// The arrows stay while the pointer is this close (points) to the shape or its arrows.
const ARROW_ZONE_PX: f32 = 6.0;
/// The radius of a connector end's handle, points.
const END_RADIUS: f32 = 4.5;

/// The pointer in page mm for the editor.
pub fn pointer_at(pointer: &ToolPointer, cx: &ToolContext<'_>) -> Option<PointerAt> {
    let space = cx.space()?;
    let m = pointer.mods;
    Some(PointerAt {
        point: space.view.to_doc(pointer.pos),
        mods: Mods { shift: m.shift, ctrl: m.cmd || m.ctrl, alt: m.alt },
        tolerance: space.view.doc_len(cx.reach()),
        // the host already waited for its slop before calling drag
        drag_threshold: 0.0,
        pixel: space.view.doc_len(1.0),
    })
}

/// The AutoConnect arrows: the shape showing them and the arrow under the pointer.
#[derive(Debug, Default)]
pub struct Arrows {
    pub shape: Option<ShapeId>,
    pub hot: Option<Direction>,
}

/// The screen box of a shape.
fn screen_box(view: &CanvasView, s: &Shape) -> Rect {
    let b = shape_box(s);
    let corners =
        [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)].map(|(x, y)| view.to_screen(Point::new(x, y)));
    Rect::from_points(&corners)
}

impl Arrows {
    /// The rectangle of arrow `dir` on the screen.
    fn rect(&self, view: &CanvasView, editor: &Editor, dir: Direction) -> Option<Rect> {
        let id = self.shape?;
        let s = editor.page()?.shape(id)?;
        let b = screen_box(view, s);
        let top = if editor.selection() == [id] { ARROW_OFFSET_TOP_SELECTED } else { ARROW_OFFSET_PX };
        let c = match dir {
            Direction::Up => pos2(b.center().x, b.top() - top),
            Direction::Right => pos2(b.right() + ARROW_OFFSET_PX, b.center().y),
            Direction::Down => pos2(b.center().x, b.bottom() + ARROW_OFFSET_PX),
            Direction::Left => pos2(b.left() - ARROW_OFFSET_PX, b.center().y),
        };
        Some(Rect::from_center_size(c, vec2(ARROW_SIZE_PX, ARROW_SIZE_PX)))
    }

    /// The arrow under `pos`.
    pub fn at(&self, view: &CanvasView, editor: &Editor, pos: Pos2) -> Option<Direction> {
        Direction::ALL.into_iter().find(|d| self.rect(view, editor, *d).is_some_and(|r| r.expand(4.0).contains(pos)))
    }

    /// The pointer moved with no button down: the arrows of the shape under it, or of the shape it
    /// just left while it is still near it.
    pub fn hover(&mut self, view: &CanvasView, editor: &Editor, at: &PointerAt, pos: Pos2) {
        self.hot = self.at(view, editor, pos);
        if self.hot.is_some() {
            return;
        }
        let under = editor.pick_at(at.point, at.tolerance).filter(|id| {
            editor.entered_group().is_none()
                && editor.page().and_then(|p| p.shape(*id)).is_some_and(is_auto_connectable)
        });
        if under.is_some() {
            self.shape = under;
            return;
        }
        let near = self.shape.and_then(|id| editor.page()?.shape(id)).is_some_and(|s| {
            let zone = Direction::ALL
                .into_iter()
                .filter_map(|d| self.rect(view, editor, d))
                .fold(screen_box(view, s), |z, r| z.union(r));
            zone.expand(ARROW_ZONE_PX).contains(pos)
        });
        if !near {
            self.shape = None;
        }
    }

    pub fn clear(&mut self) {
        *self = Arrows::default();
    }

    /// Paints the four arrows; the one under the pointer solid.
    pub fn paint(&self, draw: &Draw<'_>, view: &CanvasView, editor: &Editor) {
        if editor.is_dragging() {
            return;
        }
        let solid = draw.role(|c| c.accent.solid);
        let faded = draw.role(|c| c.accent.solid.faded(0.5));
        let edge = draw.role(|c| c.surface.page);
        for d in Direction::ALL {
            let Some(r) = self.rect(view, editor, d) else { continue };
            let shape = PaintShape::Polygon(arrow_polygon(r, d));
            draw.fill(&shape, if self.hot == Some(d) { solid } else { faded });
            draw.stroke(&shape, StrokeWidth::Hairline, edge);
        }
    }
}

fn arrow_polygon(r: Rect, d: Direction) -> Vec<Pos2> {
    let c = r.center();
    let h = r.width() / 2.0;
    let pts = match d {
        Direction::Up => [(0.0, -h), (h, h * 0.6), (-h, h * 0.6)],
        Direction::Right => [(h, 0.0), (-h * 0.6, h), (-h * 0.6, -h)],
        Direction::Down => [(0.0, h), (-h, -h * 0.6), (h, -h * 0.6)],
        Direction::Left => [(-h, 0.0), (h * 0.6, -h), (h * 0.6, h)],
    };
    pts.into_iter().map(|(x, y)| c + vec2(x, y)).collect()
}

fn polyline(view: &CanvasView, points: &[Point]) -> Vec<Pos2> {
    points.iter().map(|p| view.to_screen(*p)).collect()
}

/// The connector feedback: the shape and point an end would glue to, the connector being drawn,
/// the ends of the selected connector and the connector a moved shape would split.
pub fn paint_feedback(draw: &Draw<'_>, view: &CanvasView, editor: &Editor) {
    let Some(page) = editor.page() else { return };
    let glue = draw.role(|c| c.status.good.solid);
    let routes = editor.routes();
    if let Some(c) = editor.split_target().and_then(|id| page.shape(id)) {
        draw.stroke_path(polyline(view, &routes(page, c)), DataWidth::points(3.0), glue);
    }
    if let Some(draft) = editor.connect_draft() {
        draw.stroke_path(polyline(view, &routes(page, &draft)), StrokeWidth::Medium, draw.role(|c| c.accent.solid));
    }
    if let Some(hit) = editor.glue_hover() {
        if let Some(s) = page.shape(hit.target) {
            stroke_outline(draw, view, &s.outline(), glue);
        }
        draw.fill(&PaintShape::Circle(view.to_screen(hit.point), if hit.snapped { 4.0 } else { 3.0 }), glue);
    }
    // the ends of the selected connector: filled when glued
    if let [id] = editor.selection()[..]
        && let Some(c) = page.shape(id).filter(|s| s.is_connector())
        && !editor.is_dragging()
    {
        let route = routes(page, c);
        let edge = draw.role(|c| c.overlay.handle_stroke);
        let open = draw.role(|c| c.overlay.handle_fill);
        for (which, p) in [(0, route.first()), (1, route.last())] {
            let Some(p) = p else { continue };
            let shape = PaintShape::Circle(view.to_screen(*p), END_RADIUS);
            draw.fill(&shape, if c.ends[which].target.is_some() { glue } else { open });
            draw.stroke(&shape, StrokeWidth::Thin, edge);
        }
    }
}

fn stroke_outline(draw: &Draw<'_>, view: &CanvasView, path: &BezPath, color: craft::ui::style::StyleColor) {
    for (mut points, closed) in path_runs(view, path) {
        if closed && let Some(first) = points.first().copied() {
            points.push(first);
        }
        draw.stroke_path(points, StrokeWidth::Medium, color);
    }
}

/// The Connector tool: press where the connector starts, release where it ends.
pub struct ConnectTool<'a> {
    pub editor: &'a mut Editor,
    pub to_pointer: &'a mut bool,
}

impl CanvasTool for ConnectTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        let Some(at) = pointer_at(pointer, cx) else { return ToolAction::Ignored };
        self.editor.connect_press(at);
        ToolAction::Claimed
    }

    fn drag(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = pointer_at(pointer, cx) {
            self.editor.drag(at);
        }
    }

    fn hover(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = pointer_at(pointer, cx) {
            self.editor.connect_hover(at);
            cx.request_repaint();
        }
    }

    fn release(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        if let Some(at) = pointer_at(pointer, cx) {
            self.editor.release(at);
        }
    }

    fn cancel(&mut self, _: CancelReason, _: &mut ToolContext<'_>) {
        self.editor.cancel();
    }

    fn claims(&self) -> ToolClaims {
        ToolClaims::NONE
    }

    fn key(&mut self, key: &ToolKey, _: &mut ToolContext<'_>) -> bool {
        match key {
            ToolKey::Cancel if self.editor.is_dragging() => {
                self.editor.cancel();
                true
            }
            ToolKey::Cancel => {
                *self.to_pointer = true;
                true
            }
            _ => false,
        }
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        if let Some(space) = cx.space() {
            paint_feedback(draw, &space.view, self.editor);
        }
    }

    fn cursor(&self, _: &ToolContext<'_>) -> Cursor {
        Cursor::System(CursorIcon::Crosshair)
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command(crate::i18n::tr("View > AutoConnect, or the blue arrows around a shape"))
    }
}

/// The segment handles of the selected right-angle connector: diamonds at the middle of the
/// segments that can be moved.
pub fn paint_segment_handles(draw: &Draw<'_>, cx: &ToolContext<'_>, view: &CanvasView, editor: &Editor) {
    let Some(style) = cx.style() else { return };
    if editor.is_dragging() {
        return;
    }
    let look = style.handle();
    for h in editor.segment_handles(view.doc_len(1.0)) {
        draw.handle(&look, HandleShape::Diamond, view.to_screen(h.at), &StateSet::default());
    }
}
