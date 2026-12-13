//! DiagCraft symbol generators.
//!
//! A sandboxed Rhai host (the port of lDiagrams `src/library/LuaGenerator` + `lua/symhelpers.lua`)
//! used for:
//! - parametric library symbols: a library's `generators.rhai` defines generator functions that take
//!   a parameter map and return one symbol in the library JSON format (`size`, `graphics`,
//!   `styles`, `pins`, ...), see [`ScriptHost::call`];
//! - the built-in library sources (`libs/_src/build.rhai`), whose result is the JSON of every
//!   built-in library ([`ScriptHost::run`] with an include resolver, see [`generate_libraries`]).
//!
//! Values cross the boundary as `serde_json::Value`, in exactly the JSON shape of the library files,
//! so this crate knows nothing about the symbol types of `diagcraft-library`.
//!
//! # The script environment
//!
//! Besides Rhai's standard library (no file, network or `eval` access; `print` / `debug` are
//! discarded) every script sees:
//! - `G`: the pin grid, 2.54 mm (also `S::G`); a local variable named `G` takes precedence;
//! - `S::...`: the symbol drawing helpers (`S::line`, `S::rect`, `S::pin`, `S::join`, ...), see
//!   [`helpers`];
//! - `math::...`: Lua's `math` library (`math::floor` / `math::ceil` return integers, `math::min` /
//!   `math::max` take any number of arguments, `math::pi`, ...);
//! - `tostring(v)` / `tonumber(v)` with Lua semantics (`tostring(4.0) == "4.0"`, `%.14g` floats);
//! - with an include resolver: `include("name")` (runs script `name` and returns its value) and
//!   `import "name" as M;` (script `name` as a module: its functions and exported variables).
//!
//! A generators script defines one top-level function per generator, taking the parameter map
//! (values may be strings from the UI) and returning the symbol map; helper functions are marked
//! `private`:
//!
//! ```rhai
//! private fn int(v, d, lo, hi) { ... }
//!
//! // Busbar with an incomer on top and n outgoing feeders. params: n
//! fn busbar(p) {
//!     let n = int(p.n, 4, 1, 32);
//!     ...
//!     #{ size: [w, h], graphics: g, pins: pins }
//! }
//! ```

pub mod helpers;

mod convert;
mod fmt;
mod libs;
mod native;

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use rhai::module_resolvers::ModuleResolver;
use rhai::{
    AST, CallFnOptions, Dynamic, Engine, EvalAltResult, FnAccess, Module, NativeCallContext, Position, Scope,
    Shared as RhaiShared,
};
use serde_json::{Map, Value};

pub use libs::{
    BUILD_OPERATION_LIMIT, GenerateError, GeneratedLibrary, generate_libraries, host_for_dir, split_libraries,
    to_json_string, write_libraries,
};

/// Errors from compiling or running a script.
#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
    #[error("{0}")]
    Compile(String),
    #[error("{0}")]
    Runtime(String),
    #[error("no generator named `{0}`")]
    NoGenerator(String),
    #[error("{0}")]
    Include(String),
}

/// Resolves `include("name")` to the source text of `name`.
pub type IncludeResolver = Box<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// The default operation budget of one `run` / `call`.
pub const DEFAULT_OPERATION_LIMIT: u64 = 50_000_000;
/// Nesting limit of script function calls.
pub const MAX_CALL_LEVELS: usize = 64;
/// Nesting limit of `include` / `import`.
pub const MAX_INCLUDE_DEPTH: usize = 16;
/// Longest string a script may build (bytes).
pub const MAX_STRING_SIZE: usize = 1 << 21;
/// Largest array a script may build.
pub const MAX_ARRAY_SIZE: usize = 1 << 17;
/// Largest map a script may build.
pub const MAX_MAP_SIZE: usize = 1 << 17;

type SharedResolver = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// State shared between the host and the engine callbacks.
#[derive(Default)]
struct Shared {
    resolver: RwLock<Option<SharedResolver>>,
    /// Remaining operations of the current `run` / `call` (nested `include`s / `import`s draw
    /// from the same budget).
    budget: AtomicI64,
    include_depth: AtomicUsize,
}

