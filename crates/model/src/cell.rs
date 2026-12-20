use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The value a cell holds: the last evaluated result, or the stored one when no formula is set.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CellValue {
    /// No value.
    #[default]
    Empty,
    /// A number in the cell's natural unit (mm for lengths, degrees for angles).
    Number(f64),
    /// A boolean.
    Bool(bool),
    /// A string (colours as `#rrggbb`, ids, font names, free text).
    Text(String),
}

impl CellValue {
    /// The value as a number: numbers as they are, booleans as 1 or 0, text parsed (trimmed).
    pub fn to_number(&self) -> Option<f64> {
        match self {
            CellValue::Number(n) => Some(*n),
            CellValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            CellValue::Text(s) => s.trim().parse::<f64>().ok(),
            CellValue::Empty => None,
        }
    }

    /// The value as text: text as it is, numbers in their shortest form, booleans as `true`/`false`.
    pub fn to_text(&self) -> String {
        match self {
            CellValue::Text(s) => s.clone(),
            CellValue::Number(n) => format_number(*n),
            CellValue::Bool(b) => b.to_string(),
            CellValue::Empty => String::new(),
        }
    }

    /// Whether the value is absent or an empty string.
    pub fn is_empty(&self) -> bool {
        matches!(self, CellValue::Empty) || matches!(self, CellValue::Text(s) if s.is_empty())
    }
}

/// A number in its shortest round-tripping form, integers without a fraction.
pub fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") }
}

impl From<f64> for CellValue {
    fn from(n: f64) -> Self {
        CellValue::Number(n)
    }
}
impl From<i32> for CellValue {
    fn from(n: i32) -> Self {
        CellValue::Number(f64::from(n))
    }
}
impl From<bool> for CellValue {
    fn from(b: bool) -> Self {
        CellValue::Bool(b)
    }
}
impl From<&str> for CellValue {
    fn from(s: &str) -> Self {
        CellValue::Text(s.to_owned())
    }
}
impl From<String> for CellValue {
    fn from(s: String) -> Self {
        CellValue::Text(s)
    }
}

impl Serialize for CellValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            CellValue::Empty => serializer.serialize_unit(),
            // Integral values are written without a fraction, as lDiagrams wrote them.
            CellValue::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => serializer.serialize_i64(*n as i64),
            CellValue::Number(n) => serializer.serialize_f64(*n),
            CellValue::Bool(b) => serializer.serialize_bool(*b),
            CellValue::Text(s) => serializer.serialize_str(s),
        }
    }
}

impl<'de> Deserialize<'de> for CellValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(match value {
            serde_json::Value::Null => CellValue::Empty,
            serde_json::Value::Bool(b) => CellValue::Bool(b),
            serde_json::Value::Number(n) => n.as_f64().map_or(CellValue::Empty, CellValue::Number),
            serde_json::Value::String(s) => CellValue::Text(s),
            // Structured values never occur in cells; keep their JSON text rather than fail.
            other => CellValue::Text(other.to_string()),
        })
    }
}

/// A named property of a shape: a value and, optionally, the formula that computes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    /// The current value.
    pub value: CellValue,
    /// The formula source; empty when the value is literal.
    pub formula: String,
}

impl Cell {
    /// A cell holding `value` with no formula.
    pub fn new(value: impl Into<CellValue>) -> Self {
        Cell { value: value.into(), formula: String::new() }
    }

    /// A cell holding `value` computed by `formula`.
    pub fn with_formula(value: impl Into<CellValue>, formula: impl Into<String>) -> Self {
        Cell { value: value.into(), formula: formula.into() }
    }
}

/// Cells are stored as their bare value, or as `{"v": value, "f": formula}` when they have a formula.
impl Serialize for Cell {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.formula.is_empty() {
            return self.value.serialize(serializer);
        }
        #[derive(Serialize)]
        struct WithFormula<'a> {
            v: &'a CellValue,
            f: &'a str,
        }
        WithFormula { v: &self.value, f: &self.formula }.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Cell {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        if let serde_json::Value::Object(map) = &value {
            let v = map.get("v").cloned().unwrap_or(serde_json::Value::Null);
            let f = map.get("f").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
            let v = CellValue::deserialize(v).map_err(serde::de::Error::custom)?;
            return Ok(Cell { value: v, formula: f });
        }
        let v = CellValue::deserialize(value).map_err(serde::de::Error::custom)?;
        Ok(Cell { value: v, formula: String::new() })
    }
}

