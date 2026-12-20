//! The Inspector: the properties of the selection (one shape's size and position, the format of
//! one or several), or of the page when nothing is selected. Typed values are one undo step each; a
//! colour being picked shows live and lands as one step.

use crate::colorwell::hex;
use crate::formatbar::style_name;
use crate::i18n::{tr, trf};
use craft::behavior::{EditEvent, IconId, Mixed};
use craft::ui::buttons::{IconButton, ToggleButton};
use craft::ui::choice::{Checkbox, Switch};
use craft::ui::contract::{
    Bind, Entry, GlyphLabel, LabelKind, LabelScheme, Props as _, Show as _, ShowContainer as _, SideLabel,
};
use craft::ui::form::{Field, FieldGroup, SliderField};
use craft::ui::layout_components::Row;
use craft::ui::patterns::panels::Inspector;
use craft::ui::pickers::Select;
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::{Label, LengthUnits, UnitKind};
use craft::ui::runtime::focus::FocusRequest;
use craft::ui::sections::Section;
use craft::ui::text::{NumberField, TextField};
use diagcraft_engine::Editor;
use diagcraft_library::Catalog;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::layer::layer_members;
use diagcraft_model::protection::Lock;
use diagcraft_model::{CellValue, Color, Layer, Page, Shape, ShapeId, Unit, names};
use diagcraft_scene::style::{ARROW_STYLES, LINE_PATTERNS};
use egui::Ui;

/// The room kept clear at the Inspector's left and right edges, points.
pub const PADDING: f32 = 8.0;

