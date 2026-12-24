//! Type checking of the FEL expressions allowed in examples and invariants.

use crate::signature::{At, Param, Scalar, Signature, Ty};
use fel_ast::{Expr, Stmt};
use fel_token::Span;

/// A checked expression. Conversions from `Int` to `Float` are explicit.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    List(Scalar, Vec<Node>),
    Var(String, Ty),
    ToFloat(Box<Node>),
    Len(Box<Node>),
    /// A call to the function that the spec describes.
    Call(Vec<Node>),
    Not(Box<Node>),
    Neg(Scalar, Box<Node>),
    /// `operands` is the type of both sides.
    Bin {
        op: String,
        operands: Ty,
        left: Box<Node>,
        right: Box<Node>,
    },
}

impl Node {
    pub(crate) fn ty(&self, sig: &Signature) -> Ty {
        match self {
            Node::Int(_) | Node::Len(_) => Ty::INT,
            Node::Float(_) | Node::ToFloat(_) => Ty::FLOAT,
            Node::Bool(_) | Node::Not(_) => Ty::BOOL,
            Node::Str(_) => Ty::STR,
            Node::List(item, _) => Ty::List(*item),
            Node::Var(_, ty) => *ty,
            Node::Call(_) => sig.ret,
            Node::Neg(s, _) => Ty::Scalar(*s),
            Node::Bin { op, operands, .. } => match op.as_str() {
                "+" | "-" | "*" | "/" | "%" => *operands,
                _ => Ty::BOOL,
            },
        }
    }
}

struct Checker<'a> {
    text: &'a str,
    sig: &'a Signature,
    vars: &'a [Param],
    calls: usize,
}

/// Parses and checks one expression. Error offsets are bytes into `text`.
pub(crate) fn check(text: &str, sig: &Signature, vars: &[Param]) -> At<Node> {
    if let Some(at) = unterminated_string(text) {
        return Err((at, "this string is never closed".into()));
    }
    let (program, errors) = fel_parser::parse(text);
    if let Some(e) = errors.first() {
        let at = (e.col as usize)
            .saturating_sub(1)
            .min(text.trim_end().len());
        return Err((at, e.message.clone()));
    }
    let expr = match program.stmts.as_slice() {
        [Stmt::Expr { expr, .. }] => expr,
        [] => return Err((0, "expected an expression".into())),
        [Stmt::Expr { .. }, extra, ..] => {
            return Err((offset(stmt_span(extra)), "expected one expression".into()))
        }
        [other, ..] => {
            return Err((
                offset(stmt_span(other)),
                "statements are not allowed here".into(),
            ))
        }
    };
    let mut c = Checker {
        text,
        sig,
        vars,
        calls: 0,
    };
    let (node, ty) = c.infer(expr, None)?;
    if ty != Ty::BOOL {
        return Err((0, format!("expected a Bool expression, found {ty}")));
    }
    if c.calls == 0 {
        return Err((0, format!("this never calls `{}`", sig.name)));
    }
    Ok(node)
}

/// The FEL lexer accepts a string that runs to the end of input. A spec should not.
fn unterminated_string(text: &str) -> Option<usize> {
    let mut open = None;
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match (c, open) {
            ('"', None) => open = Some(i),
            ('"', Some(_)) => open = None,
            ('\\', Some(_)) => {
                chars.next();
            }
            _ => {}
        }
    }
    open
}

fn offset(span: Span) -> usize {
    (span.col as usize).saturating_sub(1)
}

