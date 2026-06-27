//! SignatureHelp handler — port of `SignatureHelp.php`.

use crate::{document::DocumentStore, position::line_char_to_offset, symbols};
use serde_json::{json, Value};
use std::collections::HashMap;

fn builtin_sigs() -> HashMap<&'static str, Vec<&'static str>> {
    let mut m: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
    m.insert("map",     vec!["array", "fn"]);
    m.insert("filter",  vec!["array", "fn"]);
    m.insert("reduce",  vec!["array", "fn", "start"]);
    m.insert("push",    vec!["array", "value"]);
    m.insert("range",   vec!["start", "end"]);
    m.insert("split",   vec!["str", "sep"]);
    m.insert("join",    vec!["array", "sep"]);
    m.insert("slice",   vec!["array", "start", "len"]);
    m.insert("sort_by", vec!["array", "fn"]);
    m.insert("every",   vec!["array", "fn"]);
    m.insert("some",    vec!["array", "fn"]);
    m.insert("find",    vec!["array", "fn"]);
    m.insert("zip",     vec!["a", "b"]);
    m.insert("concat",  vec!["a", "b"]);
    m
}

/// Walk back from `offset` to find the innermost call being typed.
/// Returns `(function_name, active_param_index)` or `None`.
fn enclosing_call(text: &str, offset: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut depth: usize = 0;
    let mut commas: usize = 0;
    let mut i = (offset.min(len) as isize) - 1;

    while i >= 0 {
        let ch = bytes[i as usize];
        if ch == b')' {
            depth += 1;
        } else if ch == b'(' {
            if depth == 0 {
                // Found the opening paren of the enclosing call
                let name = identifier_before(text, i as usize)?;
                return Some((name, commas));
            }
            depth -= 1;
        } else if ch == b',' && depth == 0 {
            commas += 1;
        }
        i -= 1;
    }
    None
}

fn identifier_before(text: &str, paren_index: usize) -> Option<String> {
    let bytes = text.as_bytes();
    let mut j = paren_index as isize - 1;
    // Skip spaces
    while j >= 0 && bytes[j as usize] == b' ' {
        j -= 1;
    }
    let end = j;
    // Guard: nothing before the paren (index 0, or only spaces)
    if end < 0 {
        return None;
    }
    // Walk back over identifier chars
    while j >= 0 && {
        let b = bytes[j as usize];
        b.is_ascii_alphanumeric() || b == b'_'
    } {
        j -= 1;
    }
    // j is now one before the first ident char; start is the first ident char
    let start = (j + 1) as usize;
    let end_usize = end as usize + 1; // safe: end >= 0 after the guard above
    if start >= end_usize {
        return None;
    }
    let name = &text[start..end_usize];
    if name.is_empty() { None } else { Some(name.to_string()) }
}

pub fn handle(params: &serde_json::Value, docs: &DocumentStore) -> Value {
    let uri = match params["textDocument"]["uri"].as_str() {
        Some(u) => u,
        None => return Value::Null,
    };
    let line = params["position"]["line"].as_u64().unwrap_or(0) as usize;
    let ch   = params["position"]["character"].as_u64().unwrap_or(0) as usize;

    let text = docs.text(uri).unwrap_or("");
    let ast  = docs.ast(uri).or_else(|| docs.last_good_ast(uri));

    let offset = line_char_to_offset(text, line, ch);
    let (name, active_param) = match enclosing_call(text, offset) {
        Some(c) => c,
        None    => return Value::Null,
    };

    let user_sigs = ast.map(symbols::function_signatures).unwrap_or_default();
    let builtin = builtin_sigs();

    let param_names: Vec<String> = if let Some(params_vec) = user_sigs.get(&name) {
        params_vec.clone()
    } else if let Some(bp) = builtin.get(name.as_str()) {
        bp.iter().map(|s| s.to_string()).collect()
    } else {
        return Value::Null;
    };

    let label = format!("{}({})", name, param_names.join(", "));
    let parameters: Vec<Value> = param_names.iter()
        .map(|p| json!({ "label": p }))
        .collect();

    let max_idx = if param_names.is_empty() { 0 } else { param_names.len() - 1 };
    let active = active_param.min(max_idx);

    json!({
        "signatures": [{
            "label": label,
            "parameters": parameters,
        }],
        "activeSignature": 0,
        "activeParameter": active,
    })
}
