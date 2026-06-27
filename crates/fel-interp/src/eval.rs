use std::cell::RefCell;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

use indexmap::IndexMap;

use fel_ast::{Block, Expr, Program, Stmt};

use crate::builtins;
use crate::env::{self, Env};
use crate::importer::ModuleCache;
use crate::operator;
use crate::signal::{EvalResult, Signal};
use crate::value::{FuncObj, InterfaceObj, StructInstanceObj, StructTypeObj, Value};

// ── Truthiness ────────────────────────────────────────────────────────────────

/// Port of PHP `Values::isTruthy`: only `Null` and `Bool(false)` are falsy.
pub fn is_truthy(v: &Value) -> bool {
    !matches!(v, Value::Null | Value::Bool(false))
}

// ── Interp ────────────────────────────────────────────────────────────────────

/// The main interpreter. Holds the global environment and output sink.
pub struct Interp {
    pub global: Env,
    pub output: Box<dyn Write>,
    pub stdlib_dir: PathBuf,
    pub packages_dir: PathBuf,
    pub module_cache: ModuleCache,
}

impl Interp {
    pub fn new() -> Self {
        Interp {
            global: env::new_global(),
            output: Box::new(std::io::stdout()),
            stdlib_dir: PathBuf::from("./stdlib"),
            packages_dir: PathBuf::from("./packages"),
            module_cache: ModuleCache::new(),
        }
    }

    pub fn with_output(output: Box<dyn Write>) -> Self {
        Interp {
            global: env::new_global(),
            output,
            stdlib_dir: PathBuf::from("./stdlib"),
            packages_dir: PathBuf::from("./packages"),
            module_cache: ModuleCache::new(),
        }
    }

    pub fn new_with_stdlib(output: Box<dyn Write>, stdlib_dir: PathBuf) -> Self {
        Interp {
            global: env::new_global(),
            output,
            stdlib_dir,
            packages_dir: PathBuf::from("./packages"),
            module_cache: ModuleCache::new(),
        }
    }

    pub fn new_with_dirs(
        output: Box<dyn Write>,
        stdlib_dir: PathBuf,
        packages_dir: PathBuf,
    ) -> Self {
        Interp {
            global: env::new_global(),
            output,
            stdlib_dir,
            packages_dir,
            module_cache: ModuleCache::new(),
        }
    }

    /// Evaluate a single statement in an explicitly provided environment.
    /// Used by the importer to run module code in a fresh scope.
    pub fn eval_stmt_in(&mut self, stmt: &Stmt, env: &Env) -> EvalResult {
        self.eval_stmt(stmt, env)
    }

    /// Public wrapper around `eval_block`, used by `generator::UserGen` so the
    /// coroutine closure (which only has a `*mut Interp` raw pointer, not a
    /// Rust reference to `self`) can call back into the interpreter to run the
    /// generator body.
    pub fn eval_block_pub(&mut self, block: &Block, env: &Env) -> EvalResult {
        self.eval_block(block, env)
    }

    /// Evaluate a full program. Unwraps a top-level `Return` signal.
    pub fn eval_program(&mut self, program: &Program) -> EvalResult {
        let mut result = Value::Null;
        for stmt in &program.stmts {
            result = match self.eval_stmt(stmt, &self.global.clone()) {
                Ok(v) => v,
                Err(Signal::Return(v)) => return Ok(v),
                Err(e) => return Err(e),
            };
        }
        Ok(result)
    }

    // ── Statements ────────────────────────────────────────────────────────────

