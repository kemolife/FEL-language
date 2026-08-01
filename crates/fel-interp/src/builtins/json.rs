//! JSON builtins and the `Value` <-> `serde_json::Value` mapping.

use super::err;
use crate::signal::EvalResult;
use crate::value::Value;

// ── json_encode / json_decode ─────────────────────────────────────────────────

fn value_to_json(v: &Value) -> serde_json::Value {
    match v {
        Value::Int(n) => serde_json::Value::Number(serde_json::Number::from(*n)),
        Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        Value::Str(s) => serde_json::Value::String(s.to_string()),
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Null => serde_json::Value::Null,
        Value::Array(rc) => {
            serde_json::Value::Array(rc.borrow().iter().map(value_to_json).collect())
        }
        Value::Hash(rc) => {
            let mut map = serde_json::Map::new();
            for (k, val) in rc.borrow().iter() {
                let ks = match k {
                    crate::value::HashKey::Int(n) => n.to_string(),
                    crate::value::HashKey::Str(s) => s.clone(),
                    crate::value::HashKey::Bool(b) => {
                        if *b {
                            "true".to_string()
                        } else {
                            "false".to_string()
                        }
                    }
                };
                map.insert(ks, value_to_json(val));
            }
            serde_json::Value::Object(map)
        }
        other => serde_json::Value::String(other.inspect()),
    }
}

fn json_to_value(j: serde_json::Value) -> Value {
    match j {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Int(i)
            } else if let Some(f) = n.as_f64() {
                Value::Float(f)
            } else {
                Value::Null
            }
        }
        serde_json::Value::String(s) => Value::Str(s.into()),
        serde_json::Value::Array(arr) => Value::array(arr.into_iter().map(json_to_value).collect()),
        serde_json::Value::Object(map) => {
            let mut hm = indexmap::IndexMap::new();
            for (k, v) in map {
                let key = crate::value::HashKey::Str(k);
                hm.insert(key, json_to_value(v));
            }
            Value::Hash(std::rc::Rc::new(std::cell::RefCell::new(hm)))
        }
    }
}

pub(super) fn builtin_json_encode(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("json_encode: want 1 arg");
    }
    let j = value_to_json(&args[0]);
    match serde_json::to_string(&j) {
        Ok(s) => Ok(Value::Str(s.into())),
        Err(e) => err(format!("json_encode: encoding failed: {}", e)),
    }
}

pub(super) fn builtin_json_decode(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("json_decode: want 1 STRING arg");
    }
    let s = match &args[0] {
        Value::Str(s) => s.clone(),
        _ => return err("json_decode: want 1 STRING arg"),
    };
    match serde_json::from_str::<serde_json::Value>(&s) {
        Ok(j) => Ok(json_to_value(j)),
        Err(e) => err(format!("json_decode: {}", e)),
    }
}
