use crate::ast::{Block, Expr, MatchArm, Program, Stmt};
use std::fmt;

fn join_exprs(items: &[Expr], sep: &str) -> String {
    items
        .iter()
        .map(|e| e.to_string())
        .collect::<Vec<_>>()
        .join(sep)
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
            Stmt::MethodDef {
                recv_var,
                recv_type,
                name,
                params,
                body,
                ..
            } => {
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
            Expr::Int(_, lit, _) => write!(f, "{}", lit),
            Expr::Float(_, lit, _) => write!(f, "{}", lit),
            Expr::Str(s, _) => write!(f, "{}", s),
            Expr::Bool(b, _) => write!(f, "{}", if *b { "true" } else { "false" }),
            Expr::Null(_) => write!(f, "null"),
            Expr::Prefix { op, right, .. } => write!(f, "({}{})", op, right),
            Expr::Infix {
                op, left, right, ..
            } => write!(f, "({} {} {})", left, op, right),
            Expr::If {
                cond, then, alt, ..
            } => {
                write!(f, "if{} {}", cond, then)?;
                if let Some(a) = alt {
                    write!(f, " else {}", a)?;
                }
                Ok(())
            }
            Expr::While { cond, body, .. } => write!(f, "while{} {}", cond, body),
            Expr::ForIn {
                var, iter, body, ..
            } => {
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
            Expr::StructLit {
                type_name, fields, ..
            } => {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|(n, e)| format!("{}: {}", n, e))
                    .collect();
                write!(f, "{}{{{}}}", type_name, parts.join(", "))
            }
            Expr::Match { subject, arms, .. } => {
                let parts: Vec<String> = arms.iter().map(|arm| arm.to_string()).collect();
                write!(f, "match ({}) {{ {} }}", subject, parts.join(", "))
            }
            Expr::Yield { value, .. } => write!(f, "yield {}", value),
            Expr::Try {
                body,
                catch_var,
                handler,
                ..
            } => {
                write!(f, "try {} catch ({}) {}", body, catch_var, handler)
            }
        }
    }
}

impl fmt::Display for MatchArm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let p = self
            .pattern
            .as_ref()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "_".into());
        write!(f, "{} => {}", p, self.result)
    }
}