    fn eval_stmt(&mut self, stmt: &Stmt, env: &Env) -> EvalResult {
        match stmt {
            Stmt::Let { name, value, .. } => {
                let val = match value {
                    Some(expr) => self.eval_expr(expr, env)?,
                    None => Value::Null,
                };
                env::set(env, name, val);
                Ok(Value::Null)
            }

            Stmt::Assign { name, value, .. } => {
                let val = self.eval_expr(value, env)?;
                if !env::assign(env, name, val) {
                    return Err(Signal::Error(format!("identifier not found: {}", name)));
                }
                Ok(Value::Null)
            }

            Stmt::Return { value, .. } => {
                let val = match value {
                    Some(expr) => self.eval_expr(expr, env)?,
                    None => Value::Null,
                };
                Err(Signal::Return(val))
            }

            Stmt::Break { .. } => Err(Signal::Break),
            Stmt::Continue { .. } => Err(Signal::Continue),

            Stmt::Expr { expr, .. } => self.eval_expr(expr, env),

            Stmt::Import { path, .. } => {
                // Load (and cache) the module.
                let module_val = crate::importer::load_module(path, self)?;
                // Bind under the last path component: "stdlib/math" → "math".
                let binding_name = path.rsplit('/').next().unwrap_or(path);
                env::set(env, binding_name, module_val);
                Ok(Value::Null)
            }

            // Throw: eval value, turn into Signal::Error
            Stmt::Throw { value, .. } => {
                let val = self.eval_expr(value, env)?;
                let msg = match &val {
                    Value::Str(s) => s.to_string(),
                    other => other.inspect(),
                };
                Err(Signal::Error(msg))
            }

            // struct Foo { field1, field2 }
            Stmt::StructDef { name, fields, .. } => {
                let ty = Value::StructType(Rc::new(StructTypeObj {
                    name: name.clone(),
                    fields: fields.clone(),
                    methods: RefCell::new(IndexMap::new()),
                }));
                env::set(env, name, ty);
                Ok(Value::Null)
            }

            // interface Foo { method1, method2 }
            Stmt::InterfaceDef { name, methods, .. } => {
                let iface = Value::Interface(Rc::new(InterfaceObj {
                    name: name.clone(),
                    methods: methods.clone(),
                }));
                env::set(env, name, iface);
                Ok(Value::Null)
            }

            // fn (recv_var RecvType) method_name(params) { body }
            Stmt::MethodDef {
                recv_var,
                recv_type,
                name,
                params,
                body,
                ..
            } => {
                let type_val = env::get(env, recv_type).ok_or_else(|| {
                    Signal::Error(format!(
                        "cannot define method on unknown struct: {}",
                        recv_type
                    ))
                })?;
                let struct_rc = match type_val {
                    Value::StructType(rc) => rc,
                    _ => {
                        return Err(Signal::Error(format!(
                            "cannot define method on unknown struct: {}",
                            recv_type
                        )))
                    }
                };
                let fn_obj = Value::Function(Rc::new(FuncObj {
                    params: params.clone(),
                    body: Rc::new(body.clone()),
                    env: env.clone(),
                }));
                struct_rc
                    .methods
                    .borrow_mut()
                    .insert(name.clone(), (recv_var.clone(), fn_obj));
                Ok(Value::Null)
            }
        }
    }

    // ── Block ─────────────────────────────────────────────────────────────────

    fn eval_block(&mut self, block: &Block, env: &Env) -> EvalResult {
        let mut result = Value::Null;
        for stmt in &block.stmts {
            result = self.eval_stmt(stmt, env)?; // propagates Return/Break/Continue/Error
        }
        Ok(result)
    }

    // ── Expressions ───────────────────────────────────────────────────────────

