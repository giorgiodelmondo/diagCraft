//! DiagCraft display list.
//!
//! [`build`] turns a page into a [`Scene`]: per shape, in Z order, the fills, strokes, arrow heads
//! and text blocks to draw, in page millimetres (y down). The canvas, SVG, PDF, PNG and print all
//! draw the same scene, so screen and export agree. Text is kept logical (a block with its format);
//! each renderer lays it out with its own fonts. [`hit_test`] finds the shape under a point.
//!
//! Connector routes come from a [`Routes`] provider (the editor's route cache; [`straight_route`]
//! joins the ends through the manual waypoints) and their line jumps from [`Options::jumps`].
//!
//! The page's data graphics ([`datagraphic`]) are drawn with the shapes whose data they show.

pub mod datagraphic;
pub mod gradient;
pub mod hatch;
pub mod picture;
pub mod style;

use diagcraft_model::geom::{distance_to_polyline, union};
use diagcraft_model::kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape as _, Size};
use diagcraft_model::layer::{layer_locked, layer_prints, layer_visible};
use diagcraft_model::text::{self, Format};
use diagcraft_model::{Color, Outline, Page, Shape, ShapeId, ShapeKind, connector_waypoints, names, resolve_endpoint};
use std::collections::HashMap;

/// Line join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Miter,
    Round,
}

/// Line cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Flat,
    Round,
}

/// How to stroke a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    /// Width in mm. Renderers draw at least one device pixel (a hairline), as the canvas always did.
    pub width: f64,
    /// Dash pattern in multiples of the drawn width; empty = solid.
    pub dash: &'static [f64],
    pub join: Join,
    pub cap: Cap,
}

/// A text block: plain text laid out by the renderer inside a box centred on `center`, rotated by
/// `angle_deg` (clockwise on screen).
#[derive(Clone, Debug, PartialEq)]
pub struct TextBlock {
    pub center: Point,
    pub angle_deg: f64,
    /// The block; zero = unbounded, centred on `center`, no wrapping (connector labels).
    pub size: Size,
    pub text: String,
    pub format: Format,
    pub color: Color,
    /// Painted behind the text so lines do not run through it (connector labels).
    pub knockout: Option<Color>,
    /// Characters formatted apart from `format` (empty: all in it).
    pub runs: Vec<diagcraft_model::runs::Run>,
}

/// A drawing primitive in page millimetres.
#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    /// Fill with the even-odd rule.
    Fill {
        path: BezPath,
        color: Color,
    },
    Stroke {
        path: BezPath,
        stroke: Stroke,
    },
    /// Fill with the even-odd rule, painted with a gradient.
    GradientFill {
        path: BezPath,
        gradient: gradient::Gradient,
    },
    Text(TextBlock),
    /// A picture over its shape's box.
    Image(picture::ImageBlock),
}

/// What one shape draws.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub shape: ShapeId,
    pub prims: Vec<Prim>,
    /// Everything the shape paints, strokes and arrow heads included (text blocks by their box).
    pub bounds: Rect,
}

/// A page ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// The page rectangle.
    pub page: Rect,
    /// Back to front.
    pub items: Vec<Item>,
}

impl Scene {
    pub fn item(&self, id: ShapeId) -> Option<&Item> {
        self.items.iter().find(|i| i.shape == id)
    }

    /// The items whose bounds meet `rect`, back to front.
    pub fn items_in(&self, rect: Rect) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| i.bounds.overlaps(rect) || rect.contains_rect(i.bounds))
    }
}

/// A connector's route on its page: start, bends, end.
pub type Routes<'a> = &'a dyn Fn(&Page, &Shape) -> Vec<Point>;

/// The route without a router: begin, manual waypoints, end.
pub fn straight_route(page: &Page, connector: &Shape) -> Vec<Point> {
    let mut route = vec![resolve_endpoint(page, connector, 0)];
    route.extend(connector_waypoints(connector));
    route.push(resolve_endpoint(page, connector, 1));
    route
}

/// Scene options.
#[derive(Clone, Copy)]
pub struct Options<'a> {
    /// The page colour: fills open arrow heads and connector label knockouts.
    pub background: Color,
    pub routes: Routes<'a>,
    /// The line jumps of a connector (arcs where it crosses another one).
    pub jumps: &'a dyn Fn(ShapeId) -> Vec<diagcraft_routing::Jump>,
    /// The radius of a line jump, mm.
    pub jump_radius: f64,
    /// A shape whose text is not drawn (edited in place).
    pub hide_text_of: Option<ShapeId>,
    /// The scene is printed or exported: shapes on layers that do not print are left out.
    pub printing: bool,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            background: Color::WHITE,
            routes: &straight_route,
            jumps: &no_jumps,
            jump_radius: 1.2,
            hide_text_of: None,
            printing: false,
        }
    }
}

