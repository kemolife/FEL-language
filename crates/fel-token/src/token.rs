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