    fn eval_expr(&mut self, expr: &Expr, env: &Env) -> EvalResult {
        match expr {
            // Literals
            Expr::Int(n, _, _) => Ok(Value::Int(*n)),
            Expr::Float(f, _, _) => Ok(Value::Float(*f)),
            Expr::Str(s, _) => Ok(Value::Str(s.clone().into())),
            Expr::Bool(b, _) => Ok(Value::Bool(*b)),
            Expr::Null(_) => Ok(Value::Null),

            // Identifier
            Expr::Ident(name, _) => {
                if let Some(v) = env::get(env, name) {
                    return Ok(v);
                }
                if let Some(v) = builtins::lookup(name) {
                    return Ok(v);
                }
                Err(Signal::Error(format!("identifier not found: {}", name)))
            }

            // Prefix
            Expr::Prefix { op, right, .. } => {
                let v = self.eval_expr(right, env)?;
                operator::prefix(op, &v)
            }

            // Infix — handle && / || on truthiness; delegate the rest
            Expr::Infix {
                op, left, right, ..
            } => {
                let l = self.eval_expr(left, env)?;
                let r = self.eval_expr(right, env)?;
                match op.as_str() {
                    "&&" => Ok(Value::Bool(is_truthy(&l) && is_truthy(&r))),
                    "||" => Ok(Value::Bool(is_truthy(&l) || is_truthy(&r))),
                    _ => operator::infix(op, &l, &r),
                }
            }

            // If
            Expr::If {
                cond, then, alt, ..
            } => {
                let c = self.eval_expr(cond, env)?;
                if is_truthy(&c) {
                    self.eval_block(then, env)
                } else if let Some(alt_block) = alt {
                    self.eval_block(alt_block, env)
                } else {
                    Ok(Value::Null)
                }
            }

            // While
            Expr::While { cond, body, .. } => {
                let mut result = Value::Null;
                loop {
                    let c = self.eval_expr(cond, env)?;
                    if !is_truthy(&c) {
                        break;
                    }
                    match self.eval_block(body, env) {
                        Ok(v) => result = v,
                        Err(Signal::Break) => break,
                        Err(Signal::Continue) => continue,
                        Err(other) => return Err(other),
                    }
                }
                Ok(result)
            }

            // ForIn — arrays and generators
            Expr::ForIn {
                var, iter, body, ..
            } => {
                let iterable = self.eval_expr(iter, env)?;
                match iterable {
                    Value::Array(rc) => {
                        let elements = rc.borrow().clone();
                        let mut result = Value::Null;
                        for elem in elements {
                            let loop_env = env::enclosed(env);
                            env::set(&loop_env, var, elem);
                            match self.eval_block(body, &loop_env) {
                                Ok(v) => result = v,
                                Err(Signal::Break) => break,
                                Err(Signal::Continue) => continue,
                                Err(other) => return Err(other),
                            }
                        }
                        Ok(result)
                    }
                    Value::Generator(factory) => {
                        let mut it = factory.make_iter();
                        let mut result = Value::Null;
                        loop {
                            let elem = match it.next(self) {
                                Some(v) => v,
                                None => break,
                            };
                            let loop_env = env::enclosed(env);
                            env::set(&loop_env, var, elem);
                            match self.eval_block(body, &loop_env) {
                                Ok(v) => result = v,
                                Err(Signal::Break) => break,
                                Err(Signal::Continue) => continue,
                                Err(other) => return Err(other),
                            }
                        }
                        Ok(result)
                    }
                    other => Err(Signal::Error(format!(
                        "for-in requires ARRAY or GENERATOR, got {}",
                        other.type_name()
                    ))),
                }
            }

            // Array literal — needed by ForIn in Task 4
            Expr::Array { elements, .. } => {
                let mut vals = Vec::with_capacity(elements.len());
                for elem in elements {
                    vals.push(self.eval_expr(elem, env)?);
                }
                Ok(Value::array(vals))
            }

            // Function literal: capture the defining environment (closure)
            Expr::Func { params, body, .. } => Ok(Value::Function(Rc::new(FuncObj {
                params: params.clone(),
                body: Rc::new(body.clone()),
                env: env.clone(),
            }))),

            // Call: special-case display/print/map/filter/reduce/sort_by/every/some/find,
            // then fall back to eval callee + apply.
            Expr::Call { func, args, .. } => {
                // Eval args first (needed for all cases)
                let mut arg_vals = Vec::with_capacity(args.len());
                for a in args {
                    arg_vals.push(self.eval_expr(a, env)?);
                }

                // Special-case: display / print / higher-order by callee name
                if let Expr::Ident(name, _) = func.as_ref() {
                    match name.as_str() {
                        "display" | "print" => {
                            for v in &arg_vals {
                                let line = format!("{}\n", v.inspect());
                                let _ = self.output.write_all(line.as_bytes());
                            }
                            return Ok(Value::Null);
                        }
                        "map" => {
                            if arg_vals.len() != 2 {
                                return Err(Signal::Error("map: want 2 args (arr, fn)".into()));
                            }
                            let arr = match &arg_vals[0] {
                                Value::Array(rc) => rc.clone(),
                                _ => return Err(Signal::Error("map: arg 1 must be ARRAY".into())),
                            };
                            let func_val = arg_vals[1].clone();
                            let elements = arr.borrow().clone();
                            let mut result = Vec::with_capacity(elements.len());
                            for el in elements {
                                let mapped = self.apply(func_val.clone(), vec![el])?;
                                result.push(mapped);
                            }
                            return Ok(Value::array(result));
                        }
                        "filter" => {
                            if arg_vals.len() != 2 {
                                return Err(Signal::Error("filter: want 2 args (arr, fn)".into()));
                            }
                            let arr = match &arg_vals[0] {
                                Value::Array(rc) => rc.clone(),
                                _ => {
                                    return Err(Signal::Error("filter: arg 1 must be ARRAY".into()))
                                }
                            };
                            let func_val = arg_vals[1].clone();
                            let elements = arr.borrow().clone();
                            let mut result = Vec::new();
                            for el in elements {
                                let keep = self.apply(func_val.clone(), vec![el.clone()])?;
                                if is_truthy(&keep) {
                                    result.push(el);
                                }
                            }
                            return Ok(Value::array(result));
                        }
                        "reduce" => {
                            if arg_vals.len() != 3 {
                                return Err(Signal::Error(
                                    "reduce: want 3 args (arr, fn, initial)".into(),
                                ));
                            }
                            let arr = match &arg_vals[0] {
                                Value::Array(rc) => rc.clone(),
                                _ => {
                                    return Err(Signal::Error("reduce: arg 1 must be ARRAY".into()))
                                }
                            };
                            let func_val = arg_vals[1].clone();
                            let mut acc = arg_vals[2].clone();
                            let elements = arr.borrow().clone();
                            for el in elements {
                                acc = self.apply(func_val.clone(), vec![acc, el])?;
                            }
                            return Ok(acc);
                        }
                        "sort_by" => {
                            if arg_vals.len() != 2 {
                                return Err(Signal::Error("sort_by: want 2 args (arr, fn)".into()));
                            }
                            let arr = match &arg_vals[0] {
                                Value::Array(rc) => rc.clone(),
                                _ => {
                                    return Err(Signal::Error(
                                        "sort_by: arg 1 must be ARRAY".into(),
                                    ))
                                }
                            };
                            let func_val = arg_vals[1].clone();
                            let elements = arr.borrow().clone();
                            let mut sort_err: Option<Signal> = None;
                            // collect keys first to avoid calling self in closure
                            let mut keyed: Vec<(String, Value)> =
                                Vec::with_capacity(elements.len());
                            for el in &elements {
                                match self.apply(func_val.clone(), vec![el.clone()]) {
                                    Ok(k) => keyed.push((k.inspect(), el.clone())),
                                    Err(e) => {
                                        sort_err = Some(e);
                                        break;
                                    }
                                }
                            }
                            if let Some(e) = sort_err {
                                return Err(e);
                            }
                            keyed.sort_by(|a, b| a.0.cmp(&b.0));
                            let sorted: Vec<Value> = keyed.into_iter().map(|(_, v)| v).collect();
                            return Ok(Value::array(sorted));
                        }
                        "every" => {
                            if arg_vals.len() != 2 {
                                return Err(Signal::Error("every: want 2 args (arr, fn)".into()));
                            }
                            let arr = match &arg_vals[0] {
                                Value::Array(rc) => rc.clone(),
                                _ => {
                                    return Err(Signal::Error("every: arg 1 must be ARRAY".into()))
                                }
                            };
                            let func_val = arg_vals[1].clone();
                            let elements = arr.borrow().clone();
                            for el in elements {
                                let r = self.apply(func_val.clone(), vec![el])?;
                                if !is_truthy(&r) {
                                    return Ok(Value::Bool(false));
                                }
                            }
                            return Ok(Value::Bool(true));
                        }
                        "some" => {
                            if arg_vals.len() != 2 {
                                return Err(Signal::Error("some: want 2 args (arr, fn)".into()));
                            }
                            let arr = match &arg_vals[0] {
                                Value::Array(rc) => rc.clone(),
                                _ => return Err(Signal::Error("some: arg 1 must be ARRAY".into())),
                            };
                            let func_val = arg_vals[1].clone();
                            let elements = arr.borrow().clone();
                            for el in elements {
                                let r = self.apply(func_val.clone(), vec![el])?;
                                if is_truthy(&r) {
                                    return Ok(Value::Bool(true));
                                }
                            }
                            return Ok(Value::Bool(false));
                        }
                        "find" => {
                            if arg_vals.len() != 2 {
                                return Err(Signal::Error("find: want 2 args (arr, fn)".into()));
                            }
                            let arr = match &arg_vals[0] {
                                Value::Array(rc) => rc.clone(),
                                _ => return Err(Signal::Error("find: arg 1 must be ARRAY".into())),
                            };
                            let func_val = arg_vals[1].clone();
                            let elements = arr.borrow().clone();
                            for el in elements {
                                let r = self.apply(func_val.clone(), vec![el.clone()])?;
                                if is_truthy(&r) {
                                    return Ok(el);
                                }
                            }
                            return Ok(Value::Null);
                        }
                        "take" => {
                            if arg_vals.len() != 2 {
                                return Err(Signal::Error("take: want 2 args (seq, n)".into()));
                            }
                            let n = match &arg_vals[1] {
                                Value::Int(n) => *n,
                                _ => {
                                    return Err(Signal::Error("take: arg 2 must be INTEGER".into()))
                                }
                            };
                            if n < 0 {
                                return Err(Signal::Error("take: n must be >= 0".into()));
                            }
                            match &arg_vals[0].clone() {
                                Value::Array(rc) => {
                                    let v = rc.borrow();
                                    return Ok(Value::array(
                                        v.iter().take(n as usize).cloned().collect(),
                                    ));
                                }
                                Value::Generator(factory) => {
                                    let factory = factory.clone();
                                    let mut it = factory.make_iter();
                                    let mut result = Vec::new();
                                    for _ in 0..n {
                                        match it.next(self) {
                                            Some(v) => result.push(v),
                                            None => break,
                                        }
                                    }
                                    return Ok(Value::array(result));
                                }
                                _ => {
                                    return Err(Signal::Error(
                                        "take: arg 1 must be ARRAY or GENERATOR".into(),
                                    ))
                                }
                            }
                        }
                        "to_array" => {
                            if arg_vals.len() != 1 {
                                return Err(Signal::Error("to_array: want 1 arg".into()));
                            }
                            match &arg_vals[0].clone() {
                                Value::Array(_) => return Ok(arg_vals[0].clone()),
                                Value::Generator(factory) => {
                                    let factory = factory.clone();
                                    let mut it = factory.make_iter();
                                    let mut result = Vec::new();
                                    while let Some(v) = it.next(self) {
                                        result.push(v);
                                    }
                                    return Ok(Value::array(result));
                                }
                                _ => {
                                    return Err(Signal::Error(
                                        "to_array: want GENERATOR or ARRAY".into(),
                                    ))
                                }
                            }
                        }
                        _ => {}
                    }
                }

                let callee = self.eval_expr(func, env)?;
                self.apply(callee, arg_vals)
            }

            // Hash literal: eval each key/value pair, build IndexMap<HashKey, Value>
            Expr::Hash { pairs, .. } => {
                let mut map: IndexMap<crate::value::HashKey, Value> = IndexMap::new();
                for (key_expr, val_expr) in pairs {
                    let key_val = self.eval_expr(key_expr, env)?;
                    let hk = key_val.hash_key().ok_or_else(|| {
                        Signal::Error(format!("unusable as hash key: {}", key_val.type_name()))
                    })?;
                    let v = self.eval_expr(val_expr, env)?;
                    map.insert(hk, v);
                }
                Ok(Value::Hash(Rc::new(RefCell::new(map))))
            }

            // Index: array[int], hash[key], struct.field (dot desugared to str index)
            Expr::Index { left, index, .. } => {
                let lv = self.eval_expr(left, env)?;
                let idx = self.eval_expr(index, env)?;
                self.eval_index(lv, idx)
            }

            // Struct literal: Point { x: 1, y: 2 }
            Expr::StructLit {
                type_name, fields, ..
            } => {
                let type_val = env::get(env, type_name)
                    .ok_or_else(|| Signal::Error(format!("unknown struct type: {}", type_name)))?;
                let struct_rc = match type_val {
                    Value::StructType(rc) => rc,
                    _ => return Err(Signal::Error(format!("unknown struct type: {}", type_name))),
                };
                let mut field_map: IndexMap<String, Value> = IndexMap::new();
                // eval provided fields, validate they exist
                for (fname, fexpr) in fields {
                    if !struct_rc.fields.contains(fname) {
                        return Err(Signal::Error(format!(
                            "struct {} has no field {}",
                            struct_rc.name, fname
                        )));
                    }
                    let fval = self.eval_expr(fexpr, env)?;
                    field_map.insert(fname.clone(), fval);
                }
                // default-fill unspecified declared fields with Null
                for f in &struct_rc.fields {
                    field_map.entry(f.clone()).or_insert(Value::Null);
                }
                Ok(Value::StructInstance(Rc::new(RefCell::new(
                    StructInstanceObj {
                        ty: Rc::clone(&struct_rc),
                        fields: field_map,
                    },
                ))))
            }

            // Match expression
            Expr::Match { subject, arms, .. } => {
                let subj = self.eval_expr(subject, env)?;
                for arm in arms {
                    if let Some(pattern_expr) = &arm.pattern {
                        let pat = self.eval_expr(pattern_expr, env)?;
                        let eq = operator::infix("==", &subj, &pat)?;
                        if is_truthy(&eq) {
                            return self.eval_expr(&arm.result, env);
                        }
                    } else {
                        // wildcard `_`
                        return self.eval_expr(&arm.result, env);
                    }
                }
                Ok(Value::Null)
            }

            // Try/catch: only Signal::Error is caught; Return/Break/Continue propagate
            Expr::Try {
                body,
                catch_var,
                handler,
                ..
            } => {
                let try_env = env::enclosed(env);
                match self.eval_block(body, &try_env) {
                    Ok(v) => Ok(v),
                    Err(Signal::Error(msg)) => {
                        let catch_env = env::enclosed(env);
                        env::set(&catch_env, catch_var, Value::Str(msg.into()));
                        self.eval_block(handler, &catch_env)
                    }
                    Err(other) => Err(other), // Return/Break/Continue propagate
                }
            }

            // Yield: suspend the active coroutine with the evaluated value.
            //
            // If there is no active generator coroutine on the thread-local
            // yielder stack, this is a `yield` at the top level — error.
            //
            // INVARIANT: the TOP of the yielder stack is always the yielder of
            // the CURRENTLY-RUNNING coroutine.  A suspended coroutine must NOT
            // have its yielder on the stack while control is elsewhere.
            //
            // When an outer generator drives an inner generator (for-in over a
            // nested user-generator), the inner coroutine runs, pushes its
            // yielder, and suspends — leaving its yielder on top.  If we then
            // naively read the top and call suspend from the OUTER coroutine's
            // yield expression, we'd call suspend on the INNER (already-
            // suspended) coroutine — undefined behavior.
            //
            // Fix: bracket each suspend with pop-before / push-after so that
            // while this coroutine is suspended the stack top belongs to whoever
            // resumes next (the driver, or an outer coroutine).
            Expr::Yield { value, .. } => {
                let val = self.eval_expr(value, env)?;
                // Step 1: pop THIS coroutine's yielder off the stack.
                // current_yielder() + pop_yielder() are paired: pop_yielder
                // always removes the top, which is us (the running coroutine).
                let yptr = match crate::generator::current_yielder() {
                    None => {
                        return Err(Signal::Error(
                            "yield outside of a generator function".into(),
                        ))
                    }
                    Some(ptr) => ptr,
                };
                // Pop before suspend so the stack is correct while we are
                // suspended: whoever runs next sees their own yielder on top.
                crate::generator::pop_yielder();

                // SAFETY:
                // * `yptr` was pushed onto the thread-local stack by the
                //   currently-running UserGen coroutine closure (push_yielder in
                //   generator.rs).  The Yielder lives on the coroutine's own
                //   stack and is valid for the entire duration of the coroutine
                //   body (from push_yielder until the matching pop_yielder in the
                //   coroutine closure on return).
                // * We are executing INSIDE that coroutine right now (the driver
                //   is suspended inside co.resume(…)); no other thread can touch
                //   this Yielder (cooperative same-thread scheduling).
                // * We just popped our entry from the thread-local stack, so
                //   while we are suspended the stack correctly reflects the
                //   currently-running coroutine (our caller or the driver).
                // * After suspend returns we push our yielder back, restoring the
                //   invariant for any subsequent yield or nested call inside this
                //   coroutine body.
                // * suspend() returns the *mut Interp passed by the NEXT resume;
                //   we ignore it because the pointer passed on first resume is
                //   reused for all resumes of the same Interp instance.
                let _next_interp = unsafe { (*yptr).suspend(val) };

                // Step 2: we have been resumed; push our yielder back on top so
                // the stack invariant holds again for the rest of our body.
                unsafe { crate::generator::push_yielder(yptr) };

                Ok(Value::Null)
            }
        }
    }

