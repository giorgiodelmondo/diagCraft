//! Schematic mode in the app: the net model kept up to date with the document, the net highlight
//! and the junction dots over the canvas, the Schematic panel (nets and ERC), the status bar's net
//! line, and the schematic commands (annotate, ERC, clean up junctions, netlists and the BOM).
//! Ported from lDiagrams ui/CanvasSchematic.cpp, ui/SchematicPanel.cpp and ui/SchematicActions.cpp;
//! the logic is `diagcraft_schematic`'s.

use crate::i18n::{tr, trf};
use craft::behavior::kurbo::{Point, Rect};
use craft::behavior::{CanvasView, Selection, SelectionChange};
use craft::ui::buttons::Button;
use craft::ui::choice::Segmented;
use craft::ui::contract::{
    Bind, CollectionEvent, Entry, LeastWidth, Props as _, Show as _, ShowCollection as _, ShowContainer as _, Sizing,
    WordSetCx as _,
};
use craft::ui::layout_components::Stack;
use craft::ui::list::{Finding, Findings, FindingsList, FindingsSummary, FindingsWords, List, ListRow, Severity};
use diagcraft_engine::Editor;
use diagcraft_model::{Color, Document, Page, ShapeId};
use diagcraft_schematic::{
    AnnotateOptions, ErcIssue, Highlight, NetModel, annotate, bom_csv, cleanup_junctions, csv_netlist,
    duplicate_ref_des, kicad_netlist, spice_netlist, write_text_file,
};
use egui::{Stroke, Ui};
use std::borrow::Cow;
use std::path::Path;

/// The pointer catches a wire or a pin this close, device points.
const HIGHLIGHT_PX: f64 = 8.0;
/// The highlight's colour (a see-through blue), as the drawing's colours are given.
const HIGHLIGHT: Color = Color { r: 0x25, g: 0x63, b: 0xeb, a: 0x5a };
/// The edge of highlighted pins and ports.
const ACCENT: Color = Color::rgb(0x25, 0x63, 0xeb);
/// The width of the glow under a highlighted net's wires, points.
const GLOW_PX: f32 = 6.0;
/// The radius of a highlighted pin's dot, points.
const PIN_DOT_PX: f32 = 4.5;
/// The width of the ring around a highlighted pin or junction, points.
const PIN_RING_PX: f32 = 1.5;

/// A netlist format, or the BOM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetFormat {
    Kicad,
    Spice,
    Csv,
    Bom,
}

impl NetFormat {
    /// The save dialog's title, the file kind, the extension and the suffix after the drawing's name.
    pub fn file(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            NetFormat::Kicad => (tr("Export Netlist (KiCad)"), tr("KiCad netlist"), "net", ""),
            NetFormat::Spice => (tr("Export Netlist (SPICE)"), tr("SPICE netlist"), "cir", ""),
            NetFormat::Csv => (tr("Export Netlist (CSV)"), tr("CSV file"), "csv", "-netlist"),
            NetFormat::Bom => (tr("Export Bill of Materials"), tr("CSV file"), "csv", "-bom"),
        }
    }
}

/// What the Schematic panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Tab {
    #[default]
    Nets,
    Erc,
}

/// Schematic mode's state.
#[derive(Default)]
pub struct Schematic {
    pub nets: NetModel,
    /// The session generation the model was built for.
    synced: Option<u64>,
    /// The net or bus under the pointer.
    hover: Highlight,
    tab: Tab,
    /// The last ERC's findings; `None` before the first run.
    erc: Option<Vec<ErcIssue>>,
    erc_selected: Option<u64>,
    net_selected: Option<usize>,
}

impl Schematic {
    /// Brings the net model up to date with the editor's document.
    pub fn sync(&mut self, editor: &Editor) {
        let generation = editor.session.generation();
        if self.synced != Some(generation) {
            self.nets.update(editor.session.document());
            self.synced = Some(generation);
        }
    }

    /// Forgets everything (another document).
    pub fn reset(&mut self) {
        *self = Schematic::default();
    }

