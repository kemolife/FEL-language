use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::value::Value;

// ── Types ─────────────────────────────────────────────────────────────────────

/// A lexical scope, optionally chained to an outer (parent) scope.
/// This is the Rust port of `Environment.php`.
#[derive(Debug)]
pub struct Scope {
    vars: HashMap<String, Value>,
    parent: Option<Env>,
}

/// A shared, mutable reference to a `Scope`.
/// Cloning an `Env` clones the pointer, not the scope itself.
pub type Env = Rc<RefCell<Scope>>;

// ── Free functions ────────────────────────────────────────────────────────────

/// Create a fresh top-level (global) scope with no parent.
pub fn new_global() -> Env {
    Rc::new(RefCell::new(Scope {
        vars: HashMap::new(),
        parent: None,
    }))
}

/// Create a child scope that has `outer` as its parent.
/// This is the port of `Environment::enclosed($outer)`.
pub fn enclosed(outer: &Env) -> Env {
    Rc::new(RefCell::new(Scope {
        vars: HashMap::new(),
        parent: Some(Rc::clone(outer)),
    }))
}

/// Look up `name`, walking the parent chain until found.
/// Returns `None` if the name is not bound in any enclosing scope.
/// Port of `Environment::get()`.
pub fn get(env: &Env, name: &str) -> Option<Value> {
    let scope = env.borrow();
    match scope.vars.get(name) {
        Some(v) => Some(v.clone()),
        None => scope.parent.as_ref().and_then(|p| get(p, name)),
    }
}

/// Bind `name` to `val` in the *current* (innermost) scope.
/// Shadows any outer binding.
/// Port of `Environment::set()`.
pub fn set(env: &Env, name: &str, val: Value) {
    env.borrow_mut().vars.insert(name.to_string(), val);
}

/// Mutate an *existing* binding for `name`, searching the parent chain.
/// Returns `true` if a binding was found and updated; `false` otherwise.
/// Port of `Environment::assign()`.
pub fn assign(env: &Env, name: &str, val: Value) -> bool {
    let mut scope = env.borrow_mut();
    if scope.vars.contains_key(name) {
        scope.vars.insert(name.to_string(), val);
        return true;
    }
    // Walk up: we must drop the borrow before recursing.
    if let Some(parent) = scope.parent.clone() {
        drop(scope); // release the borrow before recursing
        assign(&parent, name, val)
    } else {
        false
    }
}
