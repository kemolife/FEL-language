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
        assert_eq!(
            round("let f = fn(a, b) { a + b };"),
            "let f = fn(a, b) (a + b);"
        );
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
        assert_eq!(round("try { 1 } catch (e) { e }"), "try 1 catch (e) e");
        assert_eq!(round("throw \"boom\";"), "throw boom;");
        assert_eq!(round("yield 5"), "yield 5");
    }

    #[test]
    fn type_hints_are_discarded() {
        assert_eq!(
            round("let f = fn(a: Int, b: Int): Int { a };"),
            "let f = fn(a, b) a;"
        );
    }

    #[test]
    fn errors_are_recovered_not_panicked() {
        let (_program, errors) = parse("let = 5;");
        assert!(!errors.is_empty());
        assert!(errors[0].message.contains("expected IDENT"));
    }
}
