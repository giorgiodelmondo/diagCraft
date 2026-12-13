//! The script API (lDiagrams `Bindings.cpp`): `Shape`, `Page`, `doc`, `selection`, `app` and `ld`
//! as Rhai custom types with properties and methods.
//!
//! Every function resolves its handle against the document on each call; mutations go through
//! [`State::mutate`], so a whole run is one undo step. Handles are passed by value (they are
//! copyable references), which keeps every function callable on constants and loop variables.

mod app;
mod document;
mod ld;
mod page;
mod shape;

use std::sync::Arc;

use rhai::{Dynamic, Engine, EvalAltResult};

use crate::handles::{ActionsRef, AppRef, DataRef, DocRef, LdRef, PageRef, SelectionRef, ShapeRef};
use crate::state::{Shared, State, lock};

pub(crate) type RResult<T> = Result<T, Box<EvalAltResult>>;
/// What the API functions return before the conversion into a script error.
pub(crate) type Res<T> = Result<T, String>;

/// Runs `f` on the locked state; its error becomes a script error.
pub(crate) fn with<R>(sh: &Shared, f: impl FnOnce(&mut State) -> Res<R>) -> RResult<R> {
    let mut st = lock(&sh.state);
    f(&mut st).map_err(Into::into)
}

/// Registers every type and function.
pub(crate) fn register(engine: &mut Engine, sh: &Arc<Shared>) {
    engine
        .register_type_with_name::<ShapeRef>("Shape")
        .register_type_with_name::<PageRef>("Page")
        .register_type_with_name::<DocRef>("Document")
        .register_type_with_name::<SelectionRef>("Selection")
        .register_type_with_name::<AppRef>("App")
        .register_type_with_name::<ActionsRef>("Actions")
        .register_type_with_name::<LdRef>("Ld")
        .register_type_with_name::<DataRef>("ShapeData");
    display_fns::<ShapeRef>(engine, sh);
    display_fns::<PageRef>(engine, sh);
    display_fns::<DocRef>(engine, sh);
    display_fns::<SelectionRef>(engine, sh);
    display_fns::<AppRef>(engine, sh);
    display_fns::<ActionsRef>(engine, sh);
    display_fns::<LdRef>(engine, sh);
    display_fns::<DataRef>(engine, sh);
    shape::register(engine, sh);
    page::register(engine, sh);
    document::register(engine, sh);
    app::register(engine, sh);
    ld::register(engine, sh);
}

/// `to_string` / `to_debug` (print, string interpolation) of a handle type.
fn display_fns<T: Clone + Send + Sync + 'static>(engine: &mut Engine, sh: &Arc<Shared>) {
    for name in ["to_string", "to_debug"] {
        let s = Arc::clone(sh);
        engine.register_fn(name, move |v: T| display(&lock(&s.state), &Dynamic::from(v)));
    }
}

/// How a value prints: handles describe what they point to (`Shape(Rectangle "LNA" 1a2b3c4d)`).
pub(crate) fn display(st: &State, v: &Dynamic) -> String {
    if let Some(r) = v.clone().try_cast::<ShapeRef>() {
        let short: String = r.id.to_string().chars().take(8).collect();
        return match st.resolve(r) {
            Ok((_, _, s)) => {
                let text: String = s.text.chars().take(24).collect();
                format!("Shape({} \"{text}\" {short})", s.kind.name())
            }
            Err(_) => format!("Shape(deleted {})", r.id),
        };
    }
    if let Some(p) = v.clone().try_cast::<PageRef>() {
        return match st.page(p) {
            Ok((_, page)) => format!("Page(\"{}\")", page.name),
            Err(_) => "Page(deleted)".to_owned(),
        };
    }
    if v.is::<DocRef>() {
        return format!("Document({} page(s))", st.doc().map_or(0, |d| d.pages.len()));
    }
    if v.is::<SelectionRef>() {
        return format!("Selection({})", st.selection().len());
    }
    if let Some(d) = v.clone().try_cast::<DataRef>() {
        return format!("ShapeData({})", d.prefix);
    }
    if v.is::<AppRef>() {
        return "App".to_owned();
    }
    if v.is::<ActionsRef>() {
        return "Actions".to_owned();
    }
    if v.is::<LdRef>() {
        return "ld".to_owned();
    }
    v.to_string()
}

// --- registration helpers -------------------------------------------------------------------

/// `get$name`: a property getter.
fn getter<T, R>(engine: &mut Engine, sh: &Arc<Shared>, name: &str, f: fn(&mut State, T) -> Res<R>)
where
    T: Clone + Send + Sync + 'static,
    R: Clone + Send + Sync + 'static,
{
    method0(engine, sh, &format!("get${name}"), f);
}

/// `set$name`: a property setter (any value; the function checks it).
fn setter<T>(engine: &mut Engine, sh: &Arc<Shared>, name: &str, f: fn(&mut State, T, Dynamic) -> Res<()>)
where
    T: Clone + Send + Sync + 'static,
{
    method1(engine, sh, &format!("set${name}"), f);
}

fn method0<T, R>(engine: &mut Engine, sh: &Arc<Shared>, name: &str, f: fn(&mut State, T) -> Res<R>)
where
    T: Clone + Send + Sync + 'static,
    R: Clone + Send + Sync + 'static,
{
    let s = Arc::clone(sh);
    engine.register_fn(name, move |t: T| -> RResult<R> { with(&s, |st| f(st, t)) });
}

fn method1<T, A, R>(engine: &mut Engine, sh: &Arc<Shared>, name: &str, f: fn(&mut State, T, A) -> Res<R>)
where
    T: Clone + Send + Sync + 'static,
    A: Clone + Send + Sync + 'static,
    R: Clone + Send + Sync + 'static,
{
    let s = Arc::clone(sh);
    engine.register_fn(name, move |t: T, a: A| -> RResult<R> { with(&s, |st| f(st, t, a)) });
}

fn method2<T, A, B, R>(engine: &mut Engine, sh: &Arc<Shared>, name: &str, f: fn(&mut State, T, A, B) -> Res<R>)
where
    T: Clone + Send + Sync + 'static,
    A: Clone + Send + Sync + 'static,
    B: Clone + Send + Sync + 'static,
    R: Clone + Send + Sync + 'static,
{
    let s = Arc::clone(sh);
    engine.register_fn(name, move |t: T, a: A, b: B| -> RResult<R> { with(&s, |st| f(st, t, a, b)) });
}

fn method3<T, A, B, C, R>(engine: &mut Engine, sh: &Arc<Shared>, name: &str, f: fn(&mut State, T, A, B, C) -> Res<R>)
where
    T: Clone + Send + Sync + 'static,
    A: Clone + Send + Sync + 'static,
    B: Clone + Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
    R: Clone + Send + Sync + 'static,
{
    let s = Arc::clone(sh);
    engine.register_fn(name, move |t: T, a: A, b: B, c: C| -> RResult<R> { with(&s, |st| f(st, t, a, b, c)) });
}

/// A shape handle, or `()` (Lua `nil`).
pub(crate) fn shape_or_unit(r: Option<ShapeRef>) -> Dynamic {
    r.map_or(Dynamic::UNIT, Dynamic::from)
}

/// An array of shape handles on `page`.
pub(crate) fn shape_array(
    page: diagcraft_model::PageId,
    ids: impl IntoIterator<Item = diagcraft_model::ShapeId>,
) -> rhai::Array {
    ids.into_iter().map(|id| Dynamic::from(ShapeRef { page, id })).collect()
}
