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
