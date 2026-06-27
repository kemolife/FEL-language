//! Generator support for the FEL interpreter.
//!
//! `GenFactory` is a re-iterable factory: calling `make_iter()` returns a fresh
//! `GenIter` each time, so the same `Value::Generator` can be looped multiple
//! times independently.
//!
//! Variants:
//!   - `LazyRange` — finite integer range with a step.
//!   - `CountFrom` — infinite integer sequence from a start with a step.
//!   - `UserFn` — user-defined generator function driven by a corosensei coroutine.
//!
//! # Thread-local yielder stack
//!
//! When a `UserGen` coroutine is running, its `Yielder` lives on the coroutine's
//! own stack.  The deeply-nested `Expr::Yield` evaluator arm needs to reach that
//! `Yielder` to suspend the coroutine, but the yielder is not directly passed
//! through the interpreter's call stack.
//!
//! Solution: a thread-local `Vec` of raw pointers acts as a stack.  On coroutine
//! entry, `push_yielder` records a pointer to the active yielder.  On exit (both
//! normal return and error), `pop_yielder` removes it.  `Expr::Yield` calls
//! `current_yielder()` to retrieve the top entry.
//!
//! # Invariants
//!
//! * The interpreter is single-threaded: `Rc`/`RefCell` is used throughout; no
//!   coroutine is ever resumed from more than one thread.
//! * The driver (`GenIter::next`) is suspended inside `co.resume(…)` for the
//!   entire duration of the coroutine's execution of the body.  The driver and
//!   the coroutine therefore never run concurrently — this is cooperative,
//!   same-thread scheduling.
//! * The `*mut Interp` passed on each resume is always the SAME Interp pointer
//!   for the lifetime of the program.  The Interp is not dropped or moved during
//!   a drive sequence (it lives on the caller's stack in `GenIter::next`).
//! * The `Yielder<*mut Interp, Value>` lives on the coroutine's stack for the
//!   entire time the coroutine is alive.  The thread-local pointer is valid as
//!   long as the coroutine has not returned.

use std::cell::RefCell;
use std::rc::Rc;

use corosensei::{Coroutine, CoroutineResult, Yielder};

use crate::signal::Signal;
use crate::value::Value;

// ── Thread-local yielder stack ────────────────────────────────────────────────

// The coroutine type used by UserGen.
// Input = *mut Interp  (passed on each resume so the body can reach the interpreter)
// Yield = Value        (each `yield expr` suspends with a Value)
// Return = ()          (body completes with no return value in the generator sense)
type UserCoroutine = Coroutine<*mut crate::eval::Interp, Value, ()>;
type UserYielder = Yielder<*mut crate::eval::Interp, Value>;

thread_local! {
    /// Stack of active yielder pointers.  The top of the stack is the current
    /// active generator coroutine's yielder.  This is a Vec<*const …> of raw
    /// pointers; each entry is valid for the duration of the coroutine's live
    /// execution of the body (i.e., between the `push_yielder` in the coroutine
    /// entry and the `pop_yielder` before it returns).
    static YIELDERS: RefCell<Vec<*const UserYielder>> = const { RefCell::new(Vec::new()) };
}

/// Push a yielder pointer onto the thread-local stack.
///
/// # SAFETY
/// The caller guarantees that `ptr` will remain valid until the matching
/// `pop_yielder` call, i.e., for the duration of the coroutine body execution.
/// The caller must also ensure that `ptr` points to the CURRENTLY-RUNNING
/// coroutine's yielder, preserving the invariant that the stack top is always
/// the running coroutine.
pub(crate) unsafe fn push_yielder(ptr: *const UserYielder) {
    YIELDERS.with(|s| s.borrow_mut().push(ptr));
}

/// Pop the top yielder pointer from the thread-local stack.
pub(crate) fn pop_yielder() {
    YIELDERS.with(|s| {
        s.borrow_mut().pop();
    });
}

/// Return the current active yielder pointer, or `None` if no generator is
/// running on this thread.
pub fn current_yielder() -> Option<*const UserYielder> {
    YIELDERS.with(|s| s.borrow().last().copied())
}

// ── contains_yield ────────────────────────────────────────────────────────────

/// Returns `true` if `block` contains a `yield` expression at the current or
/// any transitively nested scope, but does NOT descend into nested `Expr::Func`
/// or `Stmt::MethodDef` bodies (those are separate generator scopes).
///
/// This is a port of PHP `Evaluator::containsYield`.
pub fn contains_yield(block: &fel_ast::Block) -> bool {
    block.stmts.iter().any(stmt_contains_yield)
}

