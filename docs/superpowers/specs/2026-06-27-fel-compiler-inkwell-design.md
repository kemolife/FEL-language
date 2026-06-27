# FEL Compiler (inkwell LLVM) — Design

**Date:** 2026-06-27
**Status:** Approved (design)
**Builds on:** Phase 1 (fel-token/lexer/ast/parser), branch `rust-rewrite`.
**Parent spec:** `2026-06-27-fel-rust-rewrite-design.md` (Phase 3 section).

## Goal

A Rust crate `fel-compiler` that compiles FEL source to a native executable
via LLVM (using the `inkwell` safe wrapper), plus a minimal `fel-cli` so the
user can run `fel compile <file>.fel` and execute the result. This is a
faithful port of the existing PHP backend (`src/Compiler/CodeGen.php`), which
already defines and verifies the supported subset.

This is the FIRST compiler milestone — scope is exactly the subset the PHP
backend compiles today (the `examples/compile_demo.fel` program). Richer
language features are explicitly out of scope for this milestone.

## Decisions (from brainstorming)

- **LLVM binding:** `inkwell`.
- **LLVM version:** target the installed `llvm@19` (`/opt/homebrew/opt/llvm@19`,
  LLVM 19.1.7) first, via inkwell's `llvm19-1` feature and
  `LLVM_SYS_191_PREFIX`. If the resolved `inkwell` version does not expose an
  llvm19 feature, fall back to `brew install llvm@18` + inkwell `llvm18-0` +
  `LLVM_SYS_181_PREFIX`. (LLVM 21 is installed but too new for inkwell.)
- **Runtime:** REWRITE the C runtime in Rust as a new `fel-runtime` crate
  (faithful port of `fel_runtime.c`/`.h`). All ABI-facing functions are
  `#[no_mangle] pub extern "C"` and all shared structs are `#[repr(C)]`, so the
  inkwell-emitted IR calls the exact same symbols (`fel_binop`, `fel_display`,
  `fel_val_int`, GC fns, …) it would for the C version. The crate is built as a
  `staticlib` and linked into the final binary. No C source remains in the repo.
  A system linker (`cc`/clang from Xcode) joins the object + staticlib — that is
  the platform linker, not a C compile step.
- **Subset:** exactly what `CodeGen.php` supports (see Scope).
- **Driver:** add a minimal `fel-cli` crate with a `compile` subcommand.
- **Verification:** golden test — native binary stdout must byte-match
  `php bin/fel examples/compile_demo.fel`.

## Supported Subset (this milestone)

Faithful to `CodeGen.php`'s `compileNode` dispatch:

- Integer and float literals; arithmetic (`+ - * / %`) and comparisons via the
  runtime `fel_binop`; unary (`-`, `!`) via `fel_unop`.
- `let` declarations and reassignment (`x = ...`), backed by `alloca` slots.
- `if` / `else`, `while` (control flow via basic blocks + `fel_is_truthy`).
- String literals and string concat / `==` / `!=` (runtime `fel_str_new` +
  `fel_binop`).
- Array literals of values (`fel_arr_new` + `fel_arr_push`).
- Top-level user functions and recursion (pre-registered so calls resolve).
- `display(x)` (runtime `fel_display`).
- Mark-and-sweep GC: codegen emits `fel_gc_init`/`fel_gc_shutdown` and
  `fel_gc_push_root`/`fel_gc_pop_roots` around top-level scope, exactly as the
  PHP backend does.

**Out of scope (error cleanly, message "not supported in native backend yet"):**
closures / function values, generic builtins beyond `display`, hashes, structs,
generators, `match`, `try`/`catch`, index/member expressions, `for-in`.
(Same boundary the PHP backend draws.)

## Architecture

```
crates/
├── fel-runtime/                # Rust port of fel_runtime.c (no C left)
│   ├── Cargo.toml              # [lib] crate-type = ["staticlib", "rlib"]
│   └── src/
│       ├── lib.rs              # #[repr(C)] FelVal/FelStr/FelArr; re-exports
│       ├── value.rs            # fel_val_int/float/bool/null, fel_str_new, fel_arr_new/push
│       ├── ops.rs              # fel_binop, fel_unop, fel_is_truthy
│       ├── display.rs          # fel_display
│       └── gc.rs               # fel_gc_init/shutdown/collect, alloc/free, push_root/pop_roots
├── fel-compiler/
│   ├── Cargo.toml              # depends fel-ast, fel-parser, fel-runtime (for the built staticlib path)
│   ├── build.rs                # locate llvm-config (env override); surface a clear error if absent
│   └── src/
│       ├── lib.rs              # pub: compile_source / compile_to_object / link_executable
│       ├── codegen.rs          # AST -> inkwell IR (port of CodeGen.php)
│       ├── symbols.rs          # scope stack of variable slots (port of SymbolTable.php)
│       ├── runtime_decls.rs    # declare the extern runtime fns in the module
│       └── link.rs             # emit object via TargetMachine; link object + fel-runtime staticlib via cc
└── fel-cli/
    ├── Cargo.toml              # depends fel-compiler (+ fel-parser for errors)
    └── src/main.rs             # clap: `fel compile <file> [--emit-llvm] [-o out]`
```

