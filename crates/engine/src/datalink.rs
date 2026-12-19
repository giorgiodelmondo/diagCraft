//! Data linking: the rows of a table copied into the shape data (`Prop.*`) of the shapes they
//! describe. A row describes a shape when its value in the key column equals the shape's text, its
//! reference (`Prop.RefDes`) or its data field of that column's name (case and surrounding spaces
//! ignored). The key column is the one that matches the most shapes.

use diagcraft_model::{CellValue, Page, Shape, ShapeId, format_number};

/// The prefix of shape data cells.
const DATA: &str = "Prop.";

/// What linking did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkReport {
    /// The key column's name; empty when no row matched a shape.
    pub key: String,
    /// Rows that matched at least one shape.
    pub matched_rows: usize,
    /// Rows that matched none.
    pub unmatched_rows: usize,
    /// Shapes that received data.
    pub shapes: usize,
}

/// A column name as a shape data field name: spaces become `_`, other characters that are not
/// letters, digits or `_` are dropped.
pub fn field_key(name: &str) -> String {
    name.trim()
        .chars()
        .filter_map(|c| if c.is_whitespace() { Some('_') } else { (c.is_alphanumeric() || c == '_').then_some(c) })
        .collect()
}

fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    !a.is_empty() && a.to_lowercase() == b.to_lowercase()
}

/// Whether `s` is the shape a row with `value` in column `key` describes.
fn describes(s: &Shape, key: &str, value: &str) -> bool {
    same(&s.text, value)
        || same(&s.text_value("Prop.RefDes"), value)
        || (!key.is_empty() && same(&s.text_value(&format!("{DATA}{key}")), value))
}

/// A field value: a number when the text is one written plainly, else the text.
fn value_of(text: &str) -> CellValue {
    let t = text.trim();
    match t.parse::<f64>() {
        Ok(n) if n.is_finite() && format_number(n) == t => CellValue::from(n),
        _ => CellValue::from(t.to_owned()),
    }
}

/// The shapes among `scope` (every shape of the page when it is empty) each row describes, by
/// column `key`.
fn matches(page: &Page, scope: &[ShapeId], columns: &[String], rows: &[Vec<String>], key: usize) -> Vec<Vec<ShapeId>> {
    let field = columns.get(key).map(|c| field_key(c)).unwrap_or_default();
    let candidates: Vec<&Shape> =
        page.shapes.iter().filter(|s| !s.is_group() && (scope.is_empty() || scope.contains(&s.id))).collect();
    rows.iter()
        .map(|row| {
            let value = row.get(key).map_or("", String::as_str);
            candidates.iter().filter(|s| describes(s, &field, value)).map(|s| s.id).collect()
        })
        .collect()
}

/// Copies every row into the data of the shapes it describes, among `scope` (every shape of the
/// page when it is empty): one field per column, named after the column, the key column included.
/// Empty values clear nothing. The key column is the one whose values describe the most shapes.
pub fn link_rows(page: &mut Page, scope: &[ShapeId], columns: &[String], rows: &[Vec<String>]) -> LinkReport {
    let best = (0..columns.len())
        .map(|k| (k, matches(page, scope, columns, rows, k)))
        .max_by_key(|(k, m)| (m.iter().filter(|ids| !ids.is_empty()).count(), std::cmp::Reverse(*k)));
    let Some((key, found)) = best.filter(|(_, m)| m.iter().any(|ids| !ids.is_empty())) else {
        return LinkReport { unmatched_rows: rows.len(), ..LinkReport::default() };
    };
    let mut touched: Vec<ShapeId> = Vec::new();
    for (row, ids) in rows.iter().zip(&found) {
        for id in ids {
            let Some(s) = page.shape_mut(*id) else { continue };
            for (column, text) in columns.iter().zip(row) {
                let name = field_key(column);
                if name.is_empty() || text.trim().is_empty() {
                    continue;
                }
                s.set_value(format!("{DATA}{name}"), value_of(text));
            }
            if !touched.contains(id) {
                touched.push(*id);
            }
        }
    }
    let matched_rows = found.iter().filter(|ids| !ids.is_empty()).count();
    LinkReport {
        key: columns[key].clone(),
        matched_rows,
        unmatched_rows: rows.len() - matched_rows,
        shapes: touched.len(),
    }
}

#[cfg(test)]
mod tests {
    use diagcraft_model::ShapeKind;
    use diagcraft_model::kurbo::{Point, Size};

    use super::*;

    fn shape(page: &mut Page, text: &str) -> ShapeId {
        let mut s = Shape::create(ShapeKind::Rectangle, Point::ZERO, Size::new(10.0, 10.0));
        s.text = text.to_owned();
        page.insert(s, None)
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn rows_land_on_the_shapes_they_name() {
        let mut page = Page::new("p");
        let sw1 = shape(&mut page, "SW1");
        let sw2 = shape(&mut page, "sw2 ");
        let other = shape(&mut page, "Printer");
        let columns = strings(&["Model", "Host Name", "Ports"]);
        let rows = vec![strings(&["C9300", "SW1", "24"]), strings(&["C9200", "SW2", ""]), strings(&["X", "SW9", "8"])];
        let report = link_rows(&mut page, &[], &columns, &rows);
        assert_eq!(report, LinkReport { key: "Host Name".into(), matched_rows: 2, unmatched_rows: 1, shapes: 2 });
        let s1 = page.shape(sw1).unwrap();
        assert_eq!(s1.text_value("Prop.Model"), "C9300");
        assert_eq!(s1.text_value("Prop.Host_Name"), "SW1");
        assert_eq!(s1.value("Prop.Ports"), Some(&CellValue::from(24.0)));
        assert!(!page.shape(sw2).unwrap().has_cell("Prop.Ports"), "empty values set nothing");
        assert!(!page.shape(other).unwrap().has_cell("Prop.Model"));
    }

    #[test]
    fn a_data_field_can_be_the_key_and_nothing_matching_changes_nothing() {
        let mut page = Page::new("p");
        let id = shape(&mut page, "");
        page.shape_mut(id).unwrap().set_value("Prop.Asset", "A-7");
        let report = link_rows(&mut page, &[], &strings(&["Asset", "Room"]), &[strings(&["a-7", "B12"])]);
        assert_eq!(report.shapes, 1);
        assert_eq!(page.shape(id).unwrap().text_value("Prop.Room"), "B12");
        let before = page.clone();
        let report = link_rows(&mut page, &[], &strings(&["Asset"]), &[strings(&["nope"])]);
        assert_eq!(report.unmatched_rows, 1);
        assert_eq!(page, before);
    }
}
