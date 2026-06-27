use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::env;
use crate::eval::Interp;
use crate::signal::{EvalResult, Signal};
use crate::value::Value;

// ── Module cache ──────────────────────────────────────────────────────────────

/// Per-interpreter import cache: maps import path → resolved module Value.
#[derive(Default)]
pub struct ModuleCache {
    entries: HashMap<String, Value>,
}

impl ModuleCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, path: &str) -> Option<&Value> {
        self.entries.get(path)
    }

    pub fn insert(&mut self, path: String, val: Value) {
        self.entries.insert(path, val);
    }
}

// ── load_module ───────────────────────────────────────────────────────────────

/// Load and evaluate a FEL module identified by `import_path`.
///
/// Resolution rules (port of `Importer::resolve` in PHP):
///   - `stdlib/<name>`  → `<stdlib_dir>/<name>.fel`
///   - bare name (no slash) → Error: package import not supported
///   - other paths with slash → `<import_path>.fel` relative to cwd
///
/// The module is evaluated in a **fresh** global environment so its let-
/// bindings don't pollute the caller's scope.  The final expression value
/// (usually a hash literal) is returned and cached.
pub fn load_module(import_path: &str, interp: &mut Interp) -> EvalResult {
    // Fast path: cache hit
    if let Some(cached) = interp.module_cache.get(import_path) {
        return Ok(cached.clone());
    }

    // Bare name with no slash → package import
    if !import_path.contains('/') {
        let pkg_index = interp
            .packages_dir
            .join(import_path)
            .join("index.fel");
        if !pkg_index.exists() {
            return Err(Signal::Error(format!(
                "import: package not found: \"{}\"",
                import_path
            )));
        }
        let source = std::fs::read_to_string(&pkg_index).map_err(|e| {
            Signal::Error(format!(
                "import: cannot read \"{}\": {}",
                pkg_index.display(),
                e
            ))
        })?;
        let (program, errors) = fel_parser::parse(&source);
        if !errors.is_empty() {
            let msg = errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(Signal::Error(format!(
                "import \"{}\": parse errors: {}",
                import_path, msg
            )));
        }
        let module_env = env::new_global();
        let mut result = Value::Null;
        for stmt in &program.stmts {
            result = match interp.eval_stmt_in(stmt, &module_env) {
                Ok(v) => v,
                Err(Signal::Return(v)) => v,
                Err(e) => return Err(e),
            };
        }
        interp
            .module_cache
            .insert(import_path.to_string(), result.clone());
        return Ok(result);
    }

    // Resolve to a filesystem path (stdlib or relative path with slash)
    let file_path = resolve(import_path, &interp.stdlib_dir)
        .ok_or_else(|| Signal::Error(format!("import: cannot find module \"{}\"", import_path)))?;

    let source = std::fs::read_to_string(&file_path).map_err(|e| {
        Signal::Error(format!(
            "import: cannot read \"{}\": {}",
            file_path.display(),
            e
        ))
    })?;

    // Parse
    let (program, errors) = fel_parser::parse(&source);
    if !errors.is_empty() {
        let msg = errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(Signal::Error(format!(
            "import \"{}\": parse errors: {}",
            import_path, msg
        )));
    }

    // Evaluate in a fresh module-level env (no access to caller's bindings)
    let module_env = env::new_global();
    let mut result = Value::Null;
    for stmt in &program.stmts {
        result = match interp.eval_stmt_in(stmt, &module_env) {
            Ok(v) => v,
            Err(Signal::Return(v)) => v,
            Err(e) => return Err(e),
        };
    }

    // Cache and return
    interp
        .module_cache
        .insert(import_path.to_string(), result.clone());
    Ok(result)
}

// ── Path resolution ───────────────────────────────────────────────────────────

fn resolve(import_path: &str, stdlib_dir: &Path) -> Option<PathBuf> {
    if let Some(name) = import_path.strip_prefix("stdlib/") {
        let path = stdlib_dir.join(format!("{}.fel", name));
        if path.exists() {
            Some(path)
        } else {
            None
        }
    } else {
        // Relative path with slash: treat as `<path>.fel` from cwd
        let path = PathBuf::from(format!("{}.fel", import_path));
        if path.exists() {
            Some(path)
        } else {
            None
        }
    }
}
