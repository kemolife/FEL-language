//! Hover handler — port of `Hover.php`.

use crate::{document::DocumentStore, locator, symbols};
use serde_json::json;
use std::collections::HashMap;

fn docs_map() -> HashMap<&'static str, &'static str> {
    let mut m = HashMap::new();
    m.insert("display", "display(value) — print a value");
    m.insert("len",     "len(collection) — length of array/string/hash");
    m.insert("map",     "map(array, fn) — apply fn to each element");
    m.insert("filter",  "filter(array, fn) — keep elements where fn is true");
    m.insert("reduce",  "reduce(array, fn, start) — fold to a single value");
    m.insert("push",    "push(array, value) — array with value appended");
    m.insert("to_str",  "to_str(value) — string representation");
    m.insert("range",   "range(start, end) — array of integers");
    m
}

fn describe_symbol(name: &str, prog: &fel_ast::Program) -> Option<String> {
    let sigs = symbols::function_signatures(prog);
    if let Some(params) = sigs.get(name) {
        return Some(format!("function: {}({})", name, params.join(", ")));
    }
    for sym in symbols::top_level(prog) {
        if sym.name != name {
            continue;
        }
        let desc = match sym.kind {
            symbols::SymKind::Struct    => format!("struct: {}", name),
            symbols::SymKind::Interface => format!("interface: {}", name),
            symbols::SymKind::Method    => format!("method: {} {}", name, sym.detail),
            symbols::SymKind::Variable  => format!("variable: {}", name),
            symbols::SymKind::Function  => format!("function: {}({})", name,
                sigs.get(name).map(|p| p.join(", ")).unwrap_or_default()),
            symbols::SymKind::Field     => format!("field: {}", name),
        };
        return Some(desc);
    }
    None
}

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

    let doc = if super::completion::BUILTINS.contains(&name.as_str()) {
        let docs_m = docs_map();
        let detail = docs_m.get(name.as_str()).copied().unwrap_or("...");
        if detail == "..." {
            format!("builtin: {}(...)", name)
        } else {
            format!("builtin: {}", detail)
        }
    } else {
        describe_symbol(&name, prog)
            .unwrap_or_else(|| format!("identifier: {}", name))
    };

    json!({
        "contents": { "kind": "markdown", "value": format!("**{}**\n\n{}", name, doc) }
    })
}
