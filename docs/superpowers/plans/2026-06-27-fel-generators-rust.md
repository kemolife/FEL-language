# FEL Generators (interpreter M2, corosensei) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `yield`/generator support to the Rust interpreter (`fel-interp`) so examples `11_generators` and `15_generators_errors` run and byte-match PHP.

**Architecture:** `Value::Generator(Rc<GenFactory>)` — a re-iterable factory. `lazy_range`/`count_from` are plain Rust integer iterators (no coroutine). User `fn` bodies containing `yield` run on a `corosensei` stackful coroutine; the evaluator reaches the active yielder via a thread-local stack, and the `&mut Interp` crosses the stack swap by raw pointer (sound: cooperative, same-thread). Drivers: `for-in`, `take`, `to_array`.

**Tech Stack:** Rust 1.96, `corosensei` (stackful coroutines). Builds on fel-interp M1. No LLVM dep.

**Reference to port:** `src/Object/Type/GeneratorObject.php` (factory + iterator), `src/Evaluator/Evaluator.php` (`evalYieldExpression`, `containsYield`, `evalForInExpression` generator branch), `src/Evaluator/Call/FunctionApplier.php` (`makeGenerator`), `src/Evaluator/Builtins.php` (`lazy_range`, `count_from`, `take`, `to_array`).

## Global Constraints

- `fel-interp` has NO LLVM dep — `cargo test -p fel-interp` runs directly. (The whole-workspace test in the final task needs `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19` because fel-cli links fel-compiler.)
- Add `corosensei` to `crates/fel-interp/Cargo.toml`; the exact version + API are LOCKED by Task 1 (the spike) and recorded in the ledger; later tasks use what Task 1 locked.
- Generators are **re-iterable**: a `Value::Generator` is a factory; each drive (`for-in`/`take`/`to_array`) creates a FRESH iterator. (Port `GeneratorObject::iterator()`.)
- `lazy_range`/`count_from` produce integer sequences (port the PHP arg-validation + semantics exactly): `lazy_range` 1–3 int args → [0,end)/[start,end)/step; `count_from` 1–2 int args → infinite from start by step (default 1); step 0 → error; args must be INTEGER.
- `take(seq, n)`: 2 args, n must be INTEGER ≥ 0; Array → first n; Generator → drive up to n. Returns an Array.
- `to_array(seq)`: 1 arg; Array → itself; Generator → drive to completion → Array (hangs on infinite, like PHP).
- `yield` outside a generator → `Signal::Error("yield outside of a generator function")`.
- A `fn` whose body contains `yield` (NOT inside a nested `Func`/`MethodDef`) is a generator: CALLING it returns a `Value::Generator`, it does NOT run the body (port `FunctionApplier`/`containsYield`).
- `Value::Generator` inspect → `<generator>`; type_name → `GENERATOR`.
- The single `unsafe` (raw `&mut Interp` across the coroutine swap) must be documented in generator.rs with the cooperative-scheduling soundness argument.
- Do NOT modify PHP, examples, stdlib, or other crates. Do NOT `git add -A` (untracked `editors/zed-fel/grammars/` must not be staged); stage only `crates/fel-interp` (+ root Cargo.toml only if changed). The golden test re-enables examples 11 & 15 — capture goldens via `php bin/fel examples/<n>.fel` (strip the amqp warning line).

---

### Task 1: corosensei API spike

**Files:** Modify `crates/fel-interp/Cargo.toml`; create `crates/fel-interp/tests/coro_spike.rs`.

**Goal:** lock the corosensei version + API by building a trivial coroutine that yields `1,2,3` and is driven to completion. This removes the API-uncertainty risk before the real driver is written. Allowed to iterate on version/API until it compiles + passes.

- [ ] **Step 1: Add the dep + write the spike test**

