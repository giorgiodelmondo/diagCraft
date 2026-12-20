//! Themes and quick styles.
//!
//! A [`Theme`] is a pair of accent colours with a text and a connector colour. Applying it recolours
//! the document's plain shapes (boxes, drawn shapes, text, containers, callouts) and connectors;
//! library symbols, pictures and waveforms keep their own colours. The theme chosen is kept with
//! the document, and the six quick styles (subtle, moderate and intense, on either accent) format
//! the selection in its colours.

use diagcraft_model::protection::{Lock, is_locked};
use diagcraft_model::{Color, Document, Page, Shape, ShapeId, ShapeKind, names};
use serde_json::Value;

/// Where a document keeps its theme's name.
pub const THEME_KEY: &str = "ld.theme";
/// The library symbol an instance shows (such shapes keep their colours).
const SYMBOL: &str = "User.ldSymbol";

/// A theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    pub accents: [Color; 2],
    pub text: Color,
    pub connector: Color,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b, a: 255 }
}

/// The built-in themes; the first is the default.
pub const THEMES: [Theme; 6] = [
    Theme {
        name: "Classic",
        accents: [rgb(37, 99, 235), rgb(249, 115, 22)],
        text: rgb(31, 41, 55),
        connector: rgb(71, 85, 105),
    },
    Theme {
        name: "Slate",
        accents: [rgb(71, 85, 105), rgb(14, 165, 233)],
        text: rgb(15, 23, 42),
        connector: rgb(100, 116, 139),
    },
    Theme {
        name: "Forest",
        accents: [rgb(21, 128, 61), rgb(161, 98, 7)],
        text: rgb(20, 40, 25),
        connector: rgb(63, 98, 18),
    },
    Theme {
        name: "Sunset",
        accents: [rgb(220, 38, 38), rgb(245, 158, 11)],
        text: rgb(69, 26, 3),
        connector: rgb(154, 52, 18),
    },
    Theme {
        name: "Ocean",
        accents: [rgb(3, 105, 161), rgb(20, 184, 166)],
        text: rgb(8, 47, 73),
        connector: rgb(14, 116, 144),
    },
    Theme {
        name: "Mono",
        accents: [rgb(17, 24, 39), rgb(107, 114, 128)],
        text: rgb(17, 24, 39),
        connector: rgb(55, 65, 81),
    },
];

/// How strongly a quick style shows its accent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    /// A pale fill, the accent's line, dark text.
    Subtle,
    /// A mid fill, the accent's line, dark text.
    Moderate,
    /// The accent's fill, a darker line, white text.
    Intense,
}

/// A quick style: a strength on accent 0 or 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuickStyle {
    pub strength: Strength,
    pub accent: usize,
}

/// `c` mixed with `other`: `t` = 0 gives `c`, 1 gives `other`.
fn mix(c: Color, other: Color, t: f64) -> Color {
    let m = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round().clamp(0.0, 255.0) as u8;
    rgb(m(c.r, other.r), m(c.g, other.g), m(c.b, other.b))
}

