//! Symbol extraction from a FEL AST.
//!
//! Port of `Symbols.php`. Provides:
//! - `top_level`           — hierarchical outline symbols
//! - `declarations`        — flat name→position list for go-to-definition
//! - `member_names`        — struct fields + method names for member completion
//! - `function_signatures` — param lists for signature help
//! - `let_names`           — all `let` binding names (deduped) for completion
//!
//! Declaration positions use the enclosing statement's `span` (1-based).
//! The Rust AST does not have a separate per-identifier token for declaration
//! names, so the statement keyword span is the best available position.

use std::collections::BTreeMap;

use fel_ast::{Block, Expr, MatchArm, Program, Stmt};
use serde_json::Value;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum SymKind {
    Variable,
    Function,
    Struct,
    Field,
    Interface,
    Method,
}

#[derive(Debug, Clone)]
pub struct Sym {
    pub name: String,
    pub kind: SymKind,
    /// 1-based line (from the statement span).
    pub line: u32,
    /// 1-based column (from the statement span).
    pub col: u32,
    pub detail: String,
    pub children: Vec<Sym>,
}

/// A name with its declaration position (1-based line/col from statement span).
#[derive(Debug, Clone)]
pub struct Decl {
    pub name: String,
    pub line: u32,
    pub col: u32,
}

// ---------------------------------------------------------------------------
// top_level
// ---------------------------------------------------------------------------

/// Hierarchical top-level symbols (for documentSymbol / outline).
pub fn top_level(program: &Program) -> Vec<Sym> {
    let mut out = Vec::new();
    for stmt in &program.stmts {
        if let Some(sym) = sym_for_stmt(stmt) {
            out.push(sym);
        }
    }
    out
}

