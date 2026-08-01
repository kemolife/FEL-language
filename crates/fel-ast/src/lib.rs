mod ast;
mod display;

pub use ast::*;

#[cfg(test)]
mod tests {
    use super::*;
    use fel_token::Span;

    fn sp() -> Span {
        Span::new(1, 1, 1)
    }

    #[test]
    fn display_let_with_infix() {
        let stmt = Stmt::Let {
            name: "x".into(),
            value: Some(Expr::Infix {
                op: "+".into(),
                left: Box::new(Expr::Int(1, "1".into(), sp())),
                right: Box::new(Expr::Int(2, "2".into(), sp())),
                span: sp(),
            }),
            span: sp(),
        };
        assert_eq!(stmt.to_string(), "let x = (1 + 2);");
    }

    #[test]
    fn display_index_and_call_and_array() {
        let call = Expr::Call {
            func: Box::new(Expr::Ident("f".into(), sp())),
            args: vec![
                Expr::Int(1, "1".into(), sp()),
                Expr::Int(2, "2".into(), sp()),
            ],
            span: sp(),
        };
        assert_eq!(call.to_string(), "f(1, 2)");

        let idx = Expr::Index {
            left: Box::new(Expr::Ident("a".into(), sp())),
            index: Box::new(Expr::Int(0, "0".into(), sp())),
            span: sp(),
        };
        assert_eq!(idx.to_string(), "(a[0])");

        let arr = Expr::Array {
            elements: vec![
                Expr::Int(1, "1".into(), sp()),
                Expr::Int(2, "2".into(), sp()),
            ],
            span: sp(),
        };
        assert_eq!(arr.to_string(), "[1, 2]");
    }

    #[test]
    fn display_match_with_wildcard() {
        let m = Expr::Match {
            subject: Box::new(Expr::Ident("c".into(), sp())),
            arms: vec![
                MatchArm {
                    pattern: Some(Expr::Int(1, "1".into(), sp())),
                    result: Expr::Str("one".into(), sp()),
                },
                MatchArm {
                    pattern: None,
                    result: Expr::Str("many".into(), sp()),
                },
            ],
            span: sp(),
        };
        assert_eq!(m.to_string(), "match (c) { 1 => one, _ => many }");
    }
}
