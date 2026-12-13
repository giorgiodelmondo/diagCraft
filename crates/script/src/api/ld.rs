//! `ld`: events, transactions, user errors, running other scripts, symbol search, units, and the
//! file / environment access of trusted scripts.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use diagcraft_model::ShapeId;
use rhai::{Array, Dynamic, Engine, EvalAltResult, FnPtr, ImmutableString, Map, NativeCallContext, Position, Scope};

use super::{RResult, Res, getter, method0, method1, method2, shape_or_unit, with};
use crate::handles::LdRef;
use crate::paths::find_script;
use crate::state::{Handler, Shared, State, lock};
use crate::values::{json_to_dynamic, num};

/// The events `ld.on` accepts.
pub(crate) const EVENTS: [&str; 5] =
    ["document_changed", "selection_changed", "shape_added", "shape_removed", "before_save"];

pub(super) fn register(engine: &mut Engine, sh: &Arc<Shared>) {
    helpers(engine, sh);
    events(engine, sh);
    control(engine, sh);
    trusted(engine, sh);
}

fn helpers(engine: &mut Engine, sh: &Arc<Shared>) {
    getter(engine, sh, "version", |_, _: LdRef| Ok(super::app::VERSION.to_owned()));
    method1(engine, sh, "shape", |st, _: LdRef, id: ImmutableString| {
        Ok(shape_or_unit(ShapeId::parse(&id).and_then(|id| st.shape_by_id(id))))
    });
    method1(engine, sh, "search_symbols", |st, _: LdRef, q: ImmutableString| Ok(search(st, &q, 20)));
    method2(engine, sh, "search_symbols", |st, _: LdRef, q: ImmutableString, limit: Dynamic| {
        // a result count
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let limit = num(&limit, "limit")?.clamp(1.0, 1000.0) as usize;
        Ok(search(st, &q, limit))
    });
    method1(engine, sh, "inch", |_, _: LdRef, v: Dynamic| Ok(num(&v, "inches")? * 25.4));
    method1(engine, sh, "pt", |_, _: LdRef, v: Dynamic| Ok(num(&v, "points")? * 25.4 / 72.0));
    method0(engine, sh, "time", |_, _: LdRef| {
        Ok(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()))
    });
    let s = Arc::clone(sh);
    engine.register_fn("clock", move |_: LdRef| s.started.elapsed().as_secs_f64());
    engine.register_fn("user_error", |_: LdRef, msg: ImmutableString| -> RResult<()> { Err(user_error(&msg)) });
}

fn search(st: &State, query: &str, limit: usize) -> Dynamic {
    json_to_dynamic(&diagcraft_ops::search_symbols(&st.catalog, query, limit))
}

/// The error `ld.user_error(msg)` raises: `#{ message, user: true }`, catchable by `try`.
pub(crate) fn user_error(msg: &str) -> Box<EvalAltResult> {
    let mut m = Map::new();
    m.insert("message".into(), msg.into());
    m.insert("user".into(), true.into());
    Box::new(EvalAltResult::ErrorRuntime(Dynamic::from_map(m), Position::NONE))
}

fn on(st: &mut State, event: &str, f: FnPtr) -> Res<i64> {
    if !EVENTS.contains(&event) {
        return Err(format!("unknown event '{event}' (known: {})", EVENTS.join(", ")));
    }
    let ast = st.ast.clone().ok_or_else(|| "ld.on: no running script".to_owned())?;
    if (event == "shape_added" || event == "shape_removed") && !st.events.track_shapes {
        st.events.track_shapes = true;
        st.events.known = st.all_shapes();
    }
    st.events.next_id += 1;
    let id = st.events.next_id;
    st.events.handlers.entry(event.to_owned()).or_default().push(Handler { id, f, ast });
    Ok(id)
}

fn off(st: &mut State, id: i64) -> bool {
    for list in st.events.handlers.values_mut() {
        if let Some(i) = list.iter().position(|h| h.id == id) {
            list.remove(i);
            return true;
        }
    }
    false
}

fn events(engine: &mut Engine, sh: &Arc<Shared>) {
    method2(engine, sh, "on", |st, _: LdRef, event: ImmutableString, f: FnPtr| on(st, &event, f));
    method1(engine, sh, "off", |st, _: LdRef, id: i64| Ok(off(st, id)));
}

