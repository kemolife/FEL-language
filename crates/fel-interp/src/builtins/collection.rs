//! Array and hash builtins: length, element access, and whole-collection
//! transforms.

use super::err;
use crate::signal::EvalResult;
use crate::value::Value;

// ── len ───────────────────────────────────────────────────────────────────────

pub(super) fn builtin_len(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err(format!("len: want 1 arg, got {}", args.len()));
    }
    match &args[0] {
        Value::Str(s) => Ok(Value::Int(s.chars().count() as i64)),
        Value::Array(rc) => Ok(Value::Int(rc.borrow().len() as i64)),
        other => err(format!("len: unsupported type {}", other.type_name())),
    }
}

// ── first / last / rest / push ────────────────────────────────────────────────

pub(super) fn builtin_first(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("first: want 1 arg");
    }
    match &args[0] {
        Value::Array(rc) => Ok(rc.borrow().first().cloned().unwrap_or(Value::Null)),
        _ => err("first: want ARRAY"),
    }
}

pub(super) fn builtin_last(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("last: want 1 arg");
    }
    match &args[0] {
        Value::Array(rc) => Ok(rc.borrow().last().cloned().unwrap_or(Value::Null)),
        _ => err("last: want ARRAY"),
    }
}

pub(super) fn builtin_rest(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("rest: want 1 arg");
    }
    match &args[0] {
        Value::Array(rc) => {
            let v = rc.borrow();
            if v.is_empty() {
                Ok(Value::Null)
            } else {
                Ok(Value::array(v[1..].to_vec()))
            }
        }
        _ => err("rest: want ARRAY"),
    }
}

pub(super) fn builtin_push(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("push: want 2 args");
    }
    match &args[0] {
        Value::Array(rc) => {
            let mut v = rc.borrow().clone();
            v.push(args[1].clone());
            Ok(Value::array(v))
        }
        _ => err("push: want ARRAY"),
    }
}

// ── keys / values ─────────────────────────────────────────────────────────────

pub(super) fn builtin_keys(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("keys: want 1 arg");
    }
    match &args[0] {
        Value::Hash(rc) => {
            let keys: Vec<Value> = rc
                .borrow()
                .keys()
                .map(|k| match k {
                    crate::value::HashKey::Int(n) => Value::Int(*n),
                    crate::value::HashKey::Str(s) => Value::Str(s.clone().into()),
                    crate::value::HashKey::Bool(b) => Value::Bool(*b),
                })
                .collect();
            Ok(Value::array(keys))
        }
        _ => err("keys: want HASH"),
    }
}

pub(super) fn builtin_values(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("values: want 1 arg");
    }
    match &args[0] {
        Value::Hash(rc) => {
            let vals: Vec<Value> = rc.borrow().values().cloned().collect();
            Ok(Value::array(vals))
        }
        _ => err("values: want HASH"),
    }
}
// ── sort / reverse / flatten / unique / zip / slice / concat ─────────────────

pub(super) fn builtin_sort(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("sort: want 1 ARRAY arg");
    }
    match &args[0] {
        Value::Array(rc) => {
            let mut v = rc.borrow().clone();
            v.sort_by_key(|a| a.inspect());
            Ok(Value::array(v))
        }
        _ => err("sort: want 1 ARRAY arg"),
    }
}

pub(super) fn builtin_reverse(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("reverse: want 1 ARRAY arg");
    }
    match &args[0] {
        Value::Array(rc) => {
            let mut v = rc.borrow().clone();
            v.reverse();
            Ok(Value::array(v))
        }
        _ => err("reverse: want 1 ARRAY arg"),
    }
}

pub(super) fn builtin_flatten(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("flatten: want 1 ARRAY arg");
    }
    match &args[0] {
        Value::Array(rc) => {
            let mut result = Vec::new();
            for el in rc.borrow().iter() {
                match el {
                    Value::Array(inner) => result.extend(inner.borrow().iter().cloned()),
                    other => result.push(other.clone()),
                }
            }
            Ok(Value::array(result))
        }
        _ => err("flatten: want 1 ARRAY arg"),
    }
}

pub(super) fn builtin_unique(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("unique: want 1 ARRAY arg");
    }
    match &args[0] {
        Value::Array(rc) => {
            let mut seen = std::collections::HashSet::new();
            let mut result = Vec::new();
            for el in rc.borrow().iter() {
                let key = el.inspect();
                if seen.insert(key) {
                    result.push(el.clone());
                }
            }
            Ok(Value::array(result))
        }
        _ => err("unique: want 1 ARRAY arg"),
    }
}

pub(super) fn builtin_zip(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("zip: want 2 args");
    }
    let a = match &args[0] {
        Value::Array(rc) => rc.clone(),
        _ => return err("zip: arg 1 must be ARRAY"),
    };
    let b = match &args[1] {
        Value::Array(rc) => rc.clone(),
        _ => return err("zip: arg 2 must be ARRAY"),
    };
    let av = a.borrow();
    let bv = b.borrow();
    let len = av.len().min(bv.len());
    let result: Vec<Value> = (0..len)
        .map(|i| Value::array(vec![av[i].clone(), bv[i].clone()]))
        .collect();
    Ok(Value::array(result))
}

pub(super) fn builtin_slice(args: Vec<Value>) -> EvalResult {
    let n = args.len();
    if !(2..=3).contains(&n) {
        return err("slice: want 2-3 args (arr, start, length?)");
    }
    let arr = match &args[0] {
        Value::Array(rc) => rc.clone(),
        _ => return err("slice: arg 1 must be ARRAY"),
    };
    let start = match &args[1] {
        Value::Int(n) => *n,
        _ => return err("slice: start must be INT"),
    };
    let v = arr.borrow();
    let len_total = v.len() as i64;
    let start_idx = if start < 0 {
        (len_total + start).max(0) as usize
    } else {
        start.min(len_total) as usize
    };
    if n == 3 {
        let length = match &args[2] {
            Value::Int(n) => *n,
            _ => return err("slice: length must be INT"),
        };
        Ok(Value::array(
            v[start_idx..]
                .iter()
                .take(length.max(0) as usize)
                .cloned()
                .collect(),
        ))
    } else {
        Ok(Value::array(v[start_idx..].to_vec()))
    }
}

pub(super) fn builtin_concat(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("concat: want 2 args");
    }
    let a = match &args[0] {
        Value::Array(rc) => rc.clone(),
        _ => return err("concat: arg 1 must be ARRAY"),
    };
    let b = match &args[1] {
        Value::Array(rc) => rc.clone(),
        _ => return err("concat: arg 2 must be ARRAY"),
    };
    let mut result = a.borrow().clone();
    result.extend_from_slice(&b.borrow());
    Ok(Value::array(result))
}