### Components

- **codegen.rs** — `Codegen<'ctx>` wrapping an inkwell `Context`, `Module`,
  `Builder`. Mirrors `CodeGen.php`: pre-collect top-level `let name = fn(...)`,
  emit each as an LLVM function, then emit `fel_main`, then a `main` wrapper
  that calls `fel_gc_init`, `fel_main`, `fel_gc_shutdown`. One method per AST
  node kind. All FEL values are `FelVal*` (LLVM opaque `ptr`).
- **symbols.rs** — push/pop scopes, `define(name, PointerValue)`,
  `resolve(name)`. Direct port of `SymbolTable.php`.
- **runtime_decls.rs** — declare every runtime function used (signatures match
  `fel_runtime.h`) so the builder can `call` them.
- **fel-runtime** — faithful Rust port of `fel_runtime.c`. `#[repr(C)]` structs
  `FelVal`/`FelStr`/`FelArr` matching the C layout (tag + payload, etc.); every
  ABI function `#[no_mangle] pub extern "C"`. Built `crate-type = ["staticlib",
  "rlib"]` — the `rlib` lets Rust unit-test the runtime directly; the
  `staticlib` is what gets linked into compiled FEL binaries. GC uses `unsafe`
  raw-pointer code, contained in `gc.rs`.
- **link.rs** — configure a `TargetMachine` for the host triple, write the
  module to an object file, then invoke the system linker (`cc`) to link the
  object with the prebuilt `fel-runtime` staticlib into an executable. No C
  compilation step.
- **fel-cli** — parse args; on `compile`, read file, `fel_parser::parse`, bail
  on parse errors, run codegen, then (unless `--emit-llvm`) link to a binary
  named after the source (or `-o`).

## Data Flow

```
file.fel
  → fel_parser::parse → (Program, Vec<ParseError>)   [bail if errors]
  → Codegen::compile(Program) → inkwell Module        [bail if unsupported node]
  → (--emit-llvm? print module.to_string() and stop)
  → TargetMachine::write_to_file(obj)
  → cc obj libfel_runtime.a -o <bin>          [link prebuilt Rust runtime staticlib]
  → <bin> runs natively, no PHP needed
```

## Error Handling

- Parse errors: printed by the CLI (reusing `ParseError` Display), non-zero exit.
- Unsupported node: codegen returns a `CompileError { message, span }`; CLI
  prints `error: <message> (line N)` and exits non-zero. Message for the
  out-of-scope set is "not supported in native backend yet: <node>".
- Missing LLVM: `build.rs` (or first inkwell use) fails with a message telling
  the user to install/point at llvm@19 (or @18) and set `LLVM_SYS_191_PREFIX`.
- Missing linker (`cc`) at link time: `link.rs` returns a clear error;
  `--emit-llvm` still works without a linker.

## Testing

Note: the `fel-compiler` crate links LLVM via inkwell, so it cannot build at
all without LLVM present. "Gated" below therefore means gated on a **linker**
(`cc`, for native linking) and on the golden output — not on LLVM, which is a
build prerequisite for the whole crate. CI that lacks LLVM skips this crate
entirely.

- **fel-runtime unit tests** (pure Rust, no LLVM): test the runtime via its
  `rlib` — `fel_binop` arithmetic/comparison/string-concat, `fel_is_truthy`,
  array push, and a GC mark-sweep round (alloc, root, collect, verify
  survival/reclaim). These port the runtime's behavior contract.
- **IR unit tests** (need LLVM to build the crate, but not a linker or PHP):
  compile small snippets and assert the emitted IR contains the expected
  runtime calls — e.g.
  `1 + 2` emits a `fel_binop` call; `let x = 1;` emits an `alloca` + `store` +
  `fel_gc_push_root`; a `while` emits a loop with `fel_is_truthy`.
- **Golden native test** (gated): if `llvm-config` and a linker (`cc`) are
  present, compile `examples/compile_demo.fel` to a binary, run it, and assert
  stdout byte-matches the output of `php bin/fel examples/compile_demo.fel`
  (captured as a committed golden string to avoid requiring PHP in CI). Skipped
  with a logged message when the toolchain is absent.
- **CLI smoke test**: `fel compile --emit-llvm examples/compile_demo.fel`
  prints a module containing `define {{.*}} @main` and `@fel_main`.

## Out of Scope

- All language features listed under "Out of scope" above.
- Optimization passes beyond LLVM defaults (may set the `TargetMachine`
  optimization level; no custom pass pipeline).
- Cross-compilation (host target only).
- Removing the PHP backend (later removal plan).

## Success Criteria

- `fel compile examples/compile_demo.fel` produces a native binary whose output
  matches the PHP interpreter's output for that program.
- `fel-runtime` Rust unit tests pass with no LLVM at all.
- IR unit tests pass once inkwell can build (LLVM libs present); the golden
  native test is gated on a linker (`cc`) and skipped otherwise.
- Existing Phase 1 crates and tests remain green.