fn sym_for_stmt(stmt: &Stmt) -> Option<Sym> {
    match stmt {
        Stmt::Let { name, value, span } => {
            let is_fn = matches!(value, Some(Expr::Func { .. }));
            Some(Sym {
                name: name.clone(),
                kind: if is_fn { SymKind::Function } else { SymKind::Variable },
                line: span.line,
                col: span.col,
                detail: if is_fn { "fn".into() } else { "let".into() },
                children: Vec::new(),
            })
        }
        Stmt::StructDef { name, fields, span } => {
            let children = fields
                .iter()
                .map(|f| Sym {
                    name: f.clone(),
                    kind: SymKind::Field,
                    line: span.line,
                    col: span.col,
                    detail: String::new(),
                    children: Vec::new(),
                })
                .collect();
            Some(Sym {
                name: name.clone(),
                kind: SymKind::Struct,
                line: span.line,
                col: span.col,
                detail: "struct".into(),
                children,
            })
        }
        Stmt::InterfaceDef { name, methods, span } => {
            let children = methods
                .iter()
                .map(|m| Sym {
                    name: m.clone(),
                    kind: SymKind::Method,
                    line: span.line,
                    col: span.col,
                    detail: String::new(),
                    children: Vec::new(),
                })
                .collect();
            Some(Sym {
                name: name.clone(),
                kind: SymKind::Interface,
                line: span.line,
                col: span.col,
                detail: "interface".into(),
                children,
            })
        }
        Stmt::MethodDef {
            recv_var,
            recv_type,
            name,
            span,
            ..
        } => Some(Sym {
            name: name.clone(),
            kind: SymKind::Method,
            line: span.line,
            col: span.col,
            detail: format!("({} {})", recv_var, recv_type),
            children: Vec::new(),
        }),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// declarations
// ---------------------------------------------------------------------------

/// Flat declaration list for go-to-definition. Includes let, struct, interface,
/// method names, and function/method parameters. Walks nested blocks too.
pub fn declarations(program: &Program) -> Vec<Decl> {
    let mut out = Vec::new();
    for stmt in &program.stmts {
        collect_decls_in_stmt(stmt, &mut out);
    }
    out
}

fn collect_decls_in_stmt(stmt: &Stmt, out: &mut Vec<Decl>) {
    match stmt {
        Stmt::Let { name, value, span } => {
            out.push(Decl { name: name.clone(), line: span.line, col: span.col });
            if let Some(expr) = value {
                collect_decls_in_expr(expr, out);
            }
        }
        Stmt::StructDef { name, span, .. } => {
            out.push(Decl { name: name.clone(), line: span.line, col: span.col });
        }
        Stmt::InterfaceDef { name, span, .. } => {
            out.push(Decl { name: name.clone(), line: span.line, col: span.col });
        }
        Stmt::MethodDef { name, params, body, span, .. } => {
            out.push(Decl { name: name.clone(), line: span.line, col: span.col });
            for p in params {
                out.push(Decl { name: p.clone(), line: span.line, col: span.col });
            }
            collect_decls_in_block(body, out);
        }
        Stmt::Assign { value, .. } => collect_decls_in_expr(value, out),
        Stmt::Return { value, .. } => {
            if let Some(e) = value {
                collect_decls_in_expr(e, out);
            }
        }
        Stmt::Throw { value, .. } => collect_decls_in_expr(value, out),
        Stmt::Expr { expr, .. } => collect_decls_in_expr(expr, out),
        Stmt::Import { .. } | Stmt::Break { .. } | Stmt::Continue { .. } => {}
    }
}

fn collect_decls_in_block(block: &Block, out: &mut Vec<Decl>) {
    for stmt in &block.stmts {
        collect_decls_in_stmt(stmt, out);
    }
}

fn collect_decls_in_match_arm(arm: &MatchArm, out: &mut Vec<Decl>) {
    if let Some(pat) = &arm.pattern {
        collect_decls_in_expr(pat, out);
    }
    collect_decls_in_expr(&arm.result, out);
}

fn collect_decls_in_expr(expr: &Expr, out: &mut Vec<Decl>) {
    match expr {
        Expr::Func { params, body, span } => {
            for p in params {
                out.push(Decl { name: p.clone(), line: span.line, col: span.col });
            }
            collect_decls_in_block(body, out);
        }
        Expr::Ident(..)
        | Expr::Int(..)
        | Expr::Float(..)
        | Expr::Str(..)
        | Expr::Bool(..)
        | Expr::Null(..) => {}
        Expr::Prefix { right, .. } => collect_decls_in_expr(right, out),
        Expr::Infix { left, right, .. } => {
            collect_decls_in_expr(left, out);
            collect_decls_in_expr(right, out);
        }
        Expr::If { cond, then, alt, .. } => {
            collect_decls_in_expr(cond, out);
            collect_decls_in_block(then, out);
            if let Some(b) = alt {
                collect_decls_in_block(b, out);
            }
        }
        Expr::While { cond, body, .. } => {
            collect_decls_in_expr(cond, out);
            collect_decls_in_block(body, out);
        }
        Expr::ForIn { iter, body, .. } => {
            collect_decls_in_expr(iter, out);
            collect_decls_in_block(body, out);
        }
        Expr::Call { func, args, .. } => {
            collect_decls_in_expr(func, out);
            for a in args {
                collect_decls_in_expr(a, out);
            }
        }
        Expr::Array { elements, .. } => {
            for e in elements {
                collect_decls_in_expr(e, out);
            }
        }
        Expr::Hash { pairs, .. } => {
            for (k, v) in pairs {
                collect_decls_in_expr(k, out);
                collect_decls_in_expr(v, out);
            }
        }
        Expr::Index { left, index, .. } => {
            collect_decls_in_expr(left, out);
            collect_decls_in_expr(index, out);
        }
        Expr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_decls_in_expr(v, out);
            }
        }
        Expr::Match { subject, arms, .. } => {
            collect_decls_in_expr(subject, out);
            for arm in arms {
                collect_decls_in_match_arm(arm, out);
            }
        }
        Expr::Yield { value, .. } => collect_decls_in_expr(value, out),
        Expr::Try { body, handler, .. } => {
            collect_decls_in_block(body, out);
            collect_decls_in_block(handler, out);
        }
    }
}

// ---------------------------------------------------------------------------
// member_names
// ---------------------------------------------------------------------------

/// Struct fields `{label, kind:5}` and method names `{label, kind:2}` (deduped,
/// insertion order preserved).
pub fn member_names(program: &Program) -> Vec<Value> {
    // Use Vec + linear search to preserve insertion order without extra deps.
    let mut fields: Vec<String> = Vec::new();
    let mut methods: Vec<String> = Vec::new();

    for stmt in &program.stmts {
        match stmt {
            Stmt::StructDef { fields: fs, .. } => {
                for f in fs {
                    if !fields.contains(f) {
                        fields.push(f.clone());
                    }
                }
            }
            Stmt::InterfaceDef { methods: ms, .. } => {
                for m in ms {
                    if !methods.contains(m) {
                        methods.push(m.clone());
                    }
                }
            }
            Stmt::MethodDef { name, .. } => {
                if !methods.contains(name) {
                    methods.push(name.clone());
                }
            }
            _ => {}
        }
    }

    let mut out = Vec::new();
    for f in &fields {
        out.push(serde_json::json!({ "label": f, "kind": 5 }));
    }
    for m in &methods {
        out.push(serde_json::json!({ "label": m, "kind": 2 }));
    }
    out
}