    // ── Function application ──────────────────────────────────────────────────

    /// Port of `FunctionApplier::apply`.
    fn apply(&mut self, callee: Value, args: Vec<Value>) -> EvalResult {
        match callee {
            Value::Function(func_rc) => {
                // Enclose the function's captured env (closure semantics)
                let call_env = env::enclosed(&func_rc.env);
                // Bind each param; missing args → Null
                for (i, param) in func_rc.params.iter().enumerate() {
                    let arg = args.get(i).cloned().unwrap_or(Value::Null);
                    env::set(&call_env, param, arg);
                }
                // If the body contains a `yield`, this is a generator function:
                // return a Generator factory (body not evaluated yet).
                // Port of PHP `FunctionApplier::makeGenerator` /
                // `Evaluator::containsYield` check.
                if crate::generator::contains_yield(&func_rc.body) {
                    let factory = crate::generator::GenFactory::UserFn {
                        body: Rc::clone(&func_rc.body),
                        env: call_env,
                    };
                    return Ok(Value::Generator(Rc::new(factory)));
                }
                // Eval body; unwrap Return signal as the return value
                match self.eval_block(&func_rc.body, &call_env) {
                    Ok(v) => Ok(v),
                    Err(Signal::Return(v)) => Ok(v),
                    Err(other) => Err(other),
                }
            }
            Value::Builtin(b) => (b.func)(args),
            other => Err(Signal::Error(format!(
                "not a function: {}",
                other.type_name()
            ))),
        }
    }

