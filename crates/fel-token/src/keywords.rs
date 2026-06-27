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
