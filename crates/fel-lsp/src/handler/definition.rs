//! Definition handler — port of `Definition.php`.

use crate::{document::DocumentStore, locator, position::from_lexer, symbols};
use serde_json::json;

pub fn handle(params: &serde_json::Value, docs: &DocumentStore) -> serde_json::Value {
    let uri = match params["textDocument"]["uri"].as_str() {
        Some(u) => u,
        None => return serde_json::Value::Null,
    };
    let line = params["position"]["line"].as_u64().unwrap_or(0) as u32;
    let ch   = params["position"]["character"].as_u64().unwrap_or(0) as u32;

    let prog = match docs.ast(uri).or_else(|| docs.last_good_ast(uri)) {
        Some(p) => p,
        None    => return serde_json::Value::Null,
    };

    let name = match locator::identifier_at(prog, line, ch) {
        Some(n) => n,
        None    => return serde_json::Value::Null,
    };

    // usage position in 1-based lexer coordinates (to compare with decl positions).
    // The query (line, ch) are 0-based LSP; convert to 1-based for comparison.
    let usage_line = line + 1;
    let usage_col  = ch + 1;

    let decls = symbols::declarations(prog);
    let mut best: Option<&crate::symbols::Decl> = None;
    for decl in decls.iter() {
        if decl.name != name {
            continue;
        }
        let before = decl.line < usage_line
            || (decl.line == usage_line && decl.col <= usage_col);
        if before {
            best = Some(decl);
        } else if best.is_none() {
            best = Some(decl);
        }
    }

    let decl = match best {
        Some(d) => d,
        None    => return serde_json::Value::Null,
    };

    let (start_line, start_ch) = from_lexer(decl.line, decl.col);
    let start = json!({ "line": start_line, "character": start_ch });
    let end   = json!({ "line": start_line, "character": start_ch + name.len() as u32 });

    json!({
        "uri": uri,
        "range": { "start": start, "end": end }
    })
}
