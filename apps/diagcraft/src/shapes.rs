//! The Shapes panel: the symbol libraries of the catalog as a tree of libraries, their categories
//! and their symbols, or the ranked results of a search across them, each symbol with a thumbnail
//! built the first time it shows. A symbol is placed by dragging its row onto the canvas, by a
//! double click or Enter (in the middle of the view), or, when it is parametric, with Place with
//! Parameters from its context menu. Shapes saved from drawings go to My Shapes, where their
//! context menu renames and deletes them.

use crate::i18n::{tr, trf};
use craft::behavior::{DisplayOrder, ItemSource, SelectionChange};
use craft::ui::contract::{
    Bind, CollectionEvent, ListDrag, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing,
};
use craft::ui::list::{List, ListRow, OpenSet, ThumbSize};
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::patterns::form_dialogs::{DialogFields, FieldValue, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;
use craft::ui::sections::Panel;
use craft::ui::text::TextField;
use diagcraft_library::my_shapes::{self, MY_SHAPES};
use diagcraft_library::{Catalog, Style, Symbol, instantiate};
use diagcraft_model::kurbo::{Affine, BezPath, PathEl, Rect, Shape as _};
use egui::{Color32, Pos2, Ui};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

/// The payload of a symbol dragged out of the panel: the symbol's id.
#[derive(Clone, Debug)]
pub struct SymbolDrag(pub String);

/// The most search results listed.
const MAX_RESULTS: usize = 200;
/// The row key prefixes of a library, a category and a symbol.
const LIB: &str = "lib:";
const CAT: &str = "cat:";
const SYM: &str = "sym:";
/// Room kept round a thumbnail's drawing, as a share of the picture's side.
const THUMB_MARGIN: f64 = 0.1;
/// The width of a thumbnail's lines, points.
const THUMB_LINE_PX: f32 = 1.0;

/// What the panel asks the app to do.
pub enum ShapesAction {
    /// Place the symbol `id` with `params` (empty: its defaults) in the middle of the view.
    Place { id: String, params: Map<String, Value> },
    /// My Shapes changed on disk: reload the libraries, then show `reveal` and `status`.
    MyShapesChanged { status: String, reveal: Option<String> },
    /// Saving to My Shapes failed.
    Failed(String),
    /// Save the masters of library `library` (shown as `name`) as a VSDX stencil.
    SaveStencil { library: String, name: String },
}

/// A name asked for: for new shapes in My Shapes, or a new name for one of them.
enum Naming {
    Add(Vec<diagcraft_model::Shape>),
    Rename(String),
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

/// One row of the tree: a library, a category or a symbol.
struct Row {
    /// [`LIB`], [`CAT`] or [`SYM`] and the id.
    key: String,
    label: String,
    depth: usize,
    /// A library's or category's: whether it is open.
    group: Option<bool>,
}

impl Row {
    fn symbol(s: &Symbol, depth: usize) -> Row {
        Row { key: format!("{SYM}{}", s.id), label: s.name.clone(), depth, group: None }
    }
}

/// The shown rows as the tree's display order.
struct Rows<'a>(&'a [Row]);

impl DisplayOrder<String> for Rows<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> String {
        self.0.get(at).map(|r| r.key.clone()).unwrap_or_default()
    }

    fn index_of(&self, key: &String) -> Option<usize> {
        self.0.iter().position(|r| &r.key == key)
    }

    fn depth(&self, at: usize) -> usize {
        self.0.get(at).map_or(0, |r| r.depth)
    }

    fn has_children(&self, at: usize) -> bool {
        self.0.get(at).is_some_and(|r| r.group.is_some())
    }

    fn open(&self, at: usize) -> bool {
        self.0.get(at).and_then(|r| r.group).unwrap_or(false)
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.0.get(at).map(|r| Cow::Borrowed(r.label.as_str()))
    }
}

impl ItemSource<String> for Rows<'_> {}

/// The panel's state.
pub struct Shapes {
    pub catalog: Catalog,
    query: String,
    /// The open libraries and categories, by row key.
    open: OpenSet<String>,
    /// Thumbnails by symbol id; `None` when the symbol could not be drawn.
    thumbs: HashMap<String, Option<Arc<Thumb>>>,
    selected: Option<String>,
    /// The symbol whose context menu is offered.
    menu_for: Option<String>,
    /// The library whose context menu is offered (one of shapes, as My Shapes and stencils).
    lib_menu_for: Option<String>,
    /// Place with Parameters: the symbol and its parameter rows while the dialog is open.
    params: Option<(String, Vec<Param>)>,
    /// The name dialog of My Shapes, while it is open.
    naming: Option<(Naming, Vec<Param>)>,
    /// The document's symbol style: the thumbnails are drawn in it.
    pub style: Style,
}

impl Shapes {
    pub fn new(catalog: Catalog) -> Self {
        Shapes {
            catalog,
            query: String::new(),
            open: OpenSet::new(),
            thumbs: HashMap::new(),
            selected: None,
            menu_for: None,
            lib_menu_for: None,
            params: None,
            naming: None,
            style: Style::Iec,
        }
    }

