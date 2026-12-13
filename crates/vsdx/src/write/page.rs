//! Page contents: shape ids, connector routes and glue, the `<PageContents>` part (shapes, group
//! members nested in their group, `<Connects>`).

use super::Writer;
use super::util::MM_PER_INCH;
use craft::xml::Writer as Xml;
use diagcraft_model::group::{members, parent_group};
use diagcraft_model::kurbo::{Affine, Point, Vec2};
use diagcraft_model::{GlueMode, Outline, Page, Shape, ShapeId, resolve_endpoint};
use diagcraft_routing::{RouteCache, RouterOptions, route_connector};
use std::collections::{HashMap, HashSet};

pub(super) const NS_MAIN: &str = "http://schemas.microsoft.com/office/visio/2012/main";
pub(super) const NS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A Connection row generated on a glue target for perimeter glue: its relative position (Visio
/// local, y up).
#[derive(Clone, Copy, Debug)]
pub(super) struct GenRow {
    pub u: f64,
    pub v: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum GlueKind {
    #[default]
    None,
    /// To the target's PinX (walking glue).
    Dynamic,
    /// To Connection row `row` (0-based) of the target.
    Point,
}

/// How one connector end is written.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct EndGlue {
    pub kind: GlueKind,
    pub target_id: u32,
    pub row: usize,
    pub t: f64,
    pub perimeter_tag: bool,
    pub pinned_tag: bool,
}

/// What the shapes of one page (or master) are written with.
pub(super) struct PageCtx<'p> {
    pub page: &'p Page,
    /// y of the page's top edge in Visio coordinates (y up).
    pub page_h_in: f64,
    /// x of the page's left edge in model coordinates (Auto Size grew it left).
    pub origin_x_in: f64,
    pub ids: HashMap<ShapeId, u32>,
    pub gen_rows: HashMap<ShapeId, Vec<GenRow>>,
    pub glue: HashMap<ShapeId, [EndGlue; 2]>,
    pub routes: HashMap<ShapeId, Vec<Point>>,
    /// Where the connectors' text is drawn, laid out together as the canvas lays it out.
    pub labels: HashMap<ShapeId, diagcraft_labels::ConnectorLabel>,
    /// The first free shape id (the sub-shapes generated for waveforms take ids from here).
    pub next_id: u32,
    /// Inside a group: page-level Visio inches -> the group's local inches.
    pub nested: bool,
    pub to_parent: Affine,
    /// The group's rotation / flip (Visio y up): member angles and flips are relative to it.
    pub parent_linear: Affine,
}

impl<'p> PageCtx<'p> {
    /// The frame of a waveform's sub-shapes: the waveform's local box (`height_mm` high, origin at
    /// its top left), not nested.
    pub fn waveform_children(page: &'p Page, height_mm: f64) -> Self {
        PageCtx { page_h_in: height_mm / MM_PER_INCH, origin_x_in: 0.0, ..PageCtx::new(page) }
    }

    pub fn new(page: &'p Page) -> Self {
        PageCtx {
            page,
            // Visio pages start at (0, 0): a page Auto Size grew left / up is rebased.
            page_h_in: (page.origin.y + page.size.height) / MM_PER_INCH,
            origin_x_in: page.origin.x / MM_PER_INCH,
            ids: HashMap::new(),
            gen_rows: HashMap::new(),
            glue: HashMap::new(),
            routes: HashMap::new(),
            labels: HashMap::new(),
            next_id: 1,
            nested: false,
            to_parent: Affine::IDENTITY,
            parent_linear: Affine::IDENTITY,
        }
    }

    /// Page mm -> Visio inches of the current parent (page or group).
    pub fn visio(&self, mm: Point) -> Point {
        self.to_parent * self.page_level(mm)
    }

    /// Page mm -> page-level Visio inches.
    pub fn page_level(&self, mm: Point) -> Point {
        Point::new(mm.x / MM_PER_INCH - self.origin_x_in, self.page_h_in - mm.y / MM_PER_INCH)
    }

