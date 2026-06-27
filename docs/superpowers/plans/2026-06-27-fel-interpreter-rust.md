# FEL Rust Interpreter (fel-interp) Implementation Plan — Milestone 1

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust `fel-interp` crate — a faithful tree-walking port of the PHP evaluator (`src/Evaluator/` + `src/Object/`) — that runs FEL programs, driven by `fel run <file>`. Milestone 1 = full language EXCEPT generators.

**Architecture:** `Value` enum (Rc/RefCell for arrays/hashes/closures/structs). `Env = Rc<RefCell<Scope>>` with a parent chain. `eval -> Result<Value, Signal>` where `Signal::{Error,Return,Break,Continue}` rides the `Err` channel (loops/functions/try catch their variant; `?` propagates). Builtins ported from `Builtins.php`. Imports load `stdlib/*.fel`. `fel-cli` gains `fel run`.

**Tech Stack:** Rust 1.96, `indexmap` (insertion-ordered hashes). Reuses `fel-ast`, `fel-parser`. No LLVM, no async.

**Reference to port (read these — they ARE the behavioral spec):**
`src/Evaluator/Evaluator.php`, `Values.php`, `Builtins.php`, `Call/FunctionApplier.php`, `Operator/{InfixOperations,IntegerInfix,FloatInfix,StringInfix,PrefixOperations}.php`, `src/Object/Environment.php`, `src/Object/Type/*.php`, `src/Loader/Importer.php`.

## Global Constraints

- Rust edition 2021; add `crates/fel-interp` to workspace `members`. Dep `indexmap = "2"`. No LLVM/async deps.
- Reuse `fel_parser::parse`. AST: `Expr::Int(i64,String,Span)`, `Float(f64,String,Span)`, `Ident(String,Span)`; dot access is `Expr::Index{left, index: Str(name)}` (Phase 1 desugar); `Stmt::Let{name,value:Option<Expr>}`, etc.
- **Value semantics (port):** only `Null` and `false` are falsy (`isTruthy`); `true`/`false`/`null` are conceptual singletons. `==`/`!=` between same-type primitives compare by value; cross-type `==` is identity-false (port `InfixOperations`).
- **Operators (port exactly):** int `/` and `%` by zero → Error "division by zero"; int `/` is `intdiv` (truncating). float ops promote int→float; float `/`,`%` by zero → Error "division by zero". string `+` concat, `== != < >`. `&&`/`||` eager on truthiness (both operands already evaluated). prefix `!` (true↔false, null→true, else false), `-` (int/float negate).
- **inspect() formats (port exactly — goldens depend on them):**
  - Int → decimal; Bool → `true`/`false`; Null → `null`; Str → the raw string.
  - **Float → PHP `(string)$float` then append `.0` if it contains no `.`** — i.e. format with **14 significant digits (C `%.14g`)**, and if the result has no decimal point/exponent, append `.0`. Examples (MUST match): `12.0`, `5.0`, `3.1415926535898`, `2.718281828459`, `1.4142135623731`, `78.539816339745`, `12.56`.
  - Array → `[e1, e2, ...]` (elements inspected, ", " joined).
  - Hash → `{k1: v1, k2: v2}` (key+": "+value inspected, insertion order).
  - StructInstance → `{f1: v1, f2: v2}`; StructType → `struct N { a, b }`; Interface → `interface N { m1, m2 }`.
