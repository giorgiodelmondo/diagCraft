//! `import "name" as m;` (lDiagrams' `require`): modules from the script folders' `lib/`, loaded
//! once per runtime. Nothing else on disk can be imported.

use std::sync::Arc;

use rhai::module_resolvers::ModuleResolver;
use rhai::{Engine, EvalAltResult, Module, Position, Scope, Shared as RhaiShared};

use crate::paths::find_module;
use crate::state::{Shared, lock};

pub(crate) struct LibModules(pub Arc<Shared>);

impl ModuleResolver for LibModules {
    fn resolve(
        &self,
        engine: &Engine,
        _source: Option<&str>,
        path: &str,
        pos: Position,
    ) -> Result<RhaiShared<Module>, Box<EvalAltResult>> {
        if let Some(m) = lock(&self.0.modules).get(path) {
            return Ok(RhaiShared::clone(m));
        }
        let roots = lock(&self.0.state).roots.clone();
        let fail =
            |e: String| -> Box<EvalAltResult> { EvalAltResult::ErrorInModule(path.to_owned(), e.into(), pos).into() };
        let Some(file) = find_module(&roots, path) else {
            return Err(EvalAltResult::ErrorModuleNotFound(
                format!("{path} (not found in the script library folders)"),
                pos,
            )
            .into());
        };
        let code = std::fs::read_to_string(&file).map_err(|e| fail(format!("cannot open {}: {e}", file.display())))?;
        let mut ast = engine.compile(crate::strip_shebang(&code)).map_err(|e| fail(e.to_string()))?;
        ast.set_source(file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()));
        let module: RhaiShared<Module> = Module::eval_ast_as_new(Scope::new(), &ast, engine)?.into();
        lock(&self.0.modules).insert(path.to_owned(), RhaiShared::clone(&module));
        Ok(module)
    }
}
