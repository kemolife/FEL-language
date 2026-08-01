//! AST locator: given a 0-based (line, char) position, find the identifier
//! token that covers that position.
//!
//! Port of `AstLocator.php`. The PHP used reflection to walk the tree; here
//! we use an explicit match-based walk over every Stmt/Expr variant.
//!
//! Span in the AST is 1-based (line, col). We convert to 0-based:
//!   line0 = span.line - 1
//!   col0  = max(0, span.col - 1)
//! A name covers (q_line, q_ch) when:
//!   q_line == line0  &&  col0 <= q_ch <= col0 + name.len()

use fel_ast::{Block, Expr, MatchArm, Program, Stmt};
use fel_token::Span;

/// Return the name of the `Expr::Ident` whose span covers 0-based `(line, ch)`,
/// or `None` if no identifier is found at that position.
pub fn identifier_at(program: &Program, line: u32, ch: u32) -> Option<String> {
    let mut idents: Vec<(String, Span)> = Vec::new();
    for stmt in &program.stmts {
        collect_in_stmt(stmt, &mut idents);
    }
    for (name, span) in idents {
        let line0 = span.line.saturating_sub(1);
        let col0 = span.col.saturating_sub(1);
        let len = name.len() as u32;
        if line == line0 && ch >= col0 && ch <= col0 + len {
            return Some(name);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Collectors
// ---------------------------------------------------------------------------

fn collect_in_stmt(stmt: &Stmt, out: &mut Vec<(String, Span)>) {
    match stmt {
        Stmt::Let { value, .. } => {
            if let Some(expr) = value {
                collect_in_expr(expr, out);
            }
        }
        // Known limitation: `Stmt::Assign.name` is a bare String with no span, so the
        // assignment LHS cannot be located. Similarly, declaration names in Let/MethodDef/
        // StructDef/InterfaceDef carry no per-identifier span — only `Expr::Ident` is
        // locatable. This is a structural constraint of the Rust AST.
        Stmt::Assign { value, .. } => {
            collect_in_expr(value, out);
        }
        Stmt::Return { value, .. } => {
            if let Some(expr) = value {
                collect_in_expr(expr, out);
            }
        }
        Stmt::Throw { value, .. } => {
            collect_in_expr(value, out);
        }
        Stmt::StructDef { .. } | Stmt::InterfaceDef { .. } | Stmt::Import { .. } => {}
        Stmt::MethodDef { body, .. } => {
            collect_in_block(body, out);
        }
        Stmt::Expr { expr, .. } => {
            collect_in_expr(expr, out);
        }
        Stmt::Break { .. } | Stmt::Continue { .. } => {}
    }
}

fn collect_in_block(block: &Block, out: &mut Vec<(String, Span)>) {
    for stmt in &block.stmts {
        collect_in_stmt(stmt, out);
    }
}

fn collect_in_match_arm(arm: &MatchArm, out: &mut Vec<(String, Span)>) {
    if let Some(pat) = &arm.pattern {
        collect_in_expr(pat, out);
    }
    collect_in_expr(&arm.result, out);
}

fn collect_in_expr(expr: &Expr, out: &mut Vec<(String, Span)>) {
    match expr {
        Expr::Ident(name, span) => {
            out.push((name.clone(), *span));
        }
        Expr::Int(..) | Expr::Float(..) | Expr::Str(..) | Expr::Bool(..) | Expr::Null(..) => {}
        Expr::Prefix { right, .. } => {
            collect_in_expr(right, out);
        }
        Expr::Infix { left, right, .. } => {
            collect_in_expr(left, out);
            collect_in_expr(right, out);
        }
        Expr::If {
            cond, then, alt, ..
        } => {
            collect_in_expr(cond, out);
            collect_in_block(then, out);
            if let Some(b) = alt {
                collect_in_block(b, out);
            }
        }
        Expr::While { cond, body, .. } => {
            collect_in_expr(cond, out);
            collect_in_block(body, out);
        }
        Expr::ForIn { iter, body, .. } => {
            collect_in_expr(iter, out);
            collect_in_block(body, out);
        }
        Expr::Func { body, .. } => {
            collect_in_block(body, out);
        }
        Expr::Call { func, args, .. } => {
            collect_in_expr(func, out);
            for arg in args {
                collect_in_expr(arg, out);
            }
        }
        Expr::Array { elements, .. } => {
            for e in elements {
                collect_in_expr(e, out);
            }
        }
        Expr::Hash { pairs, .. } => {
            for (k, v) in pairs {
                collect_in_expr(k, out);
                collect_in_expr(v, out);
            }
        }
        Expr::Index { left, index, .. } => {
            collect_in_expr(left, out);
            collect_in_expr(index, out);
        }
        Expr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_in_expr(v, out);
            }
        }
        Expr::Match { subject, arms, .. } => {
            collect_in_expr(subject, out);
            for arm in arms {
                collect_in_match_arm(arm, out);
            }
        }
        Expr::Yield { value, .. } => {
            collect_in_expr(value, out);
        }
        Expr::Try { body, handler, .. } => {
            collect_in_block(body, out);
            collect_in_block(handler, out);
        }
    }
}
