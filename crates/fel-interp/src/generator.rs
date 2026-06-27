//! Generator support for the FEL interpreter.
//!
//! `GenFactory` is a re-iterable factory: calling `make_iter()` returns a fresh
//! `GenIter` each time, so the same `Value::Generator` can be looped multiple
//! times independently.
//!
//! Variants implemented in this task (Task 2):
//!   - `LazyRange` — finite integer range with a step.
//!   - `CountFrom` — infinite integer sequence from a start with a step.
//!
//! The `UserFn` variant and `GenIter::User` are **stubs** whose `next()` always
//! returns `None`.  They exist so that `Value::Generator` can carry a UserFn
//! factory and the code compiles cleanly.  Task 3 will replace `UserGen` with
//! a real coroutine-driven implementation.

use std::rc::Rc;

use crate::value::Value;

// ── GenFactory ────────────────────────────────────────────────────────────────

/// A re-iterable description of a generator.  Cheap to clone (Rc-wrapped by
/// `Value::Generator`); each call to `make_iter` produces an independent
/// iterator positioned at the start.
#[derive(Debug)]
pub enum GenFactory {
    LazyRange { start: i64, end: i64, step: i64 },
    CountFrom { start: i64, step: i64 },
    /// Driven in Task 3; in Task 2 make_iter() returns a stub that yields nothing.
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
            // Task 3 stub: UserFn is wired here but the iterator yields nothing.
            GenFactory::UserFn { .. } => GenIter::User(UserGen),
        }
    }
}

// ── GenIter ───────────────────────────────────────────────────────────────────

/// A stateful iterator over a generator sequence.
#[derive(Debug)]
pub enum GenIter {
    Range { cur: i64, end: i64, step: i64 },
    Count { cur: i64, step: i64 },
    /// Task 3 stub — replaced with a real coroutine-backed iterator in Task 3.
    User(UserGen),
}

impl GenIter {
    /// Advance the iterator and return the next value, or `None` when exhausted.
    ///
    /// The `interp` parameter is ignored by `Range`/`Count` (pure integer math);
    /// it will be used by `User` in Task 3 to drive the coroutine.
    pub fn next(&mut self, interp: &mut crate::eval::Interp) -> Option<Value> {
        match self {
            GenIter::Range { cur, end, step } => {
                let done = if *step > 0 { *cur >= *end } else { *cur <= *end };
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
            // Task 3 stub: always exhausted until coroutine is wired in Task 3.
            GenIter::User(u) => u.next(interp),
        }
    }
}

// ── UserGen stub ──────────────────────────────────────────────────────────────

/// Stub for user-defined generator coroutines.
///
/// **Task 3 replaces this entirely** with a `corosensei::Coroutine`-backed
/// implementation that drives the `yield` expression inside the generator body.
/// Until then, `next()` simply returns `None` so that iterating a UserFn
/// generator produces an empty sequence rather than a compile error.
#[derive(Debug)]
pub struct UserGen;

impl UserGen {
    #[allow(unused_variables)]
    pub fn next(&mut self, interp: &mut crate::eval::Interp) -> Option<Value> {
        // STUB: Task 3 implements coroutine-driven yield here.
        None
    }
}
