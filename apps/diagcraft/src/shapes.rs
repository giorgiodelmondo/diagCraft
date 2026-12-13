//! The Shapes panel: the symbol libraries of the catalog in library and category groups, or the
//! ranked results of a search across them, as tiles whose thumbnails are built the first time they
//! show. A symbol is placed by dragging its tile onto the canvas, by a double click or Enter (in the
//! middle of the view), or, when it is parametric, with Place with Parameters from its context menu.

use crate::i18n::{tr, trf};
use craft::behavior::{SelectionChange, keyed};
use craft::ui::contract::{
    Bind, CollectionEvent, LeastWidth, ListDrag, Props as _, SelectMode, Show as _, ShowCollection as _,
    ShowContainer as _, Sizing,
};
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::patterns::form_dialogs::{DialogFields, FieldValue, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;
use craft::ui::text::TextField;
use craft::ui::tile_grid::{ColumnRule, GridEvent, GridZoom, Tile, TileGrid, TileGroup};
use diagcraft_library::{Catalog, Style, Symbol, instantiate};
use diagcraft_model::kurbo::{Affine, BezPath, PathEl, Rect, Shape as _};
use egui::{Color32, Pos2, Ui};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The payload of a tile dragged out of the panel: the symbol's id.
#[derive(Clone, Debug)]
pub struct SymbolDrag(pub String);

/// The tiles' size, as a factor of the grid's default.
const TILE_ZOOM: f64 = 0.5;
/// The most search results listed.
const MAX_RESULTS: usize = 200;
/// Group header keys start here, above every tile key.
const GROUP_KEYS: usize = usize::MAX / 2;
/// Room kept round a thumbnail's drawing, as a share of the picture's side.
const THUMB_MARGIN: f64 = 0.1;
/// The width of a thumbnail's lines, points.
const THUMB_LINE_PX: f32 = 1.0;

/// What the panel asks the app to do.
pub enum ShapesAction {
    /// Place the symbol `id` with `params` (empty: its defaults) in the middle of the view.
    Place { id: String, params: Map<String, Value> },
}

/// A symbol's drawing for its tile, local mm: the stroked paths of an instance, the regions filled
/// in ink (solid heads, dots, bars) and, for a symbol that is only text, its text.
struct Thumb {
    strokes: BezPath,
    fills: BezPath,
    texts: Vec<ThumbText>,
    bounds: Rect,
}

/// A text of a thumbnail: centred in its box, at its size in mm.
struct ThumbText {
    center: diagcraft_model::kurbo::Point,
    size_mm: f64,
    text: String,
}

/// One tile.
struct Entry {
    id: String,
    name: String,
}

/// The panel's state.
pub struct Shapes {
    pub catalog: Catalog,
    query: String,
    /// Closed groups: library ids, and `library/category` ids.
    closed: HashSet<String>,
    /// Thumbnails by symbol id; `None` when the symbol could not be drawn.
    thumbs: HashMap<String, Option<Arc<Thumb>>>,
    selected: Option<String>,
    /// The symbol whose context menu is offered.
    menu_for: Option<String>,
    /// Place with Parameters: the symbol and its parameter rows while the dialog is open.
    params: Option<(String, Vec<Param>)>,
    /// The document's symbol style: the thumbnails are drawn in it.
    pub style: Style,
}

impl Shapes {
    pub fn new(catalog: Catalog) -> Self {
        Shapes {
            catalog,
            query: String::new(),
            closed: HashSet::new(),
            thumbs: HashMap::new(),
            selected: None,
            menu_for: None,
            params: None,
            style: Style::Iec,
        }
    }

    /// Forgets the thumbnails (after the catalog changed).
    pub fn reloaded(&mut self) {
        self.thumbs.clear();
        self.selected = None;
        self.menu_for = None;
    }

    /// The tiles and their groups this pass.
    fn entries(&self) -> (Vec<Entry>, Vec<TileGroup<usize>>, Vec<String>) {
        let mut entries = Vec::new();
        let mut groups = Vec::new();
        let mut group_ids = Vec::new();
        let entry = |s: &Symbol| Entry { id: s.id.clone(), name: s.name.clone() };
        if !self.query.trim().is_empty() {
            entries.extend(self.catalog.search(&self.query, MAX_RESULTS).iter().map(|hit| entry(hit.symbol)));
            return (entries, groups, group_ids);
        }
        for lib in self.catalog.libraries() {
            let open = !self.closed.contains(&lib.id);
            let key = GROUP_KEYS + groups.len();
            let count: usize = lib.categories.iter().map(|c| c.symbol_ids.len()).sum();
            groups.push(TileGroup::new(key, entries.len(), 0, lib.name.clone()).open(open).detail(count.to_string()));
            group_ids.push(lib.id.clone());
            if !open {
                continue;
            }
            for cat in &lib.categories {
                let id = format!("{}/{}", lib.id, cat.id);
                let symbols = self.catalog.symbols_in(&lib.id, &cat.id);
                let key = GROUP_KEYS + groups.len();
                let group = TileGroup::new(key, entries.len(), symbols.len(), cat.name.clone())
                    .depth(1)
                    .open(!self.closed.contains(&id));
                groups.push(group);
                group_ids.push(id);
                entries.extend(symbols.into_iter().map(entry));
            }
        }
        (entries, groups, group_ids)
    }

    /// The thumbnail of symbol `id`, built on first use.
    fn thumb(&mut self, id: &str) -> Option<Arc<Thumb>> {
        let key = format!("{}:{id}", self.style.name());
        if let Some(t) = self.thumbs.get(&key) {
            return t.clone();
        }
        let built = self.catalog.find(id).and_then(|s| build_thumb(&self.catalog, s, self.style)).map(Arc::new);
        self.thumbs.insert(key, built.clone());
        built
    }

    /// Shows the panel. The action asked for this pass, if any.
    pub fn show(&mut self, ui: &mut Ui) -> Option<ShapesAction> {
        let mut action = None;
        let _ = TextField::search(Label::from(tr("Search symbols")), Bind::bound(&mut self.query))
            .placeholder(tr("Search symbols"))
            .show(ui);
        let _ = Stack::new().sizing(Sizing::RoleWidth(LeastWidth::DockColumn)).show(ui, |ui, _| {
            action = self.panel(ui);
        });
        action
    }

    fn panel(&mut self, ui: &mut Ui) -> Option<ShapesAction> {
        let mut action = None;
        let (entries, groups, group_ids) = self.entries();
        let ids: Arc<Vec<String>> = Arc::new(entries.iter().map(|e| e.id.clone()).collect());
        let keys: Vec<usize> = (0..entries.len()).collect();
        let source = keyed(&keys, |k: &usize| *k);
        let selection = self.selected.as_ref().and_then(|id| ids.iter().position(|i| i == id)).map_or_else(
            || craft::behavior::Selection::new(Vec::new(), None, None),
            craft::behavior::Selection::single,
        );
        let ink = ui.visuals().text_color();
        let payload_ids = ids.clone();
        let grid = TileGrid::<usize>::new(tr("Symbols"))
            .groups(&groups)
            .column_rule(ColumnRule::FillRow)
            .zoom(GridZoom::Fixed(TILE_ZOOM))
            .sizing(Sizing::Fill)
            .select(SelectMode::Single)
            .selection(Bind::given(selection))
            .empty(tr("No symbols"))
            .drag_payload(move |drag: &ListDrag<usize>| payload_ids.get(drag.grabbed).map(|id| SymbolDrag(id.clone())));
        let out = {
            {
                grid.show_items(ui, &source, &mut |key, _| {
                    let Some(e) = entries.get(*key) else { return Tile::new("") };
                    let tile = Tile::new(e.name.clone());
                    match self.thumb(&e.id) {
                        Some(thumb) => {
                            tile.thumb(ThumbAspect::SQUARE, move |cx, rect| paint_thumb(&cx.painter, rect, &thumb, ink))
                        }
                        None => tile,
                    }
                })
            }
        };
        for event in out.events {
            if let GridEvent::GroupOpen { group, open } = event
                && let Some(id) = group_ids.get(group)
            {
                if open {
                    self.closed.remove(id);
                } else {
                    self.closed.insert(id.clone());
                }
            }
        }
        for event in out.response.events {
            match event {
                CollectionEvent::Selection { change: SelectionChange::Set(keys), .. } => {
                    self.selected = keys.last().and_then(|k| ids.get(*k)).cloned();
                }
                CollectionEvent::Selection { change: SelectionChange::Clear, .. } => self.selected = None,
                CollectionEvent::Activate(key) => {
                    if let Some(id) = ids.get(key) {
                        action = Some(ShapesAction::Place { id: id.clone(), params: Map::new() });
                    }
                }
                CollectionEvent::ContextMenu(request) => self.menu_for = ids.get(request.key).cloned(),
                _ => {}
            }
        }
        if let Some(id) = self.menu_for.clone() {
            let parametric = self.catalog.find(&id).is_some_and(Symbol::is_parametric);
            Menu::context(tr("Symbol"), &out.response.response).show(ui, |ui, _| {
                if MenuItem::new(tr("Place")).show(ui).ran {
                    action = Some(ShapesAction::Place { id: id.clone(), params: Map::new() });
                }
                if MenuItem::new(tr("Place with Parameters…")).enabled(parametric).show(ui).ran {
                    self.params = self.catalog.find(&id).map(|s| (id.clone(), param_rows(s)));
                }
            });
        }
        if let Some(placed) = self.show_params(ui) {
            action = Some(placed);
        }
        action
    }

    /// The Place with Parameters dialog, while it is open.
    fn show_params(&mut self, ui: &mut Ui) -> Option<ShapesAction> {
        let (id, rows) = self.params.as_ref()?;
        let title = self.catalog.find(id).map_or_else(String::new, |s| trf("Place {name}", &[("name", &s.name)]));
        let out = ParamDialog::new("place_symbol", title, rows.as_slice()).show(ui);
        let mut action = None;
        if let Some(result) = &out.result {
            action = Some(ShapesAction::Place { id: id.clone(), params: params_of(&result.fields) });
        }
        if out.closed.is_some() {
            self.params = None;
        }
        action
    }
}

/// The dialog rows of a parametric symbol's parameters, with its defaults.
fn param_rows(s: &Symbol) -> Vec<Param> {
    s.params
        .iter()
        .filter_map(|(key, value)| {
            let kind = match value {
                Value::Bool(b) => ParamKind::bool(*b),
                Value::Number(n) if n.is_i64() => ParamKind::int(None, None, n.as_i64().unwrap_or(0)),
                Value::Number(n) => ParamKind::number(None, None, n.as_f64().unwrap_or(0.0), 0.1, 3),
                Value::String(t) => ParamKind::text(t.clone()),
                _ => return None,
            };
            Some(Param::new(key.clone(), Label::from(key.clone()), kind))
        })
        .collect()
}

/// The generator parameters of the dialog's answer.
fn params_of(fields: &DialogFields) -> Map<String, Value> {
    fields
        .iter()
        .filter_map(|(key, value)| {
            let v = match value {
                FieldValue::Bool(b) => Value::from(*b),
                FieldValue::Int(i) => Value::from(*i),
                FieldValue::Number(n) => Value::from(*n),
                FieldValue::Text(t) => Value::from(t.clone()),
                _ => return None,
            };
            Some((key.to_owned(), v))
        })
        .collect()
}

/// The drawing of a symbol (parametric ones with their default parameters), without its label.
fn build_thumb(catalog: &Catalog, s: &Symbol, style: Style) -> Option<Thumb> {
    if let Some(master) = &s.master {
        return master_thumb(master);
    }
    let resolved = if s.is_parametric() { catalog.resolve(s, &Map::new()).ok()? } else { s.clone() };
    let mut shape = instantiate(&resolved, style, diagcraft_model::kurbo::Point::ZERO, "");
    shape.text.clear();
    let paths = shape.draw_paths();
    let bounds = paths.stroke.bounding_box().union(shape.box_bounds());
    let fills = if shape.fills() && is_ink(shape.fill_color()) { paths.fill } else { BezPath::new() };
    (bounds.width() > 0.0 && bounds.height() > 0.0).then_some(Thumb {
        strokes: paths.stroke,
        fills,
        texts: Vec::new(),
        bounds,
    })
}

/// Whether `c` reads as ink in a thumbnail (a dark fill), not as paper.
fn is_ink(c: diagcraft_model::Color) -> bool {
    c.a > 127 && u32::from(c.r) * 3 + u32::from(c.g) * 6 + u32::from(c.b) < 128 * 10
}

/// A master's thumbnail: its shapes' strokes and ink fills (shapes without a line only count for
/// the bounds); connectors through their waypoints, with their arrow heads and dashes. A master
/// that draws nothing but text shows its text.
fn master_thumb(shapes: &[diagcraft_model::Shape]) -> Option<Thumb> {
    let mut thumb = Thumb { strokes: BezPath::new(), fills: BezPath::new(), texts: Vec::new(), bounds: Rect::ZERO };
    let mut bounds: Option<Rect> = None;
    let mut grow = |b: Rect| bounds = Some(bounds.map_or(b, |u| u.union(b)));
    let mut texts = Vec::new();
    for shape in shapes {
        if shape.is_connector() {
            let (stroke, fill) = connector_thumb(shape);
            for path in [&stroke, &fill] {
                if !path.elements().is_empty() {
                    grow(path.bounding_box());
                }
            }
            thumb.strokes.extend(stroke);
            thumb.fills.extend(fill);
            continue;
        }
        let b = shape.box_bounds();
        grow(b);
        if !shape.text.trim().is_empty() {
            let size_mm = diagcraft_model::text::format(shape).size_pt * diagcraft_model::text::PT_TO_MM;
            texts.push(ThumbText { center: b.center(), size_mm, text: shape.text.trim().to_owned() });
        }
        let mut shape = shape.clone();
        shape.text.clear();
        let paths = shape.draw_paths();
        if shape.fills() && is_ink(shape.fill_color()) && !paths.fill.elements().is_empty() {
            grow(paths.fill.bounding_box());
            thumb.fills.extend(paths.fill);
        }
        if shape.line_pattern() != 0 && !paths.stroke.elements().is_empty() {
            grow(paths.stroke.bounding_box());
            thumb.strokes.extend(paths.stroke);
        }
    }
    if thumb.strokes.elements().is_empty() && thumb.fills.elements().is_empty() {
        thumb.texts = texts;
    }
    thumb.bounds = bounds?;
    (thumb.bounds.width() > 0.0 || thumb.bounds.height() > 0.0).then_some(thumb)
}

/// A master connector's thumbnail: its stored ends joined through its waypoints, dashed when its
/// line is, and its arrow heads: (strokes, solid fills). Open heads are outlines only.
fn connector_thumb(c: &diagcraft_model::Shape) -> (BezPath, BezPath) {
    use diagcraft_model::names;
    let mut route = vec![c.ends[0].point];
    route.extend(diagcraft_model::connector_waypoints(c));
    route.push(c.ends[1].point);
    let mut out = BezPath::new();
    let length: f64 = route.windows(2).map(|w| (w[1] - w[0]).hypot()).sum();
    // dashes sized to the thumbnail, not to the line weight
    let dash = if c.line_pattern() >= 2 { length / 16.0 } else { 0.0 };
    for w in route.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = (b - a).hypot();
        if dash <= 0.0 || len <= 0.0 {
            out.move_to(a);
            out.line_to(b);
            continue;
        }
        let mut t = 0.0;
        while t < len {
            out.move_to(a + (b - a) * (t / len));
            out.line_to(a + (b - a) * ((t + dash).min(len) / len));
            t += dash * 1.7;
        }
    }
    let n = route.len();
    let weight = (length / 40.0).max(0.2);
    let mut fills = BezPath::new();
    let heads = [(names::END_ARROW, route[n - 2], route[n - 1]), (names::BEGIN_ARROW, route[1], route[0])];
    for (cell, from, to) in heads {
        let style = c.number(cell).round() as i32;
        let (ink, paper) = (diagcraft_model::Color::BLACK, diagcraft_model::Color::WHITE);
        for prim in diagcraft_scene::style::arrow_head(style, from, to, ink, weight, paper) {
            match prim {
                diagcraft_scene::Prim::Stroke { path, .. } => out.extend(path),
                diagcraft_scene::Prim::Fill { path, color } if color == ink => fills.extend(path),
                diagcraft_scene::Prim::Fill { .. } | diagcraft_scene::Prim::Text(_) => {}
            }
        }
    }
    (out, fills)
}

