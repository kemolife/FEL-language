# FEL Rust Rewrite — Design

**Date:** 2026-06-27
**Status:** Approved (design)

## Goal

Rewrite the FEL language (currently PHP) entirely in Rust. Faithful port of
existing language semantics — no language changes in this effort. The
"flexible evaluated" concept is deferred to a later, separate effort.

Scope of this rewrite:

- **Phase 1** — lexer, tokens, AST, Pratt parser.
- **LSP** — Rust language server (reuses lexer + parser).
- **Phase 3** — LLVM compiler via `inkwell` (native binary backend).
- **Removal** — delete all PHP once Rust reaches parity.

The tree-walking interpreter (Phase 2) is **out of scope** for now. The CLI
`run` subcommand is stubbed until a later effort adds it.

## Decisions (from brainstorming)

- LLVM binding: **`inkwell`** (safe wrapper over LLVM C API), not text-emit or
  Cranelift. Requires a matching LLVM toolchain installed on the build machine.
- Crate layout: **Cargo workspace** (clean boundaries; LSP + compiler share
  lexer/parser without duplication or cycles).
- End state: **pure Rust**. No PHP anywhere.

## Workspace Layout

```
fel-language/
├── Cargo.toml                # workspace manifest
├── crates/
│   ├── fel-token/            # Token, TokenType, Span
│   ├── fel-lexer/            # source → Vec<Token>
│   ├── fel-ast/              # AST node enums + Span
│   ├── fel-parser/           # Pratt parser: tokens → AST + ParseError
│   ├── fel-compiler/         # AST → LLVM IR via inkwell → native binary
│   ├── fel-lsp/              # LSP server (tower-lsp), reuses lexer+parser
│   └── fel-cli/              # `fel` binary: run/compile/lsp subcommands
├── examples/*.fel            # kept (port validation corpus)
├── tree-sitter-fel/          # kept (editor grammar)
├── editors/zed-fel/          # kept
└── stdlib/*.fel              # kept
```

Dependency graph (acyclic):

```
token  ← lexer
token  ← ast
lexer, ast ← parser
parser ← compiler
parser ← lsp
parser ← cli
```

## Components

### fel-token

- `Span { line: u32, col: u32, len: u32 }` carried on every token (current PHP
  `Token` already tracks `line`/`col`).
- `Token { ty: TokenType, literal: String, span: Span }`.
- `TokenType` enum — full 1:1 port of `src/Token/TokenType.php`:
  - Literals: `Ident, Int, Float, Str`
  - Operators: `+ - * / % == != < > <= >= && || ! = += -= *= /= %= =>`
  - Delimiters: `( ) { } [ ] , ; : .`
  - Keywords: `let fn true false if else return while for in break continue
    import null try catch throw match struct interface yield`
  - Special: `Illegal, Eof`
- Keyword lookup table (port of PHP keyword map).

### fel-lexer

- Hand-written byte scanner — direct port of `src/Lexer/Lexer.php`.
- Tracks line/col; emits `Span` per token.
- Multi-char operator lookahead: `=`→`==`/`=>`, `!`→`!=`, `<`→`<=`, `>`→`>=`,
  `+`→`+=`, `-`→`-=`, `*`→`*=`, `/`→`/=` (and `//` comment), `%`→`%=`,
  `&`→`&&`, `|`→`||`.
- `//` line comments skipped.
- Integer vs float disambiguation on `.`.
- String literals with escapes.
- Returns `Vec<Token>` ending in `Eof`.
- Tests: one per token class + edge cases (operators, comments, numbers,
  strings, identifiers/keywords).

### fel-ast

Two top-level enums, each variant carrying a `Span`. `Box<Expr>` for recursive
positions. `#[derive(Debug, Clone)]`.

- **Stmt**: `Let { name, value }`, `Assign { name, op, value }`, `Return`,
  `Break`, `Continue`, `Throw`, `Import`, `StructDef { name, fields }`,
  `InterfaceDef { name, methods }`, `MethodDef { receiver, receiver_type, name,
  params, body }`, `Expr`.
- **Expr**: `Ident`, `Int`, `Float`, `Str`, `Bool`, `Null`, `Func { params,
  body }`, `Call { callee, args }`, `Infix { op, left, right }`, `Prefix { op,
  right }`, `If { cond, then, elifs, else }`, `While { cond, body }`, `ForIn {
  var, iter, body }`, `Match { subject, arms }`, `Try { body, catch_var,
  handler }`, `Yield { value }`, `Array { elements }`, `Hash { pairs }`,
  `StructLit { name, fields }`, `Index { left, index }`, `Member { left, name }`,
  `Block { stmts }`.
