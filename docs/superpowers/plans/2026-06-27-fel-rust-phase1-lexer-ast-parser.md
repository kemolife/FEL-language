# FEL Rust Phase 1 (Lexer + AST + Parser) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port FEL's lexer, token set, AST, and Pratt parser from PHP to Rust as a Cargo workspace, validated by parsing the entire `examples/*.fel` corpus with zero errors.

**Architecture:** A Cargo workspace with four crates — `fel-token` (token types + spans), `fel-lexer` (byte scanner), `fel-ast` (Stmt/Expr enums with `Display`), `fel-parser` (Pratt parser with error recovery). Each is a faithful behavioral port of the existing PHP under `src/`. Sub-expression parse failures bail to `None` and accumulate a `ParseError` rather than panicking (the LSP depends on this).

**Tech Stack:** Rust 1.96, Cargo workspace (resolver 2), `insta` for snapshot tests. No third-party runtime deps in Phase 1.

## Global Constraints

- Rust edition: `2021`. Workspace `resolver = "2"`.
- No runtime dependencies in Phase 1 crates. `insta` is a `dev-dependency` only (parser crate).
- Crate dependency graph is acyclic: `fel-token` ← `fel-lexer`; `fel-token` ← `fel-ast`; `fel-lexer` + `fel-ast` ← `fel-parser`.
- Token `as_str()` values MUST equal the PHP `TokenType` enum backing values exactly (operators = the symbol; keywords/specials = the UPPERCASE name, e.g. `FUNCTION`, `IDENT`). Parser error messages reuse these strings.
- Span fields are 1-based `line` and `col` matching the PHP lexer; `len` = token literal byte length (min 1).
- Do not delete or modify any PHP under `src/`, `bin/`, `tests/` in this plan — PHP stays as the reference until a later removal plan.
- Existing files NOT to touch: `examples/`, `stdlib/`, `tree-sitter-fel/`, `editors/`.
- All new code lives under `crates/`.

---

### Task 1: Workspace scaffold

**Files:**
- Create: `Cargo.toml` (workspace root)
- Create: `crates/fel-token/Cargo.toml`
- Create: `crates/fel-token/src/lib.rs`
- Create: `crates/fel-lexer/Cargo.toml`
- Create: `crates/fel-lexer/src/lib.rs`
- Create: `crates/fel-ast/Cargo.toml`
- Create: `crates/fel-ast/src/lib.rs`
- Create: `crates/fel-parser/Cargo.toml`
- Create: `crates/fel-parser/src/lib.rs`
- Modify: `.gitignore` (add `/target`)

**Interfaces:**
- Consumes: nothing.
- Produces: a building empty workspace. Crate names: `fel-token`, `fel-lexer`, `fel-ast`, `fel-parser`.

- [ ] **Step 1: Write the root workspace manifest**

`Cargo.toml`:

```toml
[workspace]
resolver = "2"
members = [
    "crates/fel-token",
    "crates/fel-lexer",
    "crates/fel-ast",
    "crates/fel-parser",
]

[workspace.package]
edition = "2021"
version = "0.1.0"
license = "MIT"
```

- [ ] **Step 2: Write each crate manifest**

`crates/fel-token/Cargo.toml`:

```toml
[package]
name = "fel-token"
edition.workspace = true
version.workspace = true

[dependencies]
```

`crates/fel-lexer/Cargo.toml`:

```toml
[package]
name = "fel-lexer"
edition.workspace = true
version.workspace = true

[dependencies]
fel-token = { path = "../fel-token" }
```

`crates/fel-ast/Cargo.toml`:

```toml
[package]
name = "fel-ast"
edition.workspace = true
version.workspace = true

[dependencies]
fel-token = { path = "../fel-token" }
```

`crates/fel-parser/Cargo.toml`:

```toml
[package]
name = "fel-parser"
edition.workspace = true
version.workspace = true

[dependencies]
fel-token = { path = "../fel-token" }
fel-lexer = { path = "../fel-lexer" }
fel-ast = { path = "../fel-ast" }

[dev-dependencies]
insta = { version = "1", features = ["glob"] }
```

- [ ] **Step 3: Write placeholder lib roots**

Each of `crates/fel-token/src/lib.rs`, `crates/fel-lexer/src/lib.rs`, `crates/fel-ast/src/lib.rs`, `crates/fel-parser/src/lib.rs`:

```rust
// populated in later tasks
```

- [ ] **Step 4: Add target ignore**

Append to `.gitignore`:

```
/target
```

- [ ] **Step 5: Verify the workspace builds**

Run: `cargo build`
Expected: `Finished` with no errors (four empty crates compile).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml crates .gitignore
git commit -m "feat(rust): scaffold cargo workspace (token/lexer/ast/parser)"
```

---

### Task 2: fel-token — Span, TokenType, Token, keyword lookup

**Files:**
- Create: `crates/fel-token/src/span.rs`
- Create: `crates/fel-token/src/token_type.rs`
- Create: `crates/fel-token/src/token.rs`
- Create: `crates/fel-token/src/keywords.rs`
- Modify: `crates/fel-token/src/lib.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `Span { line: u32, col: u32, len: u32 }` (`Copy`), `Span::new(line, col, len)`.
  - `enum TokenType { ... }` (`Copy, PartialEq, Eq, Hash`) with `fn as_str(&self) -> &'static str`.
  - `struct Token { ty: TokenType, literal: String, span: Span }` with `Token::new(ty, literal, span)`.
  - `fn lookup_keyword(ident: &str) -> TokenType`.

- [ ] **Step 1: Write the failing test for keyword + as_str**

`crates/fel-token/src/lib.rs`:

```rust
mod span;
mod token_type;
mod token;
mod keywords;

pub use span::Span;
pub use token_type::TokenType;
pub use token::Token;
pub use keywords::lookup_keyword;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_lookup_maps_keywords_and_falls_back_to_ident() {
        assert_eq!(lookup_keyword("fn"), TokenType::Function);
        assert_eq!(lookup_keyword("let"), TokenType::Let);
        assert_eq!(lookup_keyword("interface"), TokenType::Interface);
        assert_eq!(lookup_keyword("yield"), TokenType::Yield);
        assert_eq!(lookup_keyword("not_a_keyword"), TokenType::Ident);
    }

    #[test]
    fn as_str_matches_php_backing_values() {
        assert_eq!(TokenType::Function.as_str(), "FUNCTION");
        assert_eq!(TokenType::Ident.as_str(), "IDENT");
        assert_eq!(TokenType::Plus.as_str(), "+");
        assert_eq!(TokenType::FatArrow.as_str(), "=>");
        assert_eq!(TokenType::NotEq.as_str(), "!=");
        assert_eq!(TokenType::Eof.as_str(), "EOF");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p fel-token`
Expected: FAIL — modules/types do not exist yet (compile error).

- [ ] **Step 3: Implement span.rs**

`crates/fel-token/src/span.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub line: u32, // 1-based
    pub col: u32,  // 1-based
    pub len: u32,  // literal byte length, min 1
}

impl Span {
    pub fn new(line: u32, col: u32, len: u32) -> Self {
        Span { line, col, len }
    }
}
```

- [ ] **Step 4: Implement token_type.rs**

`crates/fel-token/src/token_type.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenType {
    // special / literals
    Illegal,
    Eof,
    Ident,
    Int,
    Float,
    Str,
    // operators
    Assign,
    Plus,
    Minus,
    Bang,
    Asterisk,
    Slash,
    Percent,
    Lt,
    Gt,
    LtEq,
    GtEq,
    And,
    Or,
    PlusAssign,
    MinusAssign,
    AsteriskAssign,
    SlashAssign,
    PercentAssign,
    FatArrow,
    Eq,
    NotEq,
    // delimiters
    Comma,
    Semicolon,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Colon,
    Dot,
    // keywords
    Function,
    Let,
    True,
    False,
    If,
    Else,
    Return,
    While,
    For,
    In,
    Break,
    Continue,
    Import,
    Null,
    Try,
    Catch,
    Throw,
    Match,
    Struct,
    Interface,
    Yield,
}

impl TokenType {
    /// Mirrors the PHP `TokenType` enum backing values exactly.
    pub fn as_str(&self) -> &'static str {
        use TokenType::*;
        match self {
            Illegal => "ILLEGAL",
            Eof => "EOF",
            Ident => "IDENT",
            Int => "INT",
            Float => "FLOAT",
            Str => "STRING",
            Assign => "=",
            Plus => "+",
            Minus => "-",
            Bang => "!",
            Asterisk => "*",
            Slash => "/",
            Percent => "%",
            Lt => "<",
            Gt => ">",
            LtEq => "<=",
            GtEq => ">=",
            And => "&&",
            Or => "||",
            PlusAssign => "+=",
            MinusAssign => "-=",
            AsteriskAssign => "*=",
            SlashAssign => "/=",
            PercentAssign => "%=",
            FatArrow => "=>",
            Eq => "==",
            NotEq => "!=",
            Comma => ",",
            Semicolon => ";",
            LParen => "(",
            RParen => ")",
            LBrace => "{",
            RBrace => "}",
            LBracket => "[",
            RBracket => "]",
            Colon => ":",
            Dot => ".",
            Function => "FUNCTION",
            Let => "LET",
            True => "TRUE",
            False => "FALSE",
            If => "IF",
            Else => "ELSE",
            Return => "RETURN",
            While => "WHILE",
            For => "FOR",
            In => "IN",
            Break => "BREAK",
            Continue => "CONTINUE",
            Import => "IMPORT",
            Null => "NULL",
            Try => "TRY",
            Catch => "CATCH",
            Throw => "THROW",
            Match => "MATCH",
            Struct => "STRUCT",
            Interface => "INTERFACE",
            Yield => "YIELD",
        }
    }
}
```