    pub fn id(&self, s: &Shape) -> u32 {
        self.ids.get(&s.id).copied().unwrap_or_default()
    }
}

/// The Visio id an imported shape had (`Visio.ID`).
fn imported_id(s: &Shape) -> Option<u32> {
    let n = s.value("Visio.ID")?.to_number()?;
    (n >= 1.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX)).then_some(n as u32)
}

/// Imported Visio ids are kept (formulas such as `Sheet.5!Width` depend on them); the other
/// shapes get the first free ones.
fn assign_ids(ctx: &mut PageCtx<'_>) {
    let mut used = HashSet::new();
    for s in &ctx.page.shapes {
        if let Some(id) = imported_id(s).filter(|id| !used.contains(id)) {
            used.insert(id);
            ctx.ids.insert(s.id, id);
        }
    }
    let mut next = 1;
    for s in &ctx.page.shapes {
        if ctx.ids.contains_key(&s.id) {
            continue;
        }
        while used.contains(&next) {
            next += 1;
        }
        used.insert(next);
        ctx.ids.insert(s.id, next);
    }
    ctx.next_id = used.iter().max().map_or(1, |m| m + 1);
}

fn route_of(cache: &RouteCache, page: &Page, s: &Shape) -> Vec<Point> {
    let mut route = cache.points(page, s);
    if route.len() < 2 {
        route = route_connector(page, s);
    }
    if route.len() < 2 {
        route = vec![resolve_endpoint(page, s, 0), resolve_endpoint(page, s, 1)];
    }
    route
}

impl Writer<'_> {
    /// Ids, routes and glue of the page's shapes.
    pub(super) fn prepare_page(&mut self, ctx: &mut PageCtx<'_>) {
        assign_ids(ctx);
        let page = ctx.page;
        let mut cache = RouteCache::new(RouterOptions::default());
        cache.update(page);
        for s in page.shapes.iter().filter(|s| s.is_connector()) {
            ctx.routes.insert(s.id, route_of(&cache, page, s));
            let ends = [self.end_glue(ctx, s, 0), self.end_glue(ctx, s, 1)];
            ctx.glue.insert(s.id, ends);
        }
        let routes = &ctx.routes;
        ctx.labels =
            diagcraft_labels::layout_connector_labels(page, &|c| routes.get(&c.id).cloned().unwrap_or_default());
    }

    fn end_glue(&mut self, ctx: &mut PageCtx<'_>, s: &Shape, which: usize) -> EndGlue {
        let ep = &s.ends[which];
        if ep.mode == GlueMode::Free {
            return EndGlue::default();
        }
        let Some(target) = ep.target.and_then(|id| ctx.page.shape(id)).filter(|t| !t.is_connector()) else {
            self.warn("Connector ends glued to connectors or missing shapes were written unglued.");
            return EndGlue::default();
        };
        let mut g = EndGlue { target_id: ctx.id(target), ..EndGlue::default() };
        match ep.mode {
            GlueMode::Dynamic => g.kind = GlueKind::Dynamic,
            GlueMode::Pinned => match ep.pin.filter(|&p| p < target.connections.len()) {
                // A Connect to the target's existing Connection row.
                Some(pin) => {
                    g.kind = GlueKind::Point;
                    g.row = pin;
                    g.pinned_tag = true;
                }
                None => {
                    self.warn("Connector ends glued to missing connection points were written unglued.");
                    return EndGlue::default();
                }
            },
            GlueMode::Perimeter => {
                // A Connection row on the target at the attachment point.
                let rows = ctx.gen_rows.entry(target.id).or_default();
                g.kind = GlueKind::Point;
                g.row = target.connections.len() + rows.len();
                g.t = ep.t;
                g.perimeter_tag = true;
                rows.push(perimeter_row(target, ep.t));
            }
            GlueMode::Free => {}
        }
        g
    }

    /// The `<PageContents>` part of a page (`root` = `PageContents`) or a master (`MasterContents`).
    pub(super) fn contents_xml(&mut self, page: &Page, root: &str) -> Vec<u8> {
        let mut ctx = PageCtx::new(page);
        self.prepare_page(&mut ctx);
        let mut w = Xml::document();
        w.tag(root).attr("xmlns", NS_MAIN).attr("xmlns:r", NS_REL).attr("xml:space", "preserve").open();
        if !page.shapes.is_empty() {
            w.open("Shapes", &[]);
            for s in page.shapes.iter().filter(|s| parent_group(page, s).is_none()) {
                self.write_shape(&mut w, &mut ctx, s);
            }
            w.close();
        }
        write_connects(&mut w, &ctx);
        w.into_bytes()
    }

    /// Group members, inside the group's `<Shapes>`, in Z order, in the group's local frame
    /// (Visio: origin at the group's bottom-left, inches, y up), angles and flips relative to it.
    /// Glue (Connects) stays page-level by sheet id.
    pub(super) fn write_group_members(&mut self, w: &mut Xml, ctx: &mut PageCtx<'_>, g: &Shape) {
        let page = ctx.page;
        let ids = members(page, g.id, false);
        if ids.is_empty() {
            return;
        }
        let a = -g.angle().to_radians();
        let size = g.size();
        let (w_in, h_in) = (size.width / MM_PER_INCH, size.height / MM_PER_INCH);
        let pin = ctx.page_level(g.pin());
        let linear = Affine::rotate(a) * Affine::scale_non_uniform(flip(g.flip_x()), flip(g.flip_y()));
        let frame = Affine::translate(pin.to_vec2()) * linear * Affine::translate(Vec2::new(-w_in / 2.0, -h_in / 2.0));
        let saved = (ctx.nested, ctx.to_parent, ctx.parent_linear);
        ctx.nested = true;
        ctx.to_parent = frame.inverse();
        ctx.parent_linear = linear;
        w.open("Shapes", &[]);
        for id in ids {
            if let Some(m) = page.shape(id) {
                self.write_shape(w, ctx, m);
            }
        }
        w.close();
        (ctx.nested, ctx.to_parent, ctx.parent_linear) = saved;
    }
}