    // ── Index expression ──────────────────────────────────────────────────────

    fn eval_index(&self, left: Value, index: Value) -> EvalResult {
        match (&left, &index) {
            // array[int]
            (Value::Array(rc), Value::Int(i)) => {
                let arr = rc.borrow();
                let idx = *i as usize;
                if *i < 0 || idx >= arr.len() {
                    Ok(Value::Null)
                } else {
                    Ok(arr[idx].clone())
                }
            }
            // hash[hashable_key]
            (Value::Hash(rc), _) => {
                let hk = index.hash_key().ok_or_else(|| {
                    Signal::Error(format!("unusable as hash key: {}", index.type_name()))
                })?;
                Ok(rc.borrow().get(&hk).cloned().unwrap_or(Value::Null))
            }
            // struct_instance[str]  — dot access desugared to Index{index: Str("field")}
            (Value::StructInstance(_), Value::Str(member)) => {
                self.resolve_struct_member(&left, member.as_ref())
            }
            // anything else
            _ => Err(Signal::Error(format!(
                "index operator not supported: {}",
                left.type_name()
            ))),
        }
    }

    /// Port of `resolveStructMember`: field access or bound method.
    fn resolve_struct_member(&self, inst_val: &Value, member: &str) -> EvalResult {
        let inst_rc = match inst_val {
            Value::StructInstance(rc) => rc,
            _ => unreachable!(),
        };
        let inst = inst_rc.borrow();
        // Direct field
        if let Some(field_val) = inst.fields.get(member) {
            return Ok(field_val.clone());
        }
        // Method on the struct type
        let methods = inst.ty.methods.borrow();
        if let Some((recv_var, Value::Function(fn_rc))) = methods.get(member) {
            // Bind receiver: enclose the method's captured env, set recv_var = instance
            let bound_env = env::enclosed(&fn_rc.env);
            env::set(&bound_env, recv_var, inst_val.clone());
            let bound_fn = Value::Function(Rc::new(FuncObj {
                params: fn_rc.params.clone(),
                body: Rc::clone(&fn_rc.body),
                env: bound_env,
            }));
            return Ok(bound_fn);
        }
        Err(Signal::Error(format!(
            "struct {} has no field or method {}",
            inst.ty.name, member
        )))
    }
}

impl Default for Interp {
    fn default() -> Self {
        Self::new()
    }
}
