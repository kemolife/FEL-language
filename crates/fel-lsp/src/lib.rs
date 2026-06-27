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
}