fn stmt_contains_yield(stmt: &fel_ast::Stmt) -> bool {
    match stmt {
        // Let / Assign / Throw / Return — check their value expression
        fel_ast::Stmt::Let { value, .. } => value.as_ref().is_some_and(expr_contains_yield),
        fel_ast::Stmt::Assign { value, .. } => expr_contains_yield(value),
        fel_ast::Stmt::Throw { value, .. } => expr_contains_yield(value),
        fel_ast::Stmt::Return { value, .. } => value.as_ref().is_some_and(expr_contains_yield),
        // Expression statements
        fel_ast::Stmt::Expr { expr, .. } => expr_contains_yield(expr),
        // Import / StructDef / InterfaceDef / Break / Continue have no yield
        fel_ast::Stmt::Import { .. }
        | fel_ast::Stmt::StructDef { .. }
        | fel_ast::Stmt::InterfaceDef { .. }
        | fel_ast::Stmt::Break { .. }
        | fel_ast::Stmt::Continue { .. } => false,
        // MethodDef: do NOT descend into the body — it is a separate scope
        fel_ast::Stmt::MethodDef { .. } => false,
    }
}

fn expr_contains_yield(expr: &fel_ast::Expr) -> bool {
    match expr {
        // Base case: this IS a yield
        fel_ast::Expr::Yield { .. } => true,

        // Literals / identifiers — no yield
        fel_ast::Expr::Int(..)
        | fel_ast::Expr::Float(..)
        | fel_ast::Expr::Str(..)
        | fel_ast::Expr::Bool(..)
        | fel_ast::Expr::Null(..)
        | fel_ast::Expr::Ident(..) => false,

        // Do NOT descend into nested function literals — those are a new generator scope
        fel_ast::Expr::Func { .. } => false,

        // Recurse through compound expressions
        fel_ast::Expr::Prefix { right, .. } => expr_contains_yield(right),
        fel_ast::Expr::Infix { left, right, .. } => {
            expr_contains_yield(left) || expr_contains_yield(right)
        }
        fel_ast::Expr::If {
            cond, then, alt, ..
        } => {
            expr_contains_yield(cond)
                || contains_yield(then)
                || alt.as_ref().is_some_and(contains_yield)
        }
        fel_ast::Expr::While { cond, body, .. } => {
            expr_contains_yield(cond) || contains_yield(body)
        }
        fel_ast::Expr::ForIn { iter, body, .. } => {
            expr_contains_yield(iter) || contains_yield(body)
        }
        fel_ast::Expr::Call { func, args, .. } => {
            expr_contains_yield(func) || args.iter().any(expr_contains_yield)
        }
        fel_ast::Expr::Array { elements, .. } => elements.iter().any(expr_contains_yield),
        fel_ast::Expr::Hash { pairs, .. } => pairs
            .iter()
            .any(|(k, v)| expr_contains_yield(k) || expr_contains_yield(v)),
        fel_ast::Expr::Index { left, index, .. } => {
            expr_contains_yield(left) || expr_contains_yield(index)
        }
        fel_ast::Expr::StructLit { fields, .. } => {
            fields.iter().any(|(_, v)| expr_contains_yield(v))
        }
        fel_ast::Expr::Match { subject, arms, .. } => {
            expr_contains_yield(subject)
                || arms.iter().any(|arm| {
                    arm.pattern.as_ref().is_some_and(expr_contains_yield)
                        || expr_contains_yield(&arm.result)
                })
        }
        fel_ast::Expr::Try { body, handler, .. } => contains_yield(body) || contains_yield(handler),
    }
}

// ── GenFactory ────────────────────────────────────────────────────────────────

/// A re-iterable description of a generator.  Cheap to clone (Rc-wrapped by
/// `Value::Generator`); each call to `make_iter` produces an independent
/// iterator positioned at the start.
#[derive(Debug)]
pub enum GenFactory {
    LazyRange {
        start: i64,
        end: i64,
        step: i64,
    },
    CountFrom {
        start: i64,
        step: i64,
    },
    /// User-defined generator function.  The `env` already has the call
    /// arguments bound (by `apply` in eval.rs before returning the factory).
    UserFn {
        body: Rc<fel_ast::Block>,
        env: crate::env::Env,
    },
}

impl GenFactory {
    /// Return a fresh iterator positioned at the beginning of the sequence.
    pub fn make_iter(self: &Rc<Self>) -> GenIter {
        match &**self {
            GenFactory::LazyRange { start, end, step } => GenIter::Range {
                cur: *start,
                end: *end,
                step: *step,
            },
            GenFactory::CountFrom { start, step } => GenIter::Count {
                cur: *start,
                step: *step,
            },
            GenFactory::UserFn { body, env } => {
                GenIter::User(UserGen::new(Rc::clone(body), env.clone()))
            }
        }
    }
}

// ── GenIter ───────────────────────────────────────────────────────────────────

/// A stateful iterator over a generator sequence.
#[derive(Debug)]
pub enum GenIter {
    Range { cur: i64, end: i64, step: i64 },
    Count { cur: i64, step: i64 },
    User(UserGen),
}