Add to `crates/fel-interp/Cargo.toml` `[dependencies]`: `corosensei = "0.2"` (adjust to the latest resolvable version if 0.2 doesn't resolve).

`crates/fel-interp/tests/coro_spike.rs`:
```rust
// Locks the corosensei API used by the generator driver.
use corosensei::{Coroutine, CoroutineResult};

#[test]
fn coroutine_yields_then_returns() {
    // Yields 1,2,3 then returns. Resume input is () here.
    let mut co: Coroutine<(), i32, ()> = Coroutine::new(|yielder, _input: ()| {
        for i in 1..=3 {
            yielder.suspend(i);
        }
    });

    let mut got = Vec::new();
    loop {
        match co.resume(()) {
            CoroutineResult::Yield(v) => got.push(v),
            CoroutineResult::Return(()) => break,
        }
    }
    assert_eq!(got, vec![1, 2, 3]);
}
```

- [ ] **Step 2: Build + run, adjusting the API to the resolved corosensei version**

Run: `cargo test -p fel-interp --test coro_spike`
Expected: PASS. If the type params / `resume` result / `suspend` name differ in the resolved version, ADJUST the spike (and note the real API) until it compiles and prints `1,2,3`. The point is to discover the exact API. Record the working `(corosensei version, Coroutine type-param order, resume-result enum, suspend signature)` in the ledger.

- [ ] **Step 3: Commit**
```bash
git add Cargo.toml crates/fel-interp/Cargo.toml crates/fel-interp/tests/coro_spike.rs
git commit -m "feat(interp): corosensei spike — lock coroutine API for generators"
```

---

### Task 2: Value::Generator + lazy builtins (lazy_range/count_from/take/to_array, no user yield)

**Files:** Create `crates/fel-interp/src/generator.rs`; modify `value.rs` (Generator variant + inspect/type_name), `builtins.rs`/`eval.rs` (lazy_range, count_from, take, to_array), `lib.rs` (`pub mod generator;`).

**Interfaces produced:**
- `value::Value::Generator(std::rc::Rc<generator::GenFactory>)`.
- `generator::GenFactory` enum: `LazyRange { start: i64, end: i64, step: i64 }`, `CountFrom { start: i64, step: i64 }`, and `UserFn { body: std::rc::Rc<fel_ast::Block>, env: crate::env::Env }` (UserFn is wired to drive in Task 3; in Task 2 it may exist but only LazyRange/CountFrom are produced/driven).
- `generator::GenIter` with `fn next(&mut self, interp: &mut crate::eval::Interp) -> Option<Value>` — for LazyRange/CountFrom it ignores `interp` and steps an integer counter; UserFn is added in Task 3.
- `GenFactory::make_iter(&self) -> GenIter` — fresh iterator each call (re-iterable).
- `value::Value` inspect Generator → `"<generator>"`, type_name → `"GENERATOR"`.

This task makes example 11 (lazy_range/count_from/take/to_array/for-in over generators) work WITHOUT user `yield`.

- [ ] **Step 1: Failing tests** (append to lib.rs tests, using eval_str / run_capture helpers)
```rust
#[test]
fn lazy_range_via_take_and_to_array() {
    // lazy_range(0,5) → take 3 → [0, 1, 2]; to_array(lazy_range(100,103)) → [100, 101, 102]
    assert_eq!(run_capture("display(take(lazy_range(0,5), 3));"), "[0, 1, 2]\n");
    assert_eq!(run_capture("display(to_array(lazy_range(100,103)));"), "[100, 101, 102]\n");
}

#[test]
fn count_from_is_infinite_but_take_bounds_it() {
    assert_eq!(run_capture("display(take(count_from(1), 4));"), "[1, 2, 3, 4]\n");
    assert_eq!(run_capture("display(take(count_from(0, 2), 5));"), "[0, 2, 4, 6, 8]\n");
}

#[test]
fn for_in_over_lazy_range() {
    assert_eq!(run_capture("for (n in lazy_range(0,3)) { display(n); }"), "0\n1\n2\n");
}

#[test]
fn lazy_range_is_reiterable() {
    // same generator value looped twice → same sequence twice
    assert_eq!(
        run_capture("let r = lazy_range(0,2); for (x in r) { display(x); } for (x in r) { display(x); }"),
        "0\n1\n0\n1\n"
    );
}

#[test]
fn take_on_array_still_works() {
    assert_eq!(run_capture("display(take([10,20,30,40], 2));"), "[10, 20]\n");
}
```

- [ ] **Step 2: Run — FAIL** (`generators not yet supported` or wrong). `cargo test -p fel-interp`

- [ ] **Step 3: Implement generator.rs (LazyRange/CountFrom) + Value::Generator**

`generator.rs`:
```rust
use crate::env::Env;
use crate::value::Value;
use std::rc::Rc;

pub enum GenFactory {
    LazyRange { start: i64, end: i64, step: i64 },
    CountFrom { start: i64, step: i64 },
    UserFn { body: Rc<fel_ast::Block>, env: Env }, // driven in Task 3
}

impl GenFactory {
    pub fn make_iter(self: &Rc<Self>) -> GenIter {
        match &**self {
            GenFactory::LazyRange { start, end, step } => GenIter::Range {
                cur: *start, end: *end, step: *step,
            },
            GenFactory::CountFrom { start, step } => GenIter::Count { cur: *start, step: *step },
            GenFactory::UserFn { .. } => GenIter::user(self.clone()), // implemented in Task 3
        }
    }
}

pub enum GenIter {
    Range { cur: i64, end: i64, step: i64 },
    Count { cur: i64, step: i64 },
    // User variant added in Task 3
    User(UserGen),
}

impl GenIter {
    pub fn next(&mut self, interp: &mut crate::eval::Interp) -> Option<Value> {
        match self {
            GenIter::Range { cur, end, step } => {
                let done = if *step > 0 { *cur >= *end } else { *cur <= *end };
                if done { return None; }
                let v = *cur;
                *cur += *step;
                Some(Value::Int(v))
            }
            GenIter::Count { cur, step } => {
                let v = *cur;
                *cur += *step;
                Some(Value::Int(v))
            }
            GenIter::User(u) => u.next(interp), // Task 3
        }
    }
}
```
(In Task 2, stub `GenIter::user` / `UserGen` minimally so it compiles — e.g. a unit struct whose `next` returns `None` — and replace it fully in Task 3. Document the stub.)

`value.rs`: add `Generator(Rc<crate::generator::GenFactory>)` to `Value`; inspect → `"<generator>".to_string()`; type_name → `"GENERATOR"`. PartialEq: Generators compare by `Rc::ptr_eq`.

- [ ] **Step 4: Wire builtins lazy_range/count_from (pure builtins) + take/to_array + for-in (special-cased in eval, need interp to drive)**

- `lazy_range`/`count_from`: pure builtins in builtins.rs — validate args (port Builtins.php messages), build `Value::Generator(Rc::new(GenFactory::LazyRange{..}))` / `CountFrom{..}`.
- `take`/`to_array`: special-case in eval.rs's Call handling (like map/display — they need `&mut Interp` to drive a `GenIter`). `take(seq,n)`: if `Value::Array` → first n; if `Value::Generator(f)` → `let mut it = f.make_iter(); pull up to n via it.next(self)` → Array. `to_array(seq)`: Array→itself; Generator→drive to completion. Keep their existing array behavior.
- for-in over `Value::Generator` in eval.rs: `let mut it = f.make_iter(); while let Some(v) = it.next(self) { bind loop var; run body with Break/Continue/Return/Error handling }`.
- Remove the M1 "generators not yet supported" stub for lazy_range/count_from/take/to_array/for-in-over-generator.

- [ ] **Step 5: Run — PASS** (`cargo test -p fel-interp`).
- [ ] **Step 6: Commit**
```bash
git add crates/fel-interp
git commit -m "feat(interp): Value::Generator + lazy_range/count_from/take/to_array/for-in (no user yield)"
```

---

### Task 3: user `fn` generators via corosensei (yield)

**Files:** Modify `crates/fel-interp/src/generator.rs` (UserGen via corosensei + thread-local yielder), `eval.rs` (Expr::Yield arm; apply returns Generator for yield-bodies), `value.rs` if needed.

**Interfaces produced:**
- `generator::contains_yield(block: &fel_ast::Block) -> bool` — port `Evaluator::containsYield` (true if a `Expr::Yield` appears, NOT descending into a nested `Expr::Func` or `Stmt::MethodDef`).
- `generator::UserGen` — wraps a `corosensei::Coroutine` driving `GenFactory::UserFn`'s body; `next(&mut self, interp: &mut Interp) -> Option<Value>` resumes it.
- A thread-local yielder stack so the `Expr::Yield` eval arm can suspend the active coroutine.

This task makes example 15 (user `naturals`/`squares` with `yield`) work.

- [ ] **Step 1: Failing tests** (append)
```rust
#[test]
fn user_generator_finite() {
    // squares(n): yields i*i for i in 1..=n
    let src = "let squares = fn(n) { let i = 1; while (i <= n) { yield i * i; i += 1; } }; display(to_array(squares(4)));";
    assert_eq!(run_capture(src), "[1, 4, 9, 16]\n");
}

#[test]
fn user_generator_infinite_take() {
    let src = "let naturals = fn() { let i = 0; while (true) { yield i; i += 1; } }; display(to_array(take(naturals(), 5)));";
    assert_eq!(run_capture(src), "[0, 1, 2, 3, 4]\n");
}

#[test]
fn contains_yield_detection() {
    use fel_parser::parse;
    use fel_interp::generator::contains_yield; // adjust path/visibility as needed
    let (p, _e) = parse("fn() { yield 1; }");
    // extract the function body block and assert contains_yield is true;
    // and a body with a nested fn that yields → false at the outer level.
    // (Implement via a small helper that locates the first Func body.)
    let _ = p; // see implementation for the exact extraction
}

#[test]
fn yield_outside_generator_errors() {
    let r = eval_str("yield 5");
    assert!(r.unwrap_err().contains("yield outside of a generator"));
}
```
(For `contains_yield_detection`, make `contains_yield` reachable from the test — `pub` in the crate — and feed it a `Block`. If extracting the body from the parsed program is awkward in the test, assert the behavior indirectly via a generator that contains a nested non-yielding fn and still drives correctly.)

- [ ] **Step 2: Run — FAIL.** `cargo test -p fel-interp`

- [ ] **Step 3: Implement contains_yield + UserGen (corosensei) + thread-local yielder + eval hooks**

- `contains_yield(block)`: recursive walk over Stmt/Expr; `Expr::Yield` → true; do NOT descend into `Expr::Func` or `Stmt::MethodDef` bodies. (Port `containsYield`.)
- Thread-local: `thread_local! { static YIELDERS: RefCell<Vec<*mut Yielder<(), Value>>> = ... }` (type per the Task-1-locked API). `push_yielder`/`pop_yielder`/`current_yielder` helpers.
- `UserGen`: holds a `corosensei::Coroutine<*mut Interp, Value, ()>` (resume input = the interp pointer; yield = Value; return = ()). The coroutine closure owns `Rc<Block>` + `Env`. On each resume it receives the `*mut Interp`; on first entry it pushes its yielder pointer onto the thread-local stack and `eval_block(body)` via `unsafe { &mut *interp_ptr }`; on suspend it stays parked; on completion it pops the yielder and returns. Document the `unsafe` soundness (cooperative same-thread; driver suspended during resume).
  - `UserGen::next(interp)`: `match self.co.resume(interp as *mut _) { Yield(v) => Some(v), Return(()) => None }`. (If the body errors, surface it — store the `Signal::Error` and have `next` return None after recording it, or panic-free propagate; simplest faithful: the body's `Err(Signal::Error)` should propagate to the driver — store it in the UserGen and let the driving builtin/for-in check it. Keep it simple: on error, suspend a sentinel is not possible; instead store `Option<Signal>` on UserGen and expose it; the driver (take/to_array/for-in) checks and propagates. Document this.)
- `GenIter::user(factory)` / `GenIter::User(UserGen)`: build the coroutine from `GenFactory::UserFn { body, env }` (the env already has params bound by `apply`).
- eval.rs `Expr::Yield { value, .. }`: eval `value`; `current_yielder()` → if None → `Err(Signal::Error("yield outside of a generator function"))`; else `unsafe { (*yielder_ptr).suspend(value) }` and return the resume value (or Null). (suspend returns the next resume input = `*mut Interp`; ignore it for the value, the thread-local already has the yielder.)
- eval.rs `apply` for a `FuncObj`: if `contains_yield(&func.body)` → bind params into an enclosed env (as the normal call does) but DO NOT run; return `Value::Generator(Rc::new(GenFactory::UserFn { body: func.body.clone(), env: bound_env }))`.

- [ ] **Step 4: Run — PASS** (`cargo test -p fel-interp`).
- [ ] **Step 5: Commit**
```bash
git add crates/fel-interp
git commit -m "feat(interp): user yield generators via corosensei (contains_yield, coroutine driver)"
```

---

### Task 4: golden — re-enable examples 11 & 15

**Files:** Modify `crates/fel-interp/tests/golden.rs`.

- [ ] **Step 1: Capture goldens + add the tests**

Capture: `php bin/fel examples/11_generators.fel` and `php bin/fel examples/15_generators_errors.fel`, stripping the PHP amqp-startup warning line (it lands on stdout on this machine — filter the line containing `amqp` / `Unable to load dynamic library` and any leading blank line). Embed each captured stdout as a golden constant.

Add to `crates/fel-interp/tests/golden.rs` two tests that run `examples/11_generators.fel` and `examples/15_generators_errors.fel` through the interpreter (Engine with stdlib_dir at the repo stdlib) and assert stdout == the embedded golden (byte-exact `assert_eq!`). Remove the M1 assertions that these produce a "generators not yet supported" error.

- [ ] **Step 2: Run — fix any mismatch in the generator code (not the goldens).**
Run: `cargo test -p fel-interp --test golden`
Expected: all golden examples (now incl. 11 & 15) pass. If 11/15 mismatch, the bug is in the generator implementation/inspect/formatting — fix it (do NOT edit the golden strings; they are the PHP reference). Likely culprits: integer formatting in arrays, take/to_array off-by-one, infinite-loop (a missing break in the driver), or the order of yields.

- [ ] **Step 3: Commit**
```bash
git add crates/fel-interp/tests/golden.rs
git commit -m "test(interp): re-enable generator examples 11 & 15 in golden suite"
```

---

### Task 5: workspace green + clippy + fmt

**Files:** none (verification + minimal cleanup).

- [ ] **Step 1: fel-interp green (no LLVM needed)**
Run: `cargo test -p fel-interp`
Expected: all pass (M1 tests + new generator unit tests + golden incl. 11 & 15).

- [ ] **Step 2: Whole workspace green**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-runtime
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
```
Expected: all crates pass (Phase 1, fel-runtime, fel-compiler incl. golden, fel-lsp, fel-interp incl. generator goldens, fel-cli). If anything fails, report BLOCKED.

- [ ] **Step 3: Clippy + fmt**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo clippy --all-targets -- -D warnings
cargo fmt --all
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
```
Expected: zero warnings; green after fmt. The `unsafe` block in generator.rs may need a `// SAFETY:` comment to satisfy `clippy::missing_safety_doc` / `undocumented_unsafe_blocks` — add the cooperative-scheduling soundness note.

- [ ] **Step 4: Smoke test via CLI**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo run -q -p fel-cli -- run examples/15_generators_errors.fel
```
Expected: prints `[0, 1, 2, 3, 4]`, `[1, 4, 9, 16]`, `5`, `division by zero` (the example's output).

- [ ] **Step 5: Commit** (no `git add -A`; stage only crates/fel-interp + Cargo.toml if changed)
```bash
git add crates/fel-interp Cargo.toml
git commit -m "chore(interp): clippy + fmt clean for generators"
```

---

## Self-Review

**1. Spec coverage** (`2026-06-27-fel-generators-rust-design.md`): corosensei decision + spike → Task 1; Value::Generator + re-iterable factory + lazy_range/count_from/take/to_array/for-in → Task 2; contains_yield + user yield via corosensei + thread-local yielder + apply-returns-generator + Yield arm → Task 3; golden 11 & 15 → Task 4; workspace green/clippy/fmt + the documented unsafe → Task 5. The corosensei-API risk is front-loaded (Task 1). ✓

**2. Placeholder scan:** Task 2 deliberately stubs `GenIter::User`/`UserGen` minimally (returns None) and Task 3 replaces it — an explicit sequencing scaffold (so example 11 lands before example 15), removed by Task 3, not a vague gap. The `contains_yield_detection` test notes the body-extraction nuance and gives a fallback. No TBD/TODO; lazy builtins point at Builtins.php for exact arg messages but supply the Rust structure + tests + golden gate.

**3. Type consistency:** `GenFactory` variants (LazyRange/CountFrom/UserFn) and `GenIter::next(&mut self, &mut Interp) -> Option<Value>` consistent across Tasks 2–3. `Value::Generator(Rc<GenFactory>)`, inspect `<generator>`, type_name `GENERATOR` consistent (value.rs Task 2). `contains_yield(&Block) -> bool` and the thread-local yielder introduced Task 3 and used by the Yield arm. take/to_array/for-in driving via `make_iter()` + `next(interp)` consistent.

**Documented deviations:** lazy_range/count_from are plain Rust iterators (not coroutines) — an optimization over PHP's generator-for-everything, observationally identical. The single `unsafe` (interp pointer across the swap) is the corosensei analog of PHP's Fiber sharing the evaluator; documented soundness.

## Follow-up (after this)
- PHP removal becomes near-zero-regression (only native `native.php` packages remain PHP-only).
- Optional: generator support is interpreter-only (compiler stays numeric subset), same as PHP.
