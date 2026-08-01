# FEL Interpreter (Rust tree-walker) — Design

**Date:** 2026-06-27
**Status:** Approved (design)
**Builds on:** Phase 1 (fel-token/lexer/ast/parser), branch `rust-rewrite`.
**Parent spec:** `2026-06-27-fel-rust-rewrite-design.md`.

## Goal

A Rust crate `fel-interp` that executes FEL programs by walking the AST — a
faithful port of the PHP `src/Evaluator/` + `src/Object/` — so `.fel` files
*run* in Rust (not just the compile subset). Driven by `fel run <file>`.

This is **milestone 1**: the full language EXCEPT generators (`yield` /
`GeneratorObject` / lazy stdlib generators). Generators need coroutine support
and are deferred to a later milestone (the established incremental pattern; the
compiler shipped `compile_demo` first). Milestone 1 runs examples
01–10, 13, 14; examples 11 and 15 (generators) error cleanly.

## Decisions

- **Crate:** `fel-interp` (library + `pub fn run_source(src, &mut impl Write) -> Result<(), String>` and a `Engine` for embedding). `fel-cli` gains `fel run <file>`.
- **Value model:** an enum `Value` with shared/mutable types via `Rc`/`RefCell`:
  `Int(i64)`, `Float(f64)`, `Str(Rc<str>)`, `Bool(bool)`, `Null`,
  `Array(Rc<RefCell<Vec<Value>>>)`, `Hash(Rc<RefCell<IndexMap<HashKey,Value>>>)`,
  `Function(Rc<FuncObj>)`, `Builtin(Rc<BuiltinObj>)`, `StructType(Rc<StructTypeObj>)`,
  `StructInstance(Rc<RefCell<StructInstanceObj>>)`, `Interface(Rc<InterfaceObj>)`.
  `HashKey` is a hashable projection of Int/Str/Bool (port of `Hashable`).
- **Environment:** `type Env = Rc<RefCell<Scope>>`; `Scope { vars: HashMap<String,Value>, parent: Option<Env> }`. `get` walks parents; `set` defines in the current scope; `assign` mutates the nearest existing binding. Port of `Environment.php`.
- **Control flow / errors:** `eval(...) -> Result<Value, Signal>` where
  `enum Signal { Error(String), Return(Value), Break, Continue }`. Normal values
  are `Ok`; `?` propagates signals. Blocks/loops/functions/try match the
  relevant `Err` variant (loops catch Break/Continue, functions catch Return,
  try catches Error). This replaces the PHP error-as-value + sentinel-object
  approach with the idiomatic Rust channel — same observable semantics.
- **Closures:** `FuncObj { params: Vec<String>, body: Rc<Block>, env: Env }`.
  Calling encloses `env` in a fresh scope, binds params, evals the body, and
  unwraps a `Return`. Recursion + captured state work via the shared `Env`.
- **Builtins:** port `src/Evaluator/Builtins.php` (~60 functions) as Rust fns
  `fn(args: Vec<Value>) -> Result<Value, Signal>`. EXCLUDE the generator-only
  builtins (`lazy_range`, `count_from`, `take` on generators, `to_array` on
  generators) in milestone 1 — they error "generators not yet supported in the
  Rust interpreter". `take`/`to_array` still work on arrays.
- **Imports:** port `src/Loader/Importer.php` — `import "stdlib/<name>"` parses
  and evals the module `.fel` file (which ends in a hash literal) and binds it
  under the last path component. Native PHP modules (`native.php`) are NOT
  ported (milestone 1 stdlib modules that are pure `.fel` work; packages with
  `native.php` error). The bundled `stdlib/*.fel` are pure FEL → supported.

## Architecture