- [ ] **Step 5: Implement token.rs**

`crates/fel-token/src/token.rs`:

```rust
use crate::span::Span;
use crate::token_type::TokenType;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub ty: TokenType,
    pub literal: String,
    pub span: Span,
}

impl Token {
    pub fn new(ty: TokenType, literal: impl Into<String>, span: Span) -> Self {
        Token {
            ty,
            literal: literal.into(),
            span,
        }
    }
}
```

- [ ] **Step 6: Implement keywords.rs**

`crates/fel-token/src/keywords.rs`:

```rust
use crate::token_type::TokenType;

/// Port of `Fel\Token\Keywords::lookup`.
pub fn lookup_keyword(ident: &str) -> TokenType {
    match ident {
        "fn" => TokenType::Function,
        "let" => TokenType::Let,
        "true" => TokenType::True,
        "false" => TokenType::False,
        "if" => TokenType::If,
        "else" => TokenType::Else,
        "return" => TokenType::Return,
        "while" => TokenType::While,
        "for" => TokenType::For,
        "in" => TokenType::In,
        "break" => TokenType::Break,
        "continue" => TokenType::Continue,
        "import" => TokenType::Import,
        "null" => TokenType::Null,
        "try" => TokenType::Try,
        "catch" => TokenType::Catch,
        "throw" => TokenType::Throw,
        "match" => TokenType::Match,
        "struct" => TokenType::Struct,
        "interface" => TokenType::Interface,
        "yield" => TokenType::Yield,
        _ => TokenType::Ident,
    }
}
```

- [ ] **Step 7: Run tests to verify they pass**

Run: `cargo test -p fel-token`
Expected: PASS (2 tests).

- [ ] **Step 8: Commit**

```bash
git add crates/fel-token
git commit -m "feat(token): TokenType/Token/Span + keyword lookup (PHP port)"
```

---

### Task 3: fel-lexer — byte scanner

**Files:**
- Create: `crates/fel-lexer/src/lexer.rs`
- Modify: `crates/fel-lexer/src/lib.rs`

**Interfaces:**
- Consumes: `fel_token::{Token, TokenType, Span, lookup_keyword}`.
- Produces:
  - `struct Lexer` with `Lexer::new(input: &str) -> Lexer` and `fn next_token(&mut self) -> Token`.
  - `fn tokenize(input: &str) -> Vec<Token>` — drives `next_token` until (and including) one `Eof`.

Behavior port of `src/Lexer/Lexer.php`: byte-oriented (ASCII), 1-based line/col, `//` line comments skipped, multi-char operators via lookahead, string escapes `\n \t \" \\` (any other `\x` → literal `\` + `x`), numbers split into INT/FLOAT on a `.` followed by a digit, identifiers `[A-Za-z_][A-Za-z0-9_]*`, unknown byte → `Illegal`.

- [ ] **Step 1: Write the failing tests**

`crates/fel-lexer/src/lib.rs`:

```rust
mod lexer;

pub use lexer::{tokenize, Lexer};

#[cfg(test)]
mod tests {
    use super::*;
    use fel_token::TokenType as T;

    fn types(src: &str) -> Vec<T> {
        tokenize(src).into_iter().map(|t| t.ty).collect()
    }

    #[test]
    fn single_and_multi_char_operators() {
        assert_eq!(
            types("= == => ! != < <= > >= + += - -= * *= / /= % %= && ||"),
            vec![
                T::Assign, T::Eq, T::FatArrow, T::Bang, T::NotEq,
                T::Lt, T::LtEq, T::Gt, T::GtEq,
                T::Plus, T::PlusAssign, T::Minus, T::MinusAssign,
                T::Asterisk, T::AsteriskAssign, T::Slash, T::SlashAssign,
                T::Percent, T::PercentAssign, T::And, T::Or, T::Eof,
            ]
        );
    }

    #[test]
    fn identifiers_keywords_numbers() {
        let toks = tokenize("let x = 12 + 3.5; foo_bar");
        let pairs: Vec<(T, String)> =
            toks.iter().map(|t| (t.ty, t.literal.clone())).collect();
        assert_eq!(pairs[0], (T::Let, "let".into()));
        assert_eq!(pairs[1], (T::Ident, "x".into()));
        assert_eq!(pairs[2], (T::Assign, "=".into()));
        assert_eq!(pairs[3], (T::Int, "12".into()));
        assert_eq!(pairs[4], (T::Plus, "+".into()));
        assert_eq!(pairs[5], (T::Float, "3.5".into()));
        assert_eq!(pairs[6], (T::Semicolon, ";".into()));
        assert_eq!(pairs[7], (T::Ident, "foo_bar".into()));
    }

    #[test]
    fn strings_with_escapes() {
        let toks = tokenize(r#""hi\n\t\"q\\z""#);
        assert_eq!(toks[0].ty, T::Str);
        assert_eq!(toks[0].literal, "hi\n\t\"q\\z");
    }

    #[test]
    fn comments_are_skipped() {
        assert_eq!(types("1 // comment\n2"), vec![T::Int, T::Int, T::Eof]);
    }

    #[test]
    fn line_and_col_are_one_based() {
        // "a\n  b": 'a' at line1 col1; 'b' at line2 col3
        let toks = tokenize("a\n  b");
        assert_eq!((toks[0].span.line, toks[0].span.col), (1, 1));
        assert_eq!((toks[1].span.line, toks[1].span.col), (2, 3));
    }

    #[test]
    fn unknown_byte_is_illegal() {
        let toks = tokenize("@");
        assert_eq!(toks[0].ty, T::Illegal);
        assert_eq!(toks[0].literal, "@");
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p fel-lexer`
Expected: FAIL — `lexer` module not implemented (compile error).

- [ ] **Step 3: Implement lexer.rs**

`crates/fel-lexer/src/lexer.rs`:

```rust
use fel_token::{lookup_keyword, Span, Token, TokenType};

pub struct Lexer {
    input: Vec<u8>,
    position: usize,      // index of current char `ch`
    read_position: usize, // next index to read
    ch: u8,               // 0 == EOF sentinel
    line: u32,
    col: u32,
}

impl Lexer {
    pub fn new(input: &str) -> Self {
        let mut l = Lexer {
            input: input.as_bytes().to_vec(),
            position: 0,
            read_position: 0,
            ch: 0,
            line: 1,
            col: 0,
        };
        l.read_char();
        l
    }

    pub fn next_token(&mut self) -> Token {
        self.skip_whitespace_and_comments();
        let line = self.line;
        let col = self.col;

        // Tokens whose readers already advance past their last char.
        // Everything else advances exactly once after the match.
        match self.ch {
            b'"' => {
                let s = self.read_string();
                Token::new(TokenType::Str, s.clone(), Span::new(line, col, s.len().max(1) as u32))
            }
            b'=' => match self.peek_char() {
                b'=' => self.two_char(TokenType::Eq, line, col),
                b'>' => self.two_char(TokenType::FatArrow, line, col),
                _ => self.one_char(TokenType::Assign, b'=', line, col),
            },
            b'!' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::NotEq, line, col)
                } else {
                    self.one_char(TokenType::Bang, b'!', line, col)
                }
            }
            b'<' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::LtEq, line, col)
                } else {
                    self.one_char(TokenType::Lt, b'<', line, col)
                }
            }
            b'>' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::GtEq, line, col)
                } else {
                    self.one_char(TokenType::Gt, b'>', line, col)
                }
            }
            b'&' => {
                if self.peek_char() == b'&' {
                    self.two_char(TokenType::And, line, col)
                } else {
                    self.one_char(TokenType::Illegal, b'&', line, col)
                }
            }
            b'|' => {
                if self.peek_char() == b'|' {
                    self.two_char(TokenType::Or, line, col)
                } else {
                    self.one_char(TokenType::Illegal, b'|', line, col)
                }
            }
            b'+' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::PlusAssign, line, col)
                } else {
                    self.one_char(TokenType::Plus, b'+', line, col)
                }
            }
            b'-' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::MinusAssign, line, col)
                } else {
                    self.one_char(TokenType::Minus, b'-', line, col)
                }
            }
            b'*' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::AsteriskAssign, line, col)
                } else {
                    self.one_char(TokenType::Asterisk, b'*', line, col)
                }
            }
            b'/' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::SlashAssign, line, col)
                } else {
                    self.one_char(TokenType::Slash, b'/', line, col)
                }
            }
            b'%' => {
                if self.peek_char() == b'=' {
                    self.two_char(TokenType::PercentAssign, line, col)
                } else {
                    self.one_char(TokenType::Percent, b'%', line, col)
                }
            }
            b';' => self.one_char(TokenType::Semicolon, b';', line, col),
            b'(' => self.one_char(TokenType::LParen, b'(', line, col),
            b')' => self.one_char(TokenType::RParen, b')', line, col),
            b',' => self.one_char(TokenType::Comma, b',', line, col),
            b'{' => self.one_char(TokenType::LBrace, b'{', line, col),
            b'}' => self.one_char(TokenType::RBrace, b'}', line, col),
            b'[' => self.one_char(TokenType::LBracket, b'[', line, col),
            b']' => self.one_char(TokenType::RBracket, b']', line, col),
            b':' => self.one_char(TokenType::Colon, b':', line, col),
            b'.' => self.one_char(TokenType::Dot, b'.', line, col),
            0 => Token::new(TokenType::Eof, "", Span::new(line, col, 1)),
            _ => self.read_ident_or_number(line, col),
        }
    }

    /// Single-char delimiter/operator: build token, then advance one char.
    fn one_char(&mut self, ty: TokenType, ch: u8, line: u32, col: u32) -> Token {
        let tok = Token::new(ty, (ch as char).to_string(), Span::new(line, col, 1));
        self.read_char();
        tok
    }

    /// Two-char operator: literal = ch + peek, advance twice.
    fn two_char(&mut self, ty: TokenType, line: u32, col: u32) -> Token {
        let first = self.ch;
        self.read_char();
        let literal = format!("{}{}", first as char, self.ch as char);
        self.read_char();
        Token::new(ty, literal, Span::new(line, col, 2))
    }

    fn read_ident_or_number(&mut self, line: u32, col: u32) -> Token {
        if is_letter(self.ch) {
            let literal = self.read_identifier();
            let ty = lookup_keyword(&literal);
            let len = literal.len().max(1) as u32;
            return Token::new(ty, literal, Span::new(line, col, len));
        }
        if is_digit(self.ch) {
            let (literal, is_float) = self.read_number();
            let ty = if is_float { TokenType::Float } else { TokenType::Int };
            let len = literal.len().max(1) as u32;
            return Token::new(ty, literal, Span::new(line, col, len));
        }
        let ch = self.ch;
        self.read_char();
        Token::new(TokenType::Illegal, (ch as char).to_string(), Span::new(line, col, 1))
    }

    fn read_char(&mut self) {
        self.ch = if self.read_position >= self.input.len() {
            0
        } else {
            self.input[self.read_position]
        };
        self.position = self.read_position;
        self.read_position += 1;
        if self.ch == b'\n' {
            self.line += 1;
            self.col = 0;
        } else {
            self.col += 1;
        }
    }

    fn peek_char(&self) -> u8 {
        if self.read_position >= self.input.len() {
            0
        } else {
            self.input[self.read_position]
        }
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            while matches!(self.ch, b' ' | b'\t' | b'\n' | b'\r') {
                self.read_char();
            }
            if self.ch == b'/' && self.peek_char() == b'/' {
                while self.ch != b'\n' && self.ch != 0 {
                    self.read_char();
                }
                continue;
            }
            break;
        }
    }

    fn read_identifier(&mut self) -> String {
        let start = self.position;
        while is_letter(self.ch) || (self.position > start && is_digit(self.ch)) {
            self.read_char();
        }
        String::from_utf8_lossy(&self.input[start..self.position]).into_owned()
    }

    fn read_number(&mut self) -> (String, bool) {
        let start = self.position;
        while is_digit(self.ch) {
            self.read_char();
        }
        if self.ch == b'.' && is_digit(self.peek_char()) {
            self.read_char();
            while is_digit(self.ch) {
                self.read_char();
            }
            let lit = String::from_utf8_lossy(&self.input[start..self.position]).into_owned();
            return (lit, true);
        }
        let lit = String::from_utf8_lossy(&self.input[start..self.position]).into_owned();
        (lit, false)
    }

    fn read_string(&mut self) -> String {
        let mut result = Vec::new();
        self.read_char(); // skip opening quote
        while self.ch != b'"' && self.ch != 0 {
            if self.ch == b'\\' {
                self.read_char();
                match self.ch {
                    b'n' => result.push(b'\n'),
                    b't' => result.push(b'\t'),
                    b'"' => result.push(b'"'),
                    b'\\' => result.push(b'\\'),
                    other => {
                        result.push(b'\\');
                        result.push(other);
                    }
                }
            } else {
                result.push(self.ch);
            }
            self.read_char();
        }
        self.read_char(); // skip closing quote
        String::from_utf8_lossy(&result).into_owned()
    }
}

