use serde::{Deserialize, Serialize};

/// The value a cell holds: the last evaluated result, or the stored one when no formula is set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CellValue {
    /// A number in the cell's natural unit (mm for lengths, degrees for angles).
    Number(f64),
    /// A boolean.
    Bool(bool),
    /// A string (colours as `#rrggbb`, font names, free text).
    Text(String),
}

/// A named property of a shape, page or document: a value and, optionally, the formula that
/// computes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// The current value.
    pub value: CellValue,
    /// The formula source, if the value is computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
}

impl Cell {
    /// A cell holding `value` with no formula.
    pub fn value(value: CellValue) -> Self {
        Cell { value, formula: None }
    }

    /// A numeric cell with no formula.
    pub fn number(value: f64) -> Self {
        Cell::value(CellValue::Number(value))
    }

    /// The value as a number, if it is one.
    pub fn as_number(&self) -> Option<f64> {
        match self.value {
            CellValue::Number(n) => Some(n),
            _ => None,
        }
    }
}