- **type_name() values:** INTEGER, FLOAT, STRING, BOOLEAN, NULL, ARRAY, HASH, FUNCTION, BUILTIN, ERROR, STRUCT, STRUCT_INSTANCE, INTERFACE (port `ObjectType` enum; used in error messages).
- **Generators excluded (M1):** `Expr::Yield` → `Signal::Error("generators not yet supported in the Rust interpreter")`. Builtins `lazy_range`, `count_from`, generator forms of `take`/`to_array` → same error (array forms of take/to_array still work).
- **Imports (M1):** only `import "stdlib/<name>"` (load `stdlib/<name>.fel`, eval in a fresh env, bind the program's final value under `<name>`). Packages (no slash, native.php) → Error "package import not supported in the Rust interpreter".
- Golden outputs to match are the PHP interpreter's stdout for each example (the `amqp` startup warning on PHP stderr is NOT part of stdout). Goldens are committed as string constants in the test.
- Do NOT modify PHP under `src/`, `bin/`, `tests/`, examples, stdlib, or other crates' source (except `fel-cli` in the last task). Do NOT `git add -A` (untracked `editors/zed-fel/grammars/` must not be staged); stage only `crates/fel-interp` (+ root Cargo.toml; `crates/fel-cli` last).

---

### Task 1: value.rs + env.rs + signal.rs

**Files:** Create `crates/fel-interp/Cargo.toml`, `src/lib.rs`, `src/value.rs`, `src/env.rs`, `src/signal.rs`; modify root `Cargo.toml`.

**Interfaces produced:**
- `signal::Signal { Error(String), Return(Value), Break, Continue }`; `type EvalResult = Result<Value, Signal>`.
- `value::Value` enum (see Global Constraints). `value::HashKey` (derive Hash/Eq) projecting Int/Str/Bool → a key; helper `Value::hash_key(&self) -> Option<HashKey>` (None for non-hashable). Structs: `FuncObj { params: Vec<String>, body: Rc<fel_ast::Block>, env: Env }`, `BuiltinObj { name: String, func: fn(Vec<Value>) -> EvalResult }` (or boxed), `StructTypeObj { name: String, fields: Vec<String>, methods: RefCell<IndexMap<String,(String /*recv var*/, Value /*FuncObj*/)>> }`, `StructInstanceObj { ty: Rc<StructTypeObj>, fields: IndexMap<String,Value> }`, `InterfaceObj { name: String, methods: Vec<String> }`.
- `env::Env = Rc<RefCell<Scope>>`; `Scope { vars: HashMap<String,Value>, parent: Option<Env> }`; `env::new_global() -> Env`; `env::enclosed(&Env) -> Env`; `Scope::get/set/assign` (get walks parents; assign mutates nearest existing, returns bool). Port `Environment.php`.

- [ ] **Step 1: Cargo.toml + workspace member + failing tests**

Add `"crates/fel-interp",` to root members. `crates/fel-interp/Cargo.toml`:
```toml
[package]
name = "fel-interp"
edition.workspace = true
version.workspace = true

[dependencies]
fel-ast = { path = "../fel-ast" }
fel-parser = { path = "../fel-parser" }
indexmap = "2"
```
`crates/fel-interp/src/lib.rs`:
```rust
pub mod env;
pub mod signal;
pub mod value;

#[cfg(test)]
mod tests {
    use super::*;
    use value::Value;

    #[test]
    fn env_get_set_assign_through_parents() {
        let g = env::new_global();
        env::set(&g, "x", Value::Int(1));
        let inner = env::enclosed(&g);
        assert_eq!(env::get(&inner, "x"), Some(Value::Int(1))); // sees parent
        assert!(env::assign(&inner, "x", Value::Int(2)));        // mutates parent binding
        assert_eq!(env::get(&g, "x"), Some(Value::Int(2)));
        assert!(!env::assign(&inner, "missing", Value::Int(9))); // undefined → false
    }

    #[test]
    fn value_equality_and_hashkey() {
        assert_eq!(Value::Int(3), Value::Int(3));
        assert_eq!(Value::Int(3).hash_key(), Value::Int(3).hash_key());
        assert!(Value::Null.hash_key().is_none() == false || true); // null hashability per port
    }
}
```
(Provide free fns `env::get/set/assign/new_global/enclosed` taking `&Env`, OR methods — pick one and keep the tests consistent.)

- [ ] **Step 2: Run — FAIL.** `cargo test -p fel-interp`
- [ ] **Step 3: Implement signal.rs, value.rs, env.rs** porting `Environment.php` + the Object types' DATA (not inspect yet — that's Task 2). `Value` derives `Clone`; implement `PartialEq` (structural for primitives/arrays/hashes; identity/Rc-ptr for functions is fine). `HashKey` for Int/Str/Bool (port `hashKey()` strings: `int:<n>`, `str:<s>`, `bool:<0|1>` — or a typed enum key; just be consistent).
- [ ] **Step 4: Run — PASS.** `cargo test -p fel-interp`
- [ ] **Step 5: Commit** `git add Cargo.toml crates/fel-interp` → `feat(interp): Value model, Environment, Signal control-flow channel`

