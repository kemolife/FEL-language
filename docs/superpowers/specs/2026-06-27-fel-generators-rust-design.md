# FEL Generators (Rust interpreter, milestone 2) — Design

**Date:** 2026-06-27
**Status:** Approved (design)
**Builds on:** interpreter milestone 1 (`fel-interp`), branch `rust-rewrite`.
**Parent spec:** `2026-06-27-fel-interpreter-rust-design.md`.

## Goal

Add generator (`yield`) support to the Rust tree-walking interpreter so the
full FEL language runs in Rust — including lazy, infinite generators. After
this, examples `11_generators` and `15_generators_errors` run and byte-match the
PHP interpreter, removing the last execution gap before PHP can be deleted.

A faithful port of the PHP behavior (`Evaluator::evalYieldExpression` +
`FunctionApplier::makeGenerator` + `GeneratorObject` + the lazy stdlib builtins),
using a Rust stackful coroutine instead of PHP Fibers.

## Decision: stackful coroutine via `corosensei`

PHP suspends mid-stack with `Fiber::suspend`. Rust has no built-in equivalent.
The chosen mechanism is the **`corosensei`** crate — a same-thread stackful
coroutine (the Fiber analog):

- No value-model change (keeps `Rc`/`RefCell`; threads/`Arc` rejected as
  invasive + slow).
- Same thread → driver and coroutine never run simultaneously; the coroutine
  just runs on its own stack and swaps back on `suspend`.
- One contained `unsafe`: the `&mut Interp` evaluator is handed across the stack
  swap by raw pointer (sound because execution is strictly cooperative — the
  driver is suspended for the entire duration a coroutine runs, and vice versa).

Rejected: threads+channels (forces `Arc`/`Mutex` everywhere; per-yield OS
context switch; thread-per-instance; blocked-thread teardown on abandoned
infinite generators), eager materialization (cannot terminate on infinite
generators), CPS/state-machine rewrite (rewrites the whole evaluator).

## Value model addition

- `Value::Generator(Rc<GenFactory>)`. Generators are **re-iterable** (example 11
  loops the same `lazy_range` twice, fresh each time), so the value is a
  *factory* that produces a fresh coroutine on demand — mirroring PHP
  `GeneratorObject` holding a `\Generator` factory.
- `GenFactory` is an enum so both user `yield` generators and the builtin lazy
  sequences share one driver:
  - `UserFn { body: Rc<Block>, env: Env }` — a called `fn` whose body contains
    `yield`; the coroutine evals `body` in an enclosed `env`.
  - `Builtin(Rc<dyn Fn() -> GenIter>)` (or a small enum of the lazy builtins:
    `LazyRange{start,end,step}`, `CountFrom{start,step}`) — produces values
    without a coroutine where simpler, or via the same coroutine path.
- `GenIter` wraps `corosensei::Coroutine<Resume, Yield=Value, Return=()>` plus a
  `done` flag; `next(&mut self, interp: &mut Interp) -> Option<Value>` resumes
  and returns the next yielded value (or `None` when finished).

## Components

```
crates/fel-interp/
├── Cargo.toml          # + corosensei
└── src/
    ├── generator.rs    # NEW: GenFactory, GenIter, the coroutine driver,
    │                   #      thread-local yielder stack, contains_yield()
    ├── eval.rs         # MODIFY: Expr::Yield arm; apply() returns a Generator
    │                   #         when the called fn body contains yield;
    │                   #         for-in over Value::Generator
    ├── builtins.rs     # MODIFY/eval special-cases: lazy_range, count_from,
    │                   #         take (gen+array), to_array (gen+array)
    └── value.rs        # MODIFY: Value::Generator variant, inspect/type_name
```

### generator.rs

- `contains_yield(block: &Block) -> bool` — true if a `yield` appears in the
  subtree NOT descending into a nested `Func`/`MethodDef` (port `containsYield`).
- Thread-local `YIELDERS: RefCell<Vec<*mut Yielder<...>>>` — a stack of the
  currently-active coroutine yielders (supports nested generators). `yield`
  reads the top; empty → `Signal::Error("yield outside of a generator function")`.
- `GenIter::new(factory_input)` builds a `corosensei::Coroutine`. The coroutine
  closure owns the `Rc<Block>` + `Env` (both `'static`-safe via `Rc`); on each
  `resume` it receives the current `*mut Interp`. On entry it pushes its yielder
  onto the thread-local stack, evals the body via `unsafe { &mut *interp_ptr }`,
  and pops on exit/suspend.
- `GenIter::next(interp) -> Option<Value>` — `resume(interp as *mut _)`; on
  `CoroutineResult::Yield(v)` → `Some(v)`; on `Return(())` → `None` (mark done).
