//! The format toolbar under the main one: font and size, bold, italic and underline, text colour,
//! text alignment and bullets, fill and line colour, line weight and pattern, and connector arrows.
//! It shows the first selected shape's format and applies to the whole selection, one undo step
//! per change (a colour being picked shows live).

use crate::commands::DiagCommand;
use crate::i18n::tr;
use craft::behavior::EditEvent;
use craft::color_ui::ui::{ColorPopover, PickedColor};
use craft::theme::Srgba;
use craft::ui::bars::{Bar, BarItem, BarItems, BarKind};
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Divider;
use craft::ui::pickers::Select;
use diagcraft_engine::Editor;
use diagcraft_model::text::{self, HAlign, VAlign};
use diagcraft_model::{CellValue, Color, Shape, names};
use diagcraft_scene::style::{ARROW_STYLES, LINE_PATTERNS};
use egui::Ui;

/// Font sizes offered, points.
const SIZES: [i32; 17] = [6, 7, 8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 72];
/// Line weights offered, hundredths of a millimetre.
const WEIGHTS: [i32; 9] = [10, 18, 25, 35, 50, 70, 100, 140, 200];
/// The font entry that removes `CharFont` (the application font).
const DEFAULT_FONT: &str = "";

/// What the bar's controls asked for this pass, applied after it is shown.
pub enum Action {
    Cell { label: &'static str, name: &'static str, value: Option<CellValue> },
    Preview { name: &'static str, value: CellValue },
    Commit(&'static str),
    Cancel,
}

/// The installed font families, read once.
pub struct Fonts {
    entries: Vec<Entry<String>>,
}

impl Default for Fonts {
    fn default() -> Self {
        let mut entries = vec![Entry::new(DEFAULT_FONT.to_owned(), tr("Default font"))];
        entries.extend(diagcraft_export::font_families().into_iter().map(|f| Entry::new(f.clone(), f)));
        Fonts { entries }
    }
}

impl Fonts {
    /// Names the application font in the interface's new language.
    pub fn language_changed(&mut self) {
        if let Some(first) = self.entries.first_mut() {
            *first = Entry::new(DEFAULT_FONT.to_owned(), tr("Default font"));
        }
    }
}

fn srgba(c: Color) -> Srgba {
    let f = |v: u8| f32::from(v) / 255.0;
    Srgba::new(f(c.r), f(c.g), f(c.b), f(c.a))
}

fn hex(c: Srgba) -> CellValue {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    CellValue::from(Color::rgb(b(c.r), b(c.g), b(c.b)).to_string())
}

/// A colour well titled `title` over cell `name`: drags preview, a commit lands as `label`.
fn color(
    ui: &mut Ui,
    (title, label): (&'static str, &'static str),
    name: &'static str,
    now: Color,
    on: bool,
    actions: &mut Vec<Action>,
) {
    let picked = Bind::given(PickedColor::rgb(srgba(now)));
    let out = ui.add_enabled_ui(on, |ui| ColorPopover::new(title, picked).show(ui)).inner;
    for event in out.events.iter() {
        match event {
            EditEvent::Update { value, .. } => actions.push(Action::Preview { name, value: hex(value.color) }),
            EditEvent::Commit { after, .. } => {
                actions.push(Action::Preview { name, value: hex(after.color) });
                actions.push(Action::Commit(label));
            }
            EditEvent::Set { after, .. } => {
                actions.push(Action::Cell { label, name, value: Some(hex(after.color)) });
            }
            EditEvent::Cancel { .. } => actions.push(Action::Cancel),
            _ => {}
        }
    }
}

/// A drop-down over `entries` showing `now`; the entry picked this pass.
fn pick<T: craft::behavior::Value>(
    ui: &mut Ui,
    label: &'static str,
    now: T,
    entries: &[Entry<T>],
    on: bool,
) -> Option<T> {
    Select::new(label, Bind::given(now), entries).enabled(on).show(ui).events.committed().cloned()
}

/// `entries` with `now` added in order when it is not among them.
fn with_current(values: &[i32], now: i32, label: impl Fn(i32) -> String) -> Vec<Entry<i32>> {
    let mut all: Vec<i32> = values.to_vec();
    if !all.contains(&now) {
        all.push(now);
        all.sort_unstable();
    }
    all.into_iter().map(|v| Entry::new(v, label(v))).collect()
}

/// Shows the bar and applies what it asked to the editor's selection.
pub fn show(ui: &mut Ui, editor: &mut Editor, fonts: &Fonts) {
    let first: Option<Shape> =
        editor.selection().first().and_then(|id| editor.page().and_then(|p| p.shape(*id))).cloned();
    let on = first.is_some();
    let shape = first.unwrap_or_else(|| Shape::new(diagcraft_model::ShapeKind::Rectangle));
    let mut actions = Vec::new();
    let _ = Bar::new(tr("Format"), BarKind::Tool).show(ui, |ui, _| controls(ui, &shape, on, fonts, &mut actions));
    apply(editor, actions);
}

/// Applies what the controls asked for to the editor's selection.
pub fn apply(editor: &mut Editor, actions: Vec<Action>) {
    for action in actions {
        match action {
            Action::Cell { label, name, value } => editor.set_cell(label, name, value),
            Action::Preview { name, value } => editor.preview_cell(name, Some(value)),
            Action::Commit(label) => {
                editor.commit_preview(label);
            }
            Action::Cancel => editor.cancel_preview(),
        }
    }
}

fn controls(ui: &mut Ui, shape: &Shape, on: bool, fonts: &Fonts, actions: &mut Vec<Action>) {
    font_controls(ui, shape, on, fonts, actions);
    Divider::vertical().show(ui);
    let align = [
        DiagCommand::TextLeft,
        DiagCommand::TextCenter,
        DiagCommand::TextRight,
        DiagCommand::TextJustify,
        DiagCommand::TextTop,
        DiagCommand::TextMiddle,
        DiagCommand::TextBottom,
        DiagCommand::Bullets,
    ];
    let items =
        align.into_iter().enumerate().map(|(n, c)| BarItem::new(c).section(u16::from(n >= 4) + u16::from(n >= 7)));
    let _ = BarItems::new(items.collect()).show(ui);
    Divider::vertical().show(ui);
    fill_control(ui, shape, on, actions);
    line_controls(ui, shape, on, actions);
    arrow_controls(ui, shape, on, actions);
}

/// Font and size, bold, italic and underline, text colour.
pub fn font_controls(ui: &mut Ui, shape: &Shape, on: bool, fonts: &Fonts, actions: &mut Vec<Action>) {
    font_pickers(ui, shape, on, fonts, actions);
    text_style_controls(ui, shape, on, actions);
}

/// The font and size drop-downs.
pub fn font_pickers(ui: &mut Ui, shape: &Shape, on: bool, fonts: &Fonts, actions: &mut Vec<Action>) {
    let format = text::format(shape);
    if let Some(family) = pick(ui, tr("Font"), format.family.clone(), &fonts.entries, on) {
        let value = (!family.is_empty()).then(|| CellValue::from(family));
        actions.push(Action::Cell { label: "Font", name: text::CHAR_FONT, value });
    }
    let size = format.size_pt.round() as i32;
    let sizes = with_current(&SIZES, size, |v| v.to_string());
    if let Some(pt) = pick(ui, tr("Font size (pt)"), size, &sizes, on) {
        actions.push(Action::Cell { label: "Font Size", name: names::CHAR_SIZE, value: Some(f64::from(pt).into()) });
    }
}

/// Bold, italic, underline and the text colour.
pub fn text_style_controls(ui: &mut Ui, shape: &Shape, on: bool, actions: &mut Vec<Action>) {
    let style = [DiagCommand::Bold, DiagCommand::Italic, DiagCommand::Underline];
    let _ = BarItems::new(style.into_iter().map(BarItem::new).collect()).show(ui);
    color(ui, (tr("Text Color"), "Text Color"), names::CHAR_COLOR, shape.text_color(), on, actions);
}

/// The fill colour (not for connectors).
pub fn fill_control(ui: &mut Ui, shape: &Shape, on: bool, actions: &mut Vec<Action>) {
    color(
        ui,
        (tr("Fill Color"), "Fill Color"),
        names::FILL_FOREGND,
        shape.fill_color(),
        on && !shape.takes_arrows(),
        actions,
    );
}

/// Line colour, weight and pattern.
pub fn line_controls(ui: &mut Ui, shape: &Shape, on: bool, actions: &mut Vec<Action>) {
    line_color_control(ui, shape, on, actions);
    line_shape_controls(ui, shape, on, actions);
}

/// The line colour.
pub fn line_color_control(ui: &mut Ui, shape: &Shape, on: bool, actions: &mut Vec<Action>) {
    color(ui, (tr("Line Color"), "Line Color"), names::LINE_COLOR, shape.line_color(), on, actions);
}

/// The line weight and pattern.
pub fn line_shape_controls(ui: &mut Ui, shape: &Shape, on: bool, actions: &mut Vec<Action>) {
    let weight = (shape.line_weight() * 100.0).round() as i32;
    let weights = with_current(&WEIGHTS, weight, |v| format!("{:.2} mm", f64::from(v) / 100.0));
    if let Some(w) = pick(ui, tr("Line weight"), weight, &weights, on) {
        let value = Some(CellValue::from(f64::from(w) / 100.0));
        actions.push(Action::Cell { label: "Line Weight", name: names::LINE_WEIGHT, value });
    }
    let patterns: Vec<_> = LINE_PATTERNS.iter().map(|p| Entry::new(p.index, style_name(p.name))).collect();
    if let Some(index) = pick(ui, tr("Line pattern"), shape.line_pattern(), &patterns, on) {
        actions.push(Action::Cell { label: "Line Pattern", name: names::LINE_PATTERN, value: Some(index.into()) });
    }
}

/// The begin and end arrows (connectors).
pub fn arrow_controls(ui: &mut Ui, shape: &Shape, on: bool, actions: &mut Vec<Action>) {
    let arrows: Vec<_> = ARROW_STYLES.iter().map(|a| Entry::new(a.index, style_name(a.name))).collect();
    let arrowed = on && shape.takes_arrows();
    for (label, tip, name) in [
        ("Begin Arrow", tr("Begin arrow (connectors)"), names::BEGIN_ARROW),
        ("End Arrow", tr("End arrow (connectors)"), names::END_ARROW),
    ] {
        let now = shape.number_or(name, 0.0) as i32;
        if let Some(index) = pick(ui, tip, now, &arrows, arrowed) {
            actions.push(Action::Cell { label, name, value: Some(index.into()) });
        }
    }
}

/// The shown name of a line pattern or an arrow head (`diagcraft_scene::style`'s names).
pub fn style_name(name: &'static str) -> &'static str {
    match name {
        "None" => tr("None"),
        "Solid" => tr("Solid"),
        "Dashed" => tr("Dashed"),
        "Dotted" => tr("Dotted"),
        "Dash dot" => tr("Dash dot"),
        "Dash dot dot" => tr("Dash dot dot"),
        "Long dash" => tr("Long dash"),
        "Filled triangle" => tr("Filled triangle"),
        "Wide filled triangle" => tr("Wide filled triangle"),
        "Open arrow" => tr("Open arrow"),
        "Open triangle" => tr("Open triangle"),
        "Filled circle" => tr("Filled circle"),
        "Open circle" => tr("Open circle"),
        "Filled diamond" => tr("Filled diamond"),
        "Open diamond" => tr("Open diamond"),
        other => other,
    }
}

/// The text format commands, in menu order.
pub const COMMANDS: [DiagCommand; 11] = [
    DiagCommand::Bold,
    DiagCommand::Italic,
    DiagCommand::Underline,
    DiagCommand::TextLeft,
    DiagCommand::TextCenter,
    DiagCommand::TextRight,
    DiagCommand::TextJustify,
    DiagCommand::TextTop,
    DiagCommand::TextMiddle,
    DiagCommand::TextBottom,
    DiagCommand::Bullets,
];

/// The checked states of the bar's commands for the first selected shape (none without one).
pub fn checks(shape: Option<&Shape>) -> Vec<(DiagCommand, bool)> {
    let Some(shape) = shape else {
        return Vec::new();
    };
    let f = text::format(shape);
    vec![
        (DiagCommand::Bold, f.bold),
        (DiagCommand::Italic, f.italic),
        (DiagCommand::Underline, f.underline),
        (DiagCommand::TextLeft, f.h_align == HAlign::Left),
        (DiagCommand::TextCenter, f.h_align == HAlign::Center),
        (DiagCommand::TextRight, f.h_align == HAlign::Right),
        (DiagCommand::TextJustify, f.h_align == HAlign::Justify),
        (DiagCommand::TextTop, f.v_align == VAlign::Top),
        (DiagCommand::TextMiddle, f.v_align == VAlign::Middle),
        (DiagCommand::TextBottom, f.v_align == VAlign::Bottom),
        (DiagCommand::Bullets, f.bullet),
    ]
}

/// Runs a text format command on the editor's selection; false for other commands.
pub fn run(editor: &mut Editor, command: DiagCommand) -> bool {
    let first = editor.selection().first().and_then(|id| editor.page().and_then(|p| p.shape(*id))).map(text::format);
    let Some(f) = first else {
        return matches!(command, DiagCommand::Bold | DiagCommand::Italic | DiagCommand::Underline)
            || align_of(command).is_some()
            || command == DiagCommand::Bullets;
    };
    match command {
        DiagCommand::Bold => editor.set_char_style("Bold", 1, !f.bold),
        DiagCommand::Italic => editor.set_char_style("Italic", 2, !f.italic),
        DiagCommand::Underline => editor.set_char_style("Underline", 4, !f.underline),
        DiagCommand::Bullets => {
            editor.set_cell("Bullets", text::BULLET, Some(CellValue::from(if f.bullet { 0.0 } else { 1.0 })));
        }
        other => match align_of(other) {
            Some((name, value)) => editor.set_cell("Align Text", name, Some(CellValue::from(value))),
            None => return false,
        },
    }
    true
}

/// The alignment cell and value a text alignment command sets.
fn align_of(command: DiagCommand) -> Option<(&'static str, f64)> {
    Some(match command {
        DiagCommand::TextLeft => (text::HORZ_ALIGN, 0.0),
        DiagCommand::TextCenter => (text::HORZ_ALIGN, 1.0),
        DiagCommand::TextRight => (text::HORZ_ALIGN, 2.0),
        DiagCommand::TextJustify => (text::HORZ_ALIGN, 3.0),
        DiagCommand::TextTop => (text::VERTICAL_ALIGN, 0.0),
        DiagCommand::TextMiddle => (text::VERTICAL_ALIGN, 1.0),
        DiagCommand::TextBottom => (text::VERTICAL_ALIGN, 2.0),
        _ => return None,
    })
}