impl Checker<'_> {
    fn infer(&mut self, e: &Expr, want: Option<Ty>) -> At<(Node, Ty)> {
        match e {
            Expr::Int(v, ..) => Ok((Node::Int(*v), Ty::INT)),
            Expr::Float(v, ..) => Ok((Node::Float(*v), Ty::FLOAT)),
            Expr::Bool(v, _) => Ok((Node::Bool(*v), Ty::BOOL)),
            Expr::Str(v, _) => Ok((Node::Str(v.clone()), Ty::STR)),
            Expr::Ident(name, span) => match self.vars.iter().find(|p| p.name == *name) {
                Some(p) => Ok((Node::Var(name.clone(), p.ty), p.ty)),
                None => Err((offset(*span), format!("unknown name `{name}`"))),
            },
            Expr::Array { elements, span } => self.list(elements, *span, want),
            Expr::Call { func, args, span } => self.call(func, args, *span),
            Expr::Prefix { op, right, span } => {
                let (node, ty) = self.infer(right, None)?;
                match (op.as_str(), ty) {
                    ("!", Ty::BOOL) => Ok((Node::Not(Box::new(node)), ty)),
                    ("-", Ty::Scalar(s @ (Scalar::Int | Scalar::Float))) => {
                        Ok((Node::Neg(s, Box::new(node)), ty))
                    }
                    _ => Err((offset(*span), format!("`{op}` does not work on {ty}"))),
                }
            }
            Expr::Infix {
                op,
                left,
                right,
                span,
            } => self.infix(op, left, right, *span),
            other => Err((
                offset(other_span(other)),
                "this kind of expression is not allowed in a spec".into(),
            )),
        }
    }

    fn list(&mut self, elements: &[Expr], span: Span, want: Option<Ty>) -> At<(Node, Ty)> {
        let wanted = match want {
            Some(Ty::List(s)) => Some(s),
            _ => None,
        };
        let mut items = Vec::new();
        for e in elements {
            match self.infer(e, None)? {
                (node, Ty::Scalar(s)) => items.push((node, s, e)),
                (_, Ty::List(_)) => {
                    return Err((self.start(e), "lists cannot be nested".into()));
                }
            }
        }
        let item = if items.iter().any(|(_, s, _)| *s == Scalar::Float)
            && items
                .iter()
                .all(|(_, s, _)| matches!(s, Scalar::Int | Scalar::Float))
        {
            Scalar::Float
        } else {
            match (items.first(), wanted) {
                (Some((_, Scalar::Int, _)), Some(Scalar::Float)) => Scalar::Float,
                (Some((_, s, _)), _) => *s,
                (None, Some(s)) => s,
                (None, None) => {
                    return Err((
                        offset(span),
                        "cannot tell the type of this empty list".into(),
                    ))
                }
            }
        };
        let mut nodes = Vec::new();
        for (node, s, e) in items {
            nodes.push(self.coerce(node, Ty::Scalar(s), Ty::Scalar(item), e)?);
        }
        Ok((Node::List(item, nodes), Ty::List(item)))
    }

    fn call(&mut self, func: &Expr, args: &[Expr], span: Span) -> At<(Node, Ty)> {
        let Expr::Ident(name, at) = func else {
            return Err((offset(span), "only named functions can be called".into()));
        };
        if name == "len" {
            let [arg] = args else {
                return Err((
                    offset(*at),
                    format!("`len` takes 1 argument, found {}", args.len()),
                ));
            };
            return match self.infer(arg, None)? {
                (node, Ty::STR | Ty::List(_)) => Ok((Node::Len(Box::new(node)), Ty::INT)),
                (_, ty) => Err((self.start(arg), format!("`len` does not work on {ty}"))),
            };
        }
        if *name != self.sig.name {
            return Err((
                offset(*at),
                format!(
                    "unknown function `{name}`; only `{}` and `len` can be called",
                    self.sig.name
                ),
            ));
        }
        let sig = self.sig;
        if args.len() != sig.params.len() {
            return Err((
                offset(*at),
                format!(
                    "`{name}` takes {} argument(s), found {}",
                    sig.params.len(),
                    args.len()
                ),
            ));
        }
        self.calls += 1;
        let mut nodes = Vec::new();
        for (arg, param) in args.iter().zip(&sig.params) {
            let (node, ty) = self.infer(arg, Some(param.ty))?;
            nodes.push(self.coerce(node, ty, param.ty, arg)?);
        }
        Ok((Node::Call(nodes), sig.ret))
    }

    fn infix(&mut self, op: &str, left: &Expr, right: &Expr, span: Span) -> At<(Node, Ty)> {
        // An empty list takes its type from the other side.
        let empty = |e: &Expr| matches!(e, Expr::Array { elements, .. } if elements.is_empty());
        let ((l, lt), (r, rt)) = if empty(left) {
            let r = self.infer(right, None)?;
            (self.infer(left, Some(r.1))?, r)
        } else {
            let l = self.infer(left, None)?;
            let r = self.infer(right, Some(l.1))?;
            (l, r)
        };
        // Only a list literal can change its item type, so try the literal side too.
        let operands = match (lt, rt) {
            (Ty::INT, Ty::FLOAT) | (Ty::FLOAT, Ty::INT) => Ty::FLOAT,
            (Ty::List(Scalar::Int), Ty::List(Scalar::Float)) if matches!(l, Node::List(..)) => rt,
            _ => lt,
        };
        let l = self.coerce(l, lt, operands, left)?;
        let r = self.coerce(r, rt, operands, right)?;
        let numeric = operands == Ty::INT || operands == Ty::FLOAT;
        let result = match op {
            "==" | "!=" => Ty::BOOL,
            "<" | "<=" | ">" | ">=" if numeric => Ty::BOOL,
            "&&" | "||" if operands == Ty::BOOL => Ty::BOOL,
            "+" | "-" | "*" | "/" | "%" if numeric => operands,
            "+" if operands == Ty::STR => Ty::STR,
            _ => return Err((offset(span), format!("`{op}` does not work on {operands}"))),
        };
        let node = Node::Bin {
            op: op.to_string(),
            operands,
            left: Box::new(l),
            right: Box::new(r),
        };
        Ok((node, result))
    }

    fn coerce(&self, node: Node, from: Ty, to: Ty, at: &Expr) -> At<Node> {
        if from == to {
            return Ok(node);
        }
        match (from, to, node) {
            (Ty::INT, Ty::FLOAT, node) => Ok(Node::ToFloat(Box::new(node))),
            (Ty::List(Scalar::Int), Ty::List(Scalar::Float), Node::List(_, items)) => {
                let items = items
                    .into_iter()
                    .map(|n| Node::ToFloat(Box::new(n)))
                    .collect();
                Ok(Node::List(Scalar::Float, items))
            }
            _ => Err((self.start(at), format!("expected {to}, found {from}"))),
        }
    }

    /// Where an expression begins. The span of an infix or call is its operator.
    fn start(&self, e: &Expr) -> usize {
        let at = match e {
            Expr::Infix { left, .. } => return self.start(left),
            Expr::Call { func, .. } => return self.start(func),
            other => offset(other_span(other)),
        };
        at.min(self.text.len())
    }
}

fn other_span(e: &Expr) -> Span {
    match e {
        Expr::Ident(_, s)
        | Expr::Int(_, _, s)
        | Expr::Float(_, _, s)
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

fn stmt_span(s: &Stmt) -> Span {
    match s {
        Stmt::Let { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::Break { span }
        | Stmt::Continue { span }
        | Stmt::Throw { span, .. }
        | Stmt::Import { span, .. }
        | Stmt::StructDef { span, .. }
        | Stmt::InterfaceDef { span, .. }
        | Stmt::MethodDef { span, .. }
        | Stmt::Expr { span, .. } => *span,
    }
}
