//! `app`: version, the current page, the command palette's actions and the host's file dialog.

use std::sync::Arc;

use diagcraft_engine::CommandSpec;
use rhai::{Array, Dynamic, Engine, FnPtr, ImmutableString, Map, NativeCallContext};

use super::{RResult, Res, getter, method0, method1, setter, with};
use crate::handles::{ActionsRef, AppRef, DocRef, PageRef, SelectionRef};
use crate::state::{ScriptAction, Shared, State};
use crate::values::{Opts, as_str};

pub(super) fn register(engine: &mut Engine, sh: &Arc<Shared>) {
    properties(engine, sh);
    actions(engine, sh);
}

/// The DiagCraft version scripts see as `app.version` and `ld.version`.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

fn set_page(st: &mut State, v: &Dynamic) -> Res<()> {
    let index = if let Some(p) = v.clone().try_cast::<PageRef>() {
        st.page(p)?.0
    } else {
        let i = v.as_int().map_err(|_| "app.page_index is a 1-based page number".to_owned())?;
        usize::try_from(i).ok().and_then(|i| i.checked_sub(1)).ok_or_else(|| "no such page".to_owned())?
    };
    if index >= st.doc()?.pages.len() {
        return Err("no such page".to_owned());
    }
    st.set_page(index);
    Ok(())
}

fn properties(engine: &mut Engine, sh: &Arc<Shared>) {
    getter(engine, sh, "version", |_, _: AppRef| Ok(VERSION.to_owned()));
    getter(engine, sh, "headless", |st, _: AppRef| Ok(st.host.is_headless()));
    getter(engine, sh, "document", |_, _: AppRef| Ok(DocRef));
    getter(engine, sh, "selection", |_, _: AppRef| Ok(SelectionRef));
    getter(engine, sh, "actions", |_, _: AppRef| Ok(ActionsRef));
    getter(engine, sh, "page", |st, _: AppRef| Ok(st.current_page().map_or(Dynamic::UNIT, Dynamic::from)));
    setter(engine, sh, "page", |st, _: AppRef, v| set_page(st, &v));
    getter(engine, sh, "page_index", |st, _: AppRef| {
        Ok(st.current_page_index().map_or(0, |i| i64::try_from(i).unwrap_or(i64::MAX) + 1))
    });
    setter(engine, sh, "page_index", |st, _: AppRef, v| set_page(st, &v));
    method0(engine, sh, "open_file_dialog", |st, _: AppRef| Ok(open_file(st, &Map::new())));
    method1(engine, sh, "open_file_dialog", |st, _: AppRef, spec: Map| Ok(open_file(st, &spec)));
    method1(engine, sh, "register_action", register_action);
}

/// `app.open_file_dialog(#{ title, filter })`: the chosen path, `()` when cancelled or headless.
/// Only the path: reading stays with the caller's permissions.
fn open_file(st: &mut State, spec: &Map) -> Dynamic {
    let o = Opts::new(spec);
    let title = o.str("title").ok().flatten().unwrap_or_else(|| "Open".to_owned());
    let filter = o.str("filter").ok().flatten().unwrap_or_default();
    st.host.choose_open_file(&title, &filter).map_or(Dynamic::UNIT, Dynamic::from)
}

/// `app.register_action(#{ id, title, category, keywords, shortcut, run })`.
fn register_action(st: &mut State, _: AppRef, spec: Map) -> Res<bool> {
    let o = Opts::new(&spec);
    let id = o.str("id")?.filter(|id| !id.is_empty()).ok_or_else(|| "register_action: 'id' is required".to_owned())?;
    let f = o
        .get("run")
        .and_then(|v| v.clone().try_cast::<FnPtr>())
        .ok_or_else(|| "register_action: 'run' must be a function".to_owned())?;
    let keywords: Vec<String> = match o.get("keywords") {
        Some(v) if v.is_array() => v.clone().into_array().unwrap_or_default().iter().filter_map(as_str).collect(),
        Some(v) => as_str(v).unwrap_or_default().split(',').map(str::to_owned).collect(),
        None => Vec::new(),
    };
    let spec = CommandSpec {
        title: o.str("title")?.unwrap_or_else(|| id.clone()),
        category: o.str("category")?.unwrap_or_else(|| "Script".to_owned()),
        keywords: keywords.iter().map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()).collect(),
        shortcut: o.str("shortcut")?.filter(|s| !s.is_empty()),
        id,
    };
    let ast = st.ast.clone().ok_or_else(|| "register_action: no running script".to_owned())?;
    st.actions.retain(|a| a.spec.id != spec.id);
    st.host.action_registered(&spec);
    st.actions.push(ScriptAction { spec, f, ast });
    Ok(true)
}

fn action_map(spec: &CommandSpec, script: bool) -> Dynamic {
    let mut m = Map::new();
    m.insert("id".into(), spec.id.clone().into());
    m.insert("title".into(), spec.title.clone().into());
    m.insert("category".into(), spec.category.clone().into());
    m.insert("shortcut".into(), spec.shortcut.clone().unwrap_or_default().into());
    m.insert("keywords".into(), spec.keywords.iter().map(|k| Dynamic::from(k.clone())).collect::<Array>().into());
    m.insert("script".into(), script.into());
    Dynamic::from_map(m)
}

fn actions(engine: &mut Engine, sh: &Arc<Shared>) {
    method0(engine, sh, "list", |st, _: ActionsRef| {
        let mut out: Array = st.host.commands().iter().map(|c| action_map(c, false)).collect();
        out.extend(st.actions.iter().map(|a| action_map(&a.spec, true)));
        Ok(out)
    });
    let s = Arc::clone(sh);
    engine.register_fn("trigger", move |ctx: NativeCallContext, _: ActionsRef, id: ImmutableString| {
        trigger(&ctx, &s, &id)
    });
}

/// `app.actions.trigger(id)`: a script action runs inside the current run (its errors go to the
/// caller); a host command runs as its own undo step.
fn trigger(ctx: &NativeCallContext, sh: &Shared, id: &str) -> RResult<bool> {
    let action = with(sh, |st| Ok(st.actions.iter().find(|a| a.spec.id == id).cloned()))?;
    if let Some(a) = action {
        let _: Dynamic = a.f.call(ctx.engine(), &a.ast, ())?;
        return Ok(true);
    }
    with(sh, |st| trigger_host(st, id))
}

fn trigger_host(st: &mut State, id: &str) -> Res<bool> {
    if !st.host.commands().iter().any(|c| c.id == id) {
        return Err(format!("unknown action '{id}'"));
    }
    if st.explicit > 0 {
        return Err("host actions are not allowed inside ld.transaction()".to_owned());
    }
    let label = st.label.clone();
    let (page, selection, dirty) = (st.page, st.selection.clone(), st.view_dirty);
    let ed = st.editor.as_mut().ok_or_else(|| "no document".to_owned())?;
    ed.session.commit_preview(&label);
    if dirty {
        ed.set_page(page);
        ed.set_selection(&selection);
    }
    let done = st.host.trigger(ed, id);
    ed.session.begin_preview();
    st.page = ed.page_index();
    st.selection = ed.selection();
    st.view_dirty = false;
    Ok(done)
}