impl Shared {
    fn resolve(&self, name: &str) -> Result<String, String> {
        if name.contains("..") {
            return Err(format!("include(\"{name}\"): invalid name"));
        }
        let resolver = self.resolver.read().map_err(|_| "include resolver poisoned".to_string())?.clone();
        match resolver {
            Some(r) => r(name).map_err(|e| format!("include(\"{name}\"): {e}")),
            None => Err("include() is not available here".into()),
        }
    }

    /// Enters an `include` / `import`; the guard leaves it.
    fn enter(&self) -> Result<DepthGuard<'_>, String> {
        let d = self.include_depth.fetch_add(1, Ordering::SeqCst);
        let guard = DepthGuard(&self.include_depth);
        if d >= MAX_INCLUDE_DEPTH {
            return Err("include nesting too deep".into());
        }
        Ok(guard)
    }
}

struct DepthGuard<'a>(&'a AtomicUsize);

impl Drop for DepthGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// `import "name" as M;` through the include resolver.
struct IncludeModules(Arc<Shared>);

impl ModuleResolver for IncludeModules {
    fn resolve(
        &self,
        engine: &Engine,
        _: Option<&str>,
        path: &str,
        pos: Position,
    ) -> Result<RhaiShared<Module>, Box<EvalAltResult>> {
        let fail =
            |e: String| -> Box<EvalAltResult> { EvalAltResult::ErrorInModule(path.to_string(), e.into(), pos).into() };
        let _guard = self.0.enter().map_err(fail)?;
        let src = self.0.resolve(path).map_err(fail)?;
        let mut ast = engine.compile(&src).map_err(|e| fail(e.to_string()))?;
        ast.set_source(path);
        let module = Module::eval_ast_as_new(Scope::new(), &ast, engine)?;
        Ok(module.into())
    }
}

/// A sandboxed script host: no file or network access; operations, call depth, string, array and
/// map sizes are bounded. The symbol helpers are available to every script as `S`.
pub struct ScriptHost {
    engine: Engine,
    shared: Arc<Shared>,
    limit: u64,
    /// Generator name -> the script defining it and the function name.
    generators: HashMap<String, (Arc<AST>, String)>,
}

impl Default for ScriptHost {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptHost {
    /// A host with the default limits (50 million operations per call).
    pub fn new() -> Self {
        let shared = Arc::new(Shared::default());
        let engine = make_engine(&shared, DEFAULT_OPERATION_LIMIT);
        ScriptHost { engine, shared, limit: DEFAULT_OPERATION_LIMIT, generators: HashMap::new() }
    }

    /// Enables `include("name")` (and `import "name" as M;`) in scripts run afterwards.
    pub fn set_include_resolver(&mut self, resolver: IncludeResolver) {
        if let Ok(mut slot) = self.shared.resolver.write() {
            *slot = Some(Arc::from(resolver));
        }
    }

    /// The operation budget of one `run` / `call` (0 = the default).
    pub fn set_operation_limit(&mut self, operations: u64) {
        self.limit = if operations > 0 { operations } else { DEFAULT_OPERATION_LIMIT };
        self.engine.set_max_operations(self.limit);
    }

    fn arm(&self) {
        self.shared.budget.store(i64::try_from(self.limit).unwrap_or(i64::MAX), Ordering::SeqCst);
        self.shared.include_depth.store(0, Ordering::SeqCst);
    }

    /// Runs a script and returns its result (the value of its last statement) as JSON. The
    /// generator functions a script defines (public functions with one parameter) are remembered
    /// for [`ScriptHost::call`]; a later script replaces generators of the same name.
    pub fn run(&mut self, source: &str, chunk_name: &str) -> Result<Value, ScriptError> {
        let mut ast = self.engine.compile(source).map_err(|e| ScriptError::Compile(format!("{chunk_name}: {e}")))?;
        ast.set_source(chunk_name);
        self.arm();
        let result: Dynamic = self.engine.eval_ast(&ast).map_err(|e| runtime(chunk_name, &e))?;
        let ast = Arc::new(ast);
        for f in ast.iter_functions() {
            if f.access != FnAccess::Private && f.params.len() == 1 {
                let name = self.generator_name(f.name);
                self.generators.insert(name, (Arc::clone(&ast), f.name.to_string()));
            }
        }
        Ok(convert::to_json(&result))
    }