/// `ld.transaction([name,] fn)`: at the top level its own undo step (what the run changed before
/// becomes one step first), nested it joins its parent; rolled back when `fn` fails, and the
/// error raised again.
fn transaction(ctx: &NativeCallContext, sh: &Shared, name: &str, f: &FnPtr) -> RResult<Dynamic> {
    let (top, snapshot) = with(sh, |st| {
        let top = st.explicit == 0;
        let snapshot = if top {
            st.commit_implicit()?;
            None
        } else {
            Some(st.doc()?.clone())
        };
        st.explicit += 1;
        Ok((top, snapshot))
    })?;
    let result = f.call_within_context::<Dynamic>(ctx, ());
    let mut st = lock(&sh.state);
    st.explicit = st.explicit.saturating_sub(1);
    let ok = result.is_ok();
    if let Some(ed) = st.editor.as_mut() {
        match (top, ok, snapshot) {
            (true, true, _) => {
                ed.session.commit_preview(name);
                ed.session.begin_preview();
            }
            (true, false, _) => {
                ed.session.cancel_preview();
                ed.session.begin_preview();
            }
            (false, false, Some(doc)) => ed.session.preview_replace(doc),
            (false, _, _) => {}
        }
    }
    result
}

/// `ld.run_script(path [, args])`: runs a script file fresh, in the current transaction; `ARGS`
/// holds `args`. Relative paths are looked up in the script folders; absolute ones need the
/// file permission.
fn run_script(ctx: &NativeCallContext, sh: &Shared, path: &str, args: Array) -> RResult<Dynamic> {
    let (roots, files) = with(sh, |st| Ok((st.roots.clone(), st.permissions.files)))?;
    let found =
        find_script(&roots, path, files).ok_or_else(|| format!("script '{path}' not found in the script folders"))?;
    let code = std::fs::read_to_string(&found).map_err(|e| format!("cannot open {}: {e}", found.display()))?;
    let engine = ctx.engine();
    let mut ast = engine.compile(crate::strip_shebang(&code))?;
    ast.set_source(found.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()));
    let mut scope = Scope::new();
    scope.push("ARGS", args);
    engine.eval_ast_with_scope::<Dynamic>(&mut scope, &ast)
}

fn control(engine: &mut Engine, sh: &Arc<Shared>) {
    let s = Arc::clone(sh);
    engine.register_fn("transaction", move |ctx: NativeCallContext, _: LdRef, f: FnPtr| {
        transaction(&ctx, &s, "Script Transaction", &f)
    });
    let s = Arc::clone(sh);
    engine.register_fn("transaction", move |ctx: NativeCallContext, _: LdRef, name: ImmutableString, f: FnPtr| {
        transaction(&ctx, &s, &name, &f)
    });
    let s = Arc::clone(sh);
    engine.register_fn("run_script", move |ctx: NativeCallContext, _: LdRef, path: ImmutableString| {
        run_script(&ctx, &s, &path, Array::new())
    });
    let s = Arc::clone(sh);
    engine.register_fn("run_script", move |ctx: NativeCallContext, _: LdRef, path: ImmutableString, args: Array| {
        run_script(&ctx, &s, &path, args)
    });
}

fn needs_files(st: &State, what: &str) -> Res<()> {
    if st.permissions.files { Ok(()) } else { Err(format!("{what} is not permitted for untrusted scripts")) }
}

/// File and environment access, for trusted scripts only (lDiagrams' `io` and full `os`).
fn trusted(engine: &mut Engine, sh: &Arc<Shared>) {
    getter(engine, sh, "trusted", |st, _: LdRef| Ok(st.permissions.files));
    method1(engine, sh, "read_file", |st, _: LdRef, path: ImmutableString| {
        needs_files(st, "ld.read_file")?;
        std::fs::read_to_string(path.as_str()).map_err(|e| format!("cannot read {path}: {e}"))
    });
    method2(engine, sh, "write_file", |st, _: LdRef, path: ImmutableString, text: ImmutableString| {
        needs_files(st, "ld.write_file")?;
        std::fs::write(path.as_str(), text.as_bytes()).map_err(|e| format!("cannot write {path}: {e}"))
    });
    method1(engine, sh, "getenv", |st, _: LdRef, name: ImmutableString| {
        needs_files(st, "ld.getenv")?;
        Ok(std::env::var(name.as_str()).map_or(Dynamic::UNIT, Dynamic::from))
    });
}