- Function params carry optional type hints (parsed, ignored at runtime — Go
  style, dynamic).

Node set is 1:1 with `src/Ast/Node/` (33 node classes).

### fel-parser

- Pratt parser — direct port of `src/Parser/Parser.php`.
- Precedence levels (port of `Precedence.php`): `Lowest(1) → Or(2) → And(3) →
  Equals(4) → LessGreater(5) → Sum(6) → Product(7) → Prefix(8) → Call(9) →
  Index(10)`.
- Prefix + infix parse-fn dispatch keyed by `TokenType`.
- `DOT`, `LBRACKET` at `Index`; `LPAREN`, `LBRACE` (struct-literal) at `Call`.
- Error recovery: accumulate `Vec<ParseError>` (`{ message, span }`), never
  panic — matches PHP behavior the LSP depends on.
- Tests: snapshot tests (`insta`) over every `examples/*.fel`; assert zero
  parse errors and stable AST dumps.

### fel-compiler

- `inkwell` over the system LLVM (C API). Requires a matching LLVM version
  installed; documented in README.
- Strategy ported from `src/Compiler/CodeGen.php`: fully-boxed `FelVal*`
  values, mark-and-sweep GC, GC roots emitted at scope boundaries.
- Reuses the existing C runtime `fel_runtime.c` / `.h` (kept), linked into the
  final binary.
- Initial supported subset = current `compile_demo.fel`: integer/float
  arithmetic, variables + reassignment, `if`/`else`, `while`, string literals +
  concat + `==`/`!=`, arrays of numbers, top-level user functions + recursion,
  `display`.
- Pipeline: AST → LLVM IR (inkwell) → object file → link C runtime → native
  binary.
- Expansion (closures, builtins, hashes, structs, generators, match, try) is
  future work beyond initial parity.
- Tests: compile `compile_demo.fel`, run the binary, assert stdout matches the
  known-good output. Skipped automatically when LLVM/clang absent.

### fel-lsp

- `tower-lsp` (async, tokio). Reuses `fel-lexer` + `fel-parser`.
- Document store with cached AST per open document (port of `DocumentStore`).
- Handlers ported from `src/Lsp/Handler/`:
  - Diagnostics (parse errors → LSP diagnostics)
  - Hover
  - Completion (incl. member completion after `.`)
  - Signature help
  - Document symbols
  - Go-to-definition (single-file; cross-file `import` not wired, same as PHP)
- Zed extension (`editors/zed-fel/`) updated to spawn the Rust `fel lsp` instead
  of the PHP `bin/fel-lsp`.

### fel-cli

- `clap`-based `fel` binary.
- Subcommands:
  - `fel compile <file>` — Phase 3 native compile.
  - `fel lsp` — start the language server over stdio.
  - `fel run <file>` — stubbed (interpreter is out of scope); prints a clear
    "not yet implemented" message.

## PHP Removal (final step)

After Rust reaches parity and tests pass, delete:

- `src/` (all PHP), `vendor/`, `composer.json`, `composer.lock`
- `bin/fel`, `bin/fel-lsp`, `bin/ast-dump.php`
- `phpunit.xml`, `.phpunit.result.cache`, `tests/EngineTest.php`

Keep: `examples/`, `stdlib/`, `tree-sitter-fel/`, `editors/zed-fel/`, the C
runtime (`fel_runtime.c/.h`, relocated under `crates/fel-compiler/`).

Update `README.md` to describe the Rust toolchain (cargo build, LLVM
requirement, Zed install pointing at the Rust LSP).

## Validation

- **Corpus:** `examples/*.fel`.
- **Phase 1 done when:** every example lexes + parses with zero errors and AST
  snapshots are locked.
- **LSP done when:** Zed shows diagnostics/hover/completion/symbols/definition
  driven by the Rust server.
- **Compiler done when:** `compile_demo.fel` compiles to a native binary whose
  output matches the known-good result.

## Out of Scope

- Tree-walking interpreter (Phase 2) and full `fel run`.
- Native-backend support for closures, generic builtins, hashes, structs,
  generators, match, try/catch.
- The "flexible evaluated language" semantic redesign.
- Cross-file `import` resolution in the LSP.