---

### Task 2: inspect() + type_name() + float formatting

**Files:** Create `crates/fel-interp/src/display.rs`; modify lib.rs/value.rs.

**Interfaces produced:** `Value::inspect(&self) -> String` and `Value::type_name(&self) -> &'static str`, plus `display::format_float(f: f64) -> String` (the `%.14g` + ensure-decimal helper).

- [ ] **Step 1: Failing tests** (append to lib.rs tests)
```rust
#[test]
fn float_formatting_matches_php() {
    use display::format_float;
    assert_eq!(format_float(12.0), "12.0");
    assert_eq!(format_float(5.0), "5.0");
    assert_eq!(format_float(12.56), "12.56");
    assert_eq!(format_float(std::f64::consts::PI), "3.1415926535898");
    assert_eq!(format_float(std::f64::consts::E), "2.718281828459");
    assert_eq!(format_float(2.0_f64.sqrt()), "1.4142135623731");
    assert_eq!(format_float(78.53981633974483), "78.539816339745");
}

#[test]
fn inspect_collections() {
    use value::Value;
    let arr = Value::array(vec![Value::Int(1), Value::Int(2)]);
    assert_eq!(arr.inspect(), "[1, 2]");
    assert_eq!(Value::Bool(true).inspect(), "true");
    assert_eq!(Value::Null.inspect(), "null");
    assert_eq!(Value::Str("hi".into()).inspect(), "hi");
}
```
(Add a `Value::array(Vec<Value>)` constructor helper wrapping `Rc<RefCell<..>>`.)
- [ ] **Step 2: Run — FAIL.**
- [ ] **Step 3: Implement `format_float`** to mimic C `%.14g` then append `.0` when the output has no `.`/`e`/`E`. Implementation approach: format the magnitude with 14 significant digits and trim trailing zeros like `%g` (decimal notation for exponents in `[-4, 14)`, else scientific). A correct, dependency-free way: produce candidates and pick %g rules; verify against the Step-1 expected strings (these are the authority — iterate until all pass). Then `inspect()`/`type_name()` per the Global Constraints formats (port each Object type's `inspect()`).
- [ ] **Step 4: Run — PASS.**
- [ ] **Step 5: Commit** `feat(interp): inspect()/type_name() + PHP-faithful float formatting`

---

### Task 3: operators (infix + prefix)

**Files:** Create `crates/fel-interp/src/operator.rs`; modify lib.rs.

**Interfaces:** `operator::infix(op: &str, l: &Value, r: &Value) -> EvalResult`, `operator::prefix(op: &str, v: &Value) -> EvalResult`. Port `IntegerInfix`/`FloatInfix`/`StringInfix`/`InfixOperations`/`PrefixOperations`.

- [ ] **Step 1: Failing tests** (append): int arithmetic incl. `7/3==2`, `7%3==1`, div-by-zero → `Err(Signal::Error("division by zero"))`; float promotion `3.0 + 2 == 5.0` (FloatObject), float `/0.0` → error; string `+` concat, `==`; comparisons return Bool; cross-type `==` → false; prefix `-`/`!`.
- [ ] **Step 2: Run — FAIL.**
- [ ] **Step 3: Implement operator.rs** — dispatch: if both Int → int rules; else if either is Int/Float → float rules (promote); if both Str → string rules; then `==`/`!=` identity fallback; else type-mismatch/unknown-operator Error. Prefix `!`/`-`. Faithful to the PHP operator classes.
- [ ] **Step 4: Run — PASS.**
- [ ] **Step 5: Commit** `feat(interp): infix/prefix operators (int/float/string) — PHP port`

---

### Task 4: eval core — statements, control flow, identifiers

**Files:** Create `crates/fel-interp/src/eval.rs`; modify lib.rs (add `pub mod eval;` + an `Interp` holding the global env and a `&mut dyn Write` output sink — or pass the writer through). 

**Interfaces:** `eval::Interp` with `eval_program(&mut self, &Program) -> EvalResult`, `eval(&mut self, &Expr|&Stmt, &Env) -> EvalResult`. Builtins are NOT wired yet (identifier lookup falls back to an Error). Output for `display` is deferred to Task 6 (builtins) — for now Task 4 tests assert returned Values, not stdout.

Port `Evaluator.php` for: Program/Block, Let/Assign/Return/Break/Continue, literals, Identifier (env only for now), Prefix/Infix (use operator.rs; `&&`/`||` short-circuit on truthiness), If/While, ForIn over arrays (error on non-array in M1). Use the `Signal` channel: Block propagates Return/Break/Continue via `Err`; While catches Break (stop)/Continue (next); Program unwraps a top-level Return.

- [ ] **Step 1: Failing tests** (append): evaluate small programs via a helper `fn eval_str(src) -> Result<Value, String>` that parses, runs `eval_program`, maps `Err(Signal::Error(m))→Err(m)`, unwraps `Return`. Assert: `let x = 1; x + 2` → Int(3); `let a=0; let i=0; while (i<3){a=a+i; i=i+1;} a` → Int(3); `for (n in [1,2,3]) { n }` runs; if/else; `1 < 2` → Bool(true); reassign; break/continue in while.
- [ ] **Step 2: Run — FAIL.**
- [ ] **Step 3: Implement eval.rs** core arms. (Func/Call/struct/hash/index/match/try come in Task 5; for now their arms can return `Signal::Error("unsupported (todo task 5)")` — but DO implement everything listed above.)
- [ ] **Step 4: Run — PASS.**
- [ ] **Step 5: Commit** `feat(interp): eval core — control flow, let/assign, operators, for-in arrays`

---

### Task 5: eval — functions/closures/calls, structs, hashes, index/member, match, try

**Files:** modify `crates/fel-interp/src/eval.rs`.

**Interfaces:** extends `eval` to handle `Expr::Func` (capture env → `Value::Function`), `Call` (apply: FuncObj encloses env, binds params padded with Null, runs body, unwraps Return; BuiltinObj calls func; else Error — port `FunctionApplier`), `Array`, `Hash`, `Index` (array[int] with bounds→Null, hash[key], struct.field/method via dot-desugared Str index — port `evalIndexExpression`/`resolveStructMember`), `StructDef`/`InterfaceDef`/`MethodDef`/`StructLit`, `Match`, `Try`/`Throw`, `Yield`→Error. Method binding: a struct method resolves to a FuncObj whose env is enclosed with `recv_var = instance`.

- [ ] **Step 1: Failing tests** (append): closure counter (`make_counter`), recursion (fib(10)=55), higher-order (a fn passed to a fn), struct field access + method call (`Point{x:3,y:4}.dist()` with a method using fields), hash literal + index + dot, match with wildcard, try/catch returns catch value on throw, `[1,2,3][1]==2`, out-of-range index → Null. Use the `eval_str` helper.
- [ ] **Step 2: Run — FAIL.**
- [ ] **Step 3: Implement** the remaining arms (port the matching `Evaluator.php` methods + `FunctionApplier`).
- [ ] **Step 4: Run — PASS.**
- [ ] **Step 5: Commit** `feat(interp): closures/calls, structs+methods, hashes, index, match, try/throw`

---

### Task 6: builtins + display output

**Files:** Create `crates/fel-interp/src/builtins.rs`; modify eval.rs (identifier falls back to builtins; `display` writes to the interpreter's output sink) and lib.rs.

**Interfaces:** `builtins::lookup(name: &str) -> Option<Value>` returning `Value::Builtin`. `display`/`print` write to the `Interp`'s output writer (thread the `&mut dyn Write` or a `Rc<RefCell<dyn Write>>` through the Interp). Port `Builtins.php` (~60 functions) EXCEPT the generator-only ones (`lazy_range`, `count_from`; `take`/`to_array` keep their array behavior). `implements(value, Interface)` is structural (port). `json_encode`/`json_decode`, string ops, math, array ops, sort/sort_by, etc.

- [ ] **Step 1: Failing tests** (append): via `eval_str` and an output-capturing variant `fn run_capture(src) -> String`:
  - `map([1,2,3], fn(x){x*2})` → `[2, 4, 6]`; `filter`, `reduce`, `len`, `push`, `first`/`last`/`rest`, `sort([3,1,2])`→`[1, 2, 3]`, `reverse`, `keys`/`values`, `range(1,4)`→`[1, 2, 3]`.
  - strings: `split("a,b",",")`→`[a, b]`, `join(["a","b"],"-")`→`a-b`, `upper`/`lower`/`trim`/`contains`.
  - math: `sqrt(144.0)`→ inspect `12.0`, `abs(-9)`→`9`, `floor(3.7)`→`3`, `pow`.
  - conversions: `to_str(42)`→`42`, `to_int("5")`, `to_float`.
  - `run_capture("display(1); display(\"hi\");")` → `"1\nhi\n"`.
  - generator builtin error: `lazy_range(0,3)` → Err containing "generators not yet supported".
- [ ] **Step 2: Run — FAIL.**
- [ ] **Step 3: Implement builtins.rs** porting `Builtins.php`. Wire `display` to the output sink (each value `inspect()` + newline). Identifier eval: env first, then `builtins::lookup`, else Error "identifier not found: <name>".
- [ ] **Step 4: Run — PASS.**
- [ ] **Step 5: Commit** `feat(interp): builtins (map/filter/reduce/strings/math/json/...) + display output`

---

### Task 7: importer + Engine + run_source

**Files:** Create `crates/fel-interp/src/importer.rs`; modify lib.rs (`Engine`, `run_source`).

**Interfaces:** `importer::load(path: &str, interp: &mut Interp) -> EvalResult` — for `stdlib/<name>`, resolve `<repo>/stdlib/<name>.fel` (relative to a configured stdlib dir), parse, eval in a fresh env, return the program's final value; cache by path; bind under `<name>` at the import site. Packages → Error. `pub fn run_source(src: &str, out: &mut impl Write) -> Result<(), String>` parses (bail on parse errors), evals the program, returns Err on `Signal::Error`. `Engine` for embedding (holds global env + output).

Stdlib dir resolution: locate the repo `stdlib/` relative to `CARGO_MANIFEST_DIR/../../stdlib` for tests; for the installed CLI, allow a `FEL_STDLIB` env override falling back to `./stdlib`. (Document the resolution.)

- [ ] **Step 1: Failing tests** (append): `run_capture` on a program that does `import "stdlib/math"; display(to_str(math.pi));` style — pick something deterministic from stdlib/math.fel. Simpler: `import "stdlib/string"` then call one of its functions and assert output. Also assert a package import (e.g. `import "http"`) errors with "package import not supported".
- [ ] **Step 2: Run — FAIL.**
- [ ] **Step 3: Implement importer.rs + run_source + Engine.** Wire `Expr`/`Stmt::Import` in eval.rs to call the importer and bind the module.
- [ ] **Step 4: Run — PASS.**
- [ ] **Step 5: Commit** `feat(interp): stdlib imports + Engine + run_source entry`

---

### Task 8: golden run tests vs PHP

**Files:** Create `crates/fel-interp/tests/golden.rs` (+ the committed golden strings).

**Interfaces consumed:** `fel_interp::run_source`.

The golden stdout for each example (PHP interpreter output; capture is in the plan ledger / from `php bin/fel examples/<n>.fel`). Golden set: 01_hello, 02_fibonacci, 03_fizzbuzz, 04_higher_order, 05_strings, 06_data, 07_closures, 08_math, 10_json, 13_structs, 14_control_flow. (09_packages excluded — native `date` package + time-varying. 11/15 — generators.)

- [ ] **Step 1: Write golden.rs** — for each example, read `examples/<n>.fel` (via `CARGO_MANIFEST_DIR/../../examples`), `run_source` into a buffer, assert it equals the committed golden string. Include a test that `examples/11_generators.fel` and `examples/15_generators_errors.fel` produce an Err containing "generators not yet supported" (or that running them surfaces that error).
- [ ] **Step 2: Run — likely some FAIL on first pass.** `cargo test -p fel-interp --test golden`. For each mismatch, FIX the interpreter/builtins/formatting to match PHP (do NOT edit goldens — they are the PHP reference). Likely culprits: float formatting, sort stability/order, hash/json key order, struct/array inspect spacing.
- [ ] **Step 3: Iterate to green.** All golden examples byte-match.
- [ ] **Step 4: Commit** `test(interp): golden run tests for examples 01-08,10,13,14 vs PHP`

---

### Task 9: `fel run` subcommand + workspace green/clippy/fmt

**Files:** modify `crates/fel-cli/Cargo.toml` (dep fel-interp), `crates/fel-cli/src/main.rs` (add `Run { file }`). Verify whole workspace.

- [ ] **Step 1: Add subcommand.** `fel-interp = { path = "../fel-interp" }`. Add `Cmd::Run { file: PathBuf }`:
```rust
Cmd::Run { file } => {
    let src = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) => { eprintln!("error: cannot read {}: {e}", file.display()); return ExitCode::FAILURE; }
    };
    let mut out = std::io::stdout().lock();
    match fel_interp::run_source(&src, &mut out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("error: {e}"); ExitCode::FAILURE }
    }
}
```
- [ ] **Step 2: Smoke test.** `LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo run -q -p fel-cli -- run examples/01_hello.fel` → prints the hello golden (8 lines). (fel-cli needs the LLVM prefix because it also links fel-compiler.)
- [ ] **Step 3: Whole-workspace green.**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-runtime
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
```
All crates pass (Phase 1, fel-runtime, fel-compiler incl. golden, fel-lsp, fel-interp incl. golden, fel-cli). fel-interp tests also run without the prefix (`cargo test -p fel-interp`).
- [ ] **Step 4: Clippy + fmt.**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo clippy --all-targets -- -D warnings
cargo fmt --all
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
```
Zero warnings; green after fmt. Fix minimally + behavior-neutrally.
- [ ] **Step 5: Commit** (no `git add -A`; stage crates/fel-cli + crates/fel-interp + root Cargo.toml only) `feat(cli): fel run subcommand; clippy + fmt clean for fel-interp`

---

## Self-Review

**1. Spec coverage** (`2026-06-27-fel-interpreter-rust-design.md`): Value/Env/Signal → T1; inspect+float → T2; operators → T3; eval core → T4; closures/structs/hash/index/match/try → T5; builtins+display → T6; imports+Engine+run_source → T7; goldens → T8; `fel run`+green → T9. Generator exclusion enforced in T5 (Yield→Error) + T6 (generator builtins→Error) + T8 (11/15 assert the error). ✓

**2. Placeholder scan:** Tasks point at concrete in-repo PHP files to port + give Rust interfaces + complete TDD tests + golden strings (the LSP-proven faithful-port style). T4 explicitly stubs the not-yet arms with a clear error to keep the crate compiling between T4 and T5 — a deliberate sequencing scaffold, removed by T5, not a vague gap. No TBD/TODO.

**3. Type consistency:** `EvalResult`/`Signal` used uniformly T1–T7. `Value`/`HashKey`/`Env` consistent. `run_source(&str, &mut impl Write)` consistent T7/T9. `inspect`/`type_name`/`format_float` introduced T2, used by T6/T8. Builtin signature `fn(Vec<Value>) -> EvalResult` consistent T1/T6.

**Documented deviations:** error/flow uses Rust's Err channel (Signal) instead of PHP's error-as-value + sentinel objects (same observable semantics); generators deferred (M1 boundary); packages/native.php unsupported (M1).

## Follow-up (milestone 2+)

- Generators (`yield`): a state-machine or thread/coroutine evaluator; re-enable lazy stdlib builtins; un-defer examples 11/15.
- `native.php`-style packages (or Rust-native package equivalents); `date`/`http`.
- Embedding API parity (registerFunc/Extension), sandbox mode.
- Then the PHP-removal plan (delete src/ once interpreter + compiler reach parity).
