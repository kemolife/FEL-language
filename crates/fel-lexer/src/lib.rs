mod lexer;

pub use lexer::{tokenize, Lexer};

#[cfg(test)]
mod tests {
    use super::*;
    use fel_token::TokenType as T;

    fn types(src: &str) -> Vec<T> {
        tokenize(src).into_iter().map(|t| t.ty).collect()
    }

    #[test]
    fn single_and_multi_char_operators() {
        assert_eq!(
            types("= == => ! != < <= > >= + += - -= * *= / /= % %= && ||"),
            vec![
                T::Assign,
                T::Eq,
                T::FatArrow,
                T::Bang,
                T::NotEq,
                T::Lt,
                T::LtEq,
                T::Gt,
                T::GtEq,
                T::Plus,
                T::PlusAssign,
                T::Minus,
                T::MinusAssign,
                T::Asterisk,
                T::AsteriskAssign,
                T::Slash,
                T::SlashAssign,
                T::Percent,
                T::PercentAssign,
                T::And,
                T::Or,
                T::Eof,
            ]
        );
    }

    #[test]
    fn identifiers_keywords_numbers() {
        let toks = tokenize("let x = 12 + 3.5; foo_bar");
        let pairs: Vec<(T, String)> = toks.iter().map(|t| (t.ty, t.literal.clone())).collect();
        assert_eq!(pairs[0], (T::Let, "let".into()));
        assert_eq!(pairs[1], (T::Ident, "x".into()));
        assert_eq!(pairs[2], (T::Assign, "=".into()));
        assert_eq!(pairs[3], (T::Int, "12".into()));
        assert_eq!(pairs[4], (T::Plus, "+".into()));
        assert_eq!(pairs[5], (T::Float, "3.5".into()));
        assert_eq!(pairs[6], (T::Semicolon, ";".into()));
        assert_eq!(pairs[7], (T::Ident, "foo_bar".into()));
    }

    #[test]
    fn strings_with_escapes() {
        let toks = tokenize(r#""hi\n\t\"q\\z""#);
        assert_eq!(toks[0].ty, T::Str);
        assert_eq!(toks[0].literal, "hi\n\t\"q\\z");
    }

    #[test]
    fn unterminated_string_is_illegal() {
        for src in ["x \"ab\nc", "x \"ab\n\\\""] {
            let toks = tokenize(src);
            assert_eq!(toks[1].ty, T::Illegal, "{src}");
            assert_eq!(toks[1].literal, "\"ab");
            assert_eq!(toks[1].span.col, 3);
            assert_eq!(toks[2].ty, T::Eof);
        }
    }

    #[test]
    fn comments_are_skipped() {
        assert_eq!(types("1 // comment\n2"), vec![T::Int, T::Int, T::Eof]);
    }

    #[test]
    fn line_and_col_are_one_based() {
        // "a\n  b": 'a' at line1 col1; 'b' at line2 col3
        let toks = tokenize("a\n  b");
        assert_eq!((toks[0].span.line, toks[0].span.col), (1, 1));
        assert_eq!((toks[1].span.line, toks[1].span.col), (2, 3));
    }

    #[test]
    fn unknown_byte_is_illegal() {
        let toks = tokenize("@");
        assert_eq!(toks[0].ty, T::Illegal);
        assert_eq!(toks[0].literal, "@");
    }
}