    /// The net or bus under the pointer at `point` (page mm), with `pixel` mm to a device point.
    pub fn hover_at(&mut self, editor: &Editor, point: Option<Point>, pixel: f64) {
        self.hover = match (point, editor.page()) {
            (Some(p), Some(page)) => {
                let routes = editor.routes();
                let route_of = |s: &diagcraft_model::Shape| routes(page, s);
                self.nets.highlight_at(editor.page_index(), page, p, HIGHLIGHT_PX * pixel, &route_of)
            }
            _ => Highlight::None,
        };
    }

    /// What to highlight: the net or bus under the pointer, else that of the one selected wire or
    /// net shape.
    fn highlight(&self, editor: &Editor) -> Highlight {
        if self.hover != Highlight::None {
            return self.hover;
        }
        match (editor.selection().as_slice(), editor.page()) {
            ([id], Some(page)) => {
                page.shape(*id).map_or(Highlight::None, |s| self.nets.highlight_of_selection(editor.page_index(), s))
            }
            _ => Highlight::None,
        }
    }

    /// The highlight and the junction dots over the shown page, as screen shapes.
    pub fn overlay(&self, view: &CanvasView, editor: &Editor, out: &mut Vec<egui::Shape>) {
        let Some(page) = editor.page() else { return };
        let index = editor.page_index();
        let items = self.nets.highlight_items(index, page, self.highlight(editor));
        let routes = editor.routes();
        let (highlight, accent) = (crate::canvas::color32(HIGHLIGHT), crate::canvas::color32(ACCENT));
        let wide = Stroke::new(GLOW_PX, highlight);
        for id in &items.wires {
            if let Some(s) = page.shape(*id) {
                let points: Vec<egui::Pos2> = routes(page, s).iter().map(|p| view.to_screen(*p)).collect();
                out.push(egui::Shape::line(points, wide));
            }
        }
        for (_, _, at) in &items.pins {
            out.push(egui::Shape::circle_filled(view.to_screen(*at), PIN_DOT_PX, highlight));
            out.push(egui::Shape::circle_stroke(view.to_screen(*at), PIN_DOT_PX, Stroke::new(PIN_RING_PX, accent)));
        }
        for id in &items.ports {
            if let Some(corners) = page.shape(*id).map(|s| box_corners(page, *id, s.local_rect())) {
                let points: Vec<egui::Pos2> = corners.iter().map(|p| view.to_screen(*p)).collect();
                out.push(egui::Shape::convex_polygon(points, highlight, Stroke::new(PIN_RING_PX, accent)));
            }
        }
        // junction dots: T-junctions only, never plain crossings
        let r = (0.45 * view.zoom).max(2.2) as f32;
        for d in self.nets.junction_dots(index) {
            out.push(egui::Shape::circle_filled(view.to_screen(d.pos), r, crate::canvas::color32(d.color)));
        }
    }

    /// The status bar's line about the one selected wire or net shape.
    pub fn status(&self, editor: &Editor) -> Option<String> {
        let selection = editor.selection();
        let ([id], Some(page)) = (selection.as_slice(), editor.page()) else { return None };
        let s = page.shape(*id)?;
        match self.nets.highlight_of_selection(editor.page_index(), s) {
            Highlight::Net(i) => {
                let n = self.nets.nets().get(i)?;
                let mut line = trf(
                    "Net {name}: {pins}, {wires}",
                    &[("name", &n.name), ("pins", &pins(n.pins.len())), ("wires", &wires(n.wires.len()))],
                );
                if !n.bus.is_empty() {
                    line.push_str(&trf(", bus {bus}", &[("bus", &n.bus)]));
                }
                Some(line)
            }
            Highlight::Bus(i) => {
                let b = self.nets.buses().get(i)?;
                let n = b.members.len();
                let members = count(n, tr("{n} member"), tr("{n} members"));
                Some(trf("Bus {name} ({members})", &[("name", &b.name), ("members", &members)]))
            }
            Highlight::None => None,
        }
    }