- Driving an Error out of a coroutine: if the body eval returns
  `Err(Signal::Error)`, surface it (the driver builtin/for-in propagates it).

### eval.rs hooks

- `Expr::Yield { value, .. }` → eval `value`; look up the active yielder
  (thread-local); if none → `Err(Signal::Error("yield outside of a generator
  function"))`; else `suspend(value)` and return the resume input (or Null).
- `apply` (calling a `FuncObj`): if `contains_yield(&func.body)` → instead of
  running the body, bind params into an enclosed env and return
  `Value::Generator(Rc::new(GenFactory::UserFn{ body, env: bound_env }))`.
  (Port `FunctionApplier`: a generator fn call yields a generator value.)
- `for-in` over `Value::Generator` → get a fresh `GenIter` from the factory,
  loop `next(interp)`, bind the loop var, run the body (same Break/Continue/
  Return/Error handling as the array path).

### builtins (re-enabled, port `Builtins.php`)

- `lazy_range(end)` / `lazy_range(start,end)` / `lazy_range(start,end,step)` →
  `Value::Generator` (finite lazy sequence).
- `count_from(start)` / `count_from(start,step)` → `Value::Generator` (infinite).
- `take(seq, n)` → if `seq` is an Array, first `n` elements (existing behavior);
  if a Generator, drive a fresh `GenIter` pulling up to `n` values → Array.
- `to_array(seq)` → Array unchanged if Array; if Generator, drive to completion
  → Array (hangs on infinite, exactly like PHP — the user must `take` first).
  These higher-order/generator-driving builtins are special-cased in eval.rs
  (they need `&mut Interp` to drive the coroutine), like `map`/`display`.

## Data flow (example: `take(naturals(), 5)`)

```
naturals()  → apply sees body contains yield → Value::Generator(UserFn{body,env})
take(gen,5) → special-cased in eval: factory.make() → GenIter
              loop 5×: GenIter::next(interp) → resume coroutine →
                 body runs: while(true){ yield i; i+=1 } → suspend(i) → Some(i)
              collect [0,1,2,3,4] → Array; drop GenIter (coroutine stack freed)
```

## Error handling

- `yield` outside a generator → `Signal::Error("yield outside of a generator
  function")`.
- An `Error`/`throw` inside a generator body surfaces when the driver resumes
  (the driver propagates the `Signal::Error`).
- `to_array` on an infinite generator hangs (faithful to PHP — documented;
  not a crash).
- Dropping a `GenIter` mid-iteration (e.g. `take` stops early) cleanly unwinds
  the coroutine stack (corosensei drop semantics). No leaked threads/stacks.
- No panics on valid input; the single `unsafe` deref is sound by the
  cooperative-scheduling invariant (documented in generator.rs).

## Testing

- **unit:** `contains_yield` true/false (incl. not descending into nested fn);
  a simple user generator driven via `take` → expected prefix; an infinite
  generator (`while(true){yield i; i+=1}`) + `take(g,5)` → `[0,1,2,3,4]`
  (terminates); `to_array` of a finite generator; `yield` outside a generator →
  Error; re-iterating a `lazy_range` twice yields the same sequence twice.
- **golden:** re-enable `11_generators` and `15_generators_errors` in the golden
  suite — run through the interpreter, assert stdout byte-matches the PHP output
  (captured via `php bin/fel examples/<n>.fel`, stderr/amqp-warning stripped).
- **regression:** all existing fel-interp tests (90+) and the M1 golden examples
  still pass; whole workspace green + clippy clean.

## Out of scope

- Generator support in the LLVM *compiler* (compiler stays at its numeric
  subset; generators are interpreter-only, as in PHP).
- Native `native.php` packages (`date`/`http`) — separate effort; their absence
  is the only remaining gap before PHP removal after this lands.
- `match`-on-generator or other non-PHP generator features.

## Risk: corosensei API

The exact `corosensei` API (coroutine type parameters, the resume-result enum,
yielder signature, version) must be verified before writing the driver — the
implementation plan front-loads a tiny corosensei spike (build a trivial
coroutine that yields a few ints and is driven to completion) to lock the
version + API shape, exactly as the compiler effort spiked inkwell first.

## Success criteria

- `fel run examples/11_generators.fel` and `fel run examples/15_generators_errors.fel`
  produce output byte-matching the PHP interpreter.
- The generator unit tests pass, including the infinite-generator `take` case.
- All prior fel-interp + workspace tests remain green; clippy clean.
- After this, the only PHP-only functionality left is native packages — making a
  subsequent PHP-removal plan a near-zero-regression step.
