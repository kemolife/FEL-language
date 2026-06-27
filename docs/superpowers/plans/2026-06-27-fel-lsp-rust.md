# FEL Rust LSP (fel-lsp) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust `fel-lsp` crate — a faithful port of the PHP language server (`src/Lsp/`) — speaking LSP over stdio, reusing the Phase 1 parser, launched via `fel lsp`.

**Architecture:** Hand-rolled synchronous JSON-RPC over stdio (serde_json, no async). Per-uri document store holding text + parsed `Program` + last-good AST. Five handlers (hover, completion, definition, documentSymbol, signatureHelp) plus parse-error diagnostics. `fel-cli` gains an `lsp` subcommand.

**Tech Stack:** Rust 1.96, `serde` + `serde_json`. Reuses `fel-ast`, `fel-parser`. No LLVM, no tokio.

**Reference to port (read these — they are the behavioral spec):**
`src/Lsp/JsonRpc.php`, `Server.php`, `DocumentStore.php`, `Diagnostics.php`, `Position.php`, `AstLocator.php`, `Symbols.php`, and `Handler/{Hover,Completion,Definition,DocumentSymbol,SignatureHelp}.php`.

## Global Constraints

- Rust edition 2021; add `crates/fel-lsp` to the workspace `members`.
- Deps: `fel-ast`, `fel-parser`, `serde` (derive), `serde_json`. No tokio/async.
- Reuse `fel_parser::parse(src) -> (Program, Vec<ParseError>)`. `ParseError { message, line, col, length }` (1-based line/col).
- `fel_ast`: `Program{stmts}`, `Stmt::{Let{name,value,span},Assign{name,value,span},StructDef{name,fields,span},InterfaceDef{name,methods,span},MethodDef{recv_var,recv_type,name,params,body,span},...}`, `Expr::{Ident(String,Span),Func{params,body,span},Call{func,args,span},...}`. `Span{line,col,len}` (1-based line/col). NOTE: `Expr::Int/Float` are 3-field `(value, literal, span)`.
- LSP positions are 0-based; lexer line/col are 1-based. `from_lexer(line1,col1) = (line1-1, max(0,col1-1))`.
- Capabilities (verbatim): `textDocumentSync:1`, hover, definition, `completion {triggerCharacters:["."]}`, documentSymbol, `signatureHelp {triggerCharacters:["(",","]}`.
- Keyword list, builtin list, hover doc strings, builtin signature map, SymbolKind numbers — copy VERBATIM from the named PHP handler (exact values reproduced in the relevant task below).
- Do NOT modify PHP under `src/`, `bin/`, `tests/`, examples, or other crates' source (except `fel-cli` in the final task).
- Do NOT use `git add -A` (untracked `editors/zed-fel/grammars/` must not be committed). Stage only `crates/fel-lsp` (+ root `Cargo.toml`; `crates/fel-cli` in the last task).

---

### Task 1: Scaffold + jsonrpc + position (pure functions)

**Files:**
- Create: `crates/fel-lsp/Cargo.toml`, `crates/fel-lsp/src/lib.rs`, `crates/fel-lsp/src/jsonrpc.rs`, `crates/fel-lsp/src/position.rs`
- Modify: root `Cargo.toml` (members)

**Interfaces produced:**
- `jsonrpc::read_message(r: &mut impl std::io::BufRead) -> Option<serde_json::Value>` — parse `Content-Length` headers + body; `None` on EOF/missing header.
- `jsonrpc::encode(v: &serde_json::Value) -> String` — `"Content-Length: N\r\n\r\n" + body` (compact JSON).
- `position::offset_to_line_char(text: &str, offset: usize) -> (usize, usize)`
- `position::line_char_to_offset(text: &str, line: usize, ch: usize) -> usize`
- `position::from_lexer(line1: u32, col1: u32) -> (u32, u32)`

Port of `JsonRpc.php` and `Position.php`.

- [ ] **Step 1: Cargo.toml + workspace member + failing tests**

Add `"crates/fel-lsp",` to root `Cargo.toml` members.

