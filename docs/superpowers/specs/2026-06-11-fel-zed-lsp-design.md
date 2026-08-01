# FEL Zed Extension + Language Server — Design

**Date:** 2026-06-11
**Status:** Approved design, pending implementation plan

## Goal

Give FEL first-class editor support in [Zed](https://zed.dev): syntax highlighting,
outline, folding, and a full Language Server providing **live diagnostics,
autocomplete, hover, and go-to-definition**.

## Background

FEL is a tree-walking interpreter + LLVM compiler written in PHP 8.1+. It already
has a hand-written `Lexer` and `Parser` (`src/Lexer`, `src/Parser`) that produce
tokens with `line`/`col` positions and a collected list of parse errors. No editor
tooling exists yet.

Key reuse: the LSP server runs the **existing** Lexer + Parser. We do not
reimplement FEL semantics in Rust.

## How LSP works (context)

LSP (Language Server Protocol, by Microsoft) decouples editors from languages.
One server per language speaks JSON-RPC to any LSP-aware editor, solving the
N-editors × M-languages problem.

- **Client** = Zed. Knows nothing about FEL. Sends events (file opened, edited,
  hover at position).
- **Server** = a separate process (here: PHP). Knows FEL. Analyzes, replies.
- **Transport** = JSON-RPC framed messages (`Content-Length` header + JSON body)
  over the server's stdin/stdout. Zed spawns the server as a child process.

Positions are `{line, character}`, both 0-indexed. A range is `{start, end}`.

Message kinds:
- **Request/response** — client asks and waits (`hover`, `completion`, `definition`).
- **Notification** — fire-and-forget (`didOpen`, `didChange`). Diagnostics are a
  server→client notification (`textDocument/publishDiagnostics`), pushed whenever
  the server has fresh results.

Lifecycle:
```
1. Zed opens a .fel file → spawns the server
2. client → initialize          (capability handshake)
   server → result              advertises: diagnostics, hover, completion, definition
3. client → textDocument/didOpen        (full file text)
   server → publishDiagnostics          (lex+parse, push errors)
4. user edits
   client → textDocument/didChange      (new text)
   server → publishDiagnostics          (re-analyze, push fresh errors)
5. client → textDocument/hover {pos}      → server: result {markdown}
6. client → textDocument/definition {pos} → server: result {uri, range}
7. client → textDocument/completion {pos} → server: result [items]
```

## Architecture

Three components with a clean boundary. The grammar never depends on PHP; the
LSP server never consumes tree-sitter trees (it uses FEL's own AST).

```
1. tree-sitter-fel/      grammar (grammar.js → C). Syntax only.
                         Used by Zed directly, offline. Highlighting/outline/folding.

2. editors/zed-fel/      Zed extension (Rust → WASM). Thin glue.
                         Registers `.fel`, links the grammar, spawns `php bin/fel-lsp`.

3. src/Lsp/ + bin/fel-lsp   LSP server (PHP). The semantics.
                            JSON-RPC loop reusing src/Lexer + src/Parser.
```

### Component 1 — tree-sitter-fel

A tree-sitter grammar for FEL. Lives in its own directory with its own test suite.

Grammar must cover the full surface (from `src/Token/Keywords.php` and examples):
- declarations: `let`, `fn` (anonymous + named), method `fn (p Point) name() {...}`,
  `struct Name { fields }`, `interface Name { methods }`
- control flow: `if/else`, `while`, `for ... in ...`, `break`, `continue`,
  `return`, `match`, `try/catch`, `throw`, `yield`
- expressions: int/float/string/bool/null literals, array `[...]`, hash `{k: v}`,
  struct literal `Point{x: ..}`, prefix ops (`!`, `-`), infix ops
  (`+ - * / % == != < <= > >= && ||` and compound assigns `+= -= *= /= %=`),
  call `f(...)`, index `a[i]`, member `a.b`, `import "name"`
- comments: `//` line comments

Query files:
- `queries/highlights.scm` — keyword/function/type/string/number/comment/operator
- `queries/outline.scm` — `let`, `fn`, `struct`, `interface` as outline entries
- `queries/folds.scm` — fold blocks `{ }`, arrays, hashes
- `queries/brackets.scm` — auto-close/match `() [] {}`

Tests: `test/corpus/*.txt` (input → expected S-expression tree), run with
`tree-sitter test`. One file per construct group.

### Component 2 — editors/zed-fel (Zed extension)

Thin Rust crate compiled to WASM. Implements Zed's `Extension` trait.

```
editors/zed-fel/
├── extension.toml        metadata, language registration, grammar ref
├── Cargo.toml
├── src/lib.rs            ~40 lines: language_server_command() → php bin/fel-lsp
└── languages/fel/
    ├── config.toml       comment token "//", bracket pairs, word chars
    ├── highlights.scm    (mirrors / re-exports grammar queries)
    └── outline.scm
```

`lib.rs` responsibility: locate the PHP binary and the repo's `bin/fel-lsp`,
return the command + args Zed should spawn. No analysis logic here.

### Component 3 — src/Lsp + bin/fel-lsp (LSP server)

PHP. Each class has one job.

```
bin/fel-lsp                executable entrypoint; constructs Server, runs loop
src/Lsp/
├── JsonRpc.php            read/write framed messages (Content-Length + JSON) over stdio
├── Server.php             main loop: read → dispatch by method → respond. Holds DocumentStore.
├── DocumentStore.php      uri → { text, cachedAst, lastGoodAst }
├── Diagnostics.php        analyze(text): Diagnostic[]  — runs Lexer+Parser, maps errors to ranges
├── Position.php           byte-offset ↔ {line, character} conversion (shared util)
└── Handler/
    ├── Hover.php          handle(params, doc): node at position → {markdown}
    ├── Completion.php     handle(params, doc): keywords + builtins + in-scope names
    └── Definition.php     handle(params, doc): identifier → declaration range
```

Method → handler dispatch in `Server.php`:

| LSP method                     | Handler        |
|--------------------------------|----------------|
| `initialize`                   | inline (capabilities)|
| `textDocument/didOpen`         | DocumentStore + Diagnostics |
| `textDocument/didChange`       | DocumentStore + Diagnostics |
| `textDocument/didClose`        | DocumentStore |
| `textDocument/hover`           | Handler\Hover |
| `textDocument/completion`      | Handler\Completion |
| `textDocument/definition`      | Handler\Definition |
| `shutdown` / `exit`            | inline |

### Feature → parser mapping

| Feature        | Implementation |
|----------------|----------------|
| Diagnostics    | Lexer+Parser on text; convert each `ParseError` (see below) to `{range, severity, message}`. |
| Completion     | Static set: keywords (`Keywords::MAP`) + builtins (from `src/Evaluator/Builtins.php`). Smart: walk cached AST for in-scope `let`/`fn`/`struct` names. |
| Hover          | Find AST node at position → describe kind (builtin, fn, struct field, let-binding) + type annotation if present. |
| Go-to-definition | Walk AST, match identifier to its `let`/`fn`/`struct`/parameter declaration node → return that node's range. |

## Data flow

Per keystroke:
```
didChange → DocumentStore.update(uri, text)
          → Diagnostics.analyze(text)        (re-lex, re-parse, build AST)
          → cache AST (and keep as lastGoodAst if parse clean)
          → publishDiagnostics push
```

Hover / completion / definition read the **cached AST** — no re-parse on those
requests. When the current parse fails, those handlers fall back to `lastGoodAst`
so navigation still works while the user is mid-edit; diagnostics still reflect
the current (broken) text.

## Prerequisite refactor (step zero)

The Lexer already attaches `line`/`col` to every `Token`. The Parser, however,
collects errors as plain `string[]` with the line sometimes interpolated into the
message and no column or end position. LSP diagnostics need structured ranges.

Introduce a structured error type:

```php
final readonly class ParseError {
    public function __construct(
        public string $message,
        public int    $line,   // 1-based from token
        public int    $col,    // 1-based from token
        public int    $length, // token literal length, for range end
    ) {}
}
```

Parser collects `ParseError[]` (attaching the offending token's position) instead
of strings. Existing string-based callers get a `->message` shim or a
`messages(): string[]` accessor so nothing else breaks. This is a small, isolated
change; the Lexer needs no change.

`Diagnostics.php` converts `ParseError` 1-based line/col to LSP 0-based
`{line, character}` ranges.

## Error handling

- Parser/lexer throws or collects errors → caught, converted to diagnostics; the
  server never crashes on bad FEL source.
- Malformed JSON-RPC frame → log to stderr, skip the message, keep the loop alive.
- Unknown method → respond `MethodNotFound`; stay running.
- Server process crash → Zed restarts it (client responsibility).

## Testing

- **tree-sitter**: `tree-sitter test` corpus (input → expected tree), one group
  per construct.
- **LSP server (PHPUnit, in existing `tests/`)**:
  - `Diagnostics::analyze(text)` is a pure function — text in, diagnostics out.
    Easiest to TDD. Cover: clean file (no diagnostics), missing value
    (`let x =`), unterminated string, unexpected token, struct literal without
    type name.
  - Hover / Completion / Definition tested by constructing an AST + position and
    asserting the result — no editor needed.
  - `JsonRpc` framing: round-trip a message through encode/decode.
  - `Position` offset↔line/char conversion: edge cases (start, newline, EOF).
- **Manual**: build the Zed extension as a dev extension, open `examples/*.fel`,
  eyeball highlighting, squiggles, hover, completion, ctrl-click.

## Out of scope (YAGNI)

- Formatting / rename / code actions / references / signature help.
- Multi-file project-wide analysis (single-document analysis only for v1;
  `import` resolution deferred).
- Publishing to the Zed extension registry (dev/local install for v1).

## Build order

1. Step-zero refactor: `ParseError` structured errors in Parser.
2. PHP LSP server: JsonRpc → Server loop → Diagnostics (TDD) → didOpen/didChange.
3. Add Hover, Completion, Definition handlers.
4. tree-sitter-fel grammar + queries + corpus tests.
5. editors/zed-fel extension wiring.
6. Manual end-to-end in Zed.
