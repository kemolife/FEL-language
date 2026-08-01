# FEL — Zed extension

Editor support for [FEL](../../README.md) in [Zed](https://zed.dev):

- **Syntax highlighting, outline, folding** via the `tree-sitter-fel` grammar.
- **Live diagnostics, hover, completion, go-to-definition** via the FEL language
  server (`fel lsp`), which reuses FEL's own lexer + parser.

## Prerequisites

- The `fel` binary. Either on your `PATH`, or built in the repo:
  `cargo build --release` (the extension falls back to
  `<worktree>/target/release/fel`).
- Zed (it compiles the extension + grammar to WebAssembly on install).

## Install as a dev extension

1. Open Zed → command palette → **`zed: install dev extension`**.
2. Select this directory: `editors/zed-fel/`.
3. Zed compiles the grammar and the Rust extension to WASM.
4. Open any `examples/*.fel` file.

> The `[grammars.fel]` entry in `extension.toml` points at where
> `tree-sitter-fel` is published. Update its `repository` + `commit` once the
> grammar has its own git remote; for purely local work, point it at a local
> clone of `../../tree-sitter-fel`.

## What to expect

| Action | Result |
|---|---|
| Open a `.fel` file | Keywords / strings / numbers / comments colored; outline lists `let`, `struct` (+ fields), `interface` (+ methods), methods. |
| Introduce a syntax error | Red squiggle with the parser's message. |
| Type `dis…` | `display` (and other builtins) in the completion list. |
| Type after `obj.` | Completion narrows to struct fields + method names. |
| Type inside a call `map(…` | Signature help shows the parameter list, highlighting the active one. |
| Hover a builtin (e.g. `map`) or a function | Tooltip with its description / signature. |
| Cmd/Ctrl-click a variable or parameter | Jump to its declaration (scope-aware). |

## Architecture

```
tree-sitter-fel/     grammar (syntax) — used by Zed directly
editors/zed-fel/     this extension — registers .fel, spawns the server
crates/fel-lsp/      language server (semantics), driven by `fel lsp`
crates/fel-cli/      the `fel` binary (run / compile / lsp)
```

Definition resolution is single-file for v1; cross-file `import` resolution is
out of scope.