// ---------------------------------------------------------------------------
// function_signatures
// ---------------------------------------------------------------------------

/// Map of function name → ordered param names.
/// Covers top-level `let name = fn(...)` bindings and method definitions.
pub fn function_signatures(program: &Program) -> BTreeMap<String, Vec<String>> {
    let mut sigs = BTreeMap::new();
    for stmt in &program.stmts {
        match stmt {
            Stmt::Let { name, value: Some(Expr::Func { params, .. }), .. } => {
                sigs.insert(name.clone(), params.clone());
            }
            Stmt::MethodDef { name, params, .. } => {
                sigs.insert(name.clone(), params.clone());
            }
            _ => {}
        }
    }
    sigs
}

// ---------------------------------------------------------------------------
// let_names
// ---------------------------------------------------------------------------

/// All `Stmt::Let` names found anywhere in the AST (deduped, insertion order).
pub fn let_names(program: &Program) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for stmt in &program.stmts {
        collect_let_names_in_stmt(stmt, &mut seen);
    }
    seen
}

fn insert_unique(seen: &mut Vec<String>, name: &str) {
    let s = name.to_string();
    if !seen.contains(&s) {
        seen.push(s);
    }
}

fn collect_let_names_in_stmt(stmt: &Stmt, seen: &mut Vec<String>) {
    match stmt {
        Stmt::Let { name, value, .. } => {
            insert_unique(seen, name);
            if let Some(expr) = value {
                collect_let_names_in_expr(expr, seen);
            }
        }
        Stmt::Assign { value, .. } => collect_let_names_in_expr(value, seen),
        Stmt::Return { value, .. } => {
            if let Some(e) = value {
                collect_let_names_in_expr(e, seen);
            }
        }
        Stmt::Throw { value, .. } => collect_let_names_in_expr(value, seen),
        Stmt::MethodDef { body, .. } => collect_let_names_in_block(body, seen),
        Stmt::Expr { expr, .. } => collect_let_names_in_expr(expr, seen),
        _ => {}
    }
}

fn collect_let_names_in_block(block: &Block, seen: &mut Vec<String>) {
    for stmt in &block.stmts {
        collect_let_names_in_stmt(stmt, seen);
    }
}

fn collect_let_names_in_expr(expr: &Expr, seen: &mut Vec<String>) {
    match expr {
        Expr::Func { body, .. } => collect_let_names_in_block(body, seen),
        Expr::If { cond, then, alt, .. } => {
            collect_let_names_in_expr(cond, seen);
            collect_let_names_in_block(then, seen);
            if let Some(b) = alt {
                collect_let_names_in_block(b, seen);
            }
        }
        Expr::While { cond, body, .. } => {
            collect_let_names_in_expr(cond, seen);
            collect_let_names_in_block(body, seen);
        }
        Expr::ForIn { iter, body, .. } => {
            collect_let_names_in_expr(iter, seen);
            collect_let_names_in_block(body, seen);
        }
        Expr::Call { func, args, .. } => {
            collect_let_names_in_expr(func, seen);
            for a in args {
                collect_let_names_in_expr(a, seen);
            }
        }
        Expr::Infix { left, right, .. } => {
            collect_let_names_in_expr(left, seen);
            collect_let_names_in_expr(right, seen);
        }
        Expr::Prefix { right, .. } => collect_let_names_in_expr(right, seen),
        Expr::Array { elements, .. } => {
            for e in elements {
                collect_let_names_in_expr(e, seen);
            }
        }
        Expr::Hash { pairs, .. } => {
            for (k, v) in pairs {
                collect_let_names_in_expr(k, seen);
                collect_let_names_in_expr(v, seen);
            }
        }
        Expr::Index { left, index, .. } => {
            collect_let_names_in_expr(left, seen);
            collect_let_names_in_expr(index, seen);
        }
        Expr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_let_names_in_expr(v, seen);
            }
        }
        Expr::Match { subject, arms, .. } => {
            collect_let_names_in_expr(subject, seen);
            for arm in arms {
                if let Some(p) = &arm.pattern {
                    collect_let_names_in_expr(p, seen);
                }
                collect_let_names_in_expr(&arm.result, seen);
            }
        }
        Expr::Yield { value, .. } => collect_let_names_in_expr(value, seen),
        Expr::Try { body, handler, .. } => {
            collect_let_names_in_block(body, seen);
            collect_let_names_in_block(handler, seen);
        }
        Expr::Ident(..)
        | Expr::Int(..)
        | Expr::Float(..)
        | Expr::Str(..)
        | Expr::Bool(..)
        | Expr::Null(..) => {}
    }
}
