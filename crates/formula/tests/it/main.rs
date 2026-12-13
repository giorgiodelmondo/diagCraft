//! Formula tests, ported from lDiagrams tests/test_formula.cpp (15 cases, same assertions).
//!
//! The C++ engine tests drove recalculation through undo commands; here the edits are applied to
//! the model directly and announced with `Engine::cells_changed`, which is what the commands did.

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

#[cfg(test)]
mod engine;
#[cfg(test)]
mod eval;
#[cfg(test)]
mod theme;

use diagcraft_formula::{EvalContext, Ref, Sheet, Value, evaluate_formula};
use std::collections::HashMap;

/// Map-backed context for evaluator tests.
#[derive(Default)]
pub struct MapContext {
    pub cells: HashMap<String, Value>,
}

impl EvalContext for MapContext {
    fn reference(&mut self, r: &Ref) -> Value {
        let key = match r.sheet {
            Sheet::Id => format!("Sheet.{}!{}", r.id, r.cell),
            Sheet::Page => format!("ThePage!{}", r.cell),
            _ => r.cell.clone(),
        };
        match self.cells.get(&key) {
            Some(v) => v.clone(),
            None => Value::error(diagcraft_formula::ErrorCode::Ref, key),
        }
    }
}

pub fn eval(f: &str) -> Value {
    evaluate_formula(f, &mut MapContext::default())
}

pub fn eval_in(f: &str, ctx: &mut MapContext) -> Value {
    evaluate_formula(f, ctx)
}

pub fn near(a: f64, b: f64) -> bool {
    near_eps(a, b, 1e-9)
}

pub fn near_eps(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}