fn no_jumps(_: ShapeId) -> Vec<diagcraft_routing::Jump> {
    Vec::new()
}

fn line_visible(s: &Shape) -> bool {
    s.number_or(names::LINE_PATTERN, 1.0) != 0.0
}

fn fill_visible(s: &Shape) -> bool {
    s.number_or(names::FILL_PATTERN, 1.0) != 0.0
}

fn cell_i32(s: &Shape, name: &str) -> i32 {
    let v = s.number(name);
    if v.is_finite() { v.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32 } else { 0 }
}

fn shape_stroke(s: &Shape, join: Join, cap: Cap) -> Stroke {
    Stroke {
        color: s.line_paint(),
        width: s.line_weight(),
        dash: style::dash_pattern(cell_i32(s, names::LINE_PATTERN)),
        join,
        cap,
    }
}

fn polyline(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    if let Some((first, rest)) = points.split_first() {
        p.move_to(*first);
        for pt in rest {
            p.line_to(*pt);
        }
    }
    p
}

fn prim_bounds(prim: &Prim) -> Rect {
    match prim {
        Prim::Fill { path, .. } | Prim::GradientFill { path, .. } => path.bounding_box(),
        Prim::Stroke { path, stroke } => path.bounding_box().inflate(stroke.width / 2.0, stroke.width / 2.0),
        Prim::Image(image) => image.transform.transform_rect_bbox(Rect::new(0.0, 0.0, 1.0, 1.0)),
        Prim::Text(t) => {
            let half = t.size.to_vec2() / 2.0;
            let r = Rect::from_points(t.center - half, t.center + half);
            let a = Affine::rotate_about(t.angle_deg.to_radians(), t.center);
            diagcraft_model::geom::map_rect(a, r)
        }
    }
}

/// Builds the scene of `page`.
pub fn build(page: &Page, options: &Options<'_>) -> Scene {
    // connector labels are laid out together, so they keep off one another
    let labels = diagcraft_labels::layout_connector_labels(page, &|c| (options.routes)(page, c));
    let shown = |s: &&Shape| if options.printing { layer_prints(page, s) } else { layer_visible(page, s) };
    let items = page.shapes.iter().filter(shown).filter_map(|s| item(page, s, options, Some(&labels))).collect();
    Scene { page: page.rect(), items }
}

/// The scene items of the background pages behind page `index` of `doc`, the farthest first; each
/// background page routed on its own. Shown as they are on their pages: on the canvas, in print and
/// in exports, behind the page's own shapes.
pub fn background_items(
    doc: &diagcraft_model::Document,
    index: usize,
    router: diagcraft_routing::RouterOptions,
    background: Color,
    printing: bool,
) -> Vec<Item> {
    let mut items = Vec::new();
    for i in doc.background_chain(index) {
        let page = &doc.pages[i];
        let mut cache = diagcraft_routing::RouteCache::new(router);
        cache.update(page);
        let routes = |page: &Page, connector: &Shape| cache.points(page, connector);
        let jumps = |id: ShapeId| cache.route(id).map(|r| r.jumps.clone()).unwrap_or_default();
        let options = Options {
            background,
            routes: &routes,
            jumps: &jumps,
            jump_radius: cache.options().jump_radius,
            hide_text_of: None,
            printing,
        };
        items.extend(build(page, &options).items);
    }
    items
}

/// The primitives of one shape; `None` when it draws nothing. A connector's label is laid out on
/// its own (in [`build`] it also keeps off the other connectors' labels).
pub fn build_item(page: &Page, s: &Shape, options: &Options<'_>) -> Option<Item> {
    item(page, s, options, None)
}

