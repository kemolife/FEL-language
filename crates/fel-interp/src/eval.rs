use fel_ast::{Block, Expr, Program, Stmt};

use crate::env::{self, Env};
use crate::operator;
use crate::signal::{EvalResult, Signal};
use crate::value::Value;

// ── Truthiness ────────────────────────────────────────────────────────────────

/// Port of PHP `Values::isTruthy`: only `Null` and `Bool(false)` are falsy.
pub fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Null       => false,
        Value::Bool(false) => false,
        _                  => true,
    }
}

// ── Interp ────────────────────────────────────────────────────────────────────

/// The main interpreter. Holds the global environment.
/// Output sink for `display` (builtins) is deferred to Task 6.
pub struct Interp {
    pub global: Env,
}

impl Interp {
    pub fn new() -> Self {
        Interp { global: env::new_global() }
    }

    /// Evaluate a full program. Unwraps a top-level `Return` signal.
    pub fn eval_program(&mut self, program: &Program) -> EvalResult {
        let mut result = Value::Null;
        for stmt in &program.stmts {
            result = match self.eval_stmt(stmt, &self.global.clone()) {
                Ok(v)                        => v,
                Err(Signal::Return(v))       => return Ok(v),
                Err(e)                       => return Err(e),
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
                    None       => Value::Null,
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
                    None       => Value::Null,
                };
                Err(Signal::Return(val))
            }

            Stmt::Break { .. }    => Err(Signal::Break),
            Stmt::Continue { .. } => Err(Signal::Continue),

            Stmt::Expr { expr, .. } => self.eval_expr(expr, env),

            // Not in Task 4 scope
            Stmt::Throw { .. } | Stmt::Import { .. } | Stmt::StructDef { .. }
            | Stmt::InterfaceDef { .. } | Stmt::MethodDef { .. } => {
                Err(Signal::Error("not yet implemented (task 5/6)".into()))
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
            Expr::Int(n, _, _)   => Ok(Value::Int(*n)),
            Expr::Float(f, _, _) => Ok(Value::Float(*f)),
            Expr::Str(s, _)      => Ok(Value::Str(s.clone().into())),
            Expr::Bool(b, _)     => Ok(Value::Bool(*b)),
            Expr::Null(_)        => Ok(Value::Null),

            // Identifier
            Expr::Ident(name, _) => {
                env::get(env, name)
                    .ok_or_else(|| Signal::Error(format!("identifier not found: {}", name)))
            }

            // Prefix
            Expr::Prefix { op, right, .. } => {
                let v = self.eval_expr(right, env)?;
                operator::prefix(op, &v)
            }

            // Infix — handle && / || on truthiness; delegate the rest
            Expr::Infix { op, left, right, .. } => {
                let l = self.eval_expr(left, env)?;
                let r = self.eval_expr(right, env)?;
                match op.as_str() {
                    "&&" => Ok(Value::Bool(is_truthy(&l) && is_truthy(&r))),
                    "||" => Ok(Value::Bool(is_truthy(&l) || is_truthy(&r))),
                    _    => operator::infix(op, &l, &r),
                }
            }

            // If
            Expr::If { cond, then, alt, .. } => {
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
                    if !is_truthy(&c) { break; }
                    match self.eval_block(body, env) {
                        Ok(v)                    => result = v,
                        Err(Signal::Break)       => break,
                        Err(Signal::Continue)    => continue,
                        Err(other)               => return Err(other),
                    }
                }
                Ok(result)
            }

            // ForIn — arrays only (generators in Task 5/6)
            Expr::ForIn { var, iter, body, .. } => {
                let iterable = self.eval_expr(iter, env)?;
                match iterable {
                    Value::Array(rc) => {
                        let elements = rc.borrow().clone();
                        let mut result = Value::Null;
                        for elem in elements {
                            let loop_env = env::enclosed(env);
                            env::set(&loop_env, var, elem);
                            match self.eval_block(body, &loop_env) {
                                Ok(v)                    => result = v,
                                Err(Signal::Break)       => break,
                                Err(Signal::Continue)    => continue,
                                Err(other)               => return Err(other),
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

            // Not yet implemented (Task 5/6)
            Expr::Func { .. } | Expr::Call { .. }
            | Expr::Hash { .. } | Expr::Index { .. } | Expr::StructLit { .. }
            | Expr::Match { .. } | Expr::Try { .. } | Expr::Yield { .. } => {
                Err(Signal::Error("not yet implemented (task 5/6)".into()))
            }
        }
    }
}

impl Default for Interp {
    fn default() -> Self {
        Self::new()
    }
}
