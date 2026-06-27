# FEL Language Server (Rust) — Design

**Date:** 2026-06-27
**Status:** Approved (design)
**Builds on:** Phase 1 (fel-token/lexer/ast/parser), branch `rust-rewrite`.
**Parent spec:** `2026-06-27-fel-rust-rewrite-design.md` (LSP section).

## Goal

A Rust crate `fel-lsp` that implements the FEL language server, a faithful port
of the PHP server under `src/Lsp/`. It reuses the Phase 1 lexer + parser and
speaks LSP over stdio. A `fel lsp` subcommand in `fel-cli` launches it.

Capabilities (identical to the PHP server):
diagnostics (parse errors), hover, go-to-definition, completion (incl. member
completion after `.`), document symbols, and signature help.

## Decisions

- **Transport:** hand-rolled synchronous JSON-RPC over stdio, using `serde` +
  `serde_json` — a direct port of `JsonRpc.php` + `Server.php`. No async / no
  tokio. (The parent spec mentioned tower-lsp; the PHP server is a simple
  synchronous read-dispatch-reply loop, so a hand-rolled sync server is the
  more faithful, lighter port. Documented deviation.)
- **Crate:** `fel-lsp` (library + `pub fn run(stdin, stdout)`); `fel-cli` gains
  a `lsp` subcommand that calls `fel_lsp::run`.
- **AST reuse:** `fel-parser::parse` for AST + `ParseError`. No new parsing.
- **Span granularity:** the Rust AST attaches real spans to `Expr::Ident`, but
  declaration *names* (let/struct/interface/method names, params) carry the
  enclosing statement's span (the keyword), not a dedicated name span. Hover /
  definition / document-symbol ranges therefore point at the declaration's
  statement position — close enough and matches the PHP server's single-file
  resolution intent. (A later enrichment could add name spans.)

## Supported LSP methods (port of `Server::dispatch`)

- `initialize` → capabilities: `textDocumentSync: 1` (full), `hoverProvider`,
  `definitionProvider`, `completionProvider {triggerCharacters: ["."]}`,
  `documentSymbolProvider`, `signatureHelpProvider {triggerCharacters: ["(", ","]}`.
- `initialized` (no-op), `shutdown` (reply null), `exit` (stop loop).
- `textDocument/didOpen|didChange|didClose` → update the document store; publish
  diagnostics on open/change.
- `textDocument/hover|completion|definition|documentSymbol|signatureHelp` →
  dispatch to the matching handler.
- Unknown method with an id → JSON-RPC error `-32601`.

## Architecture

```
crates/fel-lsp/
├── Cargo.toml            # deps: fel-ast, fel-parser, serde, serde_json
└── src/
    ├── lib.rs            # pub fn run(read, write); re-exports
    ├── jsonrpc.rs        # read_message / encode (Content-Length framing)
    ├── server.rs         # dispatch loop + capabilities + publishDiagnostics
    ├── document.rs       # DocumentStore: text + AST + last-good AST per uri
    ├── position.rs       # offset<->(line,char); from_lexer(line1,col1)
    ├── locator.rs        # identifier_at(program, line, char) over Expr::Ident spans
    ├── symbols.rs        # top_level / declarations / member_names / function_signatures
    └── handler/
        ├── hover.rs
        ├── completion.rs
        ├── definition.rs
        ├── document_symbol.rs
        └── signature_help.rs
```

`fel-cli` gains `Cmd::Lsp` → `fel_lsp::run(std::io::stdin().lock(), std::io::stdout().lock())`.

### Components (faithful ports)

- **jsonrpc.rs** — `read_message(&mut impl BufRead) -> Option<serde_json::Value>`
  parses `Content-Length` headers then the JSON body; `encode(&Value) -> String`
  prepends the framing. Port of `JsonRpc.php`.
- **server.rs** — owns `DocumentStore`; loops reading messages, dispatches by
  `method`, replies with `{jsonrpc, id, result}` or publishes
  `textDocument/publishDiagnostics`. Port of `Server.php`.
- **document.rs** — per-uri `text`, parsed `Program`, and `last_good` AST (kept
  only when parse had no errors). Port of `DocumentStore.php`.
- **position.rs** — `offset_to_line_char`, `line_char_to_offset`,
  `from_lexer(line1, col1) -> (line0, char0)`. Port of `Position.php`.
- **locator.rs** — `identifier_at`: walk the AST collecting `Expr::Ident`
  (name + span), return the one whose span covers (line, char). Port of
  `AstLocator.php` (Rust uses an explicit `Expr`/`Stmt` walk, not reflection).
- **symbols.rs** — `top_level` (let→variable/function, struct + field children,
  interface + method children, method), `declarations` (name + position for
  let/struct/interface/method/params), `member_names` (struct fields kind 5 +
  methods kind 2), `function_signatures` (name → param-name list for top-level
  `let = fn` and methods). Port of `Symbols.php`.
- **handlers** — hover (builtin docs + symbol description), completion (keywords
  + builtins + let-names; member names after `.`), definition (nearest prior
  declaration of the identifier), document_symbol (LSP SymbolKind mapping),
  signature_help (text-scan enclosing call + user/builtin signatures). Ports of
  the `Handler/*.php` files; the keyword/builtin lists and builtin doc strings
  are copied verbatim.

## Data flow

```
editor --stdio--> jsonrpc.read_message --> server.dispatch
  didOpen/didChange: document.set (parse) --> diagnostics (parse errors) --> publish
  hover/def/completion/symbol/sighelp: handler(params, &store) --> reply
```

## Error handling

- Malformed / EOF on stdin → loop ends cleanly.
- Missing AST (unparseable, no last-good) → handlers return null/empty (no crash).
- Unknown request method → JSON-RPC `-32601`.
- Handlers never panic; all lookups are total (Option-returning).

## Testing

- **jsonrpc**: round-trip encode → read_message; header parsing; EOF → None.
- **position**: offset↔line/char on multi-line text; from_lexer 1-based→0-based.
- **diagnostics**: a known-bad source (`let = 5;`) yields one diagnostic with
  the right 0-based range and message; a good source yields none.
- **symbols**: a source with let/fn/struct/interface/method yields the expected
  top-level symbols, declarations, member names, and function signatures.
- **locator**: identifier_at returns the right name for a position inside an
  `Expr::Ident`; returns None off-token.
- **completion**: member-context detection (`.` before cursor) true/false;
  non-member returns keywords+builtins+let-names.
- **signature_help**: enclosing-call scan returns (name, active_param) for
  nested/comma cases; None outside a call.
- **dispatch integration**: feed `initialize` then `didOpen` then `hover`
  through `server` with in-memory reader/writer; assert the replies' shape
  (capabilities present; hover contents for a known identifier).

## Out of scope

- Async / multi-threading (PHP server is synchronous).
- Cross-file `import` resolution (PHP is single-file; same here).
- Incremental sync (full-text sync only, like PHP `textDocumentSync: 1`).
- Formatting, rename, code actions, semantic tokens (not in the PHP server).
- Removing the PHP LSP (later removal plan).

## Success criteria

- `fel lsp` runs a server that, driven by the integration tests, returns
  capabilities on `initialize`, publishes parse-error diagnostics on `didOpen`,
  and answers hover/completion/definition/documentSymbol/signatureHelp.
- Pure helper functions (jsonrpc, position, diagnostics, symbols, locator,
  completion/signature scanning) are unit-tested and pass without an editor.
- Existing crates + tests remain green.