fn item(
    page: &Page,
    s: &Shape,
    options: &Options<'_>,
    labels: Option<&HashMap<ShapeId, diagcraft_labels::ConnectorLabel>>,
) -> Option<Item> {
    let mut prims = Vec::new();
    // Schematic junction nodes are drawn as dots by the schematic overlay; the routing-point
    // nodes not at all.
    if diagcraft_model::is_junction(s) || diagcraft_model::is_routing_point_node(s) {
        return None;
    }
    if s.is_connector() {
        let route = (options.routes)(page, s);
        if route.len() >= 2 {
            if line_visible(s) {
                let jumps = (options.jumps)(s.id);
                let path = if diagcraft_routing::is_curved(s) {
                    diagcraft_routing::curved_path(&route)
                } else if jumps.is_empty() {
                    polyline(&route)
                } else {
                    diagcraft_routing::jump_path(&route, &jumps, options.jump_radius)
                };
                prims.push(Prim::Stroke { path, stroke: shape_stroke(s, Join::Round, Cap::Flat) });
                let n = route.len();
                for (cell, from, to) in
                    [(names::END_ARROW, route[n - 2], route[n - 1]), (names::BEGIN_ARROW, route[1], route[0])]
                {
                    prims.extend(style::arrow_head(
                        cell_i32(s, cell),
                        from,
                        to,
                        s.line_paint(),
                        s.line_weight(),
                        options.background,
                    ));
                }
            }
            if options.hide_text_of != Some(s.id)
                && !s.text.is_empty()
                && let Some(label) = match labels {
                    Some(all) => all.get(&s.id).copied(),
                    None => diagcraft_labels::layout_connector_label(s, &route, Some(page)),
                }
            {
                prims.push(Prim::Text(TextBlock {
                    center: label.center,
                    angle_deg: 0.0,
                    size: Size::ZERO,
                    text: s.text.clone(),
                    format: text::format(s),
                    color: s.text_color(),
                    knockout: Some(options.background),
                    runs: diagcraft_model::runs::runs(s),
                }));
            }
        }
    } else if s.kind == ShapeKind::Waveform {
        prims.extend(waveform_prims(s));
    } else {
        let paths = s.draw_paths();
        if let Some((color, offset)) = s.shadow() {
            let moved = Affine::translate(offset);
            if fill_visible(s) && !paths.fill.elements().is_empty() {
                prims.push(Prim::Fill { path: moved * paths.fill.clone(), color });
            } else if line_visible(s) && !paths.stroke.elements().is_empty() {
                let stroke = Stroke { color, ..shape_stroke(s, Join::Miter, Cap::Flat) };
                prims.push(Prim::Stroke { path: moved * paths.stroke.clone(), stroke });
            }
        }
        // colour by value (data graphics) paints over the shape's own fill, without changing it
        let data_fill = page.data_graphics.fill_of(s).filter(|_| !paths.fill.elements().is_empty());
        if let Some(color) = data_fill {
            prims.push(Prim::Fill { path: paths.fill.clone(), color });
        } else if fill_visible(s) && !paths.fill.elements().is_empty() {
            match (gradient::Gradient::of(s), s.fill_hatch()) {
                (Some(gradient), _) => prims.push(Prim::GradientFill { path: paths.fill, gradient }),
                (None, Some(h)) => prims.extend(hatch::prims(&paths.fill, &h)),
                (None, None) => prims.push(Prim::Fill { path: paths.fill, color: s.fill_paint() }),
            }
        }
        if picture::has_picture(s) {
            prims.extend(picture_prims(s));
        }
        if line_visible(s) && !paths.stroke.elements().is_empty() {
            prims.push(Prim::Stroke { path: paths.stroke, stroke: shape_stroke(s, Join::Miter, Cap::Flat) });
            prims.extend(path_arrows(s, options.background));
        }
        if options.hide_text_of != Some(s.id) && !s.text.is_empty() {
            // the text block cells (a library symbol's label box, the TxtPin cells), else the shape's box
            let block = diagcraft_labels::shape_text_block(s);
            prims.push(Prim::Text(TextBlock {
                center: block.as_ref().map_or_else(|| s.pin(), |b| b.center),
                angle_deg: block.as_ref().map_or_else(|| s.angle(), |b| b.angle),
                size: block.as_ref().map_or_else(|| s.size(), |b| b.size),
                text: s.text.clone(),
                format: text::format(s),
                color: s.text_color(),
                knockout: None,
                runs: diagcraft_model::runs::runs(s),
            }));
        }
    }
    let mut bounds = prims.iter().map(prim_bounds).reduce(union)?;
    let data = datagraphic::prims(&page.data_graphics, s, bounds);
    if !data.is_empty() {
        bounds = data.iter().map(prim_bounds).fold(bounds, union);
        prims.extend(data);
    }
    Some(Item { shape: s.id, prims, bounds })
}