/// What the Inspector's controls asked for this pass, applied after it is shown.
enum Action {
    Box { pin: Point, size: Size, angle: f64 },
    Cell { label: &'static str, name: &'static str, value: CellValue },
    PreviewCell { name: &'static str, value: CellValue },
    Commit(&'static str),
    Cancel,
    RenamePage(String),
    Data { id: ShapeId, name: String, value: CellValue },
    RemoveData { id: ShapeId, name: String },
    OpenLink(String),
    RemoveLinks(ShapeId),
    AddLayer(String),
    SetLayer(usize, Layer),
    RemoveLayer(usize),
    AssignLayer(Option<usize>),
    Protect(Lock, bool),
}

fn millimetres() -> LengthUnits {
    LengthUnits::new(UnitKind::Millimetres, UnitKind::Millimetres, 96.0)
}

/// Lengths in a page's drawing units: the unit kind, and drawing units per paper millimetre.
#[derive(Clone, Copy)]
struct Drawn {
    kind: UnitKind,
    per_mm: f64,
}

impl Drawn {
    fn of(page: &Page) -> Self {
        let kind = match page.units {
            Unit::Millimetre => UnitKind::Millimetres,
            Unit::Centimetre => UnitKind::Centimetres,
            Unit::Metre => UnitKind::Metres,
            Unit::Inch => UnitKind::Inches,
            Unit::Foot => UnitKind::Feet,
        };
        Drawn { kind, per_mm: page.to_drawing(1.0) }
    }
}

/// A labelled row holding a number field: `glyph` is a short label drawn beside the field (its name
/// otherwise); `units` makes it a length in those units. The value typed this pass.
fn field(ui: &mut Ui, name: &str, glyph: Option<&str>, value: f64, units: Option<LengthUnits>) -> Option<f64> {
    let side = match glyph {
        Some(g) => SideLabel::new().kind(LabelKind::Glyph(GlyphLabel::caption(Label::from(g.to_owned())))).scrub(true),
        None => SideLabel::new().scrub(true),
    };
    // The body may run more than once in a pass and only the run that reads the input reports the
    // commit, so it is kept from whichever run has it.
    let mut typed = None;
    let _ = Field::new(Label::from(name.to_owned())).side(side).show(ui, |ui, _| {
        let label = Label::from(name.to_owned());
        let number = match units {
            Some(units) => NumberField::length(label, Bind::given(Some(value)), units),
            None => NumberField::new(label, Bind::given(Some(value))),
        };
        if let Some(v) = number.scrub_by_label().show(ui).edit.events.committed().copied().flatten() {
            typed = Some(v);
        }
    });
    typed
}

/// A length field (mm) labelled `name`; the value typed this pass.
fn length(ui: &mut Ui, name: &str, value: f64) -> Option<f64> {
    field(ui, name, None, value, Some(millimetres()))
}

/// A number field labelled `name`; the value typed this pass.
fn number(ui: &mut Ui, name: &str, value: f64) -> Option<f64> {
    field(ui, name, None, value, None)
}

/// Two glyph-labelled length fields sharing a row, as X and Y.
fn pair(ui: &mut Ui, drawn: Drawn, a: (&str, &str, f64), b: (&str, &str, f64)) -> [Option<f64>; 2] {
    let mut out = [None, None];
    let units = LengthUnits::new(drawn.kind, drawn.kind, 96.0);
    let shown = |mm: f64| mm * drawn.per_mm;
    let typed = |v: Option<f64>| v.filter(|_| drawn.per_mm > 0.0).map(|v| v / drawn.per_mm);
    let _ = Row::new().fill_width().show(ui, |ui, _| {
        out[0] = out[0].or(typed(field(ui, a.0, Some(a.1), shown(a.2), Some(units))));
        out[1] = out[1].or(typed(field(ui, b.0, Some(b.1), shown(b.2), Some(units))));
    });
    out
}

/// A group of labelled fields named `title`, its labels in the Inspector's scheme.
fn group(ui: &mut Ui, title: &str, mut body: impl FnMut(&mut Ui)) {
    let _ = FieldGroup::new(Label::from(title.to_owned())).labels(LabelScheme::Inspector).show(ui, |ui, _| body(ui));
}

/// A colour well titled `title` over cell `name`: the picker's drags preview, its commits land as
/// `label`.
fn color(
    ui: &mut Ui,
    (title, label): (&'static str, &'static str),
    name: &'static str,
    now: Color,
    actions: &mut Vec<Action>,
) {
    for event in &crate::colorwell::show(ui, title, now, true) {
        match event {
            EditEvent::Update { value, .. } => actions.push(Action::PreviewCell { name, value: hex(value.color) }),
            EditEvent::Commit { after, .. } => {
                actions.push(Action::PreviewCell { name, value: hex(after.color) });
                actions.push(Action::Commit(label));
            }
            EditEvent::Set { after, .. } => actions.push(Action::Cell { label, name, value: hex(after.color) }),
            EditEvent::Cancel { .. } => actions.push(Action::Cancel),
            _ => {}
        }
    }
}

/// A labelled row holding whatever `body` shows.
fn labelled(ui: &mut Ui, name: &str, mut body: impl FnMut(&mut Ui)) {
    let _ = Field::new(Label::from(name.to_owned())).show(ui, |ui, _| body(ui));
}

/// A labelled drop-down over `entries` showing `now`; the entry picked this pass.
fn pick(ui: &mut Ui, name: &str, now: i32, entries: &[Entry<i32>]) -> Option<i32> {
    let mut picked = None;
    labelled(ui, name, |ui| {
        let out = Select::new(Label::from(name.to_owned()), Bind::given(now), entries).show(ui);
        picked = picked.or(out.events.committed().copied());
    });
    picked
}

/// The format rows of one or several shapes, read from `first`.
fn format_rows(ui: &mut Ui, first: &diagcraft_model::Shape, actions: &mut Vec<Action>) {
    let (fill, line, text) = (first.fill_color(), first.line_color(), first.text_color());
    let (weight, size) = (first.line_weight(), first.char_size());
    // Open lines and connectors have nothing to fill.
    if !first.takes_arrows() {
        let _ = Section::fixed(tr("Fill")).show(ui, |ui, _| {
            group(ui, tr("Fill"), |ui| {
                labelled(ui, tr("Show"), |ui| {
                    let out = Switch::new(Bind::given(first.fills())).show(ui);
                    if let Some(on) = out.events.committed() {
                        let value = CellValue::from(if *on { 1.0 } else { 0.0 });
                        actions.push(Action::Cell { label: "Fill", name: names::FILL_PATTERN, value });
                    }
                });
                if first.fills() {
                    pattern_rows(ui, first, actions);
                }
                labelled(ui, tr("Colour"), |ui| {
                    color(ui, (tr("Fill Color"), "Fill Color"), names::FILL_FOREGND, fill, actions)
                });
                if first.fill_hatch().is_some() {
                    let back = first.color_or(names::FILL_BKGND, Color::WHITE);
                    labelled(ui, tr("Background"), |ui| {
                        color(
                            ui,
                            (tr("Pattern Background Color"), "Pattern Background Color"),
                            names::FILL_BKGND,
                            back,
                            actions,
                        )
                    });
                }
                transparency(ui, first, ("Fill Transparency", names::FILL_TRANS), actions);
                gradient_rows(ui, first, actions);
            });
        });
        shadow_rows(ui, first, actions);
    }
    let _ = Section::fixed(tr("Line")).show(ui, |ui, _| {
        group(ui, tr("Line"), |ui| {
            let patterns: Vec<_> = LINE_PATTERNS.iter().map(|p| Entry::new(p.index, style_name(p.name))).collect();
            if let Some(index) = pick(ui, tr("Pattern"), first.line_pattern(), &patterns) {
                actions.push(Action::Cell { label: "Line Pattern", name: names::LINE_PATTERN, value: index.into() });
            }
            labelled(ui, tr("Colour"), |ui| {
                color(ui, (tr("Line Color"), "Line Color"), names::LINE_COLOR, line, actions)
            });
            if let Some(w) = length(ui, tr("Weight"), weight) {
                actions.push(Action::Cell { label: "Line Weight", name: names::LINE_WEIGHT, value: w.max(0.0).into() });
            }
            transparency(ui, first, ("Line Transparency", names::LINE_TRANS), actions);
            if first.takes_arrows() {
                let arrows: Vec<_> = ARROW_STYLES.iter().map(|a| Entry::new(a.index, style_name(a.name))).collect();
                let at = |name| first.number_or(name, 0.0) as i32;
                for (label, field, name) in
                    [("Begin Arrow", tr("Begin"), names::BEGIN_ARROW), ("End Arrow", tr("End"), names::END_ARROW)]
                {
                    if let Some(index) = pick(ui, field, at(name), &arrows) {
                        actions.push(Action::Cell { label, name, value: index.into() });
                    }
                }
            }
        });
    });
    let _ = Section::fixed(tr("Text")).show(ui, |ui, _| {
        group(ui, tr("Text"), |ui| {
            labelled(ui, tr("Colour"), |ui| {
                color(ui, (tr("Text Color"), "Text Color"), names::CHAR_COLOR, text, actions)
            });
            if let Some(pt) = number(ui, tr("Size (pt)"), size) {
                actions.push(Action::Cell {
                    label: "Font Size",
                    name: names::CHAR_SIZE,
                    value: pt.clamp(1.0, 400.0).into(),
                });
            }
        });
    });
}

/// A transparency slider in percent, 0 to 100, over the 0 to 1 cell `name`: a drag previews, its
/// release lands as `label`.
fn transparency(ui: &mut Ui, first: &Shape, (label, name): (&'static str, &'static str), actions: &mut Vec<Action>) {
    let stored = first.number_or(name, 0.0) * 100.0;
    // The value the slider last emitted while the cell still holds it: the cell's float, a hair
    // off, would read to the slider as a change under its drag and end it.
    let key = egui::Id::NULL.with(("transparency", name));
    let mine: Option<f64> = ui.data(|d| d.get_temp(key));
    let now = mine.filter(|m| (m - stored).abs() < 1e-6).unwrap_or(stored);
    let cell = |percent: f64| CellValue::from(percent.clamp(0.0, 100.0) / 100.0);
    let out = SliderField::new(tr("Transparency (%)"), Bind::given(now), 0.0..=100.0).step(1.0).show(ui);
    for event in out.edit.events.iter() {
        let last = match event {
            EditEvent::Update { value, .. } => {
                actions.push(Action::PreviewCell { name, value: cell(*value) });
                Some(*value)
            }
            EditEvent::Commit { after, .. } => {
                actions.push(Action::PreviewCell { name, value: cell(*after) });
                actions.push(Action::Commit(label));
                Some(*after)
            }
            EditEvent::Set { after, .. } => {
                actions.push(Action::Cell { label, name, value: cell(*after) });
                Some(*after)
            }
            EditEvent::Cancel { .. } => {
                actions.push(Action::Cancel);
                None
            }
            _ => None,
        };
        if let Some(last) = last {
            ui.data_mut(|d| d.insert_temp(key, last.clamp(0.0, 100.0)));
        }
    }
}

/// The fill's pattern: solid, or lines, grids and dots over a background colour.
fn pattern_rows(ui: &mut Ui, first: &Shape, actions: &mut Vec<Action>) {
    let now = first.fill_pattern();
    let mut entries = vec![Entry::new(1, tr("Solid").to_owned())];
    entries.extend(diagcraft_model::patterns::FILL_PATTERNS.iter().map(|p| Entry::new(p.index, tr(p.name).to_owned())));
    if diagcraft_model::patterns::legacy_gradient(now).is_some() {
        entries.push(Entry::new(now, tr("Imported Gradient").to_owned()));
    }
    if let Some(index) = pick(ui, tr("Pattern"), now, &entries) {
        actions.push(Action::Cell { label: "Fill Pattern", name: names::FILL_PATTERN, value: index.into() });
    }
}

/// The gradient of the fill: on or off, then its end colour, its style and (linear) its angle.
fn gradient_rows(ui: &mut Ui, first: &Shape, actions: &mut Vec<Action>) {
    let gradient = first.fill_gradient();
    labelled(ui, tr("Gradient"), |ui| {
        let out = Switch::new(Bind::given(gradient.is_some())).show(ui);
        if let Some(on) = out.events.committed() {
            let value = CellValue::from(if *on { 1.0 } else { 0.0 });
            actions.push(Action::Cell { label: "Gradient", name: names::FILL_GRADIENT, value });
        }
    });
    let Some(g) = gradient else { return };
    let end = first.color_or(names::FILL_BKGND, Color::WHITE);
    labelled(ui, tr("End Colour"), |ui| {
        color(ui, (tr("Gradient End Color"), "Gradient End Color"), names::FILL_BKGND, end, actions)
    });
    let styles = [Entry::new(0, tr("Linear").to_owned()), Entry::new(1, tr("Radial").to_owned())];
    if let Some(style) = pick(ui, tr("Style"), i32::from(g.radial), &styles) {
        actions.push(Action::Cell { label: "Gradient Style", name: names::FILL_GRADIENT_DIR, value: style.into() });
    }
    if !g.radial
        && let Some(angle) = number(ui, tr("Angle (°)"), g.angle_deg)
    {
        let angle = angle.rem_euclid(360.0);
        actions.push(Action::Cell { label: "Gradient Angle", name: names::FILL_GRADIENT_ANGLE, value: angle.into() });
    }
}

/// The drop shadow: on or off, its colour and transparency.
fn shadow_rows(ui: &mut Ui, first: &Shape, actions: &mut Vec<Action>) {
    let shadow = first.shadow();
    let _ = Section::fixed(tr("Shadow")).show(ui, |ui, _| {
        group(ui, tr("Shadow"), |ui| {
            labelled(ui, tr("Show"), |ui| {
                let out = Switch::new(Bind::given(shadow.is_some())).show(ui);
                if let Some(on) = out.events.committed() {
                    let value = CellValue::from(if *on { 1.0 } else { 0.0 });
                    actions.push(Action::Cell { label: "Shadow", name: names::SHADOW_PATTERN, value });
                }
            });
            if shadow.is_some() {
                let now = first.value(names::SHADOW_COLOR).and_then(|v| Color::parse(&v.to_text()));
                let now = now.unwrap_or(Color::rgb(128, 128, 128));
                labelled(ui, tr("Colour"), |ui| {
                    color(ui, (tr("Shadow Color"), "Shadow Color"), names::SHADOW_COLOR, now, actions)
                });
                transparency(ui, first, ("Shadow Transparency", names::SHADOW_TRANS), actions);
            }
        });
    });
}

/// The prefix of shape data cells.
const DATA: &str = "Prop.";

/// The shown name of shape data field `key` (`Prop.<key>`).
fn data_name(key: &str) -> String {
    match key {
        "RefDes" => tr("Reference").to_owned(),
        "Value" => tr("Value").to_owned(),
        _ => key.to_owned(),
    }
}

/// The shape data of `s` (its `Prop.*` cells), designator and value first, each a text field
/// with a button that removes it, then a field that adds one by its name.
fn data_rows(ui: &mut Ui, s: &Shape, actions: &mut Vec<Action>) {
    let mut keys: Vec<&str> = s.cells.keys().filter_map(|k| k.strip_prefix(DATA)).collect();
    let rank = |k: &str| match k {
        "RefDes" => 0,
        "Value" => 1,
        _ => 2,
    };
    keys.sort_by_key(|k| rank(k));
    let _ = Section::fixed(tr("Shape Data")).show(ui, |ui, _| {
        group(ui, tr("Shape Data"), |ui| {
            for key in &keys {
                let name = format!("{DATA}{key}");
                let now = s.text_value(&name);
                let label = data_name(key);
                labelled(ui, &label, |ui| {
                    let _ = Row::new().show(ui, |ui, _| {
                        let out =
                            TextField::new(Label::from(label.clone()), Bind::given(now.clone())).submits().show(ui);
                        if let Some(new) = out.events.committed().filter(|n| **n != now) {
                            // a number stays a number when what is typed reads as one
                            let value = match (s.value(&name), new.trim().parse::<f64>()) {
                                (Some(CellValue::Number(_)), Ok(n)) => CellValue::from(n),
                                _ => CellValue::from(new.clone()),
                            };
                            actions.push(Action::Data { id: s.id, name: name.clone(), value });
                        }
                        let remove = trf("Remove {field}", &[("field", &label)]);
                        if IconButton::new(IconSpec::svg(IconId::new("trash"))).label(remove).show(ui).clicked() {
                            actions.push(Action::RemoveData { id: s.id, name: name.clone() });
                        }
                    });
                });
            }
            labelled(ui, tr("New field"), |ui| {
                let out = TextField::new(tr("New field"), Bind::given(String::new()))
                    .placeholder(tr("Name, then Enter"))
                    .submits()
                    .show(ui);
                if let Some(key) = out.events.committed().map(|n| field_key(n)).filter(|k| !k.is_empty()) {
                    let name = format!("{DATA}{key}");
                    if s.value(&name).is_none() {
                        actions.push(Action::Data { id: s.id, name, value: CellValue::from(String::new()) });
                    }
                }
            });
        });
    });
}

/// The first hyperlink of `s`: its row key (`Hyperlink.<row>.Address`), address and description.
pub fn hyperlink(s: &Shape) -> Option<(String, String, String)> {
    let row = s.cells.keys().find_map(|k| k.strip_prefix("Hyperlink.")?.strip_suffix(".Address"))?.to_owned();
    let address = s.text_value(&format!("Hyperlink.{row}.Address"));
    let description = s.text_value(&format!("Hyperlink.{row}.Description"));
    Some((row, address, description))
}

/// The shape's hyperlink: its address and description, a button that opens it and one that
/// removes it. Typing an address on a shape without one adds it.
fn link_rows(ui: &mut Ui, s: &Shape, actions: &mut Vec<Action>) {
    let (row, address, description) = hyperlink(s).unwrap_or_else(|| ("Row_1".into(), String::new(), String::new()));
    let _ = Section::fixed(tr("Hyperlink")).show(ui, |ui, _| {
        group(ui, tr("Hyperlink"), |ui| {
            labelled(ui, tr("Address"), |ui| {
                let _ = Row::new().show(ui, |ui, _| {
                    let out = TextField::new(tr("Address"), Bind::given(address.clone()))
                        .placeholder(tr("https://… or a file"))
                        .submits()
                        .show(ui);
                    if let Some(new) = out.events.committed().map(|n| n.trim().to_owned()).filter(|n| *n != address) {
                        let name = format!("Hyperlink.{row}.Address");
                        actions.push(Action::Data { id: s.id, name, value: CellValue::from(new) });
                    }
                    if !address.is_empty() {
                        let open = IconButton::new(IconSpec::svg(IconId::new("open"))).label(tr("Open Hyperlink"));
                        if open.show(ui).clicked() {
                            actions.push(Action::OpenLink(address.clone()));
                        }
                        let remove = IconButton::new(IconSpec::svg(IconId::new("trash"))).label(tr("Remove Hyperlink"));
                        if remove.show(ui).clicked() {
                            actions.push(Action::RemoveLinks(s.id));
                        }
                    }
                });
            });
            if !address.is_empty() {
                labelled(ui, tr("Description"), |ui| {
                    let out = TextField::new(tr("Description"), Bind::given(description.clone())).submits().show(ui);
                    if let Some(new) = out.events.committed().filter(|n| **n != description) {
                        let name = format!("Hyperlink.{row}.Description");
                        actions.push(Action::Data { id: s.id, name, value: CellValue::from(new.clone()) });
                    }
                });
            }
        });
    });
}

/// The page's layers, one row each: the name, then toggles to show, print and lock the layer's
/// shapes, and a button that removes the layer (its shapes stay). *New layer* adds one.
fn layer_list(ui: &mut Ui, layers: &[Layer], actions: &mut Vec<Action>) {
    let _ = Section::fixed(tr("Layers")).show(ui, |ui, _| {
        for (i, layer) in layers.iter().enumerate() {
            let _ = Row::new().id_salt(("layer", i)).show(ui, |ui, _| {
                let out = TextField::new(tr("Layer name"), Bind::given(layer.name.clone())).submits().show(ui);
                if let Some(name) = out.events.committed().map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()) {
                    actions.push(Action::SetLayer(i, Layer { name, ..layer.clone() }));
                }
                let flags = [
                    (tr("Visible"), "eye", layer.visible),
                    (tr("Print"), "file", layer.print),
                    (tr("Lock"), "lock", layer.lock),
                ];
                for (k, (label, icon, on)) in flags.into_iter().enumerate() {
                    let out = ToggleButton::new(label, Bind::given(on)).icon(IconId::new(icon)).icon_only().show(ui);
                    if let Some(now) = out.edit.events.committed().copied() {
                        let mut changed = layer.clone();
                        *[&mut changed.visible, &mut changed.print, &mut changed.lock][k] = now;
                        actions.push(Action::SetLayer(i, changed));
                    }
                }
                let remove = trf("Remove {field}", &[("field", &layer.name)]);
                if IconButton::new(IconSpec::svg(IconId::new("trash"))).label(remove).show(ui).clicked() {
                    actions.push(Action::RemoveLayer(i));
                }
            });
        }
        let out = TextField::new(tr("New layer"), Bind::given(String::new()))
            .placeholder(tr("New layer name, then Enter"))
            .submits()
            .show(ui);
        if let Some(name) = out.events.committed().map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()) {
            actions.push(Action::AddLayer(name));
        }
    });
}