impl Theme {
    /// The theme named `name` (case ignored).
    pub fn named(name: &str) -> Option<Theme> {
        THEMES.into_iter().find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// The fill, line and text colours of a quick style.
    pub fn colors(&self, style: QuickStyle) -> (Color, Color, Color) {
        let accent = self.accents[style.accent.min(1)];
        match style.strength {
            Strength::Subtle => (mix(accent, Color::WHITE, 0.85), accent, self.text),
            Strength::Moderate => (mix(accent, Color::WHITE, 0.55), mix(accent, Color::BLACK, 0.15), self.text),
            Strength::Intense => (accent, mix(accent, Color::BLACK, 0.3), Color::WHITE),
        }
    }
}

/// The document's theme (the default when it has none).
pub fn document_theme(doc: &Document) -> Theme {
    doc.pass_through.get(THEME_KEY).and_then(Value::as_str).and_then(Theme::named).unwrap_or(THEMES[0])
}

/// Whether a theme or a quick style recolours `s`.
fn themed(s: &Shape) -> bool {
    !s.is_group()
        && s.kind != ShapeKind::Waveform
        && s.text_value(SYMBOL).is_empty()
        && !diagcraft_scene::picture::has_picture(s)
}

fn set_color(s: &mut Shape, name: &str, c: Color) {
    s.set_value(name, c.to_string());
}

/// Formats `s` with `style` of `theme`: connectors take the line colour only, text shapes the
/// text colour only, others fill (when they fill), line and text.
fn restyle(s: &mut Shape, theme: &Theme, style: QuickStyle) {
    let (fill, line, text) = theme.colors(style);
    if s.is_connector() {
        set_color(s, names::LINE_COLOR, line);
        return;
    }
    if s.kind == ShapeKind::Text {
        set_color(s, names::CHAR_COLOR, if style.strength == Strength::Intense { line } else { text });
        return;
    }
    if s.fills() {
        set_color(s, names::FILL_FOREGND, fill);
        s.remove_cell(names::FILL_GRADIENT);
    }
    set_color(s, names::LINE_COLOR, line);
    set_color(s, names::CHAR_COLOR, text);
}

/// Applies a quick style of the document's theme to `ids` (not to shapes whose format is locked);
/// returns how many shapes changed.
pub fn apply_quick_style(doc_theme: &Theme, page: &mut Page, ids: &[ShapeId], style: QuickStyle) -> usize {
    let mut changed = 0;
    for id in diagcraft_model::group::with_descendants(page, ids) {
        if is_locked(page, id, Lock::Format) {
            continue;
        }
        if let Some(s) = page.shape_mut(id).filter(|s| themed(s)) {
            restyle(s, doc_theme, style);
            changed += 1;
        }
    }
    changed
}

/// Makes `theme` the document's and recolours every page: shapes in the subtle style of the first
/// accent, connectors in the theme's connector colour, text in its text colour; shapes whose format
/// is locked keep it. Returns how many shapes changed.
pub fn apply_theme(doc: &mut Document, theme: &Theme) -> usize {
    doc.pass_through.insert(THEME_KEY.into(), Value::String(theme.name.into()));
    let subtle = QuickStyle { strength: Strength::Subtle, accent: 0 };
    let mut changed = 0;
    for page in &mut doc.pages {
        let kept: Vec<ShapeId> =
            page.shapes.iter().filter(|s| is_locked(page, s.id, Lock::Format)).map(|s| s.id).collect();
        for s in page.shapes.iter_mut().filter(|s| themed(s) && !kept.contains(&s.id)) {
            if s.is_connector() {
                set_color(s, names::LINE_COLOR, theme.connector);
            } else {
                restyle(s, theme, subtle);
            }
            changed += 1;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use diagcraft_model::kurbo::{Point, Size};

    use super::*;

    #[test]
    fn a_theme_recolours_plain_shapes_and_is_kept() {
        let mut doc = Document::default();
        let page = &mut doc.pages[0];
        let plain = page.insert(Shape::create(ShapeKind::Rectangle, Point::ZERO, Size::new(10.0, 10.0)), None);
        let mut symbol = Shape::create(ShapeKind::Path, Point::ZERO, Size::new(10.0, 10.0));
        symbol.set_value(SYMBOL, "passive:resistor");
        symbol.set_value(names::LINE_COLOR, "#000000");
        let symbol = page.insert(symbol, None);
        let ocean = Theme::named("ocean").unwrap();
        assert_eq!(apply_theme(&mut doc, &ocean), 1);
        assert_eq!(document_theme(&doc), ocean);
        let page = &doc.pages[0];
        assert_eq!(page.shape(plain).unwrap().line_color(), ocean.accents[0]);
        assert_eq!(page.shape(symbol).unwrap().line_color(), Color::BLACK);
    }

    #[test]
    fn quick_styles_use_the_document_theme() {
        let mut page = Page::new("p");
        let id = page.insert(Shape::create(ShapeKind::Rectangle, Point::ZERO, Size::new(10.0, 10.0)), None);
        let theme = THEMES[0];
        let intense = QuickStyle { strength: Strength::Intense, accent: 1 };
        assert_eq!(apply_quick_style(&theme, &mut page, &[id], intense), 1);
        let s = page.shape(id).unwrap();
        assert_eq!(s.fill_color(), theme.accents[1]);
        assert_eq!(s.text_color(), Color::WHITE);
        assert_eq!(document_theme(&Document::default()), THEMES[0]);
    }
}