    /// Runs the electrical rules check and shows its findings.
    pub fn run_erc(&mut self, editor: &Editor) -> String {
        self.sync(editor);
        let issues = self.nets.erc(editor.session.document());
        let errors = issues.iter().filter(|i| i.severity == diagcraft_schematic::Severity::Error).count();
        let warnings = issues.len() - errors;
        self.erc = Some(issues);
        self.erc_selected = None;
        self.tab = Tab::Erc;
        if errors + warnings == 0 {
            tr("ERC: no problems found").to_owned()
        } else {
            let errors = count(errors, tr("{n} error"), tr("{n} errors"));
            let warnings = count(warnings, tr("{n} warning"), tr("{n} warnings"));
            trf("ERC: {errors}, {warnings}", &[("errors", &errors), ("warnings", &warnings)])
        }
    }

    /// The Schematic panel: the nets, or the ERC's findings. Activating a row selects its shapes.
    pub fn panel(&mut self, ui: &mut Ui, editor: &mut Editor) {
        self.sync(editor);
        let tabs = [Entry::new(Tab::Nets, tr("Nets")), Entry::new(Tab::Erc, tr("ERC"))];
        let mut pick = None;
        let tab = self.tab;
        let _ = Stack::new()
            .sizing(Sizing::RoleWidth(LeastWidth::DockColumn))
            .header(|ui, _| {
                pick = Segmented::new(tr("Schematic"), Bind::given(tab), &tabs).show(ui).value().copied();
            })
            .show(ui, |ui, _| match tab {
                Tab::Nets => self.nets_list(ui, editor),
                Tab::Erc => self.erc_list(ui, editor),
            });
        if let Some(tab) = pick {
            self.tab = tab;
        }
    }

    fn nets_list(&mut self, ui: &mut Ui, editor: &mut Editor) {
        let doc = editor.session.document();
        let nets = self.nets.nets();
        let names: Vec<String> = nets.iter().map(|n| n.name.clone()).collect();
        let details: Vec<String> = nets
            .iter()
            .map(|n| {
                let pins = n.pin_labels(doc);
                if pins.is_empty() { wires(n.wires.len()) } else { pins.join(", ") }
            })
            .collect();
        let mut selection = self.net_selected.map_or_else(Selection::default, Selection::single);
        let out = List::<usize>::new(tr("Nets"))
            .empty(tr("No nets"))
            .selection(Bind::bound(&mut selection))
            .show_items(ui, &Rows(&names), &mut |key, _| {
                ListRow::new(names[*key].clone()).detail(details[*key].clone())
            });
        let mut target = None;
        for event in out.events {
            match event {
                CollectionEvent::Selection { change: SelectionChange::Set(keys), .. } => {
                    self.net_selected = keys.last().copied();
                    target = self.net_selected;
                }
                CollectionEvent::Activate(key) => target = Some(key),
                _ => {}
            }
        }
        if let Some(net) = target.and_then(|i| self.nets.nets().get(i)) {
            let (page, ids) = net.select_target();
            show_shapes(editor, page, &ids);
        }
    }

    fn erc_list(&mut self, ui: &mut Ui, editor: &mut Editor) {
        if Button::command(crate::commands::DiagCommand::Erc).show(ui).clicked() {
            let _ = self.run_erc(editor);
        }
        let Some(issues) = &self.erc else { return };
        let findings: Vec<Finding> = issues
            .iter()
            .enumerate()
            .map(|(at, i)| {
                let severity = match i.severity {
                    diagcraft_schematic::Severity::Error => Severity::Error,
                    diagcraft_schematic::Severity::Warning => Severity::Warning,
                };
                let page = editor.session.document().pages.get(i.page).map_or_else(String::new, |p| p.name.clone());
                Finding::new(at as u64, severity, i.message.clone()).detail(page)
            })
            .collect();
        FindingsSummary::new(&findings).show(ui);
        let mut selection = self.erc_selected.map_or_else(Selection::default, Selection::single);
        let source = Findings::new(&findings);
        let out = FindingsList::new(tr("ERC findings")).selection(Bind::bound(&mut selection)).show_items(
            ui,
            &source,
            &mut |key, icx| findings[*key as usize].row(&icx.words::<FindingsWords>()),
        );
        let mut target = None;
        for event in out.events {
            match event {
                CollectionEvent::Selection { change: SelectionChange::Set(keys), .. } => {
                    self.erc_selected = keys.last().copied();
                    target = self.erc_selected;
                }
                CollectionEvent::Activate(key) => target = Some(key),
                _ => {}
            }
        }
        if let Some(issue) = target.and_then(|k| issues.get(k as usize)) {
            let (page, ids) = (issue.page, issue.shapes.clone());
            show_shapes(editor, page, &ids);
        }
    }
}