/// The layer of the selected shapes (the first one's first layer), to put them on another.
fn layer_pick(ui: &mut Ui, layers: &[Layer], shapes: &[&Shape], actions: &mut Vec<Action>) {
    if layers.is_empty() {
        return;
    }
    let now = shapes.first().and_then(|s| layer_members(s).first().copied()).map_or(-1, |i| i as i32);
    let mut entries = vec![Entry::new(-1, tr("None"))];
    entries.extend(layers.iter().enumerate().map(|(i, l)| Entry::new(i as i32, l.name.clone())));
    let _ = Section::fixed(tr("Layer")).show(ui, |ui, _| {
        group(ui, tr("Layer"), |ui| {
            if let Some(picked) = pick(ui, tr("Layer"), now, &entries) {
                actions.push(Action::AssignLayer(usize::try_from(picked).ok()));
            }
        });
    });
}

/// The shown name of a protection lock.
fn lock_name(lock: Lock) -> &'static str {
    match lock {
        Lock::Width => tr("Width"),
        Lock::Height => tr("Height"),
        Lock::Aspect => tr("Aspect ratio"),
        Lock::MoveX => tr("X position"),
        Lock::MoveY => tr("Y position"),
        Lock::Rotate => tr("Rotation and flips"),
        Lock::TextEdit => tr("Text"),
        Lock::Format => tr("Format"),
        Lock::Select => tr("Selection"),
        Lock::Delete => tr("Deletion"),
    }
}

