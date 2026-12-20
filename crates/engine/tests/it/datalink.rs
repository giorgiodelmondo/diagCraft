//! Linked data: the table remembered on the page and read again by Refresh Linked Data.

use crate::add_rect;
use diagcraft_engine::Editor;
use diagcraft_engine::datalink::TableRows;
use diagcraft_model::data::DataLink;
use std::path::{Path, PathBuf};

/// A comma-separated file read plainly (the app reads tables with `diagcraft-io`).
fn read_csv(link: &DataLink) -> Result<TableRows, String> {
    let text = std::fs::read_to_string(&link.path).map_err(|e| e.to_string())?;
    let mut lines = text.lines().map(|l| l.split(',').map(str::to_owned).collect::<Vec<String>>());
    let columns = lines.next().ok_or("empty")?;
    Ok((columns, lines.collect()))
}

fn table(path: &Path) -> TableRows {
    read_csv(&DataLink { path: path.to_string_lossy().into_owned(), ..DataLink::default() }).unwrap()
}

fn temp_file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("diagcraft-datalink-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn editor_with_switches() -> (Editor, [diagcraft_model::ShapeId; 2]) {
    let mut e = Editor::default();
    let ids = e
        .edit_page("Add", |p| {
            let a = add_rect(p, (20.0, 20.0), (20.0, 10.0));
            let b = add_rect(p, (80.0, 20.0), (20.0, 10.0));
            p.shape_mut(a).unwrap().text = "SW1".into();
            p.shape_mut(b).unwrap().text = "SW2".into();
            [a, b]
        })
        .unwrap();
    (e, ids)
}

#[test]
fn linking_remembers_the_table_and_refresh_reads_it_again() {
    let path = temp_file("refresh.csv", "Host,Status,Load\nSW1,Up,20\nSW2,Up,40\n");
    let (mut e, [a, b]) = editor_with_switches();
    let (columns, rows) = table(&path);
    let shown = path.to_string_lossy().into_owned();
    let report = e.link_data(&shown, None, &columns, &rows);
    assert_eq!(report.shapes, 2);
    let link = &e.page().unwrap().data_links[0];
    assert_eq!((link.path.as_str(), link.key.as_str(), link.shapes.len()), (shown.as_str(), "Host", 0));
    // linking the same table again replaces the link
    e.link_data(&shown, None, &columns, &rows);
    assert_eq!(e.page().unwrap().data_links.len(), 1);

    // the file changes: one shape's data with it
    std::fs::write(&path, "Host,Status,Load\nSW1,Down,95\nSW2,Up,40\n").unwrap();
    let steps = e.session.undo_count();
    let report = e.refresh_linked_data(&read_csv).unwrap();
    assert_eq!((report.links, report.shapes), (1, 1));
    assert_eq!(e.session.undo_count(), steps + 1);
    let page = e.page().unwrap();
    assert_eq!(page.shape(a).unwrap().text_value("Prop.Status"), "Down");
    assert_eq!(page.shape(a).unwrap().number("Prop.Load"), 95.0);
    assert_eq!(page.shape(b).unwrap().text_value("Prop.Status"), "Up");
    // nothing changed since: no step
    assert_eq!(e.refresh_linked_data(&read_csv).unwrap().shapes, 0);
    assert_eq!(e.session.undo_count(), steps + 1);
    // one undo takes the refresh back
    assert!(e.undo());
    assert_eq!(e.page().unwrap().shape(a).unwrap().text_value("Prop.Status"), "Up");
    std::fs::remove_file(&path).ok();
}

#[test]
fn refresh_keeps_the_linked_shapes_and_the_key_column() {
    let path = temp_file("scope.csv", "Status,Host\nUp,SW1\nUp,SW2\n");
    let (mut e, [a, b]) = editor_with_switches();
    let (columns, rows) = table(&path);
    e.set_selection(&[a]);
    let shown = path.to_string_lossy().into_owned();
    assert_eq!(e.link_data(&shown, None, &columns, &rows).shapes, 1);
    assert_eq!(e.page().unwrap().data_links[0].shapes, vec![a]);
    e.set_selection(&[]);
    std::fs::write(&path, "Status,Host\nDown,SW1\nDown,SW2\n").unwrap();
    let report = e.refresh_linked_data(&read_csv).unwrap();
    assert_eq!(report.shapes, 1);
    let page = e.page().unwrap();
    assert_eq!(page.shape(a).unwrap().text_value("Prop.Status"), "Down");
    assert!(!page.shape(b).unwrap().has_cell("Prop.Status"), "only the linked shapes take data");
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_missing_table_is_an_error_and_changes_nothing() {
    let path = temp_file("gone.csv", "Host,Status\nSW1,Up\n");
    let (mut e, [a, _]) = editor_with_switches();
    let (columns, rows) = table(&path);
    let shown = path.to_string_lossy().into_owned();
    e.link_data(&shown, None, &columns, &rows);
    std::fs::remove_file(&path).unwrap();
    let steps = e.session.undo_count();
    let before = e.session.document().clone();
    let error = e.refresh_linked_data(&read_csv).unwrap_err();
    assert_eq!(error.path, shown);
    assert_eq!(e.session.undo_count(), steps);
    assert_eq!(e.session.document(), &before);
    assert_eq!(e.page().unwrap().shape(a).unwrap().text_value("Prop.Status"), "Up");
    // a drawing without links refreshes nothing
    assert_eq!(Editor::default().refresh_linked_data(&read_csv).unwrap().links, 0);
}