```
crates/fel-interp/
├── Cargo.toml          # deps: fel-ast, fel-parser, indexmap
└── src/
    ├── lib.rs          # Engine, run_source, re-exports
    ├── value.rs        # Value, HashKey, FuncObj/StructTypeObj/etc, inspect()/type_name()
    ├── env.rs          # Scope / Env (get/set/assign/enclosed)
    ├── signal.rs       # Signal enum + EvalResult alias
    ├── eval.rs         # the tree-walker (one fn per node kind)
    ├── operator.rs     # infix + prefix operator evaluation (port Operator/*)
    ├── builtins.rs     # the builtin registry (port Builtins.php, minus generators)
    └── importer.rs     # module loading (stdlib/*.fel)
```

`fel-cli` gains `Cmd::Run { file }` → read file, `fel_interp::run_source(&src, &mut stdout)`, print errors to stderr with non-zero exit.

### Eval contract (port of `Evaluator::eval`)

One match arm per `Stmt`/`Expr` (the Rust AST). Notable:
- `Program`/`Block`: eval each stmt; a `Return`/`Break`/`Continue`/`Error`
  short-circuits (Block returns it up; Program unwraps a top-level Return value).
- `Let` defines; `Assign` mutates nearest binding (error if undefined).
- `Infix`: eval both, short-circuit `&&`/`||` on truthiness, else `operator::infix`.
- `If`/`While`/`ForIn` (arrays only in M1; generator iterables error).
- `Func` → `Value::Function` capturing env; `Call` → apply (builtin or function;
  struct method binding via receiver).
- `Index`: array[int], hash[key], struct.field / struct.method (dot desugars to
  Index with a Str key, per Phase 1).
- `Match` (== comparison, `_` wildcard), `Try`/`Throw` (Error↔catch), structs,
  interfaces (`implements` builtin, structural), method definitions.
- `Yield` → `Signal::Error("generators not yet supported in the Rust interpreter")`.

## Data flow

```
fel run file.fel
  → fel_parser::parse → bail on parse errors (printed)
  → Engine::new() (builtins registered) → eval(Program, global_env)
  → on Signal::Error → print "runtime error: <msg>" to stderr, exit 1
  → display(...) writes to the provided writer (stdout)
```

## Error handling

- Parse errors → printed, exit 1 (no eval).
- Runtime errors (`Signal::Error`) reaching the top → "runtime error: <msg>",
  exit 1. `try/catch` intercepts them as a string before they reach the top.
- Builtins validate arity/types and return `Signal::Error` on misuse (port the
  PHP messages where practical).
- No panics on any input; all value access is total.

## Testing

- **value/env unit tests:** scope get/set/assign/enclosed; HashKey equality.
- **eval unit tests** (pure, no LLVM): arithmetic, let/assign, if/while/for-in
  over arrays, closures + captured counter, recursion (fib), structs + methods +
  field access, interfaces + `implements`, match, try/catch/throw, hashes,
  string ops. Each asserts the `Value` (or rendered output).
- **builtins tests:** map/filter/reduce, len/push/first/last/rest, sort/reverse,
  keys/values, string split/join/upper/lower/trim, math sqrt/abs/floor, to_str/
  to_int/to_float, range. (Generator builtins assert the "not yet supported" error.)
- **golden run tests:** run examples 01–10, 13, 14 through `run_source` and
  assert stdout byte-matches the committed PHP output for each (captured as
  golden strings; `examples/11` and `15` assert a clean generator error).
- **dispatch:** `fel run examples/01_hello.fel` smoke via the CLI.

## Out of scope (milestone 1)

- Generators / `yield` / lazy stdlib (`lazy_range`, `count_from`, generator
  `take`/`to_array`). Deferred to a generator milestone (likely a state-machine
  or thread/coroutine approach).
- `native.php` packages (the `http`/`date` packages and any package with native
  PHP). Pure-FEL stdlib modules work.
- Sandbox mode parity, the embedding `registerFunc`/`Extension` API beyond a
  minimal `Engine` (can be added later).
- Removing the PHP interpreter (later removal plan).

## Success criteria

- `fel run examples/<name>.fel` for 01–10, 13, 14 produces output byte-matching
  the PHP interpreter; 11 & 15 fail with a clear "generators not yet supported".
- Unit + golden tests pass with no LLVM (fel-interp has no LLVM dependency).
- Existing crates + tests remain green.