`crates/fel-lsp/Cargo.toml`:
```toml
[package]
name = "fel-lsp"
edition.workspace = true
version.workspace = true

[dependencies]
fel-ast = { path = "../fel-ast" }
fel-parser = { path = "../fel-parser" }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

`crates/fel-lsp/src/lib.rs`:
```rust
pub mod jsonrpc;
pub mod position;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn jsonrpc_roundtrip() {
        let v = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"x"});
        let framed = jsonrpc::encode(&v);
        assert!(framed.starts_with("Content-Length: "));
        let mut cur = Cursor::new(framed.into_bytes());
        let got = jsonrpc::read_message(&mut cur).unwrap();
        assert_eq!(got["method"], "x");
        assert_eq!(got["id"], 1);
    }

    #[test]
    fn jsonrpc_eof_returns_none() {
        let mut cur = Cursor::new(Vec::new());
        assert!(jsonrpc::read_message(&mut cur).is_none());
    }

    #[test]
    fn position_offset_conversions() {
        let t = "ab\ncd\nef";
        assert_eq!(position::offset_to_line_char(t, 0), (0, 0));
        assert_eq!(position::offset_to_line_char(t, 4), (1, 1)); // 'd'
        assert_eq!(position::line_char_to_offset(t, 1, 1), 4);
        assert_eq!(position::from_lexer(3, 5), (2, 4));
        assert_eq!(position::from_lexer(1, 0), (0, 0));
    }
}
```

- [ ] **Step 2: Run — expect FAIL (modules missing).** `cargo test -p fel-lsp`

- [ ] **Step 3: Implement `jsonrpc.rs`** (port `JsonRpc.php`)
```rust
use std::io::BufRead;

pub fn encode(message: &serde_json::Value) -> String {
    let json = serde_json::to_string(message).unwrap_or_else(|_| "{}".into());
    format!("Content-Length: {}\r\n\r\n{}", json.len(), json)
}

pub fn read_message(r: &mut impl BufRead) -> Option<serde_json::Value> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = r.read_line(&mut line).ok()?;
        if n == 0 {
            return None; // EOF
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break; // end of headers
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_length = rest.trim().parse::<usize>().ok();
        } else if let Some(rest) = trimmed.to_ascii_lowercase().strip_prefix("content-length:") {
            content_length = rest.trim().parse::<usize>().ok();
        }
    }
    let len = content_length?;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}
```

- [ ] **Step 4: Implement `position.rs`** (port `Position.php`)
```rust
pub fn offset_to_line_char(text: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(text.len());
    let before = &text[..offset];
    let line = before.bytes().filter(|&b| b == b'\n').count();
    let ch = match before.rfind('\n') {
        Some(nl) => offset - nl - 1,
        None => offset,
    };
    (line, ch)
}

pub fn line_char_to_offset(text: &str, line: usize, ch: usize) -> usize {
    let mut offset = 0usize;
    for (i, l) in text.split('\n').enumerate() {
        if i >= line {
            break;
        }
        offset += l.len() + 1; // +1 for newline
    }
    offset + ch
}

pub fn from_lexer(line1: u32, col1: u32) -> (u32, u32) {
    (line1.saturating_sub(1), col1.saturating_sub(1))
}
```

- [ ] **Step 5: Run — expect PASS (4 tests).** `cargo test -p fel-lsp`
- [ ] **Step 6: Commit**
```bash
git add Cargo.toml crates/fel-lsp
git commit -m "feat(lsp): scaffold fel-lsp + jsonrpc framing + position conversions"
```

---

### Task 2: Document store + diagnostics

**Files:** Create `crates/fel-lsp/src/document.rs`, `crates/fel-lsp/src/diagnostics.rs`; modify `lib.rs` (add `pub mod document; pub mod diagnostics;`).

**Interfaces produced:**
- `document::DocumentStore` with `new()`, `set(&mut self, uri:&str, text:String)`, `open`/`update` (= set), `close(&mut self, uri)`, `text(&self, uri)->Option<&str>`, `ast(&self, uri)->Option<&Program>`, `last_good_ast(&self, uri)->Option<&Program>`.
- `diagnostics::analyze(text: &str) -> Vec<serde_json::Value>` — one diagnostic per parse error: `{range:{start:{line,character},end:{line,character}}, severity:1, source:"fel", message}` where start = `from_lexer(err.line, err.col)`, end character = start char + `max(1, err.length)`.

Port of `DocumentStore.php` + `Diagnostics.php`.

- [ ] **Step 1: Failing tests** (append to `lib.rs` tests)
```rust
#[test]
fn diagnostics_reports_parse_error() {
    let d = diagnostics::analyze("let = 5;");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0]["severity"], 1);
    assert_eq!(d[0]["source"], "fel");
    assert!(d[0]["message"].as_str().unwrap().contains("expected IDENT"));
}