    /// The generator name of script function `f`: a generator whose name is a Rhai keyword
    /// (`switch`, `loop`, ...) is written with a trailing underscore (`fn switch_(p)`).
    fn generator_name(&self, f: &str) -> String {
        if let Some(base) = f.strip_suffix('_')
            && !base.is_empty()
            && self.engine.compile(format!("fn {base}(p) {{}}")).is_err()
        {
            return base.to_string();
        }
        f.to_string()
    }

    /// Whether a generator `name` was defined by the scripts run so far.
    pub fn has_generator(&self, name: &str) -> bool {
        self.generators.contains_key(name)
    }

    /// The names of the generators defined so far (sorted).
    pub fn generator_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.generators.keys().cloned().collect();
        v.sort();
        v
    }

    /// Calls generator `name` with `params` and returns the symbol it builds (library JSON shape).
    pub fn call(&self, name: &str, params: &Map<String, Value>) -> Result<Value, ScriptError> {
        let (ast, fn_name) = self.generators.get(name).ok_or_else(|| ScriptError::NoGenerator(name.to_string()))?;
        self.arm();
        let arg = Dynamic::from_map(convert::map_from_json(params));
        let options = CallFnOptions::new().eval_ast(false).rewind_scope(true);
        let result: Dynamic = self
            .engine
            .call_fn_with_options(options, &mut Scope::new(), ast, fn_name, (arg,))
            .map_err(|e| runtime(name, &e))?;
        if !(result.is_map() || result.is_array()) {
            return Err(ScriptError::Runtime(format!("generator \"{name}\" did not return a map")));
        }
        Ok(convert::to_json(&result))
    }
}

fn runtime(chunk: &str, e: &EvalAltResult) -> ScriptError {
    let msg = match e {
        EvalAltResult::ErrorTooManyOperations(_) | EvalAltResult::ErrorTerminated(..) => {
            format!("{chunk}: operation limit exceeded")
        }
        _ => format!("{chunk}: {e}"),
    };
    ScriptError::Runtime(msg)
}

fn include(shared: &Arc<Shared>, ctx: &NativeCallContext, name: &str) -> Result<Dynamic, Box<EvalAltResult>> {
    let _guard = shared.enter()?;
    let src = shared.resolve(name)?;
    let engine = ctx.engine();
    let mut ast = engine.compile(&src).map_err(|e| format!("{name}: {e}"))?;
    ast.set_source(name);
    engine.eval_ast::<Dynamic>(&ast)
}

#[allow(deprecated)] // `on_var` is marked volatile, not deprecated
fn make_engine(shared: &Arc<Shared>, limit: u64) -> Engine {
    let mut engine = Engine::new();
    engine.set_module_resolver(IncludeModules(Arc::clone(shared)));
    engine.disable_symbol("eval");
    engine.on_print(|_| {});
    engine.on_debug(|_, _, _| {});
    engine.set_max_operations(limit);
    engine.set_max_call_levels(MAX_CALL_LEVELS);
    engine.set_max_expr_depths(256, 128);
    engine.set_max_string_size(MAX_STRING_SIZE);
    engine.set_max_array_size(MAX_ARRAY_SIZE);
    engine.set_max_map_size(MAX_MAP_SIZE);
    engine.set_max_modules(256);

    // One budget across nested evaluations (`include`, `import`).
    let budget = Arc::clone(shared);
    engine.on_progress(move |_| if budget.shared_budget_exhausted() { Some(Dynamic::UNIT) } else { None });

    // `G`: the pin grid, unless a variable of that name is in scope.
    engine.on_var(|name, _, ctx| {
        if name == "G" && !ctx.scope().contains("G") {
            return Ok(Some(Dynamic::from_float(helpers::G)));
        }
        Ok(None)
    });

    let mut globals = Module::new();
    native::register_globals(&mut globals);
    let inc = Arc::clone(shared);
    globals.set_native_fn("include", move |ctx: NativeCallContext, name: &str| include(&inc, &ctx, name));
    engine.register_global_module(globals.into());
    engine.register_static_module("S", helpers::module().into());
    engine.register_static_module("math", native::math_module().into());
    engine
}

impl Shared {
    fn shared_budget_exhausted(&self) -> bool {
        self.budget.fetch_sub(1, Ordering::Relaxed) <= 0
    }
}