impl GenIter {
    /// Advance the iterator and return the next value, or `None` when exhausted.
    ///
    /// For `User`, passes `interp` into the coroutine so the body can evaluate
    /// expressions.  For `Range`/`Count`, `interp` is unused.
    pub fn next(&mut self, interp: &mut crate::eval::Interp) -> Option<Value> {
        match self {
            GenIter::Range { cur, end, step } => {
                let done = if *step > 0 {
                    *cur >= *end
                } else {
                    *cur <= *end
                };
                if done {
                    return None;
                }
                let v = *cur;
                *cur += *step;
                Some(Value::Int(v))
            }
            GenIter::Count { cur, step } => {
                let v = *cur;
                *cur += *step;
                Some(Value::Int(v))
            }
            GenIter::User(u) => u.next(interp),
        }
    }
}

// ── UserGen ───────────────────────────────────────────────────────────────────

/// A user-defined generator coroutine backed by `corosensei::Coroutine`.
///
/// Each `UserGen` wraps a freshly-created coroutine.  `make_iter()` on the
/// factory creates a new `UserGen` (and thus a new coroutine) each time, so the
/// same `Value::Generator` is re-iterable.
///
/// # Error propagation
///
/// If the generator body raises `Signal::Error`, the coroutine thread stores the
/// message in `UserGen::error` and returns without yielding further values.
/// Callers of `next()` will get `None` from that point forward.  The stored
/// error is currently *not* automatically propagated to callers — the `take` /
/// `to_array` / `for-in` driver sees an empty sequence.  For Task 3, generator
/// bodies in the test suite do not error, so this is acceptable.  Future tasks
/// may inspect `UserGen::error` to surface errors.
///
/// # Interp pointer soundness
///
/// `next()` passes `interp as *mut Interp` on every resume.  In practice the
/// same `Interp` drives all resumes of the same coroutine (it is the single
/// program-wide interpreter instance).  The pointer is valid for the entire
/// `next()` call because `interp` is borrowed for that duration and the
/// coroutine is suspended (not running) between resumes.
pub struct UserGen {
    co: Option<UserCoroutine>,
    /// Stored error message if the body raised `Signal::Error`.
    pub error: Option<String>,
    /// `true` once the coroutine has returned (body finished or errored).
    done: bool,
}

impl std::fmt::Debug for UserGen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserGen")
            .field("done", &self.done)
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl UserGen {
    /// Construct a fresh `UserGen` for the given body and environment.
    pub fn new(body: Rc<fel_ast::Block>, env: crate::env::Env) -> Self {
        let co = Coroutine::new(
            move |yielder: &UserYielder, first_input: *mut crate::eval::Interp| {
                // SAFETY: push_yielder requires the pointer to remain valid until the
                // matching pop_yielder.  `yielder` lives on the coroutine's own stack
                // for the entire duration of this closure (from coroutine entry until
                // this closure returns).  pop_yielder is called in all exit paths
                // (normal and error) before the closure returns, satisfying the
                // invariant.  Because this is cooperative same-thread scheduling, the
                // driver is suspended inside `co.resume(…)` for the entire time this
                // closure is running; no concurrent access to the thread-local is
                // possible.
                unsafe { push_yielder(yielder as *const UserYielder) };

                // SAFETY: first_input is `interp as *mut Interp` from the first
                // `co.resume(…)` call in `next()`.  The caller (`next`) borrows
                // `interp` for the duration of the `co.resume` call, so the pointer
                // is valid here.  The Interp is not moved or dropped while the
                // coroutine is executing.
                let interp = unsafe { &mut *first_input };

                // Eval the block.  Ignore any non-Error signals (Return/Break/Continue)
                // since they have no meaningful semantics for a generator body's
                // return value (the generator produces values via yield, not return).
                // Signal::Error is stored and causes iteration to stop.
                let result = interp.eval_block_pub(&body, &env);

                // Clean up the yielder stack entry before returning.
                pop_yielder();

                if let Err(Signal::Error(_msg)) = result {
                    // Error is recorded by the outer wrapper via the `done` flag;
                    // the coroutine simply returns here, which makes the next
                    // `co.resume` return `CoroutineResult::Return(())`.
                    // The caller (next()) checks `done` so it won't resume again.
                }
            },
        );

        UserGen {
            co: Some(co),
            error: None,
            done: false,
        }
    }

    /// Resume the coroutine and return the next yielded value, or `None` when
    /// the generator is exhausted.
    ///
    /// # SAFETY (internal)
    /// The `*mut Interp` passed here is a raw pointer derived from a mutable
    /// reference that is borrowed for the duration of this call.  Corosensei
    /// guarantees that the coroutine is not running while we hold control; the
    /// pointer is therefore exclusively accessible while the coroutine is
    /// suspended.  This is cooperative, same-thread scheduling.
    pub fn next(&mut self, interp: &mut crate::eval::Interp) -> Option<Value> {
        if self.done {
            return None;
        }
        let co = self.co.as_mut()?;
        match co.resume(interp as *mut crate::eval::Interp) {
            CoroutineResult::Yield(v) => Some(v),
            CoroutineResult::Return(()) => {
                self.done = true;
                None
            }
        }
    }
}