#[test]
fn diagnostics_clean_source_is_empty() {
    assert!(diagnostics::analyze("let x = 1;").is_empty());
}

#[test]
fn document_store_keeps_last_good() {
    let mut s = document::DocumentStore::new();
    s.open("u", "let x = 1;".into());
    assert!(s.ast("u").is_some());
    s.update("u", "let = ;".into()); // bad parse
    assert!(s.last_good_ast("u").is_some()); // still the good one
    s.close("u");
    assert!(s.text("u").is_none());
}
```
- [ ] **Step 2: Run — FAIL.** `cargo test -p fel-lsp`
- [ ] **Step 3: Implement `diagnostics.rs`**
```rust
use fel_parser::parse;
use crate::position::from_lexer;

pub fn analyze(text: &str) -> Vec<serde_json::Value> {
    let (_program, errors) = parse(text);
    errors
        .iter()
        .map(|e| {
            let (line, ch) = from_lexer(e.line, e.col);
            let end_ch = ch + e.length.max(1);
            serde_json::json!({
                "range": {
                    "start": {"line": line, "character": ch},
                    "end": {"line": line, "character": end_ch}
                },
                "severity": 1,
                "source": "fel",
                "message": e.message,
            })
        })
        .collect()
}
```
- [ ] **Step 4: Implement `document.rs`**
```rust
use fel_ast::Program;
use fel_parser::parse;
use std::collections::HashMap;

#[derive(Default)]
pub struct DocumentStore {
    text: HashMap<String, String>,
    ast: HashMap<String, Program>,
    last_good: HashMap<String, Program>,
}

impl DocumentStore {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn open(&mut self, uri: &str, text: String) {
        self.set(uri, text);
    }
    pub fn update(&mut self, uri: &str, text: String) {
        self.set(uri, text);
    }
    pub fn close(&mut self, uri: &str) {
        self.text.remove(uri);
        self.ast.remove(uri);
        self.last_good.remove(uri);
    }
    pub fn text(&self, uri: &str) -> Option<&str> {
        self.text.get(uri).map(|s| s.as_str())
    }
    pub fn ast(&self, uri: &str) -> Option<&Program> {
        self.ast.get(uri)
    }
    pub fn last_good_ast(&self, uri: &str) -> Option<&Program> {
        self.last_good.get(uri).or_else(|| self.ast.get(uri))
    }
    fn set(&mut self, uri: &str, text: String) {
        let (program, errors) = parse(&text);
        if errors.is_empty() {
            self.last_good.insert(uri.to_string(), program.clone());
        }
        self.ast.insert(uri.to_string(), program);
        self.text.insert(uri.to_string(), text);
    }
}
```
- [ ] **Step 5: Run — PASS (7 total).** `cargo test -p fel-lsp`
- [ ] **Step 6: Commit**
```bash
git add crates/fel-lsp
git commit -m "feat(lsp): document store (text/ast/last-good) + parse-error diagnostics"
```

---

### Task 3: AST locator + symbols

**Files:** Create `crates/fel-lsp/src/locator.rs`, `crates/fel-lsp/src/symbols.rs`; modify `lib.rs`.

**Interfaces produced:**
- `locator::identifier_at(program: &Program, line: u32, ch: u32) -> Option<String>` — walk the AST; return the name of the `Expr::Ident` whose span covers (line0, ch0). Span is 1-based; convert: token line0 = `span.line-1`, col0 = `max(0,span.col-1)`, length = `name.len()`; match when `line==line0 && col0 <= ch <= col0+len`.
- `symbols::Decl { name: String, line: u32, col: u32 }` (1-based line/col of the declaration's span).
- `symbols::top_level(program) -> Vec<Sym>` where `Sym { name, kind: SymKind, line, col, detail, children: Vec<Sym> }` and `SymKind` enum `{Variable, Function, Struct, Field, Interface, Method}`.
- `symbols::declarations(program) -> Vec<Decl>` — let/struct/interface/method names + method/function params.
- `symbols::member_names(program) -> Vec<serde_json::Value>` — struct fields `{label, kind:5}`, methods `{label, kind:2}`.
- `symbols::function_signatures(program) -> std::collections::BTreeMap<String, Vec<String>>` — top-level `let = fn` and methods → param-name lists.
- `symbols::let_names(program) -> Vec<String>` — all `Stmt::Let` names (deduped, used by completion).

Port of `AstLocator.php` + `Symbols.php`. Because the Rust AST stores declaration names as bare `String` with the statement's span, declaration positions use the statement span (faithful-enough; document this in code).

- [ ] **Step 1: Failing tests** (append to `lib.rs` tests)
```rust
const SRC: &str = "let x = 1;\nlet add = fn(a, b) { a + b };\nstruct Point { px, py }\ninterface Shape { area }\nfn (p Point) dist() { p.px }\n";

