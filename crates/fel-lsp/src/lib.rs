pub mod diagnostics;
pub mod document;
pub mod jsonrpc;
pub mod position;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn jsonrpc_roundtrip() {
        let v = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"x"});
        let framed = jsonrpc::encode(&v);
        assert!(framed.starts_with("Content-Length: "));
        let mut cur = Cursor::new(framed.into_bytes());
        let got = jsonrpc::read_message(&mut cur).unwrap();
        assert_eq!(got["method"], "x");
        assert_eq!(got["id"], 1);
    }

    #[test]
    fn jsonrpc_eof_returns_none() {
        let mut cur = Cursor::new(Vec::new());
        assert!(jsonrpc::read_message(&mut cur).is_none());
    }

    #[test]
    fn position_offset_conversions() {
        let t = "ab\ncd\nef";
        assert_eq!(position::offset_to_line_char(t, 0), (0, 0));
        assert_eq!(position::offset_to_line_char(t, 4), (1, 1)); // 'd'
        assert_eq!(position::line_char_to_offset(t, 1, 1), 4);
        assert_eq!(position::from_lexer(3, 5), (2, 4));
        assert_eq!(position::from_lexer(1, 0), (0, 0));
    }

    #[test]
    fn diagnostics_reports_parse_error() {
        let d = diagnostics::analyze("let = 5;");
        assert!(!d.is_empty());
        assert_eq!(d[0]["severity"], 1);
        assert_eq!(d[0]["source"], "fel");
        assert!(d[0]["message"].as_str().unwrap().contains("expected IDENT"));
    }

    #[test]
    fn diagnostics_clean_source_is_empty() {
        assert!(diagnostics::analyze("let x = 1;").is_empty());
    }

    #[test]
    fn document_store_keeps_last_good() {
        let mut s = document::DocumentStore::new();
        s.open("u", "let x = 1;".into());
        assert!(s.ast("u").is_some());
        s.update("u", "let = ;".into()); // bad parse
        assert!(s.last_good_ast("u").is_some()); // still the good one
        s.close("u");
        assert!(s.text("u").is_none());
    }
}