pub(super) fn flip(on: bool) -> f64 {
    if on { -1.0 } else { 1.0 }
}

/// The relative position on `target` (Visio local, y up) of perimeter parameter `t`.
fn perimeter_row(target: &Shape, t: f64) -> GenRow {
    let page_pt = Outline::new(target.outline()).point_at(t);
    let m = target.local_to_page();
    let reference =
        if target.ref_size.width <= 0.0 || target.ref_size.height <= 0.0 { target.size() } else { target.ref_size };
    let local = if m.determinant().abs() > 1e-300 {
        m.inverse() * page_pt
    } else {
        Point::new(reference.width / 2.0, reference.height / 2.0)
    };
    GenRow {
        u: if reference.width > 1e-9 { local.x / reference.width } else { 0.5 },
        v: if reference.height > 1e-9 { 1.0 - local.y / reference.height } else { 0.5 },
    }
}

fn write_connects(w: &mut Xml, ctx: &PageCtx<'_>) {
    let mut any = false;
    for s in &ctx.page.shapes {
        let Some(ends) = ctx.glue.get(&s.id) else { continue };
        for (which, g) in ends.iter().enumerate() {
            if g.kind == GlueKind::None {
                continue;
            }
            if !any {
                w.open("Connects", &[]);
                any = true;
            }
            let (to_cell, to_part) = match g.kind {
                GlueKind::Dynamic => ("PinX".to_owned(), "3".to_owned()),
                _ => (format!("Connections.X{}", g.row + 1), (100 + g.row).to_string()),
            };
            w.tag("Connect")
                .attr("FromSheet", ctx.id(s))
                .attr("FromCell", if which == 0 { "BeginX" } else { "EndX" })
                .attr("FromPart", if which == 0 { "9" } else { "12" })
                .attr("ToSheet", g.target_id)
                .attr("ToCell", to_cell)
                .attr("ToPart", to_part)
                .empty();
        }
    }
    if any {
        w.close();
    }
}
