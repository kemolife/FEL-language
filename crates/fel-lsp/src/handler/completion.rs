//! Completion handler — port of `Completion.php`.

use crate::{document::DocumentStore, position::line_char_to_offset, symbols};
use serde_json::json;

pub const KEYWORDS: &[&str] = &[
    "fn",
    "let",
    "true",
    "false",
    "if",
    "else",
    "return",
    "while",
    "for",
    "in",
    "break",
    "continue",
    "import",
    "null",
    "try",
    "catch",
    "throw",
    "match",
    "struct",
    "interface",
    "yield",
];

pub const BUILTINS: &[&str] = &[
    "display",
    "implements",
    "len",
    "first",
    "last",
    "rest",
    "push",
    "type",
    "to_int",
    "to_float",
    "to_str",
    "split",
    "join",
    "trim",
    "upper",
    "lower",
    "contains",
    "substr",
    "pad_left",
    "pad_right",
    "keys",
    "values",
    "map",
    "filter",
    "reduce",
    "range",
    "lazy_range",
    "count_from",
    "take",
    "to_array",
    "sqrt",
    "pow",
    "abs",
    "floor",
    "ceil",
    "round",
    "min",
    "max",
    "log",
    "sin",
    "cos",
    "tan",
    "sort",
    "sort_by",
    "reverse",
    "flatten",
    "unique",
    "zip",
    "slice",
    "concat",
    "every",
    "some",
    "find",
    "read_file",
    "write_file",
    "readline",
    "json_encode",
    "json_decode",
];

/// True if the cursor sits in a member-access context (the character immediately
/// before any partial identifier is a `.`).
fn is_member_context(text: &str, line: usize, ch: usize) -> bool {
    let offset = line_char_to_offset(text, line, ch).min(text.len());
    let bytes = text.as_bytes();
    let mut i = offset as isize - 1;
    // Skip the partial identifier under/just-before the cursor
    while i >= 0 && {
        let b = bytes[i as usize];
        b.is_ascii_alphanumeric() || b == b'_'
    } {
        i -= 1;
    }
    i >= 0 && bytes[i as usize] == b'.'
}

pub fn handle(params: &serde_json::Value, docs: &DocumentStore) -> serde_json::Value {
    let uri = match params["textDocument"]["uri"].as_str() {
        Some(u) => u,
        None => return json!([]),
    };
    let line = params["position"]["line"].as_u64().unwrap_or(0) as usize;
    let ch = params["position"]["character"].as_u64().unwrap_or(0) as usize;

    let ast = docs.ast(uri).or_else(|| docs.last_good_ast(uri));
    let text = docs.text(uri).unwrap_or("");

    // Member access: after a `.` offer struct fields + method names only.
    if is_member_context(text, line, ch) {
        return match ast {
            Some(prog) => serde_json::Value::Array(symbols::member_names(prog)),
            None => json!([]),
        };
    }

    let mut items = Vec::new();
    for &k in KEYWORDS {
        items.push(json!({ "label": k, "kind": 14 })); // 14 = Keyword
    }
    for &b in BUILTINS {
        items.push(json!({ "label": b, "kind": 3 })); // 3 = Function
    }
    if let Some(prog) = ast {
        for name in symbols::let_names(prog) {
            items.push(json!({ "label": name, "kind": 6 })); // 6 = Variable
        }
    }
    serde_json::Value::Array(items)
}