/// The protection of the selected shapes: a check box per lock, a dash where they differ. Each
/// change is one undo step.
fn protection_rows(ui: &mut Ui, editor: &Editor, actions: &mut Vec<Action>) {
    let _ = Section::fixed(tr("Protection")).show(ui, |ui, _| {
        group(ui, tr("Protect from changes to"), |ui| {
            for lock in Lock::ALL {
                let now = editor.selection_lock(lock).map_or(Mixed::Mixed, Mixed::Same);
                let out = Checkbox::new(Bind::given(now)).label(lock_name(lock)).show(ui);
                if let Some(on) = out.events.committed() {
                    actions.push(Action::Protect(lock, *on));
                }
            }
        });
    });
}

/// The shape's comment, several lines: it shows as the shape's tip on the canvas, which marks
/// the shapes that have one.
fn comment_rows(ui: &mut Ui, s: &Shape, actions: &mut Vec<Action>) {
    let comment = s.text_value(names::COMMENT);
    let _ = Section::fixed(tr("Comment")).show(ui, |ui, _| {
        let out = TextField::new(tr("Comment"), Bind::given(comment.clone()))
            .placeholder(tr("Add a comment"))
            .lines(3)
            .show(ui);
        if let Some(new) = out.events.committed().map(|n| n.trim_end().to_owned()).filter(|n| *n != comment) {
            actions.push(if new.is_empty() {
                Action::RemoveData { id: s.id, name: names::COMMENT.into() }
            } else {
                Action::Data { id: s.id, name: names::COMMENT.into(), value: CellValue::from(new) }
            });
        }
    });
}

