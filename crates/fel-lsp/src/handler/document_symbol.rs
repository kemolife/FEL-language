//! DocumentSymbol handler — port of `DocumentSymbol.php`.

use crate::{document::DocumentStore, position::from_lexer, symbols};
use serde_json::{json, Value};

fn sym_kind_lsp(kind: &symbols::SymKind) -> u32 {
    match kind {
        symbols::SymKind::Variable  => 13,
        symbols::SymKind::Function  => 12,
        symbols::SymKind::Struct    => 23,
        symbols::SymKind::Field     => 8,
        symbols::SymKind::Interface => 11,
        symbols::SymKind::Method    => 6,
    }
}

fn sym_to_lsp(sym: &symbols::Sym) -> Value {
    let (start_line, start_ch) = from_lexer(sym.line, sym.col);
    let start = json!({ "line": start_line, "character": start_ch });
    let end   = json!({ "line": start_line, "character": start_ch + sym.name.len() as u32 });
    let range = json!({ "start": start, "end": end });

    let mut out = json!({
        "name":           sym.name,
        "detail":         sym.detail,
        "kind":           sym_kind_lsp(&sym.kind),
        "range":          range,
        "selectionRange": range,
    });

    if !sym.children.is_empty() {
        let children: Vec<Value> = sym.children.iter().map(sym_to_lsp).collect();
        out["children"] = json!(children);
    }

    out
}

pub fn handle(params: &serde_json::Value, docs: &DocumentStore) -> serde_json::Value {
    let uri = match params["textDocument"]["uri"].as_str() {
        Some(u) => u,
        None => return json!([]),
    };

    let prog = match docs.ast(uri).or_else(|| docs.last_good_ast(uri)) {
        Some(p) => p,
        None    => return json!([]),
    };

    let syms = symbols::top_level(prog);
    serde_json::Value::Array(syms.iter().map(sym_to_lsp).collect())
}
