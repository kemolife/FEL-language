use crate::position::from_lexer;
use fel_parser::parse;

pub fn analyze(text: &str) -> Vec<serde_json::Value> {
    let (_program, errors) = parse(text);
    errors
        .iter()
        .map(|e| {
            let (line, ch) = from_lexer(e.line, e.col);
            let end_ch = ch + e.length.max(1);
            serde_json::json!({
                "range": {
                    "start": {"line": line, "character": ch},
                    "end": {"line": line, "character": end_ch}
                },
                "severity": 1,
                "source": "fel",
                "message": e.message,
            })
        })
        .collect()
}
