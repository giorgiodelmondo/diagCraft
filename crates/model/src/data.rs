//! A page's linked data and data graphics.
//!
//! - [`DataLink`]: where the shape data of the page's shapes came from (a table file, its sheet,
//!   the key column and the shapes it was linked to), so it can be read again (Refresh).
//! - [`DataGraphics`]: how the page shows its shapes' data: per item a shape data field and a
//!   kind (a text label, the fill coloured by value, a data bar, an icon). Drawn over the shapes
//!   at draw time; the shapes themselves are not changed.

use crate::cell::CellValue;
use crate::color::Color;
use crate::shape::{Shape, ShapeId};
use serde::{Deserialize, Serialize};

/// The prefix of shape data cells.
pub const DATA_PREFIX: &str = "Prop.";

/// A table the shape data of a page was linked from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DataLink {
    /// The table file, as it was chosen.
    pub path: String,
    /// The workbook sheet read; `None` for text tables (and the first sheet of old links).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// The key column: rows describe shapes by their value in it.
    pub key: String,
    /// The shapes linked (the selection when the data was linked); empty: every shape of the page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<ShapeId>,
}

impl DataLink {
    /// Whether `other` reads the same table (same file and sheet).
    pub fn same_source(&self, other: &DataLink) -> bool {
        self.path == other.path && self.sheet == other.sheet
    }
}

/// What a data graphic item draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DataGraphicKind {
    /// The value as a small label under the shape.
    #[default]
    Text,
    /// The shape's fill coloured by the value: from the value → colour table, else (an empty table)
    /// between the low and high colours over the min..max range.
    Color,
    /// A small horizontal bar under the shape showing the number between min and max.
    Bar,
    /// A coloured dot at the shape's top right corner, its colour chosen by the thresholds.
    Icon,
}

impl DataGraphicKind {
    pub const ALL: [DataGraphicKind; 4] =
        [DataGraphicKind::Text, DataGraphicKind::Color, DataGraphicKind::Bar, DataGraphicKind::Icon];

    /// The kind's key in files.
    pub fn key(self) -> &'static str {
        match self {
            DataGraphicKind::Text => "text",
            DataGraphicKind::Color => "color",
            DataGraphicKind::Bar => "bar",
            DataGraphicKind::Icon => "icon",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }
}

/// One row of a colour-by-value table: shapes whose value is `value` (case and surrounding spaces
/// ignored) take `color`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValueColor {
    pub value: String,
    pub color: Color,
}

/// One data graphic: a shape data field shown one way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DataGraphicItem {
    /// The shape data field (`Prop.<field>`), named without the prefix.
    pub field: String,
    pub kind: DataGraphicKind,
    /// Text: the label reads `Field: value`.
    pub show_name: bool,
    /// Color: the value → colour table; empty: the colour comes from the range.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<ValueColor>,
    /// Color (range) and Bar: the values at either end.
    pub min: f64,
    pub max: f64,
    /// Color (range): the colour at `min`.
    pub low: Color,
    /// Color (range): the colour at `max`; Bar: the bar's colour.
    pub high: Color,
    /// Icon: below the first threshold the first colour, below the second the second, else the
    /// third.
    pub thresholds: [f64; 2],
    pub icons: [Color; 3],
}

impl Default for DataGraphicItem {
    fn default() -> Self {
        DataGraphicItem {
            field: String::new(),
            kind: DataGraphicKind::Text,
            show_name: false,
            colors: Vec::new(),
            min: 0.0,
            max: 100.0,
            low: Color::rgb(0xdd, 0xee, 0xff),
            high: Color::rgb(0x1f, 0x6f, 0xc4),
            thresholds: [33.0, 66.0],
            icons: [Color::rgb(0xd9, 0x30, 0x25), Color::rgb(0xf2, 0xa9, 0x00), Color::rgb(0x2e, 0x9e, 0x44)],
        }
    }
}

/// `t` of the way from `a` to `b`.
fn mix(a: Color, b: Color, t: f64) -> Color {
    let ch = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * t).round().clamp(0.0, 255.0) as u8;
    Color { r: ch(a.r, b.r), g: ch(a.g, b.g), b: ch(a.b, b.b), a: ch(a.a, b.a) }
}

impl DataGraphicItem {
    /// An item of `kind` on `field`, with the default settings.
    pub fn new(field: impl Into<String>, kind: DataGraphicKind) -> Self {
        DataGraphicItem { field: field.into(), kind, ..DataGraphicItem::default() }
    }

    /// The cell the item reads (`Prop.<field>`).
    pub fn cell(&self) -> String {
        let field = self.field.trim();
        let field = field.strip_prefix(DATA_PREFIX).unwrap_or(field);
        format!("{DATA_PREFIX}{field}")
    }

    /// The value `s` holds in the item's field; `None` when it has none (or an empty one).
    pub fn value_of<'a>(&self, s: &'a Shape) -> Option<&'a CellValue> {
        let field = self.field.trim();
        if field.is_empty() {
            return None;
        }
        s.value(&self.cell()).filter(|v| !v.is_empty())
    }

    /// Where `value` lies between min and max, 0 to 1; `None` for no number or an empty range.
    pub fn fraction(&self, value: &CellValue) -> Option<f64> {
        let n = value.to_number().filter(|n| n.is_finite())?;
        let span = self.max - self.min;
        (span.is_finite() && span.abs() > 1e-12).then(|| ((n - self.min) / span).clamp(0.0, 1.0))
    }

    /// The label text for `value`.
    pub fn label(&self, value: &CellValue) -> String {
        let field = self.field.trim();
        let field = field.strip_prefix(DATA_PREFIX).unwrap_or(field);
        if self.show_name { format!("{field}: {}", value.to_text()) } else { value.to_text() }
    }

    /// The fill colour for `value` (Color items).
    pub fn fill_color(&self, value: &CellValue) -> Option<Color> {
        if !self.colors.is_empty() {
            let text = value.to_text();
            let text = text.trim().to_lowercase();
            return self.colors.iter().find(|c| c.value.trim().to_lowercase() == text).map(|c| c.color);
        }
        self.fraction(value).map(|t| mix(self.low, self.high, t))
    }

    /// The icon colour for `value` (Icon items); `None` when it is no number.
    pub fn icon_color(&self, value: &CellValue) -> Option<Color> {
        let n = value.to_number().filter(|n| n.is_finite())?;
        let [low, high] = self.thresholds;
        Some(if n < low {
            self.icons[0]
        } else if n < high {
            self.icons[1]
        } else {
            self.icons[2]
        })
    }
}

/// A page's data graphics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DataGraphics {
    /// Shown (on the canvas, in print and exports); hidden they are kept.
    pub show: bool,
    pub items: Vec<DataGraphicItem>,
}

impl Default for DataGraphics {
    fn default() -> Self {
        DataGraphics { show: true, items: Vec::new() }
    }
}

impl DataGraphics {
    /// Whether there is something to draw.
    pub fn is_active(&self) -> bool {
        self.show && !self.items.is_empty()
    }

    /// Whether nothing differs from a new page's (nothing to save).
    pub fn is_default(&self) -> bool {
        *self == DataGraphics::default()
    }

    /// The fill `s` takes from the colour-by-value items (the last that gives one), while shown.
    pub fn fill_of(&self, s: &Shape) -> Option<Color> {
        if !self.show {
            return None;
        }
        self.items
            .iter()
            .filter(|i| i.kind == DataGraphicKind::Color)
            .filter_map(|i| i.value_of(s).and_then(|v| i.fill_color(v)))
            .next_back()
    }
}
