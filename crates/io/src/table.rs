//! Tables of data to link to shapes: the first sheet of an Excel workbook (`.xlsx`, `.xlsm`,
//! `.xlsb`) or delimited text (`.csv`, `.tsv`, `.txt`: comma, semicolon or tab, found from the
//! text). The first row holds the column names.

use crate::Error;
use craft::xlsx::{Limits, Package, Value};
use diagcraft_model::format_number;

/// The most rows and columns read.
pub const MAX_ROWS: usize = 100_000;
pub const MAX_COLUMNS: usize = 256;

/// A table: column names and the rows under them, every row as long as the names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// The workbook sheet read; `None` for delimited text.
    pub sheet: Option<String>,
}

impl Table {
    /// The first row as the column names, the rest as rows; trailing empty rows dropped and every
    /// row padded or cut to the names.
    fn from_records(mut records: Vec<Vec<String>>) -> Result<Table, Error> {
        while records.last().is_some_and(|r| r.iter().all(|f| f.trim().is_empty())) {
            records.pop();
        }
        if records.is_empty() {
            return Err(Error::Format("the table is empty".into()));
        }
        let columns: Vec<String> = records.remove(0).into_iter().map(|c| c.trim().to_owned()).collect();
        let rows = records
            .into_iter()
            .filter(|r| r.iter().any(|f| !f.trim().is_empty()))
            .map(|mut r| {
                r.resize(columns.len(), String::new());
                r
            })
            .collect();
        Ok(Table { columns, rows, sheet: None })
    }
}

/// Reads a table from a file's bytes; `extension` (lower case, no dot) tells the kind. A workbook's
/// first sheet is read.
pub fn read_table(bytes: &[u8], extension: &str) -> Result<Table, Error> {
    read_table_sheet(bytes, extension, None)
}

/// Like [`read_table`], reading the workbook sheet named `sheet` (case ignored; the first sheet
/// when `None`). Delimited text has no sheets: `sheet` is ignored.
pub fn read_table_sheet(bytes: &[u8], extension: &str, sheet: Option<&str>) -> Result<Table, Error> {
    match extension {
        "xlsx" | "xlsm" | "xlsb" => read_workbook(bytes, sheet),
        _ => {
            let text = craft::csv::decode_text(bytes);
            let delimiter =
                if extension == "tsv" { '\t' } else { char::from(craft::csv::sniff_csv_delimiter(&text, '"')) };
            Table::from_records(craft::csv::records(&text, delimiter, '"', MAX_ROWS + 1, MAX_COLUMNS))
        }
    }
}

/// A cell value as text: numbers in the shortest plain form, booleans as TRUE / FALSE.
fn text_of(v: &Value) -> String {
    match v {
        Value::Empty | Value::Error(_) => String::new(),
        Value::Number(n) => format_number(*n),
        Value::Text(t) => t.to_string(),
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
    }
}

fn read_workbook(bytes: &[u8], sheet: Option<&str>) -> Result<Table, Error> {
    let fail = |e: craft::xlsx::Error| Error::Format(e.to_string());
    let mut package = Package::open(bytes, &Limits::default()).map_err(fail)?;
    let workbook = package.workbook().map_err(fail)?;
    let strings = package.shared_strings().map_err(fail)?;
    let chosen = match sheet {
        Some(name) => workbook.sheets.iter().find(|s| s.name.trim().eq_ignore_ascii_case(name.trim())),
        None => workbook.sheets.first(),
    };
    let Some(first) = chosen else {
        return Err(Error::Format(match sheet {
            Some(name) => format!("the workbook has no sheet named \"{name}\""),
            None => "the workbook has no sheet".into(),
        }));
    };
    let name = first.name.clone();
    let mut records: Vec<Vec<String>> = Vec::new();
    package
        .sheet(first, |row| {
            let at = row.index as usize;
            if at > MAX_ROWS {
                return Ok(());
            }
            if records.len() <= at {
                records.resize(at + 1, Vec::new());
            }
            let record = &mut records[at];
            for cell in &row.cells {
                let col = cell.at.col as usize;
                if col >= MAX_COLUMNS {
                    continue;
                }
                if record.len() <= col {
                    record.resize(col + 1, String::new());
                }
                record[col] = text_of(&cell.value.resolve(&strings, workbook.date_1904));
            }
            Ok(())
        })
        .map_err(fail)?;
    // the table starts at its first non-empty row
    let start = records.iter().position(|r| r.iter().any(|f| !f.is_empty())).unwrap_or(0);
    let mut table = Table::from_records(records.split_off(start))?;
    table.sheet = Some(name);
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delimited_text_reads_with_its_delimiter() {
        let t = read_table(b"Name;IP;Ports\r\nSW1;10.0.0.1;24\r\nSW2;10.0.0.2\r\n\r\n", "csv").unwrap();
        assert_eq!(t.columns, ["Name", "IP", "Ports"]);
        assert_eq!(t.rows, [vec!["SW1", "10.0.0.1", "24"], vec!["SW2", "10.0.0.2", ""]]);
        let t = read_table(b"a\tb\n1\t2\n", "tsv").unwrap();
        assert_eq!(t.rows, [vec!["1", "2"]]);
        assert!(read_table(b"", "csv").is_err());
    }

    #[test]
    fn the_first_sheet_of_a_workbook_reads() {
        let sheet = r#"<row r="2"><c r="A2" t="s"><v>0</v></c><c r="B2" t="s"><v>1</v></c></row><row r="3"><c r="A3" t="s"><v>2</v></c><c r="B3"><v>24</v></c></row>"#;
        let bytes = craft::xlsx::testing::workbook(&[("Devices", sheet)], &["Name", "Ports", "SW1"]).unwrap();
        let t = read_table(&bytes, "xlsx").unwrap();
        assert_eq!(t.columns, ["Name", "Ports"]);
        assert_eq!(t.rows, [vec!["SW1", "24"]]);
        assert_eq!(t.sheet.as_deref(), Some("Devices"));
    }
}