/// Paints `thumb` fitted into `rect`.
fn paint_thumb(painter: &egui::Painter, rect: egui::Rect, thumb: &Thumb, ink: Color32) {
    let side = f64::from(rect.width().min(rect.height()));
    let room = side * (1.0 - 2.0 * THUMB_MARGIN);
    let b = thumb.bounds;
    let scale = room / b.width().max(b.height());
    let center = rect.center();
    let map = Affine::translate((f64::from(center.x), f64::from(center.y)))
        * Affine::scale(scale)
        * Affine::translate(-b.center().to_vec2());
    for ring in polylines(&(map * thumb.fills.clone()), 0.25) {
        if ring.len() >= 3 {
            painter.add(egui::Shape::mesh(craft::ui::primitives::fill_polygon(&ring, ink, 1.0)));
        }
    }
    let stroke = egui::Stroke::new(THUMB_LINE_PX, ink);
    for line in polylines(&(map * thumb.strokes.clone()), 0.25) {
        if line.len() >= 2 {
            painter.add(egui::Shape::line(line, stroke));
        }
    }
    for t in &thumb.texts {
        let at = map * t.center;
        let size = ((t.size_mm * scale) as f32).max(7.0);
        let font = egui::FontId::proportional(size);
        let pos = Pos2::new(at.x as f32, at.y as f32);
        let _ = painter.text(pos, egui::Align2::CENTER_CENTER, &t.text, font, ink);
    }
}

/// `path` flattened into polylines (closed ones repeat their first point).
fn polylines(path: &BezPath, tolerance: f64) -> Vec<Vec<Pos2>> {
    let mut out = Vec::new();
    let mut run: Vec<Pos2> = Vec::new();
    let pos = |p: diagcraft_model::kurbo::Point| Pos2::new(p.x as f32, p.y as f32);
    diagcraft_model::kurbo::flatten(path, tolerance, |el| match el {
        PathEl::MoveTo(p) => {
            if run.len() > 1 {
                out.push(std::mem::take(&mut run));
            }
            run.clear();
            run.push(pos(p));
        }
        PathEl::LineTo(p) => run.push(pos(p)),
        PathEl::ClosePath => {
            if let Some(first) = run.first().copied() {
                run.push(first);
            }
            if run.len() > 1 {
                out.push(std::mem::take(&mut run));
            }
            run.clear();
        }
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
    });
    if run.len() > 1 {
        out.push(run);
    }
    out
}