/// A picture shape's picture; a crossed grey box when it cannot be decoded (metafiles, SVG).
fn picture_prims(s: &Shape) -> Vec<Prim> {
    let transform = picture::unit_square_to_page(s);
    if let Some(picture) = picture::picture_of(s) {
        return vec![Prim::Image(picture::ImageBlock { transform, picture })];
    }
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| transform * Point::new(x, y));
    let mut path = polyline(&[corners[0], corners[1], corners[2], corners[3], corners[0], corners[2]]);
    path.move_to(corners[1]);
    path.line_to(corners[3]);
    let grey = Color::rgb(160, 160, 160);
    vec![Prim::Stroke {
        path,
        stroke: Stroke { color: grey, width: 0.25, dash: &[], join: Join::Miter, cap: Cap::Flat },
    }]
}

/// A waveform's display list on the page: its paths as fills and round-joined strokes (dashed rails,
/// grid and markers), its labels as text blocks in the waveform's alignment, at the shape's pin,
/// rotation and flips.
fn waveform_prims(s: &Shape) -> Vec<Prim> {
    let t = diagcraft_wave::wave_local_to_page(s);
    let family = text::format(s).family;
    let mut out = Vec::new();
    for pr in diagcraft_wave::wave_shape_scene(s) {
        match pr.kind {
            diagcraft_wave::WavePrimKind::Path => {
                if pr.path.elements().is_empty() {
                    continue;
                }
                let path = t * pr.path;
                if let Some(color) = pr.brush {
                    out.push(Prim::Fill { path: path.clone(), color });
                }
                if let Some(color) = pr.pen {
                    let dash: &'static [f64] = if pr.dashed { &[3.0, 3.0] } else { &[] };
                    let stroke = Stroke { color, width: pr.width, dash, join: Join::Round, cap: Cap::Round };
                    out.push(Prim::Stroke { path, stroke });
                }
            }
            diagcraft_wave::WavePrimKind::Text if !pr.text.is_empty() => {
                out.push(Prim::Text(waveform_text(s, t, &pr, &family)))
            }
            diagcraft_wave::WavePrimKind::Text => {}
        }
    }
    out
}

/// A waveform label as a text block: a box around the measured text (widened, so renderers whose
/// font runs wider do not wrap), aligned on the label's anchor.
fn waveform_text(s: &Shape, t: Affine, pr: &diagcraft_wave::WavePrim, family: &str) -> TextBlock {
    let w = pr.text_box.width() * 1.25 + pr.size * 0.4;
    let h = pr.size * 1.6;
    let x0 = match pr.h_align {
        a if a < 0 => 0.0,
        a if a > 0 => -w,
        _ => -w / 2.0,
    };
    let local = pr.anchor + (Affine::rotate(pr.angle.to_radians()) * Point::new(x0 + w / 2.0, 0.0)).to_vec2();
    let mirrored = s.flip_x() != s.flip_y();
    let h_align = match pr.h_align {
        a if (a < 0) != s.flip_x() && a != 0 => text::HAlign::Left,
        0 => text::HAlign::Center,
        _ => text::HAlign::Right,
    };
    TextBlock {
        center: t * local,
        angle_deg: s.angle() + if mirrored { -pr.angle } else { pr.angle },
        size: Size::new(w, h),
        text: pr.text.clone(),
        format: Format {
            family: family.to_owned(),
            size_pt: pr.size / text::PT_TO_MM,
            bold: pr.bold,
            italic: false,
            underline: false,
            h_align,
            v_align: text::VAlign::Middle,
            line_spacing: 1.0,
            bullet: false,
            margins_mm: text::Margins { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 },
        },
        color: pr.color,
        knockout: None,
        runs: Vec::new(),
    }
}

/// Arrow heads of a drawn open line (one open geometry section).
fn path_arrows(s: &Shape, background: Color) -> Vec<Prim> {
    let (begin, end) = (cell_i32(s, names::BEGIN_ARROW), cell_i32(s, names::END_ARROW));
    if (begin == 0 && end == 0) || s.is_connector() || !s.takes_arrows() {
        return Vec::new();
    }
    let sec = &s.geometry[0];
    if sec.no_show || sec.no_line || sec.is_closed() {
        return Vec::new();
    }
    let outline = Outline::new(s.local_to_page() * sec.path());
    let len = outline.length();
    if len < 1e-6 {
        return Vec::new();
    }
    // Outline::point_at wraps t; stay inside (0, 1) for the end point.
    let t = (style::arrow_size(s.line_weight()) / len).clamp(1e-3, 0.5);
    let at = |t: f64| outline.point_at(t);
    let mut out = Vec::new();
    if end != 0 {
        out.extend(style::arrow_head(end, at(1.0 - t), at(1.0 - 1e-9), s.line_paint(), s.line_weight(), background));
    }
    if begin != 0 {
        out.extend(style::arrow_head(begin, at(t), at(0.0), s.line_paint(), s.line_weight(), background));
    }
    out
}