fn is_letter(ch: u8) -> bool {
    ch.is_ascii_alphabetic() || ch == b'_'
}

fn is_digit(ch: u8) -> bool {
    ch.is_ascii_digit()
}

pub fn tokenize(input: &str) -> Vec<Token> {
    let mut lexer = Lexer::new(input);
    let mut out = Vec::new();
    loop {
        let tok = lexer.next_token();
        let is_eof = tok.ty == TokenType::Eof;
        out.push(tok);
        if is_eof {
            break;
        }
    }
    out
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p fel-lexer`
Expected: PASS (6 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/fel-lexer
git commit -m "feat(lexer): byte scanner port with spans, comments, escapes"
```

---

### Task 4: fel-ast — Stmt/Expr enums with Display

**Files:**
- Create: `crates/fel-ast/src/ast.rs`
- Create: `crates/fel-ast/src/display.rs`
- Modify: `crates/fel-ast/src/lib.rs`

**Interfaces:**
- Consumes: `fel_token::Span`.
- Produces (all `#[derive(Debug, Clone, PartialEq)]`):
  - `struct Program { stmts: Vec<Stmt> }`
  - `struct Block { stmts: Vec<Stmt> }`
  - `struct MatchArm { pattern: Option<Expr>, result: Expr }`
  - `enum Stmt { Let{name,value,span}, Assign{name,value,span}, Return{value,span}, Break{span}, Continue{span}, Throw{value,span}, Import{path,span}, StructDef{name,fields,span}, InterfaceDef{name,methods,span}, MethodDef{recv_var,recv_type,name,params,body,span}, Expr{expr,span} }`
  - `enum Expr { Ident(String,Span), Int(i64,Span), Float(f64,Span), Str(String,Span), Bool(bool,Span), Null(Span), Prefix{op,right,span}, Infix{op,left,right,span}, If{cond,then,alt,span}, While{cond,body,span}, ForIn{var,iter,body,span}, Func{params,body,span}, Call{func,args,span}, Array{elements,span}, Hash{pairs,span}, Index{left,index,span}, StructLit{type_name,fields,span}, Match{subject,arms,span}, Yield{value,span}, Try{body,catch_var,handler,span} }`
  - `Display` for `Program`, `Block`, `Stmt`, `Expr` mirroring the PHP `string()` forms.

Field types: `value: Option<Expr>` for `Let` and `Return`; `value: Expr` for `Assign`/`Throw`. `Box<Expr>` for every recursive `Expr` position. `pairs: Vec<(Expr, Expr)>` for `Hash`; `fields: Vec<(String, Expr)>` for `StructLit`. `params`/`fields`/`methods` of definitions are `Vec<String>`.

- [ ] **Step 1: Write the failing Display test**

`crates/fel-ast/src/lib.rs`:

```rust
mod ast;
mod display;

pub use ast::*;

#[cfg(test)]
mod tests {
    use super::*;
    use fel_token::Span;

    fn sp() -> Span {
        Span::new(1, 1, 1)
    }

    #[test]
    fn display_let_with_infix() {
        let stmt = Stmt::Let {
            name: "x".into(),
            value: Some(Expr::Infix {
                op: "+".into(),
                left: Box::new(Expr::Int(1, sp())),
                right: Box::new(Expr::Int(2, sp())),
                span: sp(),
            }),
            span: sp(),
        };
        assert_eq!(stmt.to_string(), "let x = (1 + 2);");
    }

    #[test]
    fn display_index_and_call_and_array() {
        let call = Expr::Call {
            func: Box::new(Expr::Ident("f".into(), sp())),
            args: vec![Expr::Int(1, sp()), Expr::Int(2, sp())],
            span: sp(),
        };
        assert_eq!(call.to_string(), "f(1, 2)");

        let idx = Expr::Index {
            left: Box::new(Expr::Ident("a".into(), sp())),
            index: Box::new(Expr::Int(0, sp())),
            span: sp(),
        };
        assert_eq!(idx.to_string(), "(a[0])");

        let arr = Expr::Array {
            elements: vec![Expr::Int(1, sp()), Expr::Int(2, sp())],
            span: sp(),
        };
        assert_eq!(arr.to_string(), "[1, 2]");
    }

    #[test]
    fn display_match_with_wildcard() {
        let m = Expr::Match {
            subject: Box::new(Expr::Ident("c".into(), sp())),
            arms: vec![
                MatchArm {
                    pattern: Some(Expr::Int(1, sp())),
                    result: Expr::Str("one".into(), sp()),
                },
                MatchArm {
                    pattern: None,
                    result: Expr::Str("many".into(), sp()),
                },
            ],
            span: sp(),
        };
        assert_eq!(m.to_string(), "match (c) { 1 => one, _ => many }");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p fel-ast`
Expected: FAIL — `ast`/`display` modules missing (compile error).

- [ ] **Step 3: Implement ast.rs**

`crates/fel-ast/src/ast.rs`:

```rust
use fel_token::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: Option<Expr>, // None == `_` wildcard
    pub result: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Let { name: String, value: Option<Expr>, span: Span },
    Assign { name: String, value: Expr, span: Span },
    Return { value: Option<Expr>, span: Span },
    Break { span: Span },
    Continue { span: Span },
    Throw { value: Expr, span: Span },
    Import { path: String, span: Span },
    StructDef { name: String, fields: Vec<String>, span: Span },
    InterfaceDef { name: String, methods: Vec<String>, span: Span },
    MethodDef {
        recv_var: String,
        recv_type: String,
        name: String,
        params: Vec<String>,
        body: Block,
        span: Span,
    },
    Expr { expr: Expr, span: Span },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Ident(String, Span),
    Int(i64, Span),
    Float(f64, Span),
    Str(String, Span),
    Bool(bool, Span),
    Null(Span),
    Prefix { op: String, right: Box<Expr>, span: Span },
    Infix { op: String, left: Box<Expr>, right: Box<Expr>, span: Span },
    If { cond: Box<Expr>, then: Block, alt: Option<Block>, span: Span },
    While { cond: Box<Expr>, body: Block, span: Span },
    ForIn { var: String, iter: Box<Expr>, body: Block, span: Span },
    Func { params: Vec<String>, body: Block, span: Span },
    Call { func: Box<Expr>, args: Vec<Expr>, span: Span },
    Array { elements: Vec<Expr>, span: Span },
    Hash { pairs: Vec<(Expr, Expr)>, span: Span },
    Index { left: Box<Expr>, index: Box<Expr>, span: Span },
    StructLit { type_name: String, fields: Vec<(String, Expr)>, span: Span },
    Match { subject: Box<Expr>, arms: Vec<MatchArm>, span: Span },
    Yield { value: Box<Expr>, span: Span },
    Try { body: Block, catch_var: String, handler: Block, span: Span },
}
```

- [ ] **Step 4: Implement display.rs**

`crates/fel-ast/src/display.rs`:

```rust
use crate::ast::{Block, Expr, MatchArm, Program, Stmt};
use std::fmt;

fn join_exprs(items: &[Expr], sep: &str) -> String {
    items.iter().map(|e| e.to_string()).collect::<Vec<_>>().join(sep)
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for s in &self.stmts {
            write!(f, "{}", s)?;
        }
        Ok(())
    }
}

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for s in &self.stmts {
            write!(f, "{}", s)?;
        }
        Ok(())
    }
}

impl fmt::Display for Stmt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stmt::Let { name, value, .. } => {
                let v = value.as_ref().map(|e| e.to_string()).unwrap_or_default();
                write!(f, "let {} = {};", name, v)
            }
            Stmt::Assign { name, value, .. } => write!(f, "{} = {};", name, value),
            Stmt::Return { value, .. } => {
                let v = value.as_ref().map(|e| e.to_string()).unwrap_or_default();
                write!(f, "return {};", v)
            }
            Stmt::Break { .. } => write!(f, "break;"),
            Stmt::Continue { .. } => write!(f, "continue;"),
            Stmt::Throw { value, .. } => write!(f, "throw {};", value),
            Stmt::Import { path, .. } => write!(f, "import \"{}\"", path),
            Stmt::StructDef { name, fields, .. } => {
                write!(f, "struct {} {{ {} }}", name, fields.join(", "))
            }
            Stmt::InterfaceDef { name, methods, .. } => {
                write!(f, "interface {} {{ {} }}", name, methods.join(", "))
            }
            Stmt::MethodDef { recv_var, recv_type, name, params, body, .. } => {
                write!(
                    f,
                    "fn ({} {}) {}({}) {}",
                    recv_var,
                    recv_type,
                    name,
                    params.join(", "),
                    body
                )
            }
            Stmt::Expr { expr, .. } => write!(f, "{}", expr),
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Ident(name, _) => write!(f, "{}", name),
            Expr::Int(v, _) => write!(f, "{}", v),
            Expr::Float(v, _) => write!(f, "{}", v),
            Expr::Str(s, _) => write!(f, "{}", s),
            Expr::Bool(b, _) => write!(f, "{}", if *b { "true" } else { "false" }),
            Expr::Null(_) => write!(f, "null"),
            Expr::Prefix { op, right, .. } => write!(f, "({}{})", op, right),
            Expr::Infix { op, left, right, .. } => write!(f, "({} {} {})", left, op, right),
            Expr::If { cond, then, alt, .. } => {
                write!(f, "if{} {}", cond, then)?;
                if let Some(a) = alt {
                    write!(f, " else {}", a)?;
                }
                Ok(())
            }
            Expr::While { cond, body, .. } => write!(f, "while{} {}", cond, body),
            Expr::ForIn { var, iter, body, .. } => {
                write!(f, "for ({} in {}) {}", var, iter, body)
            }
            Expr::Func { params, body, .. } => {
                write!(f, "fn({}) {}", params.join(", "), body)
            }
            Expr::Call { func, args, .. } => write!(f, "{}({})", func, join_exprs(args, ", ")),
            Expr::Array { elements, .. } => write!(f, "[{}]", join_exprs(elements, ", ")),
            Expr::Hash { pairs, .. } => {
                let parts: Vec<String> =
                    pairs.iter().map(|(k, v)| format!("{}:{}", k, v)).collect();
                write!(f, "{{{}}}", parts.join(", "))
            }
            Expr::Index { left, index, .. } => write!(f, "({}[{}])", left, index),
            Expr::StructLit { type_name, fields, .. } => {
                let parts: Vec<String> =
                    fields.iter().map(|(n, e)| format!("{}: {}", n, e)).collect();
                write!(f, "{}{{{}}}", type_name, parts.join(", "))
            }
            Expr::Match { subject, arms, .. } => {
                let parts: Vec<String> = arms.iter().map(MatchArm::to_string).collect();
                write!(f, "match ({}) {{ {} }}", subject, parts.join(", "))
            }
            Expr::Yield { value, .. } => write!(f, "yield {}", value),
            Expr::Try { body, catch_var, handler, .. } => {
                write!(f, "try {} catch ({}) {}", body, catch_var, handler)
            }
        }
    }
}

impl MatchArm {
    fn to_string(&self) -> String {
        let p = self.pattern.as_ref().map(|e| e.to_string()).unwrap_or_else(|| "_".into());
        format!("{} => {}", p, self.result)
    }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p fel-ast`
Expected: PASS (3 tests).

- [ ] **Step 6: Commit**

```bash
git add crates/fel-ast
git commit -m "feat(ast): Stmt/Expr enums + Display mirroring PHP node string()"
```

---

### Task 5: fel-parser — TokenStream, ParseError, Precedence

**Files:**
- Create: `crates/fel-parser/src/stream.rs`
- Create: `crates/fel-parser/src/error.rs`
- Create: `crates/fel-parser/src/precedence.rs`
- Modify: `crates/fel-parser/src/lib.rs`

**Interfaces:**
- Consumes: `fel_token::{Token, TokenType}`, `fel_lexer::Lexer`.
- Produces:
  - `struct TokenStream` with `TokenStream::new(input: &str)`, `cur(&self) -> &Token`, `peek(&mut self) -> &Token`, `peek_at(&mut self, n: usize) -> &Token`, `next(&mut self)`, `cur_is(&self, TokenType) -> bool`, `peek_is(&mut self, TokenType) -> bool`.
  - `struct ParseError { message: String, line: u32, col: u32, length: u32 }` with `Display` → `"{message} (line {line})"`.
  - `fn precedence_of(t: TokenType) -> u8` and `pub const LOWEST/.../INDEX` levels.

- [ ] **Step 1: Write the failing tests**

`crates/fel-parser/src/lib.rs`:

```rust
mod error;
mod precedence;
mod stream;

pub use error::ParseError;

#[cfg(test)]
mod support_tests {
    use super::precedence::*;
    use super::stream::TokenStream;
    use fel_token::TokenType as T;

    #[test]
    fn stream_cur_peek_and_advance() {
        let mut s = TokenStream::new("let x");
        assert_eq!(s.cur().ty, T::Let);
        assert_eq!(s.peek().ty, T::Ident);
        s.next();
        assert_eq!(s.cur().ty, T::Ident);
        assert_eq!(s.peek().ty, T::Eof);
    }

    #[test]
    fn stream_peek_at_multiple() {
        // method-def detection peeks 2 and 3 ahead
        let mut s = TokenStream::new("fn (p Point)");
        assert_eq!(s.cur().ty, T::Function);
        assert_eq!(s.peek_at(1).ty, T::LParen);
        assert_eq!(s.peek_at(2).ty, T::Ident); // p
        assert_eq!(s.peek_at(3).ty, T::Ident); // Point
    }

    #[test]
    fn precedence_table() {
        assert_eq!(precedence_of(T::Or), OR);
        assert_eq!(precedence_of(T::Plus), SUM);
        assert_eq!(precedence_of(T::Asterisk), PRODUCT);
        assert_eq!(precedence_of(T::LParen), CALL);
        assert_eq!(precedence_of(T::LBrace), CALL);
        assert_eq!(precedence_of(T::LBracket), INDEX);
        assert_eq!(precedence_of(T::Dot), INDEX);
        assert_eq!(precedence_of(T::Semicolon), LOWEST);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p fel-parser`
Expected: FAIL — modules missing (compile error).

- [ ] **Step 3: Implement error.rs**

`crates/fel-parser/src/error.rs`:

```rust
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub line: u32,   // 1-based
    pub col: u32,    // 1-based
    pub length: u32, // offending token literal length, min 1
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (line {})", self.message, self.line)
    }
}
```

- [ ] **Step 4: Implement precedence.rs**

`crates/fel-parser/src/precedence.rs`:

```rust
use fel_token::TokenType;

pub const LOWEST: u8 = 1;
pub const OR: u8 = 2;
pub const AND: u8 = 3;
pub const EQUALS: u8 = 4;
pub const LESS_GREATER: u8 = 5;
pub const SUM: u8 = 6;
pub const PRODUCT: u8 = 7;
pub const PREFIX: u8 = 8;
pub const CALL: u8 = 9;
pub const INDEX: u8 = 10;

pub fn precedence_of(t: TokenType) -> u8 {
    use TokenType::*;
    match t {
        Or => OR,
        And => AND,
        Eq | NotEq => EQUALS,
        Lt | Gt | LtEq | GtEq => LESS_GREATER,
        Plus | Minus => SUM,
        Slash | Asterisk | Percent => PRODUCT,
        LParen => CALL,
        LBrace => CALL,
        LBracket => INDEX,
        Dot => INDEX,
        _ => LOWEST,
    }
}
```

- [ ] **Step 5: Implement stream.rs**

`crates/fel-parser/src/stream.rs`:

```rust
use fel_lexer::Lexer;
use fel_token::{Token, TokenType};

pub struct TokenStream {
    lexer: Lexer,
    cur: Token,
    buffer: Vec<Token>, // lookahead, index 0 == peek(1)
}

impl TokenStream {
    pub fn new(input: &str) -> Self {
        let mut lexer = Lexer::new(input);
        let cur = lexer.next_token();
        let first_peek = lexer.next_token();
        TokenStream {
            lexer,
            cur,
            buffer: vec![first_peek],
        }
    }

    pub fn cur(&self) -> &Token {
        &self.cur
    }

    pub fn peek(&mut self) -> &Token {
        self.peek_at(1)
    }

    pub fn peek_at(&mut self, n: usize) -> &Token {
        while self.buffer.len() < n {
            let t = self.lexer.next_token();
            self.buffer.push(t);
        }
        &self.buffer[n - 1]
    }

    pub fn next(&mut self) {
        // pop front of buffer into cur; refill if empty
        self.cur = self.buffer.remove(0);
        if self.buffer.is_empty() {
            let t = self.lexer.next_token();
            self.buffer.push(t);
        }
    }

    pub fn cur_is(&self, t: TokenType) -> bool {
        self.cur.ty == t
    }

    pub fn peek_is(&mut self, t: TokenType) -> bool {
        self.peek().ty == t
    }
}
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cargo test -p fel-parser support_tests`
Expected: PASS (3 tests).

- [ ] **Step 7: Commit**

```bash
git add crates/fel-parser
git commit -m "feat(parser): TokenStream + Precedence + ParseError (PHP port)"
```

---

### Task 6: fel-parser — the Pratt parser

**Files:**
- Create: `crates/fel-parser/src/parser.rs`
- Modify: `crates/fel-parser/src/lib.rs`

**Interfaces:**
- Consumes: `fel_ast::{Program, Block, Stmt, Expr, MatchArm}`, `fel_token::{Token, TokenType, Span}`, `TokenStream`, `precedence_of`, `ParseError`.
- Produces:
  - `struct Parser { stream: TokenStream, errors: Vec<ParseError> }`
  - `fn parse(input: &str) -> (Program, Vec<ParseError>)` — top-level convenience.
  - `Parser::new(input)`, `Parser::parse_program(&mut self) -> Program`, `Parser::errors(&self) -> &[ParseError]`.

Behavior is a faithful port of `src/Parser/Parser.php`. Desugarings to preserve:
- Dot access `a.b` → `Expr::Index { left: a, index: Expr::Str("b") }`.
- `else if` → `alt = Block { stmts: [Stmt::Expr(nested If)] }`.
- Compound assign `x += e` → `Stmt::Assign { name: "x", value: Expr::Infix { op: "+", left: Ident("x"), right: e } }`.
- `match` arm `_` → `MatchArm.pattern = None`.
- Optional `: Type` (and `: []Type`) annotations parsed then discarded.
- Method def detected when `fn` is followed by `(` IDENT IDENT.
- A sub-parse returning `None` bails the enclosing node to `None`; a `ParseError` is recorded.

- [ ] **Step 1: Write the failing parser tests**

Replace the contents of `crates/fel-parser/src/lib.rs` with:

```rust
mod error;
mod parser;
mod precedence;
mod stream;

pub use error::ParseError;
pub use parser::{parse, Parser};

#[cfg(test)]
mod support_tests {
    use super::precedence::*;
    use super::stream::TokenStream;
    use fel_token::TokenType as T;

    #[test]
    fn stream_cur_peek_and_advance() {
        let mut s = TokenStream::new("let x");
        assert_eq!(s.cur().ty, T::Let);
        assert_eq!(s.peek().ty, T::Ident);
        s.next();
        assert_eq!(s.cur().ty, T::Ident);
        assert_eq!(s.peek().ty, T::Eof);
    }

    #[test]
    fn stream_peek_at_multiple() {
        let mut s = TokenStream::new("fn (p Point)");
        assert_eq!(s.cur().ty, T::Function);
        assert_eq!(s.peek_at(1).ty, T::LParen);
        assert_eq!(s.peek_at(2).ty, T::Ident);
        assert_eq!(s.peek_at(3).ty, T::Ident);
    }

    #[test]
    fn precedence_table() {
        assert_eq!(precedence_of(T::Or), OR);
        assert_eq!(precedence_of(T::Plus), SUM);
        assert_eq!(precedence_of(T::Asterisk), PRODUCT);
        assert_eq!(precedence_of(T::LParen), CALL);
        assert_eq!(precedence_of(T::LBrace), CALL);
        assert_eq!(precedence_of(T::LBracket), INDEX);
        assert_eq!(precedence_of(T::Dot), INDEX);
        assert_eq!(precedence_of(T::Semicolon), LOWEST);
    }
}

#[cfg(test)]
mod parser_tests {
    use super::parse;

    fn round(src: &str) -> String {
        let (program, errors) = parse(src);
        assert!(errors.is_empty(), "unexpected parse errors: {:?}", errors);
        program.to_string()
    }

    #[test]
    fn operator_precedence() {
        assert_eq!(round("1 + 2 * 3"), "(1 + (2 * 3))");
        assert_eq!(round("(1 + 2) * 3"), "((1 + 2) * 3)");
        assert_eq!(round("a && b || c"), "((a && b) || c)");
        assert_eq!(round("-a + b"), "((-a) + b)");
    }

    #[test]
    fn let_and_compound_assign() {
        assert_eq!(round("let x = 1;"), "let x = 1;");
        assert_eq!(round("x = 2;"), "x = 2;");
        assert_eq!(round("x += 3;"), "x = (x + 3);");
        assert_eq!(round("x *= 2;"), "x = (x * 2);");
    }

    #[test]
    fn dot_access_desugars_to_index() {
        assert_eq!(round("p.x"), "(p[x])");
        assert_eq!(round("p.scale(2).y"), "((p[scale])(2)[y])");
    }

    #[test]
    fn if_else_if_chain() {
        let out = round("if (n < 0) { 1 } else if (n == 0) { 2 } else { 3 }");
        assert_eq!(out, "if(n < 0) 1 else if(n == 0) 2 else 3");
    }

    #[test]
    fn function_literal_and_call() {
        assert_eq!(round("let f = fn(a, b) { a + b };"), "let f = fn(a, b) (a + b);");
        assert_eq!(round("f(1, 2)"), "f(1, 2)");
    }

    #[test]
    fn struct_def_method_and_literal() {
        assert_eq!(round("struct Point { x, y }"), "struct Point { x, y }");
        assert_eq!(
            round("fn (p Point) dist() { p.x }"),
            "fn (p Point) dist() (p[x])"
        );
        assert_eq!(round("Point{x: 1, y: 2}"), "Point{x: 1, y: 2}");
    }

    #[test]
    fn match_with_wildcard() {
        let out = round("match (c) { 1 => \"one\", _ => \"many\" }");
        assert_eq!(out, "match (c) { 1 => one, _ => many }");
    }

    #[test]
    fn try_throw_yield() {
        assert_eq!(
            round("try { 1 } catch (e) { e }"),
            "try 1 catch (e) e"
        );
        assert_eq!(round("throw \"boom\";"), "throw boom;");
        assert_eq!(round("yield 5"), "yield 5");
    }

    #[test]
    fn type_hints_are_discarded() {
        assert_eq!(round("let f = fn(a: Int, b: Int): Int { a };"), "let f = fn(a, b) a;");
    }

    #[test]
    fn errors_are_recovered_not_panicked() {
        let (_program, errors) = parse("let = 5;");
        assert!(!errors.is_empty());
        assert!(errors[0].message.contains("expected IDENT"));
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p fel-parser`
Expected: FAIL — `parser` module missing (compile error).

- [ ] **Step 3: Implement parser.rs**

`crates/fel-parser/src/parser.rs`:

```rust
use crate::error::ParseError;
use crate::precedence::{precedence_of, LOWEST, PREFIX};
use crate::stream::TokenStream;
use fel_ast::{Block, Expr, MatchArm, Program, Stmt};
use fel_token::{Span, Token, TokenType};

pub struct Parser {
    stream: TokenStream,
    errors: Vec<ParseError>,
}

pub fn parse(input: &str) -> (Program, Vec<ParseError>) {
    let mut p = Parser::new(input);
    let program = p.parse_program();
    let errors = p.errors;
    (program, errors)
}

impl Parser {
    pub fn new(input: &str) -> Self {
        Parser {
            stream: TokenStream::new(input),
            errors: Vec::new(),
        }
    }

    pub fn errors(&self) -> &[ParseError] {
        &self.errors
    }

    pub fn parse_program(&mut self) -> Program {
        let mut stmts = Vec::new();
        while self.stream.cur().ty != TokenType::Eof {
            if let Some(stmt) = self.parse_statement() {
                stmts.push(stmt);
            }
            self.stream.next();
        }
        Program { stmts }
    }

    fn span_of(tok: &Token) -> Span {
        tok.span
    }

    fn parse_statement(&mut self) -> Option<Stmt> {
        // method def: `fn (recv Type) name(...) {...}`
        if self.stream.cur_is(TokenType::Function)
            && self.stream.peek_at(1).ty == TokenType::LParen
            && self.stream.peek_at(2).ty == TokenType::Ident
            && self.stream.peek_at(3).ty == TokenType::Ident
        {
            return self.parse_method_definition();
        }
        match self.stream.cur().ty {
            TokenType::Let => self.parse_let_statement(),
            TokenType::Return => self.parse_return_statement(),
            TokenType::Import => self.parse_import_statement(),
            TokenType::Break => Some(self.parse_break_statement()),
            TokenType::Continue => Some(self.parse_continue_statement()),
            TokenType::Throw => self.parse_throw_statement(),
            TokenType::Struct => self.parse_struct_definition(),
            TokenType::Interface => self.parse_interface_definition(),
            _ => self.parse_expression_statement_or_assign(),
        }
    }

    fn parse_let_statement(&mut self) -> Option<Stmt> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let name = self.stream.cur().literal.clone();
        self.skip_optional_type();
        if !self.expect_peek(TokenType::Assign) {
            return None;
        }
        self.stream.next();
        let value = self.parse_expression(LOWEST);
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        Some(Stmt::Let { name, value, span })
    }

    fn parse_return_statement(&mut self) -> Option<Stmt> {
        let span = Self::span_of(self.stream.cur());
        self.stream.next();
        let value = self.parse_expression(LOWEST);
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        Some(Stmt::Return { value, span })
    }

    fn parse_break_statement(&mut self) -> Stmt {
        let span = Self::span_of(self.stream.cur());
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        Stmt::Break { span }
    }

    fn parse_continue_statement(&mut self) -> Stmt {
        let span = Self::span_of(self.stream.cur());
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        Stmt::Continue { span }
    }

    fn parse_throw_statement(&mut self) -> Option<Stmt> {
        let span = Self::span_of(self.stream.cur());
        self.stream.next();
        let value = self.parse_expression(LOWEST)?;
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        Some(Stmt::Throw { value, span })
    }

    fn parse_import_statement(&mut self) -> Option<Stmt> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::Str) {
            return None;
        }
        let path = self.stream.cur().literal.clone();
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        Some(Stmt::Import { path, span })
    }

    fn parse_struct_definition(&mut self) -> Option<Stmt> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let name = self.stream.cur().literal.clone();
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let fields = self.parse_ident_list();
        if !self.expect_peek(TokenType::RBrace) {
            return None;
        }
        Some(Stmt::StructDef { name, fields, span })
    }

    fn parse_interface_definition(&mut self) -> Option<Stmt> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let name = self.stream.cur().literal.clone();
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let methods = self.parse_ident_list();
        if !self.expect_peek(TokenType::RBrace) {
            return None;
        }
        Some(Stmt::InterfaceDef { name, methods, span })
    }

    /// Comma-separated bare identifiers up to (not including) `}`.
    fn parse_ident_list(&mut self) -> Vec<String> {
        let mut names = Vec::new();
        if self.stream.peek_is(TokenType::RBrace) {
            return names;
        }
        if !self.expect_peek(TokenType::Ident) {
            return names;
        }
        names.push(self.stream.cur().literal.clone());
        self.skip_optional_type();
        while self.stream.peek_is(TokenType::Comma) {
            self.stream.next();
            self.stream.next();
            names.push(self.stream.cur().literal.clone());
            self.skip_optional_type();
        }
        names
    }

    fn parse_method_definition(&mut self) -> Option<Stmt> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::LParen) {
            return None;
        }
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let recv_var = self.stream.cur().literal.clone();
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let recv_type = self.stream.cur().literal.clone();
        if !self.expect_peek(TokenType::RParen) {
            return None;
        }
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let name = self.stream.cur().literal.clone();
        if !self.expect_peek(TokenType::LParen) {
            return None;
        }
        let params = self.parse_function_parameters();
        self.skip_optional_type();
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let body = self.parse_block_statement();
        Some(Stmt::MethodDef {
            recv_var,
            recv_type,
            name,
            params,
            body,
            span,
        })
    }

    fn parse_expression_statement_or_assign(&mut self) -> Option<Stmt> {
        if self.stream.cur().ty == TokenType::Ident && self.stream.peek_is(TokenType::Assign) {
            return self.parse_assign_statement();
        }
        if self.stream.cur().ty == TokenType::Ident {
            if let Some(op) = compound_op(self.stream.peek().ty) {
                return self.parse_compound_assign_statement(op);
            }
        }
        let span = Self::span_of(self.stream.cur());
        let expr = self.parse_expression(LOWEST)?;
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        Some(Stmt::Expr { expr, span })
    }

    fn parse_assign_statement(&mut self) -> Option<Stmt> {
        let tok = self.stream.cur().clone();
        let name = tok.literal.clone();
        self.stream.next(); // IDENT
        self.stream.next(); // =
        let value = self.parse_expression(LOWEST)?;
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        Some(Stmt::Assign { name, value, span: tok.span })
    }

    fn parse_compound_assign_statement(&mut self, op: &'static str) -> Option<Stmt> {
        let tok = self.stream.cur().clone();
        let name = tok.literal.clone();
        self.stream.next(); // IDENT
        let op_span = self.stream.cur().span;
        self.stream.next(); // op=
        let rhs = self.parse_expression(LOWEST)?;
        if self.stream.peek_is(TokenType::Semicolon) {
            self.stream.next();
        }
        let combined = Expr::Infix {
            op: op.to_string(),
            left: Box::new(Expr::Ident(name.clone(), tok.span)),
            right: Box::new(rhs),
            span: op_span,
        };
        Some(Stmt::Assign { name, value: combined, span: tok.span })
    }

    fn parse_expression(&mut self, priority: u8) -> Option<Expr> {
        let mut left = self.parse_prefix()?;
        while !self.stream.peek_is(TokenType::Semicolon) && priority < self.peek_priority() {
            let next_ty = self.stream.peek().ty;
            if !is_infix(next_ty) {
                return Some(left);
            }
            self.stream.next();
            left = self.parse_infix(next_ty, left)?;
        }
        Some(left)
    }

    fn parse_prefix(&mut self) -> Option<Expr> {
        let tok = self.stream.cur().clone();
        match tok.ty {
            TokenType::Ident => Some(Expr::Ident(tok.literal, tok.span)),
            TokenType::Int => self.parse_integer_literal(),
            TokenType::Float => self.parse_float_literal(),
            TokenType::Str => Some(Expr::Str(tok.literal, tok.span)),
            TokenType::True => Some(Expr::Bool(true, tok.span)),
            TokenType::False => Some(Expr::Bool(false, tok.span)),
            TokenType::Null => Some(Expr::Null(tok.span)),
            TokenType::Bang | TokenType::Minus => self.parse_prefix_expression(),
            TokenType::LParen => self.parse_grouped_expression(),
            TokenType::If => self.parse_if_expression(),
            TokenType::While => self.parse_while_expression(),
            TokenType::For => self.parse_for_in_expression(),
            TokenType::Function => self.parse_function_literal(),
            TokenType::LBracket => Some(self.parse_array_literal()),
            TokenType::LBrace => self.parse_hash_literal(),
            TokenType::Try => self.parse_try_expression(),
            TokenType::Match => self.parse_match_expression(),
            TokenType::Yield => self.parse_yield_expression(),
            _ => {
                self.add_error(
                    format!("no prefix parse function for {} found", tok.ty.as_str()),
                    &tok,
                );
                None
            }
        }
    }

    fn parse_infix(&mut self, ty: TokenType, left: Expr) -> Option<Expr> {
        match ty {
            TokenType::LParen => Some(self.parse_call_expression(left)),
            TokenType::LBracket => self.parse_index_expression(left),
            TokenType::Dot => self.parse_dot_access(left),
            TokenType::LBrace => self.parse_struct_literal(left),
            _ => Some(self.parse_infix_expression(left)),
        }
    }

    fn parse_integer_literal(&mut self) -> Option<Expr> {
        let tok = self.stream.cur().clone();
        match tok.literal.parse::<i64>() {
            Ok(v) => Some(Expr::Int(v, tok.span)),
            Err(_) => {
                self.add_error(format!("could not parse {} as integer", tok.literal), &tok);
                None
            }
        }
    }

    fn parse_float_literal(&mut self) -> Option<Expr> {
        let tok = self.stream.cur().clone();
        match tok.literal.parse::<f64>() {
            Ok(v) => Some(Expr::Float(v, tok.span)),
            Err(_) => {
                self.add_error(format!("could not parse {} as float", tok.literal), &tok);
                None
            }
        }
    }

    fn parse_prefix_expression(&mut self) -> Option<Expr> {
        let tok = self.stream.cur().clone();
        let op = tok.literal.clone();
        self.stream.next();
        let right = self.parse_expression(PREFIX)?;
        Some(Expr::Prefix { op, right: Box::new(right), span: tok.span })
    }

    fn parse_infix_expression(&mut self, left: Expr) -> Expr {
        let tok = self.stream.cur().clone();
        let op = tok.literal.clone();
        let priority = precedence_of(tok.ty);
        self.stream.next();
        let right = self.parse_expression(priority);
        // PHP stores possibly-null right; mirror by substituting Null on failure.
        let right = right.unwrap_or(Expr::Null(tok.span));
        Expr::Infix { op, left: Box::new(left), right: Box::new(right), span: tok.span }
    }

    fn parse_grouped_expression(&mut self) -> Option<Expr> {
        self.stream.next();
        let exp = self.parse_expression(LOWEST)?;
        if !self.expect_peek(TokenType::RParen) {
            return None;
        }
        Some(exp)
    }

    fn parse_block_statement(&mut self) -> Block {
        let mut stmts = Vec::new();
        self.stream.next();
        while !self.stream.cur_is(TokenType::RBrace) && !self.stream.cur_is(TokenType::Eof) {
            if let Some(stmt) = self.parse_statement() {
                stmts.push(stmt);
            }
            self.stream.next();
        }
        Block { stmts }
    }

    fn parse_if_expression(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::LParen) {
            return None;
        }
        self.stream.next();
        let cond = self.parse_expression(LOWEST)?;
        if !self.expect_peek(TokenType::RParen) {
            return None;
        }
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let then = self.parse_block_statement();
        let mut alt = None;
        if self.stream.peek_is(TokenType::Else) {
            self.stream.next();
            if self.stream.peek_is(TokenType::If) {
                self.stream.next();
                let nested = self.parse_if_expression()?;
                let nested_span = expr_span(&nested);
                alt = Some(Block {
                    stmts: vec![Stmt::Expr { expr: nested, span: nested_span }],
                });
            } else {
                if !self.expect_peek(TokenType::LBrace) {
                    return None;
                }
                alt = Some(self.parse_block_statement());
            }
        }
        Some(Expr::If { cond: Box::new(cond), then, alt, span })
    }

    fn parse_while_expression(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::LParen) {
            return None;
        }
        self.stream.next();
        let cond = self.parse_expression(LOWEST)?;
        if !self.expect_peek(TokenType::RParen) {
            return None;
        }
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let body = self.parse_block_statement();
        Some(Expr::While { cond: Box::new(cond), body, span })
    }

    fn parse_for_in_expression(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::LParen) {
            return None;
        }
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let var = self.stream.cur().literal.clone();
        if !self.expect_peek(TokenType::In) {
            return None;
        }
        self.stream.next();
        let iter = self.parse_expression(LOWEST)?;
        if !self.expect_peek(TokenType::RParen) {
            return None;
        }
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let body = self.parse_block_statement();
        Some(Expr::ForIn { var, iter: Box::new(iter), body, span })
    }

    fn parse_function_literal(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::LParen) {
            return None;
        }
        let params = self.parse_function_parameters();
        self.skip_optional_type();
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let body = self.parse_block_statement();
        Some(Expr::Func { params, body, span })
    }

    fn parse_function_parameters(&mut self) -> Vec<String> {
        let mut params = Vec::new();
        if self.stream.peek_is(TokenType::RParen) {
            self.stream.next();
            return params;
        }
        self.stream.next();
        params.push(self.stream.cur().literal.clone());
        self.skip_optional_type();
        while self.stream.peek_is(TokenType::Comma) {
            self.stream.next();
            self.stream.next();
            params.push(self.stream.cur().literal.clone());
            self.skip_optional_type();
        }
        if !self.expect_peek(TokenType::RParen) {
            return Vec::new();
        }
        params
    }

    /// Optional Go-style `: Type` / `: []Type` — parsed and discarded.
    fn skip_optional_type(&mut self) {
        if !self.stream.peek_is(TokenType::Colon) {
            return;
        }
        self.stream.next(); // ':'
        if self.stream.peek_is(TokenType::LBracket) {
            self.stream.next();
            self.expect_peek(TokenType::RBracket);
        }
        self.expect_peek(TokenType::Ident);
    }

    fn parse_call_expression(&mut self, func: Expr) -> Expr {
        let span = Self::span_of(self.stream.cur());
        let args = self.parse_expression_list(TokenType::RParen);
        Expr::Call { func: Box::new(func), args, span }
    }

    fn parse_array_literal(&mut self) -> Expr {
        let span = Self::span_of(self.stream.cur());
        let elements = self.parse_expression_list(TokenType::RBracket);
        Expr::Array { elements, span }
    }

    fn parse_expression_list(&mut self, end: TokenType) -> Vec<Expr> {
        let mut list = Vec::new();
        if self.stream.peek_is(end) {
            self.stream.next();
            return list;
        }
        self.stream.next();
        if let Some(e) = self.parse_expression(LOWEST) {
            list.push(e);
        }
        while self.stream.peek_is(TokenType::Comma) {
            self.stream.next();
            self.stream.next();
            if let Some(e) = self.parse_expression(LOWEST) {
                list.push(e);
            }
        }
        if !self.expect_peek(end) {
            return Vec::new();
        }
        list
    }

    fn parse_index_expression(&mut self, left: Expr) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        self.stream.next();
        let index = self.parse_expression(LOWEST)?;
        if !self.expect_peek(TokenType::RBracket) {
            return None;
        }
        Some(Expr::Index { left: Box::new(left), index: Box::new(index), span })
    }

    fn parse_hash_literal(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        let mut pairs = Vec::new();
        while !self.stream.peek_is(TokenType::RBrace) {
            self.stream.next();
            let key = self.parse_expression(LOWEST)?;
            if !self.expect_peek(TokenType::Colon) {
                return None;
            }
            self.stream.next();
            let value = self.parse_expression(LOWEST)?;
            pairs.push((key, value));
            if !self.stream.peek_is(TokenType::RBrace) && !self.expect_peek(TokenType::Comma) {
                return None;
            }
        }
        if !self.expect_peek(TokenType::RBrace) {
            return None;
        }
        Some(Expr::Hash { pairs, span })
    }

    fn parse_dot_access(&mut self, left: Expr) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let key_tok = self.stream.cur().clone();
        let key = Expr::Str(key_tok.literal, key_tok.span);
        Some(Expr::Index { left: Box::new(left), index: Box::new(key), span })
    }

    fn parse_struct_literal(&mut self, left: Expr) -> Option<Expr> {
        let type_name = match &left {
            Expr::Ident(name, _) => name.clone(),
            _ => {
                let tok = self.stream.cur().clone();
                self.add_error("struct literal requires a type name".to_string(), &tok);
                return None;
            }
        };
        let span = Self::span_of(self.stream.cur());
        let mut fields = Vec::new();
        while !self.stream.peek_is(TokenType::RBrace) {
            if !self.expect_peek(TokenType::Ident) {
                return None;
            }
            let field_name = self.stream.cur().literal.clone();
            if !self.expect_peek(TokenType::Colon) {
                return None;
            }
            self.stream.next();
            let val = self.parse_expression(LOWEST)?;
            fields.push((field_name, val));
            if !self.stream.peek_is(TokenType::RBrace) && !self.expect_peek(TokenType::Comma) {
                return None;
            }
        }
        if !self.expect_peek(TokenType::RBrace) {
            return None;
        }
        Some(Expr::StructLit { type_name, fields, span })
    }

    fn parse_match_expression(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::LParen) {
            return None;
        }
        self.stream.next();
        let subject = self.parse_expression(LOWEST)?;
        if !self.expect_peek(TokenType::RParen) {
            return None;
        }
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let mut arms = Vec::new();
        while !self.stream.peek_is(TokenType::RBrace) {
            self.stream.next();
            let pattern = if self.stream.cur_is(TokenType::Ident)
                && self.stream.cur().literal == "_"
            {
                None
            } else {
                Some(self.parse_expression(LOWEST)?)
            };
            if !self.expect_peek(TokenType::FatArrow) {
                return None;
            }
            self.stream.next();
            let result = self.parse_expression(LOWEST)?;
            arms.push(MatchArm { pattern, result });
            if !self.stream.peek_is(TokenType::RBrace) && !self.expect_peek(TokenType::Comma) {
                return None;
            }
        }
        if !self.expect_peek(TokenType::RBrace) {
            return None;
        }
        Some(Expr::Match { subject: Box::new(subject), arms, span })
    }

    fn parse_try_expression(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let body = self.parse_block_statement();
        if !self.expect_peek(TokenType::Catch) {
            return None;
        }
        if !self.expect_peek(TokenType::LParen) {
            return None;
        }
        if !self.expect_peek(TokenType::Ident) {
            return None;
        }
        let catch_var = self.stream.cur().literal.clone();
        if !self.expect_peek(TokenType::RParen) {
            return None;
        }
        if !self.expect_peek(TokenType::LBrace) {
            return None;
        }
        let handler = self.parse_block_statement();
        Some(Expr::Try { body, catch_var, handler, span })
    }

    fn parse_yield_expression(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        self.stream.next();
        let value = self.parse_expression(LOWEST)?;
        Some(Expr::Yield { value: Box::new(value), span })
    }

    fn expect_peek(&mut self, t: TokenType) -> bool {
        if self.stream.peek_is(t) {
            self.stream.next();
            true
        } else {
            let peek = self.stream.peek().clone();
            self.add_error(
                format!("expected {}, got {}", t.as_str(), peek.ty.as_str()),
                &peek,
            );
            false
        }
    }

    fn add_error(&mut self, message: String, at: &Token) {
        self.errors.push(ParseError {
            message,
            line: at.span.line,
            col: at.span.col.max(1),
            length: (at.literal.len() as u32).max(1),
        });
    }

    fn peek_priority(&mut self) -> u8 {
        precedence_of(self.stream.peek().ty)
    }
}

fn expr_span(e: &Expr) -> Span {
    match e {
        Expr::Ident(_, s)
        | Expr::Int(_, s)
        | Expr::Float(_, s)
        | Expr::Str(_, s)
        | Expr::Bool(_, s)
        | Expr::Null(s) => *s,
        Expr::Prefix { span, .. }
        | Expr::Infix { span, .. }
        | Expr::If { span, .. }
        | Expr::While { span, .. }
        | Expr::ForIn { span, .. }
        | Expr::Func { span, .. }
        | Expr::Call { span, .. }
        | Expr::Array { span, .. }
        | Expr::Hash { span, .. }
        | Expr::Index { span, .. }
        | Expr::StructLit { span, .. }
        | Expr::Match { span, .. }
        | Expr::Yield { span, .. }
        | Expr::Try { span, .. } => *span,
    }
}

fn compound_op(t: TokenType) -> Option<&'static str> {
    match t {
        TokenType::PlusAssign => Some("+"),
        TokenType::MinusAssign => Some("-"),
        TokenType::AsteriskAssign => Some("*"),
        TokenType::SlashAssign => Some("/"),
        TokenType::PercentAssign => Some("%"),
        _ => None,
    }
}

fn is_infix(t: TokenType) -> bool {
    use TokenType::*;
    matches!(
        t,
        Plus | Minus | Asterisk | Slash | Percent | Eq | NotEq | Lt | Gt | LtEq | GtEq | And
            | Or | LParen | LBracket | Dot | LBrace
    )
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p fel-parser`
Expected: PASS (support_tests + parser_tests, 13 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/fel-parser
git commit -m "feat(parser): Pratt parser port (statements, expressions, desugaring)"
```

---

### Task 7: Corpus snapshot validation

**Files:**
- Create: `crates/fel-parser/tests/corpus.rs`
- Create: `crates/fel-parser/tests/snapshots/` (generated by `insta`)

**Interfaces:**
- Consumes: `fel_parser::parse`, the `examples/*.fel` files at repo root.
- Produces: an integration test asserting every example parses with zero errors, plus a reviewed snapshot of each example's AST string form.

**Note on stdlib/yield:** `examples/15_generators_errors.fel` and `examples/11_generators.fel` use `yield`/generators — these parse fine (grammar-level), so they are included. No example is excluded.

- [ ] **Step 1: Write the corpus test**

`crates/fel-parser/tests/corpus.rs`:

```rust
use fel_parser::parse;
use std::path::PathBuf;

/// Repo root = two levels up from this crate's manifest dir.
fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
}

#[test]
fn every_example_parses_without_errors() {
    let dir = examples_dir();
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).expect("examples dir exists") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("fel") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        let (_program, errors) = parse(&src);
        assert!(
            errors.is_empty(),
            "parse errors in {:?}: {:?}",
            path.file_name().unwrap(),
            errors
        );
        checked += 1;
    }
    assert!(checked >= 14, "expected to check >=14 examples, got {}", checked);
}

#[test]
fn example_ast_snapshots() {
    let dir = examples_dir();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("fel"))
        .collect();
    entries.sort();

    for path in entries {
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let (program, errors) = parse(&src);
        assert!(errors.is_empty(), "errors in {}: {:?}", name, errors);
        insta::assert_snapshot!(format!("ast_{}", name), program.to_string());
    }
}
```

- [ ] **Step 2: Run the no-errors test**

Run: `cargo test -p fel-parser --test corpus every_example_parses_without_errors`
Expected: PASS. If any example fails, fix the parser to match PHP behavior for that construct before continuing.

- [ ] **Step 3: Generate and review snapshots**

Run: `cargo test -p fel-parser --test corpus example_ast_snapshots`
Expected: FAIL on first run (snapshots not yet accepted — `insta` writes `.snap.new` files).

Review the pending snapshots:

Run: `cargo insta review` (if `cargo-insta` installed) OR inspect each `crates/fel-parser/tests/snapshots/*.snap.new` by eye.
For each, confirm the AST string form is sensible (matches the source program's structure). Accept:

Run: `cargo insta accept` OR rename each `.snap.new` to `.snap`.

- [ ] **Step 4: Re-run to confirm snapshots are stable**

Run: `cargo test -p fel-parser --test corpus`
Expected: PASS (both tests).

- [ ] **Step 5: Commit**

```bash
git add crates/fel-parser/tests
git commit -m "test(parser): corpus parse + AST snapshot validation over examples/"
```

---

### Task 8: Workspace-wide green + plan close-out

**Files:** none (verification only).

- [ ] **Step 1: Run the whole suite**

Run: `cargo test`
Expected: PASS — all crates (`fel-token`, `fel-lexer`, `fel-ast`, `fel-parser` unit + corpus).

- [ ] **Step 2: Lint clean**

Run: `cargo clippy --all-targets -- -D warnings`
Expected: no warnings. Fix any that appear (most likely needless clones — leave faithful ones, silence with justification only if behavior-neutral).

- [ ] **Step 3: Format**

Run: `cargo fmt --all`
Then: `git diff --stat` to see formatting changes.

- [ ] **Step 4: Commit any fmt/clippy fixes**

```bash
git add -A
git commit -m "chore(rust): clippy + fmt clean for phase 1"
```

---

## Self-Review

**1. Spec coverage (Phase 1 portion of `2026-06-27-fel-rust-rewrite-design.md`):**
- Workspace layout with `fel-token/lexer/ast/parser` → Task 1. ✓ (compiler/lsp/cli are later plans, intentionally not in workspace members yet.)
- `fel-token`: Span, TokenType (full set), Token, keyword lookup → Task 2. ✓
- `fel-lexer`: byte scanner, line/col, comments, multi-char ops, escapes, INT/FLOAT split → Task 3. ✓
- `fel-ast`: Stmt/Expr enums 1:1 with PHP nodes, dot→Index (no separate Member), Display → Task 4. ✓
- `fel-parser`: Pratt parser, 10 precedence levels, error recovery (Vec<ParseError>), all desugarings → Tasks 5–6. ✓
- Validation: corpus parse + snapshots → Task 7. ✓

**2. Placeholder scan:** No TBD/TODO; every code step has complete code. ✓

**3. Type consistency:** `parse(input) -> (Program, Vec<ParseError>)` used consistently in Tasks 6–7. `TokenStream` method names (`cur/peek/peek_at/next/cur_is/peek_is`) consistent across Tasks 5–6. `Stmt`/`Expr` variant shapes defined in Task 4 match constructions in Task 6. `as_str()` strings (Task 2) match error-message expectations (Task 6 `errors_are_recovered_not_panicked` expects "expected IDENT"). ✓

**Deviations from a literal PHP port (documented, behavior-preserving):**
- `parse_infix_expression` substitutes `Expr::Null` for a failed right operand (PHP stores literal `null` in the node). On valid corpus programs this branch never triggers; it only affects malformed input where errors are already reported.
- Prefix/infix dispatch uses a `match` on `TokenType` instead of PHP's closure maps — same dispatch behavior, no functional difference.

## Follow-up Plans (not in this plan)

- **Phase LSP** — `fel-lsp` crate (tower-lsp): diagnostics, hover, completion, signature help, document symbols, go-to-definition; Zed extension repointed to `fel lsp`.
- **Phase 3** — `fel-compiler` crate (inkwell): numeric subset matching `compile_demo.fel`, then expansion. Requires LLVM toolchain + `llvm-config` on PATH (currently missing locally).
- **Removal** — delete all PHP; relocate C runtime under `crates/fel-compiler/`; rewrite README for the Rust toolchain.