/// Cell names. VSDX names where one exists; DiagCraft extensions in `User.ld*` rows.
/// Units: millimetres, y down, degrees.
pub mod names {
    pub const PIN_X: &str = "PinX";
    pub const PIN_Y: &str = "PinY";
    pub const WIDTH: &str = "Width";
    pub const HEIGHT: &str = "Height";
    pub const ANGLE: &str = "Angle";
    pub const FILL_FOREGND: &str = "FillForegnd";
    pub const FILL_PATTERN: &str = "FillPattern";
    pub const LINE_COLOR: &str = "LineColor";
    pub const LINE_PATTERN: &str = "LinePattern";
    pub const LINE_WEIGHT: &str = "LineWeight";
    pub const CHAR_SIZE: &str = "CharSize";
    pub const CHAR_COLOR: &str = "CharColor";
    /// ShapeSheet Char.Style bits: 1 bold, 2 italic, 4 underline.
    pub const CHAR_STYLE: &str = "CharStyle";
    pub const BEGIN_ARROW: &str = "BeginArrow";
    pub const END_ARROW: &str = "EndArrow";
    pub const ROUTE_STYLE: &str = "RouteStyle";
    /// Transparency of the fill and of the line, 0 (opaque) to 1 (invisible).
    pub const FILL_TRANS: &str = "FillForegndTrans";
    pub const LINE_TRANS: &str = "LineColorTrans";
    /// The shape's drop shadow: on when not 0.
    pub const SHADOW_PATTERN: &str = "ShdwPattern";
    pub const SHADOW_COLOR: &str = "ShdwForegnd";
    /// Transparency of the shadow, 0 to 1.
    pub const SHADOW_TRANS: &str = "ShdwForegndTrans";
    /// How far the shadow lies from the shape, mm (y down).
    pub const SHADOW_OFFSET_X: &str = "ShapeShdwOffsetX";
    pub const SHADOW_OFFSET_Y: &str = "ShapeShdwOffsetY";
    /// Gradient fill: on when not 0; it runs from the fill colour to `FILL_BKGND`.
    pub const FILL_GRADIENT: &str = "FillGradientEnabled";
    /// The gradient's end colour.
    pub const FILL_BKGND: &str = "FillBkgnd";
    /// 0 = linear, otherwise radial from the centre.
    pub const FILL_GRADIENT_DIR: &str = "FillGradientDir";
    /// Direction of a linear gradient, degrees clockwise on screen from left-to-right (90 = top
    /// to bottom), turning with the shape.
    pub const FILL_GRADIENT_ANGLE: &str = "FillGradientAngle";
    /// The indexes of the page layers the shape belongs to, `;`-separated.
    pub const LAYER_MEMBER: &str = "LayerMember";
    /// The shape's comment (a VSDX editor's screen tip).
    pub const COMMENT: &str = "Comment";
    /// Mirrors the local geometry about the box centre.
    pub const FLIP_X: &str = "FlipX";
    pub const FLIP_Y: &str = "FlipY";
    /// The id of the group shape the shape belongs to.
    pub const GROUP_ID: &str = "GroupId";
    /// Restricts glue to the shape's connection points (library symbols).
    pub const PINS_ONLY: &str = "User.ldPinsOnly";
    /// Manual connector waypoints: `x1,y1;x2,y2;...` in page mm.
    pub const WAYPOINTS: &str = "User.ldWaypoints";
    /// Schematic role: `junction`, `label`, `power`, `noconnect`, `busentry`.
    pub const NET_ROLE: &str = "User.ldNetRole";
    /// ShapeSheet Protection cells (see [`crate::protection`]): on when not 0.
    /// Resizes keep the width-to-height ratio.
    pub const LOCK_ASPECT: &str = "LockAspect";
    /// The pin keeps its x (moves keep the shape's horizontal place).
    pub const LOCK_MOVE_X: &str = "LockMoveX";
    /// The pin keeps its y.
    pub const LOCK_MOVE_Y: &str = "LockMoveY";
    pub const LOCK_WIDTH: &str = "LockWidth";
    pub const LOCK_HEIGHT: &str = "LockHeight";
    /// No rotating or flipping.
    pub const LOCK_ROTATE: &str = "LockRotate";
    pub const LOCK_DELETE: &str = "LockDelete";
    /// Clicks, marquees and Select All pass the shape by.
    pub const LOCK_SELECT: &str = "LockSelect";
    pub const LOCK_TEXT_EDIT: &str = "LockTextEdit";
    /// Fill, line, text format, the Format Painter, quick styles and themes leave the shape as it is.
    pub const LOCK_FORMAT: &str = "LockFormat";
}