/// Shows page `page` and selects `ids` on it.
fn show_shapes(editor: &mut Editor, page: usize, ids: &[ShapeId]) {
    if editor.page_index() != page {
        editor.set_page(page);
    }
    editor.set_selection(ids);
}

/// The corners of shape `id`'s box `local` on the page.
fn box_corners(page: &Page, id: ShapeId, local: Rect) -> [Point; 4] {
    let to_page = page.shape(id).map_or(craft::behavior::kurbo::Affine::IDENTITY, |s| s.rotation());
    [(local.x0, local.y0), (local.x1, local.y0), (local.x1, local.y1), (local.x0, local.y1)]
        .map(|(x, y)| to_page * Point::new(x, y))
}

/// `n` filled into the template `one` (n = 1) or `many`.
fn count(n: usize, one: &'static str, many: &'static str) -> String {
    craft::i18n::fmt(if n == 1 { one } else { many }, &[("n", &n.to_string())])
}

/// `n pin(s)`.
fn pins(n: usize) -> String {
    count(n, tr("{n} pin"), tr("{n} pins"))
}

/// `n wire(s)`.
fn wires(n: usize) -> String {
    count(n, tr("{n} wire"), tr("{n} wires"))
}

/// The net names as the list's rows.
struct Rows<'a>(&'a [String]);

impl craft::behavior::DisplayOrder<usize> for Rows<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0.len()).then_some(*key)
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.0.get(at).map(|s| Cow::Borrowed(s.as_str()))
    }
}

impl craft::behavior::ItemSource<usize> for Rows<'_> {}

/// Annotate: designators for the components that have none (`keep_existing`) or for all. Returns
/// the status line.
pub fn annotate_document(editor: &mut Editor, keep_existing: bool) -> String {
    let label = if keep_existing { "Annotate" } else { "Annotate (Renumber All)" };
    let shown = if keep_existing { tr("Annotate") } else { tr("Annotate (Renumber All)") };
    let mut changed = 0;
    let mut probe = editor.session.document().clone();
    if annotate(&mut probe, AnnotateOptions { keep_existing }) > 0 {
        changed = editor.session.edit(label, |doc| annotate(doc, AnnotateOptions { keep_existing }));
    }
    let duplicates = duplicate_ref_des(editor.session.document());
    let designators = count(changed, tr("{n} designator changed"), tr("{n} designators changed"));
    let mut line = trf("{label}: {designators}", &[("label", shown), ("designators", &designators)]);
    if !duplicates.is_empty() {
        line.push_str(&trf("; duplicate designators: {list}", &[("list", &duplicates.join(", "))]));
    }
    line
}

/// Clean Up Junctions: removes the junctions that only join two wires or that no wire uses.
pub fn clean_up_junctions(editor: &mut Editor) -> String {
    let mut probe = editor.page().cloned();
    if !probe.as_mut().is_some_and(cleanup_junctions) {
        return tr("Clean Up Junctions: nothing to clean up").to_owned();
    }
    editor.edit_page("Clean Up Junctions", cleanup_junctions);
    tr("Clean Up Junctions: done").to_owned()
}

/// Writes the netlist or the BOM of `doc` to `path`.
pub fn export(doc: &Document, nets: &NetModel, format: NetFormat, path: &Path) -> std::io::Result<()> {
    let name = path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let text = match format {
        NetFormat::Kicad => kicad_netlist(doc, nets, &name),
        NetFormat::Spice => spice_netlist(doc, nets, &name),
        NetFormat::Csv => csv_netlist(doc, nets),
        NetFormat::Bom => bom_csv(doc),
    };
    write_text_file(path, &text)
}