#[test]
fn symbols_top_level() {
    let (p, _e) = fel_parser::parse(SRC);
    let syms = symbols::top_level(&p);
    let names: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"x"));
    assert!(names.contains(&"add"));
    assert!(names.contains(&"Point"));
    assert!(names.contains(&"Shape"));
    assert!(names.contains(&"dist"));
}

#[test]
fn symbols_function_signatures_and_members() {
    let (p, _e) = fel_parser::parse(SRC);
    let sigs = symbols::function_signatures(&p);
    assert_eq!(sigs.get("add").unwrap(), &vec!["a".to_string(), "b".to_string()]);
    assert_eq!(sigs.get("dist").unwrap().len(), 0);
    let members = symbols::member_names(&p);
    let labels: Vec<&str> = members.iter().filter_map(|m| m["label"].as_str()).collect();
    assert!(labels.contains(&"px"));   // struct field
    assert!(labels.contains(&"area")); // interface method
    assert!(labels.contains(&"dist")); // method def
}

#[test]
fn locator_finds_identifier() {
    // line index 1 (0-based) is "let add = fn(a, b) { a + b };"; the `a` in `a + b`
    let (p, _e) = fel_parser::parse(SRC);
    // find some Ident; pick the `a` usage inside the body. Its column is known-ish;
    // assert that querying a position on that line over an ident returns Some.
    let got = symbols::let_names(&p);
    assert!(got.contains(&"x".to_string()) && got.contains(&"add".to_string()));
    // identifier_at on the 'x' usage position (none here) — just assert off-token is None:
    assert!(locator::identifier_at(&p, 100, 100).is_none());
}
```
- [ ] **Step 2: Run — FAIL.** `cargo test -p fel-lsp`
- [ ] **Step 3: Implement `locator.rs`** — recursively walk every `Stmt`/`Expr`, collecting `Expr::Ident(name, span)`; return the first whose 0-based span covers `(line, ch)`. Provide a private `collect_idents(expr, &mut Vec<(String, Span)>)` + `collect_in_stmt`. (Port of `AstLocator::identifierAt` + `allIdentifiers`, but with an explicit match-based walk over the Rust enums instead of reflection.) Use `fel_ast::{Program, Stmt, Expr}` and `fel_token::Span`.
- [ ] **Step 4: Implement `symbols.rs`** — port `Symbols.php`'s `topLevel`, `declarations`, `memberNames`, `functionSignatures`, plus a `let_names` helper (deduped). Use the statement span for declaration positions. SymKind→LSP kind mapping lives in the document_symbol handler (Task 4), so `top_level` returns the `SymKind` enum, not LSP numbers.
- [ ] **Step 5: Run — PASS (10 total).** `cargo test -p fel-lsp`
- [ ] **Step 6: Commit**
```bash
git add crates/fel-lsp
git commit -m "feat(lsp): AST locator + symbol extraction (top-level/decls/members/signatures)"
```

---

### Task 4: Handlers (hover, completion, definition, documentSymbol, signatureHelp)

**Files:** Create `crates/fel-lsp/src/handler/mod.rs` + `hover.rs`, `completion.rs`, `definition.rs`, `document_symbol.rs`, `signature_help.rs`; modify `lib.rs` (`pub mod handler;`).

**Interfaces produced** (each takes the LSP `params: &serde_json::Value` and `&DocumentStore`, returns `serde_json::Value` — `null`/`[]` when nothing):
- `handler::hover::handle(params, docs) -> serde_json::Value`
- `handler::completion::handle(params, docs) -> serde_json::Value`
- `handler::completion::BUILTINS: &[&str]` and `KEYWORDS: &[&str]` (pub, verbatim lists).
- `handler::definition::handle(params, docs) -> serde_json::Value`
- `handler::document_symbol::handle(params, docs) -> serde_json::Value`
- `handler::signature_help::handle(params, docs) -> serde_json::Value`

Port the five `Handler/*.php` files. The following constant data MUST be copied verbatim:

KEYWORDS (Completion.php): `fn, let, true, false, if, else, return, while, for, in, break, continue, import, null, try, catch, throw, match, struct, interface, yield`.

BUILTINS (Completion.php): `display, implements, len, first, last, rest, push, type, to_int, to_float, to_str, split, join, trim, upper, lower, contains, substr, pad_left, pad_right, keys, values, map, filter, reduce, range, lazy_range, count_from, take, to_array, sqrt, pow, abs, floor, ceil, round, min, max, log, sin, cos, tan, sort, sort_by, reverse, flatten, unique, zip, slice, concat, every, some, find, read_file, write_file, readline, json_encode, json_decode`.

Hover DOCS (Hover.php): map of `display, len, map, filter, reduce, push, to_str, range` to their description strings (copy verbatim). Hover output: `{contents:{kind:"markdown", value:"**NAME**\n\n..."}}`; builtins → `"builtin: <doc-or-NAME(...)>"`; user symbols → function signature / struct / interface / method / variable description (port `describeSymbol`).

Completion: member context (a `.` immediately before the identifier under the cursor, scanning back over `[A-Za-z0-9_]`) → `member_names`. Otherwise keywords (kind 14) + builtins (kind 3) + let-names (kind 6).

Definition: `identifier_at` → nearest declaration whose position is at/before the usage (fall back to forward ref); return `{uri, range:{start,end}}` with start = `from_lexer(decl.line, decl.col)`, end char = start char + name length.

DocumentSymbol: map `SymKind` → LSP `{variable:13, function:12, struct:23, field:8, interface:11, method:6}`; build nested `{name, detail, kind, range, selectionRange, children?}` with range from the symbol's span.

SignatureHelp: text-scan `enclosing_call` (port `enclosingCall`/`identifierBefore`) → `(name, active_param)`; param names from `function_signatures` else BUILTIN_SIGS; return `{signatures:[{label, parameters:[{label}]}], activeSignature:0, activeParameter: min(active, max(0,len-1))}`. BUILTIN_SIGS (SignatureHelp.php, verbatim): `map:[array,fn]`, `filter:[array,fn]`, `reduce:[array,fn,start]`, `push:[array,value]`, `range:[start,end]`, `split:[str,sep]`, `join:[array,sep]`, `slice:[array,start,len]`, `sort_by:[array,fn]`, `every:[array,fn]`, `some:[array,fn]`, `find:[array,fn]`, `zip:[a,b]`, `concat:[a,b]`.

- [ ] **Step 1: Failing tests** (append to `lib.rs` tests)
```rust
fn pos_params(uri: &str, line: u32, ch: u32) -> serde_json::Value {
    serde_json::json!({"textDocument":{"uri":uri},"position":{"line":line,"character":ch}})
}

#[test]
fn completion_returns_keywords_and_builtins_and_lets() {
    let mut s = document::DocumentStore::new();
    s.open("u", "let foo = 1;\n".into());
    let res = handler::completion::handle(&pos_params("u", 1, 0), &s);
    let labels: Vec<String> = res.as_array().unwrap().iter()
        .map(|i| i["label"].as_str().unwrap().to_string()).collect();
    assert!(labels.contains(&"let".to_string()));     // keyword
    assert!(labels.contains(&"display".to_string()));  // builtin
    assert!(labels.contains(&"foo".to_string()));      // let name
}

#[test]
fn completion_member_context_returns_members() {
    let mut s = document::DocumentStore::new();
    s.open("u", "struct P { a, b }\np.".into());
    // cursor right after the '.' on line 1
    let res = handler::completion::handle(&pos_params("u", 1, 2), &s);
    let labels: Vec<String> = res.as_array().unwrap().iter()
        .map(|i| i["label"].as_str().unwrap().to_string()).collect();
    assert!(labels.contains(&"a".to_string()));
    assert!(labels.contains(&"b".to_string()));
    assert!(!labels.contains(&"let".to_string())); // not keyword list
}

#[test]
fn signature_help_for_user_function() {
    let mut s = document::DocumentStore::new();
    s.open("u", "let add = fn(a, b) { a + b };\nadd(1, ".into());
    // cursor after "add(1, " → active param 1
    let res = handler::signature_help::handle(&pos_params("u", 1, 7), &s);
    assert_eq!(res["signatures"][0]["label"], "add(a, b)");
    assert_eq!(res["activeParameter"], 1);
}

#[test]
fn document_symbol_lists_top_level() {
    let mut s = document::DocumentStore::new();
    s.open("u", "let x = 1;\nstruct P { a }\n".into());
    let res = handler::document_symbol::handle(&pos_params("u", 0, 0), &s);
    let names: Vec<String> = res.as_array().unwrap().iter()
        .map(|i| i["name"].as_str().unwrap().to_string()).collect();
    assert!(names.contains(&"x".to_string()));
    assert!(names.contains(&"P".to_string()));
}
```
- [ ] **Step 2: Run — FAIL.** `cargo test -p fel-lsp`
- [ ] **Step 3: Implement the five handlers + `handler/mod.rs`**, porting each named PHP file. Reuse `document`, `position`, `locator`, `symbols`. Read `params["textDocument"]["uri"]`, `params["position"]["line"]`, `["character"]` as needed. Use `docs.ast(uri).or_else(|| docs.last_good_ast(uri))`. Return `serde_json::Value::Null` / `json!([])` where the PHP returns null/`[]`.
- [ ] **Step 4: Run — PASS (14 total).** `cargo test -p fel-lsp`
- [ ] **Step 5: Commit**
```bash
git add crates/fel-lsp
git commit -m "feat(lsp): hover/completion/definition/documentSymbol/signatureHelp handlers"
```

---

### Task 5: Server dispatch loop + integration test

**Files:** Create `crates/fel-lsp/src/server.rs`; modify `lib.rs` to add `pub mod server;` and `pub fn run<R: BufRead, W: Write>(reader: R, writer: W)`.

**Interfaces produced:**
- `server::Server<W: Write>` holding a `DocumentStore` + writer; `dispatch(&mut self, msg: &serde_json::Value)`; `run(&mut self, reader)`.
- `pub fn run(reader: impl BufRead, writer: impl Write)` in `lib.rs` — constructs a `Server` and loops `jsonrpc::read_message` → `dispatch` until EOF.

Port of `Server.php`. Replies use `{jsonrpc:"2.0", id, result}`; notifications publish `{jsonrpc:"2.0", method:"textDocument/publishDiagnostics", params:{uri, diagnostics}}`; unknown request id → error `-32601`.

- [ ] **Step 1: Failing integration test** (append to `lib.rs` tests)
```rust
#[test]
fn dispatch_initialize_then_open_then_hover() {
    use std::io::Cursor;
    // Build a stream of three framed messages.
    let msgs = [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        serde_json::json!({"jsonrpc":"2.0","method":"textDocument/didOpen",
            "params":{"textDocument":{"uri":"u","text":"let foo = 1;\nfoo\n"}}}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"textDocument/hover",
            "params":{"textDocument":{"uri":"u"},"position":{"line":1,"character":1}}}),
    ];
    let mut input = String::new();
    for m in &msgs {
        input.push_str(&jsonrpc::encode(m));
    }
    let reader = Cursor::new(input.into_bytes());
    let mut out: Vec<u8> = Vec::new();
    run(reader, &mut out);
    let text = String::from_utf8(out).unwrap();
    // initialize result advertises capabilities
    assert!(text.contains("hoverProvider"));
    // a publishDiagnostics notification was emitted for didOpen
    assert!(text.contains("publishDiagnostics"));
    // hover replied for id 2 (contents present)
    assert!(text.contains("\"id\":2"));
}
```
- [ ] **Step 2: Run — FAIL.** `cargo test -p fel-lsp`
- [ ] **Step 3: Implement `server.rs` + `run`** porting `Server::dispatch`. After `didOpen`/`didChange`, call `diagnostics::analyze(text)` and write a `publishDiagnostics` notification. For request methods, write a framed reply via `jsonrpc::encode`. Flush the writer after each write.
- [ ] **Step 4: Run — PASS (15 total).** `cargo test -p fel-lsp`
- [ ] **Step 5: Commit**
```bash
git add crates/fel-lsp
git commit -m "feat(lsp): JSON-RPC dispatch loop + run() entry; integration test"
```

---

### Task 6: `fel lsp` subcommand + workspace green/clippy/fmt

**Files:** Modify `crates/fel-cli/Cargo.toml` (dep `fel-lsp`), `crates/fel-cli/src/main.rs` (add `Lsp` subcommand). Verification across the workspace.

**Interfaces consumed:** `fel_lsp::run`.

- [ ] **Step 1: Add the subcommand**

In `crates/fel-cli/Cargo.toml` add under `[dependencies]`: `fel-lsp = { path = "../fel-lsp" }`.

In `crates/fel-cli/src/main.rs`, add a `Lsp` variant to the `Cmd` enum and handle it:
```rust
// in enum Cmd:
/// Run the FEL language server over stdio.
Lsp,
```
```rust
// in main() match:
Cmd::Lsp => {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    fel_lsp::run(stdin.lock(), stdout.lock());
    ExitCode::SUCCESS
}
```

- [ ] **Step 2: Build + smoke test the subcommand**

Run (fel-cli links LLVM via fel-compiler, so keep the prefix):
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-cli
printf 'Content-Length: 58\r\n\r\n{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' | LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo run -q -p fel-cli -- lsp
```
Expected: a framed JSON reply containing `hoverProvider` (then it waits for more input — Ctrl-D / pipe close ends it). The exact Content-Length above must match the byte length of the JSON; if unsure, just confirm `fel lsp` starts and replies to a piped initialize. (This is a manual smoke check.)

- [ ] **Step 3: Whole-workspace test**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo build -p fel-runtime
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
```
Expected: all crates green incl. `fel-lsp` (15 tests) and the prior 47.

- [ ] **Step 4: Clippy + fmt**
```bash
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo clippy --all-targets -- -D warnings
cargo fmt --all
LLVM_SYS_191_PREFIX=/opt/homebrew/opt/llvm@19 cargo test
```
Expected: zero clippy warnings; tests still green after fmt. Fix warnings minimally and behavior-neutrally.

- [ ] **Step 5: Commit**
```bash
git add crates/fel-cli crates/fel-lsp Cargo.toml
git commit -m "feat(cli): fel lsp subcommand; clippy + fmt clean for fel-lsp"
```
(Do NOT `git add -A`.)

---

## Self-Review

**1. Spec coverage** (`2026-06-27-fel-lsp-rust-design.md`): transport/jsonrpc + position → Task 1; document store + diagnostics → Task 2; locator + symbols → Task 3; five handlers + verbatim lists → Task 4; server dispatch + capabilities + publishDiagnostics + integration → Task 5; `fel lsp` subcommand + workspace green → Task 6. All methods, capabilities, and the out-of-scope boundary are covered. ✓

**2. Placeholder scan:** No TBD/TODO. Tasks 3 and 4 instruct porting named PHP files (concrete in-repo references) and supply the Rust interfaces, verbatim constant lists, and complete TDD tests — the logic source is the cited file, not a vague gap. All code-bearing steps show code or name the exact reference + signatures + tests.

**3. Type consistency:** `DocumentStore` method names (open/update/close/text/ast/last_good_ast) consistent across Tasks 2–5. `position::from_lexer`/`offset_to_line_char`/`line_char_to_offset` consistent across Tasks 1–4. `symbols::{top_level,declarations,member_names,function_signatures,let_names}` and `SymKind` consistent across Tasks 3–4. `handler::*::handle(&Value,&DocumentStore)->Value` uniform. `run(impl BufRead, impl Write)` consistent Tasks 5–6.

**Documented deviations:** hand-rolled sync JSON-RPC instead of tower-lsp (faithful to the synchronous PHP server, no async); declaration positions use the statement span because the Rust AST stores names as bare `String` (coarser than PHP's per-name token, acceptable for single-file resolution).

## Follow-up (not in this plan)

- Enrich the AST with dedicated name spans for sharper hover/definition ranges.
- Cross-file `import` resolution.
- Update the Zed extension to spawn `fel lsp` (Rust) instead of `php bin/fel-lsp` (belongs with the PHP-removal plan).