/// A typed field name as a cell name's key: letters, digits and underscores, spaces as underscores.
fn field_key(typed: &str) -> String {
    typed
        .trim()
        .chars()
        .filter_map(|c| if c.is_whitespace() { Some('_') } else { (c.is_alphanumeric() || c == '_').then_some(c) })
        .collect()
}

/// The shown name of a selected shape: its library symbol's name, else its kind's.
fn shape_name(s: &Shape, catalog: &Catalog) -> String {
    let symbol = s.text_value(diagcraft_library::cells::SYMBOL);
    match catalog.find(&symbol) {
        Some(found) if !symbol.is_empty() => found.name.clone(),
        _ if diagcraft_scene::picture::has_picture(s) => tr("Picture").to_owned(),
        _ if diagcraft_engine::containers::is_container(s) => tr("Container").to_owned(),
        _ if s.has_cell(diagcraft_engine::containers::CALLOUT_OF) => tr("Callout").to_owned(),
        _ => kind_name(s.kind).to_owned(),
    }
}

/// The shown name of a shape kind.
fn kind_name(kind: diagcraft_model::ShapeKind) -> &'static str {
    use diagcraft_model::ShapeKind;
    match kind {
        ShapeKind::Rectangle => tr("Rectangle"),
        ShapeKind::Ellipse => tr("Ellipse"),
        ShapeKind::Diamond => tr("Diamond"),
        ShapeKind::Text => tr("Text"),
        ShapeKind::Connector => tr("Connector"),
        ShapeKind::Path => tr("Path"),
        ShapeKind::Waveform => tr("Waveform"),
        ShapeKind::Group => tr("Group"),
    }
}

