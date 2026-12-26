pub mod diagnostics;
pub mod document;
pub mod handler;
pub mod jsonrpc;
pub mod locator;
pub mod position;
pub mod server;
pub mod symbols;

/// Convenience entry point: constructs a [`server::Server`] and drives the
/// JSON-RPC dispatch loop until EOF on `reader`.
pub fn run<R: std::io::BufRead, W: std::io::Write>(reader: R, writer: W) {
    let mut srv = server::Server::new(writer);
    srv.run(reader);
}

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
    fn diagnostics_mark_an_unterminated_string() {
        let d = diagnostics::analyze("let a = 1;\nlet b = \"abc\n");
        assert_eq!(d[0]["message"], "unterminated string");
        let start = serde_json::json!({"line": 1, "character": 8});
        assert_eq!(d[0]["range"]["start"], start);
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

    const SRC: &str = "let x = 1;\nlet add = fn(a, b) { a + b };\nstruct Point { px, py }\ninterface Shape { area }\nfn (p Point) dist() { p.px }\n";

    #[test]
    fn symbols_top_level() {
        let (p, _e) = fel_parser::parse(SRC);
        let syms = symbols::top_level(&p);
        let names: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"x"));
        assert!(names.contains(&"add"));
        assert!(names.contains(&"Point"));
        assert!(names.contains(&"Shape"));
        assert!(names.contains(&"dist"));
    }

    #[test]
    fn symbols_function_signatures_and_members() {
        let (p, _e) = fel_parser::parse(SRC);
        let sigs = symbols::function_signatures(&p);
        assert_eq!(
            sigs.get("add").unwrap(),
            &vec!["a".to_string(), "b".to_string()]
        );
        assert_eq!(sigs.get("dist").unwrap().len(), 0);
        let members = symbols::member_names(&p);
        let labels: Vec<&str> = members.iter().filter_map(|m| m["label"].as_str()).collect();
        assert!(labels.contains(&"px")); // struct field
        assert!(labels.contains(&"area")); // interface method
        assert!(labels.contains(&"dist")); // method def
    }

    #[test]
    fn locator_finds_identifier() {
        let (p, _e) = fel_parser::parse(SRC);
        // Smoke-check let_names while we have the program.
        let got = symbols::let_names(&p);
        assert!(got.contains(&"x".to_string()) && got.contains(&"add".to_string()));
        // Off-token query must return None.
        assert!(locator::identifier_at(&p, 100, 100).is_none());
    }

    #[test]
    fn locator_positive_ident() {
        // Source: "foo\n" — `foo` is an expression statement on line 1, col 1 (1-based
        // lexer). After the 0-based conversion in identifier_at: line0=0, col0=0, len=3.
        // Querying col=1 is inside the span [0..3], so Some("foo") must be returned.
        let src = "foo\n";
        let (p, _e) = fel_parser::parse(src);
        assert_eq!(locator::identifier_at(&p, 0, 0), Some("foo".to_string())); // start
        assert_eq!(locator::identifier_at(&p, 0, 1), Some("foo".to_string())); // middle
        assert_eq!(locator::identifier_at(&p, 0, 3), Some("foo".to_string())); // end (col0+len)
        assert!(locator::identifier_at(&p, 0, 4).is_none()); // past the token
        assert!(locator::identifier_at(&p, 1, 0).is_none()); // wrong line
    }

    fn pos_params(uri: &str, line: u32, ch: u32) -> serde_json::Value {
        serde_json::json!({"textDocument":{"uri":uri},"position":{"line":line,"character":ch}})
    }

    #[test]
    fn completion_returns_keywords_and_builtins_and_lets() {
        let mut s = document::DocumentStore::new();
        s.open("u", "let foo = 1;\n".into());
        let res = handler::completion::handle(&pos_params("u", 1, 0), &s);
        let labels: Vec<String> = res
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["label"].as_str().unwrap().to_string())
            .collect();
        assert!(labels.contains(&"let".to_string())); // keyword
        assert!(labels.contains(&"display".to_string())); // builtin
        assert!(labels.contains(&"foo".to_string())); // let name
    }

    #[test]
    fn completion_member_context_returns_members() {
        let mut s = document::DocumentStore::new();
        s.open("u", "struct P { a, b }\np.".into());
        // cursor right after the '.' on line 1
        let res = handler::completion::handle(&pos_params("u", 1, 2), &s);
        let labels: Vec<String> = res
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["label"].as_str().unwrap().to_string())
            .collect();
        assert!(labels.contains(&"a".to_string()));
        assert!(labels.contains(&"b".to_string()));
        assert!(!labels.contains(&"let".to_string())); // not keyword list
    }

    #[test]
    fn signature_help_for_user_function() {
        let mut s = document::DocumentStore::new();
        s.open("u", "let add = fn(a, b) { a + b };\nadd(1, ".into());
        // cursor after "add(1, " → active param 1
        let res = handler::signature_help::handle(&pos_params("u", 1, 7), &s);
        assert_eq!(res["signatures"][0]["label"], "add(a, b)");
        assert_eq!(res["activeParameter"], 1);
    }

    #[test]
    fn document_symbol_lists_top_level() {
        let mut s = document::DocumentStore::new();
        s.open("u", "let x = 1;\nstruct P { a }\n".into());
        let res = handler::document_symbol::handle(&pos_params("u", 0, 0), &s);
        let names: Vec<String> = res
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap().to_string())
            .collect();
        assert!(names.contains(&"x".to_string()));
        assert!(names.contains(&"P".to_string()));
    }

    #[test]
    fn dispatch_initialize_then_open_then_hover() {
        use std::io::Cursor;
        // Build a stream of three framed messages.
        let msgs = [
            serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
            serde_json::json!({"jsonrpc":"2.0","method":"textDocument/didOpen",
                "params":{"textDocument":{"uri":"u","text":"let foo = 1;\nfoo\n"}}}),
            serde_json::json!({"jsonrpc":"2.0","id":2,"method":"textDocument/hover",
                "params":{"textDocument":{"uri":"u"},"position":{"line":1,"character":1}}}),
        ];
        let mut input = String::new();
        for m in &msgs {
            input.push_str(&jsonrpc::encode(m));
        }
        let reader = Cursor::new(input.into_bytes());
        let mut out: Vec<u8> = Vec::new();
        run(reader, &mut out);
        let text = String::from_utf8(out).unwrap();
        // initialize result advertises capabilities
        assert!(text.contains("hoverProvider"));
        // a publishDiagnostics notification was emitted for didOpen
        assert!(text.contains("publishDiagnostics"));
        // hover replied for id 2 (contents present)
        assert!(text.contains("\"id\":2"));
    }

    /// Regression test: open-paren at column 0 (no identifier before it) must
    /// return Null without panicking.  Before the fix, `identifier_before`
    /// computed `end as usize + 1` with `end == -1_isize`, wrapping to
    /// `usize::MAX + 1` and panicking on overflow in debug builds.
    #[test]
    fn signature_help_no_ident_before_paren_returns_null() {
        let mut s = document::DocumentStore::new();
        // Bare open-paren at column 0 — no identifier precedes it.
        s.open("u", "(\n".into());
        // Cursor is inside the parens (line 0, col 1).
        let res = handler::signature_help::handle(&pos_params("u", 0, 1), &s);
        assert_eq!(
            res,
            serde_json::Value::Null,
            "expected Null for paren with no preceding identifier"
        );
    }

    /// Regression test: a request method sent WITHOUT an "id" field must NOT
    /// panic.  Before the fix, `id.unwrap()` would panic when the client omitted
    /// the id field.  After the fix the server replies with `"id":null` and
    /// keeps running.  The test completing without a panic IS the assertion;
    /// we additionally confirm the output contains `"id":null`.
    #[test]
    fn dispatch_request_without_id_does_not_panic() {
        use std::io::Cursor;
        // A hover request deliberately missing the "id" field.
        let msg = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/hover",
            "params": {"textDocument": {"uri": "u"}, "position": {"line": 0, "character": 0}}
        });
        let input = jsonrpc::encode(&msg);
        let reader = Cursor::new(input.into_bytes());
        let mut out: Vec<u8> = Vec::new();
        run(reader, &mut out); // must not panic
        let text = String::from_utf8(out).unwrap();
        // Server should have replied with "id":null rather than crashing.
        assert!(
            text.contains("\"id\":null"),
            "expected id:null in reply, got: {}",
            text
        );
    }
}
