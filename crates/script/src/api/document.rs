//! `doc` (pages, save, export, undo) and `selection`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use diagcraft_model::ShapeId;
use rhai::{Array, Dynamic, Engine, ImmutableString};

use super::{Res, getter, method0, method1, shape_array, with};
use crate::OutputKind;
use crate::handles::{DocRef, PageRef, SelectionRef};
use crate::state::{Shared, State};
use crate::values::{as_str, shape_list};

pub(super) fn register(engine: &mut Engine, sh: &Arc<Shared>) {
    document(engine, sh);
    files(engine, sh);
    selection(engine, sh);
}

fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// The page `key` names: a 1-based index or a name; `()` when there is none.
fn page(st: &mut State, key: &Dynamic) -> Res<Dynamic> {
    let doc = st.doc()?;
    let found = if let Ok(i) = key.as_int() {
        usize::try_from(i).ok().and_then(|i| i.checked_sub(1)).and_then(|i| doc.pages.get(i))
    } else if let Some(name) = as_str(key) {
        doc.pages.iter().find(|p| p.name == name)
    } else {
        return Err("doc.page() expects an index (1-based) or a name".to_owned());
    };
    Ok(found.map_or(Dynamic::UNIT, |p| Dynamic::from(PageRef { id: p.id })))
}

fn add_page(st: &mut State, name: Option<String>) -> Res<PageRef> {
    st.mutate(|doc| {
        let i = doc.add_page();
        if let Some(name) = name {
            doc.pages[i].name = name;
        }
        Ok(PageRef { id: doc.pages[i].id })
    })
}

/// `doc.undo()` / `doc.redo()`: what the run changed so far becomes its own step first.
fn history(st: &mut State, undo: bool) -> Res<bool> {
    if st.explicit > 0 {
        return Err("not allowed inside ld.transaction()".to_owned());
    }
    let label = st.label.clone();
    let ed = st.editor_mut()?;
    ed.session.commit_preview(&label);
    let done = if undo { ed.session.undo() } else { ed.session.redo() };
    ed.session.begin_preview();
    Ok(done)
}

fn document(engine: &mut Engine, sh: &Arc<Shared>) {
    getter(engine, sh, "page_count", |st, _: DocRef| Ok(count(st.doc()?.pages.len())));
    getter(engine, sh, "path", |st, _: DocRef| {
        Ok(st.path.as_ref().map_or_else(String::new, |p| p.display().to_string()))
    });
    getter(engine, sh, "modified", |st, _: DocRef| Ok(st.editor()?.session.is_modified()));
    getter(engine, sh, "can_undo", |st, _: DocRef| Ok(st.editor()?.session.can_undo()));
    method0(engine, sh, "pages", |st, _: DocRef| {
        Ok(st.doc()?.pages.iter().map(|p| Dynamic::from(PageRef { id: p.id })).collect::<Array>())
    });
    method1(engine, sh, "page", |st, _: DocRef, key: Dynamic| page(st, &key));
    method0(engine, sh, "add_page", |st, _: DocRef| add_page(st, None));
    method1(engine, sh, "add_page", |st, _: DocRef, name: Dynamic| add_page(st, as_str(&name)));
    method0(engine, sh, "undo", |st, _: DocRef| history(st, true));
    method0(engine, sh, "redo", |st, _: DocRef| history(st, false));
}

/// `doc.save([path])`: the native format only (`.diagcraft`).
fn save(st: &mut State, path: Option<String>) -> Res<bool> {
    let path = match path.map(PathBuf::from).or_else(|| st.path.clone()) {
        Some(p) => p,
        None => return Err("doc.save() needs a path (the drawing has none yet)".to_owned()),
    };
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext != diagcraft_io::diagcraft::EXTENSION {
        return Err(format!(
            "unsupported format '.{ext}' (supported: .{}; use doc.export_file() for other formats)",
            diagcraft_io::diagcraft::EXTENSION
        ));
    }
    diagcraft_io::file::save(st.doc()?, &path).map_err(|e| format!("save failed: {e}"))?;
    if st.path.is_none() {
        st.path = Some(path);
    }
    Ok(true)
}

/// `doc.export_file(path)` (lDiagrams `doc:export`; `export` is a Rhai keyword): a copy by extension (`.diagcraft`, `.vsdx`, `.svg`, `.png`, `.pdf`).
fn export(st: &mut State, path: &Path) -> Res<Vec<String>> {
    if path.as_os_str().is_empty() {
        return Err("doc.export_file() needs a path".to_owned());
    }
    diagcraft_ops::export_document(st.doc()?, path).map_err(|e| format!("export failed: {e}"))
}

fn files(engine: &mut Engine, sh: &Arc<Shared>) {
    method0(engine, sh, "save", |st, _: DocRef| save(st, None));
    method1(engine, sh, "save", |st, _: DocRef, path: ImmutableString| save(st, Some(path.to_string())));
    let s = Arc::clone(sh);
    engine.register_fn("export_file", move |_: DocRef, path: ImmutableString| -> super::RResult<bool> {
        let warnings = with(&s, |st| export(st, Path::new(path.as_str())))?;
        for w in warnings {
            s.output(&format!("export: {w}"), OutputKind::Info);
        }
        Ok(true)
    });
}

/// `selection.set(shapes)`: one page only; switches to it.
fn select(st: &mut State, shapes: &Dynamic) -> Res<()> {
    let list = shape_list(shapes)?;
    let mut ids: Vec<ShapeId> = Vec::new();
    if let Some(first) = list.first() {
        let page = st.page_index(first.page)?;
        for r in &list {
            if r.page != first.page {
                return Err("selection must be on one page".to_owned());
            }
            st.resolve(*r)?;
            ids.push(r.id);
        }
        if Some(page) != st.current_page_index() {
            st.set_page(page);
        }
    }
    st.selection = ids;
    st.view_dirty = true;
    Ok(())
}

fn add_to_selection(st: &mut State, shapes: &Dynamic) -> Res<()> {
    let mut ids = st.selection();
    for r in shape_list(shapes)? {
        st.resolve(r)?;
        if !ids.contains(&r.id) {
            ids.push(r.id);
        }
    }
    st.selection = ids;
    st.view_dirty = true;
    Ok(())
}

fn selection(engine: &mut Engine, sh: &Arc<Shared>) {
    getter(engine, sh, "count", |st, _: SelectionRef| Ok(count(st.selection().len())));
    method0(engine, sh, "list", |st, _: SelectionRef| {
        let page = st.current_page().ok_or_else(|| "no page".to_owned())?;
        Ok(shape_array(page.id, st.selection()))
    });
    method1(engine, sh, "set", |st, _: SelectionRef, shapes: Dynamic| select(st, &shapes));
    method1(engine, sh, "add", |st, _: SelectionRef, shapes: Dynamic| add_to_selection(st, &shapes));
    method0(engine, sh, "clear", |st, _: SelectionRef| {
        st.selection.clear();
        st.view_dirty = true;
        Ok(())
    });
}