/// The topmost shape under `p` within `tolerance` mm: connectors by their route, other shapes by
/// the inside or the edge of their outline. Groups without geometry are hit through their members.
pub fn hit_test(page: &Page, p: Point, tolerance: f64, routes: Routes<'_>) -> Option<ShapeId> {
    page.shapes.iter().rev().find(|s| hits(page, s, p, tolerance, routes)).map(|s| s.id)
}

fn hits(page: &Page, s: &Shape, p: Point, tol: f64, routes: Routes<'_>) -> bool {
    if (s.is_group() && s.geometry.is_empty()) || !pickable(page, s) {
        return false;
    }
    if s.is_connector() {
        let mut route = routes(page, s);
        if diagcraft_routing::is_curved(s) {
            route = diagcraft_routing::curved_points(&route, tol / 4.0);
        }
        return bounds_of(&route).is_some_and(|r| r.inflate(tol, tol).contains(p))
            && distance_to_polyline(&route, p) <= tol;
    }
    if text_block_hit(s, p) {
        return true;
    }
    let outline = s.outline();
    if !outline.bounding_box().inflate(tol, tol).contains(p) {
        return false;
    }
    if outline.winding(p) % 2 != 0 {
        return true;
    }
    distance_to_path(&outline, p) <= tol
}

/// Whether `p` is on the text of `s` that stands apart from its body: a symbol's label, or shape
/// text moved by its handle (centred text is hit through the body).
pub fn text_block_hit(s: &Shape, p: Point) -> bool {
    use diagcraft_labels::{TextBlockKind, estimate_text_size, has_manual_text_position, shape_text_block};
    match diagcraft_labels::text_block_kind(s) {
        TextBlockKind::SymbolLabel => diagcraft_labels::symbol_label_rect(s).is_some_and(|r| r.contains(p)),
        TextBlockKind::ShapeText if has_manual_text_position(s) => {
            let Some(b) = shape_text_block(s).filter(|b| b.is_valid()) else { return false };
            let est = estimate_text_size(&s.text, s.char_size());
            let size = Size::new(b.size.width.min(est.width.max(2.0)), est.height.max(2.0));
            let local = Affine::rotate(-b.angle.to_radians()) * (p - b.center).to_point();
            Rect::from_center_size(Point::ZERO, size).contains(local)
        }
        _ => false,
    }
}

fn bounds_of(points: &[Point]) -> Option<Rect> {
    diagcraft_model::geom::bounds_of(points.iter().copied())
}

/// The distance from `p` to the nearest point of `path` (flattened to 0.01 mm).
pub fn distance_to_path(path: &BezPath, p: Point) -> f64 {
    let mut best = f64::INFINITY;
    let mut start = Point::ZERO;
    let mut last = Point::ZERO;
    diagcraft_model::kurbo::flatten(path, 0.01, |el| match el {
        PathEl::MoveTo(q) => {
            start = q;
            last = q;
            best = best.min((p - q).hypot());
        }
        PathEl::LineTo(q) => {
            best = best.min(diagcraft_model::geom::distance_to_segment(p, last, q));
            last = q;
        }
        PathEl::ClosePath => {
            best = best.min(diagcraft_model::geom::distance_to_segment(p, last, start));
            last = start;
        }
        _ => {}
    });
    best
}

/// Whether `s` can be picked: on a visible layer that is not locked (or on none).
fn pickable(page: &Page, s: &Shape) -> bool {
    layer_visible(page, s) && !layer_locked(page, s)
}

/// The shapes whose outline (or route) lies entirely inside `rect` (marquee selection), back to
/// front. Groups count by their box; the caller keeps the selectable ones.
pub fn shapes_inside(page: &Page, rect: Rect, routes: Routes<'_>) -> Vec<ShapeId> {
    page.shapes
        .iter()
        .filter(|s| pickable(page, s))
        .filter(|s| {
            let b = if s.is_connector() { bounds_of(&routes(page, s)) } else { Some(s.outline().bounding_box()) };
            b.is_some_and(|b| rect.contains_rect(b))
        })
        .map(|s| s.id)
        .collect()
}