    /// Asks a name for `shapes`, then saves them in My Shapes.
    pub fn ask_add(&mut self, shapes: Vec<diagcraft_model::Shape>) {
        // the shape's text names it, else a plain name
        let named = match shapes.iter().filter(|s| !s.is_connector() && s.parent_group_id().is_none()).count() {
            1 => shapes.iter().find_map(|s| s.text.lines().next().map(str::trim).filter(|t| !t.is_empty())),
            _ => None,
        };
        let name = named.map_or_else(|| tr("My shape").to_owned(), str::to_owned);
        self.naming = Some((Naming::Add(shapes), name_rows(&name)));
    }

    /// Opens My Shapes and its category and selects symbol `id`.
    pub fn reveal(&mut self, id: &str) {
        self.query.clear();
        if let Some(s) = self.catalog.find(id) {
            self.open.set(&format!("{LIB}{}", s.library), true);
            self.open.set(&format!("{CAT}{}/{}", s.library, s.category), true);
            self.selected = Some(id.to_owned());
        }
    }

    /// Forgets the thumbnails (after the catalog changed).
    pub fn reloaded(&mut self) {
        self.thumbs.clear();
        self.selected = None;
        self.menu_for = None;
        self.lib_menu_for = None;
    }

    /// The rows shown this pass: the libraries, their open categories and the symbols of the open
    /// ones; or, while a search is typed, its results.
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if !self.query.trim().is_empty() {
            for hit in self.catalog.search(&self.query, MAX_RESULTS) {
                rows.push(Row::symbol(hit.symbol, 0));
            }
            return rows;
        }
        for lib in self.catalog.libraries() {
            let key = format!("{LIB}{}", lib.id);
            let open = self.open.is_open(&key);
            let count: usize = lib.categories.iter().map(|c| c.symbol_ids.len()).sum();
            let mine = lib.id == MY_SHAPES;
            let name = if mine { tr("My Shapes") } else { lib.name.as_str() };
            rows.push(Row { key, label: format!("{name} ({count})"), depth: 0, group: Some(open) });
            if !open {
                continue;
            }
            for cat in &lib.categories {
                let symbols = self.catalog.symbols_in(&lib.id, &cat.id);
                let key = format!("{CAT}{}/{}", lib.id, cat.id);
                let open = self.open.is_open(&key);
                let name = if mine { tr("My Shapes") } else { cat.name.as_str() };
                let label = format!("{name} ({})", symbols.len());
                rows.push(Row { key, label, depth: 1, group: Some(open) });
                if open {
                    rows.extend(symbols.into_iter().map(|s| Row::symbol(s, 2)));
                }
            }
        }
        rows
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
        let _ = Panel::new(tr("Shapes")).sizing(Sizing::Fill).show(ui, |ui, _| {
            let _ = TextField::search(Label::from(tr("Search symbols")), Bind::bound(&mut self.query))
                .placeholder(tr("Search symbols"))
                .sizing(Sizing::FillWidth)
                .show(ui);
            action = self.panel(ui);
        });
        action
    }

    fn panel(&mut self, ui: &mut Ui) -> Option<ShapesAction> {
        let mut action = None;
        let rows = self.rows();
        let by_key: HashMap<&str, &Row> = rows.iter().map(|r| (r.key.as_str(), r)).collect();
        let ink = ui.visuals().text_color();
        let selection = self.selected.as_ref().map(|id| format!("{SYM}{id}")).map_or_else(
            || craft::behavior::Selection::new(Vec::new(), None, None),
            craft::behavior::Selection::single,
        );
        let list = List::<String>::new(tr("Symbols"))
            .tree(true)
            .select(SelectMode::Single)
            .type_ahead(true)
            .selection(Bind::given(selection))
            .empty(tr("No symbols"))
            .can_drag(|key: &String| key.starts_with(SYM))
            .drag_payload(|drag: &ListDrag<String>| drag.grabbed.strip_prefix(SYM).map(|id| SymbolDrag(id.to_owned())));
        let out = list.show_items(ui, &Rows(&rows), &mut |key, _| {
            let Some(row) = by_key.get(key.as_str()) else { return ListRow::spacer() };
            let item = ListRow::new(row.label.clone()).depth(row.depth);
            if let Some(open) = row.group {
                return item.group(open);
            }
            match key.strip_prefix(SYM).and_then(|id| self.thumb(id)) {
                Some(thumb) => {
                    item.thumb(ThumbSize::Medium, move |cx, rect| paint_thumb(&cx.painter, rect, &thumb, ink))
                }
                None => item,
            }
        });
        let groups: Vec<String> = rows.iter().filter(|r| r.group.is_some()).map(|r| r.key.clone()).collect();
        for event in out.events {
            match event {
                CollectionEvent::Open(change) => self.open.apply(&change.key, change.open, change.all, groups.iter()),
                CollectionEvent::Selection { change: SelectionChange::Set(keys), .. } => {
                    if let Some(id) = keys.last().and_then(|k| k.strip_prefix(SYM)) {
                        self.selected = Some(id.to_owned());
                    }
                }
                CollectionEvent::Selection { change: SelectionChange::Clear, .. } => self.selected = None,
                CollectionEvent::Activate(key) => {
                    if let Some(id) = key.strip_prefix(SYM) {
                        action = Some(ShapesAction::Place { id: id.to_owned(), params: Map::new() });
                    } else if let Some(row) = by_key.get(key.as_str()) {
                        // a library or category opens and closes from the keyboard and with a double click
                        self.open.set(&key, !row.group.unwrap_or(false));
                    }
                }
                CollectionEvent::ContextMenu(request) => {
                    self.menu_for = request.key.strip_prefix(SYM).map(str::to_owned);
                    self.lib_menu_for = request
                        .key
                        .strip_prefix(LIB)
                        .map(str::to_owned)
                        .filter(|id| self.catalog.symbols().iter().any(|s| s.library == *id && s.master.is_some()));
                }
                _ => {}
            }
        }
        if let Some(id) = self.menu_for.clone() {
            let symbol = self.catalog.find(&id);
            let parametric = symbol.is_some_and(Symbol::is_parametric);
            let mine = symbol.filter(|s| s.library == MY_SHAPES).map(|s| (s.local_id.clone(), s.name.clone()));
            Menu::context(tr("Symbol"), &out.response).show(ui, |ui, _| {
                if MenuItem::new(tr("Place")).show(ui).ran {
                    action = Some(ShapesAction::Place { id: id.clone(), params: Map::new() });
                }
                if MenuItem::new(tr("Place with Parameters…")).enabled(parametric).show(ui).ran {
                    self.params = self.catalog.find(&id).map(|s| (id.clone(), param_rows(s)));
                }
                if let Some((local, name)) = &mine {
                    craft::ui::display::Divider::horizontal().show(ui);
                    if MenuItem::new(tr("Rename…")).show(ui).ran {
                        self.naming = Some((Naming::Rename(local.clone()), name_rows(name)));
                    }
                    if MenuItem::new(tr("Delete from My Shapes")).show(ui).ran {
                        let status = trf("Deleted {name} from My Shapes", &[("name", name)]);
                        action = Some(on_disk(|root| my_shapes::remove(root, local).map(|()| None), status));
                    }
                }
            });
        }
        if let Some(library) = self.lib_menu_for.clone() {
            let name = if library == MY_SHAPES {
                tr("My Shapes").to_owned()
            } else {
                self.catalog.library(&library).map_or_else(String::new, |l| l.name.clone())
            };
            Menu::context(tr("Library"), &out.response).show(ui, |ui, _| {
                if MenuItem::new(tr("Save as Stencil…")).show(ui).ran {
                    action = Some(ShapesAction::SaveStencil { library: library.clone(), name: name.clone() });
                }
            });
        }
        if let Some(placed) = self.show_params(ui) {
            action = Some(placed);
        }
        if let Some(named) = self.show_naming(ui) {
            action = Some(named);
        }
        action
    }

    /// The name dialog of My Shapes, while it is open.
    fn show_naming(&mut self, ui: &mut Ui) -> Option<ShapesAction> {
        let (naming, rows) = self.naming.as_ref()?;
        let title = match naming {
            Naming::Add(_) => tr("Add to My Shapes"),
            Naming::Rename(_) => tr("Rename"),
        };
        let out = ParamDialog::new("my_shapes_name", title.to_owned(), rows.as_slice()).show(ui);
        let mut action = None;
        if let Some(result) = &out.result {
            let name = match result.fields.iter().find(|(key, _)| *key == "name") {
                Some((_, FieldValue::Text(t))) => t.trim().to_owned(),
                _ => String::new(),
            };
            action = Some(match naming {
                Naming::Add(shapes) => on_disk(
                    |root| my_shapes::add(root, &name, shapes).map(Some),
                    trf("Added {name} to My Shapes", &[("name", &name)]),
                ),
                Naming::Rename(local) => on_disk(
                    |root| my_shapes::rename(root, local, &name).map(|()| Some(format!("{MY_SHAPES}:{local}"))),
                    trf("Renamed to {name}", &[("name", &name)]),
                ),
            });
        }
        if out.closed.is_some() {
            self.naming = None;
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

/// The name row of the My Shapes dialog, holding `name`.
fn name_rows(name: &str) -> Vec<Param> {
    vec![Param::new("name", Label::from(tr("Name")), ParamKind::text(name.to_owned()))]
}

/// Runs `change` on the user library folder (it gives the symbol to show after it); what the app
/// is to do then, telling `status`.
fn on_disk(
    change: impl FnOnce(&std::path::Path) -> Result<Option<String>, diagcraft_library::Error>,
    status: String,
) -> ShapesAction {
    let Some(root) = Catalog::user_library_root() else {
        return ShapesAction::Failed(tr("No folder for user libraries").to_owned());
    };
    match change(&root) {
        Ok(reveal) => ShapesAction::MyShapesChanged { status, reveal },
        Err(error) => ShapesAction::Failed(error.to_string()),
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
                diagcraft_scene::Prim::Fill { .. }
                | diagcraft_scene::Prim::GradientFill { .. }
                | diagcraft_scene::Prim::Text(_)
                | diagcraft_scene::Prim::Image(_) => {}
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
