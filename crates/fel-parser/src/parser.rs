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
        Some(Stmt::InterfaceDef {
            name,
            methods,
            span,
        })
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
        Some(Stmt::Assign {
            name,
            value,
            span: tok.span,
        })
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
        Some(Stmt::Assign {
            name,
            value: combined,
            span: tok.span,
        })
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
            TokenType::Illegal if tok.literal.starts_with('"') => {
                self.add_error("unterminated string".to_string(), &tok);
                None
            }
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
            Ok(v) => Some(Expr::Int(v, tok.literal.clone(), tok.span)),
            Err(_) => {
                self.add_error(format!("could not parse {} as integer", tok.literal), &tok);
                None
            }
        }
    }

    fn parse_float_literal(&mut self) -> Option<Expr> {
        let tok = self.stream.cur().clone();
        match tok.literal.parse::<f64>() {
            Ok(v) => Some(Expr::Float(v, tok.literal.clone(), tok.span)),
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
        Some(Expr::Prefix {
            op,
            right: Box::new(right),
            span: tok.span,
        })
    }

    fn parse_infix_expression(&mut self, left: Expr) -> Expr {
        let tok = self.stream.cur().clone();
        let op = tok.literal.clone();
        let priority = precedence_of(tok.ty);
        self.stream.next();
        let right = self.parse_expression(priority);
        // DELIBERATE: PHP's InfixExpression stores a literal null node when the right operand is
        // absent (error path). We mirror that here with Expr::Null rather than propagating None.
        // Do not "fix" this to return None — it would diverge from PHP on malformed input.
        let right = right.unwrap_or(Expr::Null(tok.span));
        Expr::Infix {
            op,
            left: Box::new(left),
            right: Box::new(right),
            span: tok.span,
        }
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
                    stmts: vec![Stmt::Expr {
                        expr: nested,
                        span: nested_span,
                    }],
                });
            } else {
                if !self.expect_peek(TokenType::LBrace) {
                    return None;
                }
                alt = Some(self.parse_block_statement());
            }
        }
        Some(Expr::If {
            cond: Box::new(cond),
            then,
            alt,
            span,
        })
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
        Some(Expr::While {
            cond: Box::new(cond),
            body,
            span,
        })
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
        Some(Expr::ForIn {
            var,
            iter: Box::new(iter),
            body,
            span,
        })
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
        Expr::Call {
            func: Box::new(func),
            args,
            span,
        }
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
        Some(Expr::Index {
            left: Box::new(left),
            index: Box::new(index),
            span,
        })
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
        Some(Expr::Index {
            left: Box::new(left),
            index: Box::new(key),
            span,
        })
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
        Some(Expr::StructLit {
            type_name,
            fields,
            span,
        })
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
            let pattern =
                if self.stream.cur_is(TokenType::Ident) && self.stream.cur().literal == "_" {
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
        Some(Expr::Match {
            subject: Box::new(subject),
            arms,
            span,
        })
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
        Some(Expr::Try {
            body,
            catch_var,
            handler,
            span,
        })
    }

    fn parse_yield_expression(&mut self) -> Option<Expr> {
        let span = Self::span_of(self.stream.cur());
        self.stream.next();
        let value = self.parse_expression(LOWEST)?;
        Some(Expr::Yield {
            value: Box::new(value),
            span,
        })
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
        Plus | Minus
            | Asterisk
            | Slash
            | Percent
            | Eq
            | NotEq
            | Lt
            | Gt
            | LtEq
            | GtEq
            | And
            | Or
            | LParen
            | LBracket
            | Dot
            | LBrace
    )
}