/// Shows the Inspector of the editor's selection or page.
/// `rename` puts the focus in the page's Name field (with nothing selected), once.
pub fn show(ui: &mut Ui, editor: &mut Editor, catalog: &Catalog, rename: &mut bool) {
    let room = ui.max_rect();
    let _ = ui.scope_builder(egui::UiBuilder::new().max_rect(room.shrink2(egui::vec2(PADDING, 0.0))), |ui| {
        panel(ui, editor, catalog, rename);
    });
}

fn panel(ui: &mut Ui, editor: &mut Editor, catalog: &Catalog, rename: &mut bool) {
    let mut actions = Vec::new();
    let selection = editor.selection();
    let Some(page) = editor.page() else { return };
    let shapes: Vec<_> = selection.iter().filter_map(|id| page.shape(*id)).collect();
    let inspector = Inspector::new(tr("Properties"));
    let _ = match shapes.as_slice() {
        [] => {
            let name = page.name.clone();
            inspector.target(("page", editor.page_index())).header(name.clone()).kind(tr("Page")).show(ui, |ui, _| {
                let _ = Section::fixed(tr("Page")).show(ui, |ui, _| {
                    group(ui, tr("Page"), |ui| {
                        labelled(ui, tr("Name"), |ui| {
                            let mut field = TextField::new(tr("Name"), Bind::given(name.clone())).submits();
                            // after the click that asked for it, which focuses what it clicked
                            let clicking = ui.input(|i| i.pointer.any_pressed() || i.pointer.any_released());
                            if *rename && clicking {
                                ui.ctx().request_repaint();
                            } else if std::mem::take(rename) {
                                field = field.request_focus(FocusRequest::Take).select_all(true);
                            }
                            let out = field.show(ui);
                            if let Some(new) = out.events.committed().filter(|n| !n.trim().is_empty()) {
                                actions.push(Action::RenamePage(new.trim().to_owned()));
                            }
                        });
                    });
                });
                layer_list(ui, &page.layers, &mut actions);
            })
        }
        [s] => {
            let (pin, size, angle) = (s.pin(), s.size(), s.angle());
            let connector = s.is_connector();
            inspector
                .target(("shape", s.id))
                .header(shape_name(s, catalog))
                .icon(IconSpec::svg(IconId::new("settings")))
                .show(ui, |ui, _| {
                    if !connector {
                        let _ = Section::fixed(tr("Size & Position")).show(ui, |ui, _| {
                            let mut typed = [None; 5];
                            group(ui, tr("Size & Position"), |ui| {
                                let drawn = Drawn::of(page);
                                let [x, y] = pair(ui, drawn, ("X", "X", pin.x), ("Y", "Y", pin.y));
                                let [w, h] = pair(
                                    ui,
                                    drawn,
                                    (tr("Width"), tr("W"), size.width),
                                    (tr("Height"), tr("H"), size.height),
                                );
                                let a = number(ui, tr("Angle (°)"), angle);
                                for (slot, v) in typed.iter_mut().zip([x, y, w, h, a]) {
                                    *slot = slot.or(v);
                                }
                            });
                            if typed.iter().any(Option::is_some) {
                                let [x, y, w, h, a] = typed;
                                actions.push(Action::Box {
                                    pin: Point::new(x.unwrap_or(pin.x), y.unwrap_or(pin.y)),
                                    size: Size::new(w.unwrap_or(size.width), h.unwrap_or(size.height)),
                                    angle: a.unwrap_or(angle),
                                });
                            }
                        });
                    }
                    layer_pick(ui, &page.layers, &shapes, &mut actions);
                    data_rows(ui, s, &mut actions);
                    link_rows(ui, s, &mut actions);
                    comment_rows(ui, s, &mut actions);
                    format_rows(ui, s, &mut actions);
                    protection_rows(ui, editor, &mut actions);
                })
        }
        [first, ..] => {
            let count = shapes.len();
            inspector.target("selection").header(trf("{count} shapes", &[("count", &count.to_string())])).show(
                ui,
                |ui, _| {
                    layer_pick(ui, &page.layers, &shapes, &mut actions);
                    format_rows(ui, first, &mut actions);
                    protection_rows(ui, editor, &mut actions);
                },
            )
        }
    };
    for action in actions {
        match action {
            Action::Box { pin, size, angle } => {
                editor.set_selection_box(pin, size, angle);
            }
            Action::Cell { label, name, value } => editor.set_cell(label, name, Some(value)),
            Action::PreviewCell { name, value } => editor.preview_cell(name, Some(value)),
            Action::Commit(label) => {
                editor.commit_preview(label);
            }
            Action::Cancel => editor.cancel_preview(),
            Action::Data { id, name, value } => {
                editor.set_shape_data(id, &name, value);
            }
            Action::RemoveData { id, name } => {
                editor.remove_shape_data(id, &name);
            }
            Action::OpenLink(address) => {
                if let Err(error) = craft::platform::open::open_external(&address) {
                    log::warn!("{address}: {error}");
                }
            }
            Action::RemoveLinks(id) => {
                editor.remove_hyperlinks(id);
            }
            Action::AddLayer(name) => {
                editor.add_layer(&name);
            }
            Action::SetLayer(index, layer) => {
                editor.set_layer(index, layer);
            }
            Action::RemoveLayer(index) => {
                editor.remove_layer(index);
            }
            Action::AssignLayer(layer) => {
                editor.assign_layer(&selection, layer);
            }
            Action::Protect(lock, on) => {
                editor.set_selection_lock(lock, on);
            }
            Action::RenamePage(name) => {
                let index = editor.page_index();
                editor.rename_page(index, &name);
            }
        }
    }
}
