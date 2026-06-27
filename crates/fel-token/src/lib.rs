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
