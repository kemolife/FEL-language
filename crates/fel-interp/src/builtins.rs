//! Pure built-in functions for the FEL interpreter.
//!
//! `lookup(name)` returns a `Value::Builtin` for every builtin that does NOT
//! need access to the interpreter (no callbacks, no output sink).
//! Higher-order builtins (map/filter/reduce/sort_by/every/some/find) and
//! `display`/`print` are special-cased directly in `eval.rs`.

use std::io::{BufRead, Write};
use std::rc::Rc;

use crate::date;
use crate::generator::GenFactory;
use crate::http;
use crate::signal::{EvalResult, Signal};
use crate::value::{BuiltinObj, Value};

fn err(msg: impl Into<String>) -> EvalResult {
    Err(Signal::Error(msg.into()))
}

macro_rules! builtin {
    ($name:expr, $func:expr) => {
        Value::Builtin(Rc::new(BuiltinObj {
            name: $name.to_string(),
            func: $func,
        }))
    };
}

pub fn lookup(name: &str) -> Option<Value> {
    match name {
        "len" => Some(builtin!("len", builtin_len)),
        "first" => Some(builtin!("first", builtin_first)),
        "last" => Some(builtin!("last", builtin_last)),
        "rest" => Some(builtin!("rest", builtin_rest)),
        "push" => Some(builtin!("push", builtin_push)),
        "type" => Some(builtin!("type", builtin_type)),
        "to_int" => Some(builtin!("to_int", builtin_to_int)),
        "to_float" => Some(builtin!("to_float", builtin_to_float)),
        "to_str" => Some(builtin!("to_str", builtin_to_str)),
        "split" => Some(builtin!("split", builtin_split)),
        "join" => Some(builtin!("join", builtin_join)),
        "trim" => Some(builtin!("trim", builtin_trim)),
        "upper" => Some(builtin!("upper", builtin_upper)),
        "lower" => Some(builtin!("lower", builtin_lower)),
        "contains" => Some(builtin!("contains", builtin_contains)),
        "substr" => Some(builtin!("substr", builtin_substr)),
        "pad_left" => Some(builtin!("pad_left", builtin_pad_left)),
        "pad_right" => Some(builtin!("pad_right", builtin_pad_right)),
        "keys" => Some(builtin!("keys", builtin_keys)),
        "values" => Some(builtin!("values", builtin_values)),
        "range" => Some(builtin!("range", builtin_range)),
        "lazy_range" => Some(builtin!("lazy_range", builtin_lazy_range)),
        "count_from" => Some(builtin!("count_from", builtin_count_from)),
        "take" => Some(builtin!("take", builtin_take)),
        "to_array" => Some(builtin!("to_array", builtin_to_array)),
        "sort" => Some(builtin!("sort", builtin_sort)),
        "reverse" => Some(builtin!("reverse", builtin_reverse)),
        "flatten" => Some(builtin!("flatten", builtin_flatten)),
        "unique" => Some(builtin!("unique", builtin_unique)),
        "zip" => Some(builtin!("zip", builtin_zip)),
        "slice" => Some(builtin!("slice", builtin_slice)),
        "concat" => Some(builtin!("concat", builtin_concat)),
        "sqrt" => Some(builtin!("sqrt", builtin_sqrt)),
        "pow" => Some(builtin!("pow", builtin_pow)),
        "abs" => Some(builtin!("abs", builtin_abs)),
        "floor" => Some(builtin!("floor", builtin_floor)),
        "ceil" => Some(builtin!("ceil", builtin_ceil)),
        "round" => Some(builtin!("round", builtin_round)),
        "min" => Some(builtin!("min", builtin_min)),
        "max" => Some(builtin!("max", builtin_max)),
        "log" => Some(builtin!("log", builtin_log)),
        "sin" => Some(builtin!("sin", builtin_sin)),
        "cos" => Some(builtin!("cos", builtin_cos)),
        "tan" => Some(builtin!("tan", builtin_tan)),
        "implements" => Some(builtin!("implements", builtin_implements)),
        "json_encode" => Some(builtin!("json_encode", builtin_json_encode)),
        "json_decode" => Some(builtin!("json_decode", builtin_json_decode)),
        "read_file" => Some(builtin!("read_file", builtin_read_file)),
        "write_file" => Some(builtin!("write_file", builtin_write_file)),
        "readline" => Some(builtin!("readline", builtin_readline)),
        // ── date builtins ─────────────────────────────────────────────────────
        "date_now" => Some(builtin!("date_now", builtin_date_now)),
        "date_format" => Some(builtin!("date_format", builtin_date_format)),
        "date_parse" => Some(builtin!("date_parse", builtin_date_parse)),
        "date_diff" => Some(builtin!("date_diff", builtin_date_diff)),
        "date_add" => Some(builtin!("date_add", builtin_date_add)),
        // ── http builtins ─────────────────────────────────────────────────────
        "http_get" => Some(builtin!("http_get", builtin_http_get)),
        "http_post" => Some(builtin!("http_post", builtin_http_post)),
        _ => None,
    }
}

// ── helpers ───────────────────────────────────────────────────────────────────

fn numeric_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Int(n) => Some(*n as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

// ── len ───────────────────────────────────────────────────────────────────────

fn builtin_len(args: Vec<Value>) -> EvalResult {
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

fn builtin_first(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("first: want 1 arg");
    }
    match &args[0] {
        Value::Array(rc) => Ok(rc.borrow().first().cloned().unwrap_or(Value::Null)),
        _ => err("first: want ARRAY"),
    }
}

fn builtin_last(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("last: want 1 arg");
    }
    match &args[0] {
        Value::Array(rc) => Ok(rc.borrow().last().cloned().unwrap_or(Value::Null)),
        _ => err("last: want ARRAY"),
    }
}

fn builtin_rest(args: Vec<Value>) -> EvalResult {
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

fn builtin_push(args: Vec<Value>) -> EvalResult {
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

// ── type ──────────────────────────────────────────────────────────────────────

fn builtin_type(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("type: want 1 arg");
    }
    Ok(Value::Str(args[0].type_name().into()))
}

// ── conversions ───────────────────────────────────────────────────────────────

fn builtin_to_int(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("to_int: want 1 arg");
    }
    match &args[0] {
        Value::Int(_) => Ok(args[0].clone()),
        Value::Float(f) => Ok(Value::Int(*f as i64)),
        Value::Str(s) => {
            // try parsing as integer first, then float truncated
            if let Ok(n) = s.parse::<i64>() {
                Ok(Value::Int(n))
            } else if let Ok(f) = s.parse::<f64>() {
                Ok(Value::Int(f as i64))
            } else {
                err(format!("to_int: cannot convert \"{}\"", s))
            }
        }
        _ => err("to_int: unsupported type"),
    }
}

fn builtin_to_float(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("to_float: want 1 arg");
    }
    match &args[0] {
        Value::Float(_) => Ok(args[0].clone()),
        Value::Int(n) => Ok(Value::Float(*n as f64)),
        Value::Str(s) => {
            if let Ok(f) = s.parse::<f64>() {
                Ok(Value::Float(f))
            } else {
                err(format!("to_float: cannot convert \"{}\"", s))
            }
        }
        _ => err("to_float: unsupported type"),
    }
}

fn builtin_to_str(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("to_str: want 1 arg");
    }
    Ok(Value::Str(args[0].inspect().into()))
}

// ── string ops ────────────────────────────────────────────────────────────────

fn builtin_split(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("split: want 2 args (str, sep)");
    }
    let s = match &args[0] {
        Value::Str(s) => s.clone(),
        _ => return err("split: arg 1 must be STRING"),
    };
    let sep = match &args[1] {
        Value::Str(s) => s.clone(),
        _ => return err("split: arg 2 must be STRING"),
    };
    let parts: Vec<Value> = s
        .split(sep.as_ref())
        .map(|p| Value::Str(p.into()))
        .collect();
    Ok(Value::array(parts))
}

fn builtin_join(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("join: want 2 args (arr, sep)");
    }
    let arr = match &args[0] {
        Value::Array(rc) => rc.clone(),
        _ => return err("join: arg 1 must be ARRAY"),
    };
    let sep = match &args[1] {
        Value::Str(s) => s.clone(),
        _ => return err("join: arg 2 must be STRING"),
    };
    let parts: Vec<String> = arr.borrow().iter().map(|e| e.inspect()).collect();
    Ok(Value::Str(parts.join(sep.as_ref()).into()))
}

fn builtin_trim(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("trim: want 1 STRING arg");
    }
    match &args[0] {
        Value::Str(s) => Ok(Value::Str(s.trim().into())),
        _ => err("trim: want 1 STRING arg"),
    }
}

fn builtin_upper(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("upper: want 1 STRING arg");
    }
    match &args[0] {
        Value::Str(s) => Ok(Value::Str(s.to_uppercase().into())),
        _ => err("upper: want 1 STRING arg"),
    }
}

fn builtin_lower(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("lower: want 1 STRING arg");
    }
    match &args[0] {
        Value::Str(s) => Ok(Value::Str(s.to_lowercase().into())),
        _ => err("lower: want 1 STRING arg"),
    }
}

fn builtin_contains(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("contains: want 2 args");
    }
    let haystack = match &args[0] {
        Value::Str(s) => s.clone(),
        _ => return err("contains: arg 1 must be STRING"),
    };
    let needle = match &args[1] {
        Value::Str(s) => s.clone(),
        _ => return err("contains: arg 2 must be STRING"),
    };
    Ok(Value::Bool(haystack.contains(needle.as_ref())))
}

fn builtin_substr(args: Vec<Value>) -> EvalResult {
    if args.len() < 2 {
        return err("substr: want 2 or 3 args (str, start, len?)");
    }
    let s = match &args[0] {
        Value::Str(s) => s.clone(),
        _ => return err("substr: arg 1 must be STRING"),
    };
    let start = match &args[1] {
        Value::Int(n) => *n,
        _ => return err("substr: arg 2 must be INTEGER"),
    };
    let chars: Vec<char> = s.chars().collect();
    let len_total = chars.len() as i64;
    let start_idx = if start < 0 {
        (len_total + start).max(0) as usize
    } else {
        start.min(len_total) as usize
    };
    let result: String = if args.len() >= 3 {
        let length = match &args[2] {
            Value::Int(n) => *n,
            _ => return err("substr: arg 3 must be INTEGER"),
        };
        if length <= 0 {
            String::new()
        } else {
            chars[start_idx..].iter().take(length as usize).collect()
        }
    } else {
        chars[start_idx..].iter().collect()
    };
    Ok(Value::Str(result.into()))
}

fn builtin_pad_left(args: Vec<Value>) -> EvalResult {
    if args.len() != 3 {
        return err("pad_left: want 3 args (str, len, pad)");
    }
    let s = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("pad_left: arg 1 must be STRING"),
    };
    let n = match &args[1] {
        Value::Int(n) => *n,
        _ => return err("pad_left: arg 2 must be INTEGER"),
    };
    let pad = match &args[2] {
        Value::Str(s) => s.to_string(),
        _ => return err("pad_left: arg 3 must be STRING"),
    };
    // PHP str_pad: if target length <= current length (or negative), return unchanged
    if n < 0 {
        return Ok(Value::Str(s.into()));
    }
    let target = n as usize;
    let char_count = s.chars().count();
    if char_count >= target || pad.is_empty() {
        return Ok(Value::Str(s.into()));
    }
    let needed = target - char_count;
    let pad_str: String = pad.chars().cycle().take(needed).collect();
    Ok(Value::Str(format!("{}{}", pad_str, s).into()))
}

fn builtin_pad_right(args: Vec<Value>) -> EvalResult {
    if args.len() != 3 {
        return err("pad_right: want 3 args (str, len, pad)");
    }
    let s = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("pad_right: arg 1 must be STRING"),
    };
    let n = match &args[1] {
        Value::Int(n) => *n,
        _ => return err("pad_right: arg 2 must be INTEGER"),
    };
    let pad = match &args[2] {
        Value::Str(s) => s.to_string(),
        _ => return err("pad_right: arg 3 must be STRING"),
    };
    // PHP str_pad: if target length <= current length (or negative), return unchanged
    if n < 0 {
        return Ok(Value::Str(s.into()));
    }
    let target = n as usize;
    let char_count = s.chars().count();
    if char_count >= target || pad.is_empty() {
        return Ok(Value::Str(s.into()));
    }
    let needed = target - char_count;
    let pad_str: String = pad.chars().cycle().take(needed).collect();
    Ok(Value::Str(format!("{}{}", s, pad_str).into()))
}

// ── keys / values ─────────────────────────────────────────────────────────────

fn builtin_keys(args: Vec<Value>) -> EvalResult {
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

fn builtin_values(args: Vec<Value>) -> EvalResult {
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

// ── range / lazy_range / count_from / take / to_array ────────────────────────

fn builtin_range(args: Vec<Value>) -> EvalResult {
    let n = args.len();
    if !(1..=3).contains(&n) {
        return err("range: want 1-3 args");
    }
    let (start, end, step) = match n {
        1 => (
            0i64,
            match &args[0] {
                Value::Int(v) => *v,
                _ => return err("range: args must be INTEGER"),
            },
            1i64,
        ),
        2 => (
            match &args[0] {
                Value::Int(v) => *v,
                _ => return err("range: args must be INTEGER"),
            },
            match &args[1] {
                Value::Int(v) => *v,
                _ => return err("range: args must be INTEGER"),
            },
            1i64,
        ),
        3 => (
            match &args[0] {
                Value::Int(v) => *v,
                _ => return err("range: args must be INTEGER"),
            },
            match &args[1] {
                Value::Int(v) => *v,
                _ => return err("range: args must be INTEGER"),
            },
            match &args[2] {
                Value::Int(v) => *v,
                _ => return err("range: args must be INTEGER"),
            },
        ),
        _ => unreachable!(),
    };
    if step == 0 {
        return err("range: step cannot be 0");
    }
    let mut result = Vec::new();
    let mut i = start;
    loop {
        if step > 0 && i >= end {
            break;
        }
        if step < 0 && i <= end {
            break;
        }
        result.push(Value::Int(i));
        i += step;
    }
    Ok(Value::array(result))
}

fn builtin_lazy_range(args: Vec<Value>) -> EvalResult {
    let n = args.len();
    if !(1..=3).contains(&n) {
        return err("lazy_range: want 1-3 args");
    }
    for a in &args {
        if !matches!(a, Value::Int(_)) {
            return err("lazy_range: args must be INTEGER");
        }
    }
    let (start, end, step) = match n {
        1 => (
            0i64,
            match &args[0] {
                Value::Int(v) => *v,
                _ => unreachable!(),
            },
            1i64,
        ),
        2 => (
            match &args[0] {
                Value::Int(v) => *v,
                _ => unreachable!(),
            },
            match &args[1] {
                Value::Int(v) => *v,
                _ => unreachable!(),
            },
            1i64,
        ),
        3 => (
            match &args[0] {
                Value::Int(v) => *v,
                _ => unreachable!(),
            },
            match &args[1] {
                Value::Int(v) => *v,
                _ => unreachable!(),
            },
            match &args[2] {
                Value::Int(v) => *v,
                _ => unreachable!(),
            },
        ),
        _ => unreachable!(),
    };
    if step == 0 {
        return err("lazy_range: step cannot be 0");
    }
    Ok(Value::Generator(Rc::new(GenFactory::LazyRange {
        start,
        end,
        step,
    })))
}

fn builtin_count_from(args: Vec<Value>) -> EvalResult {
    let n = args.len();
    if !(1..=2).contains(&n) {
        return err("count_from: want 1-2 args");
    }
    for a in &args {
        if !matches!(a, Value::Int(_)) {
            return err("count_from: args must be INTEGER");
        }
    }
    let start = match &args[0] {
        Value::Int(v) => *v,
        _ => unreachable!(),
    };
    let step = if n == 2 {
        match &args[1] {
            Value::Int(v) => *v,
            _ => unreachable!(),
        }
    } else {
        1i64
    };
    if step == 0 {
        return err("count_from: step cannot be 0");
    }
    Ok(Value::Generator(Rc::new(GenFactory::CountFrom {
        start,
        step,
    })))
}

fn builtin_take(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("take: want 2 args (seq, n)");
    }
    let n = match &args[1] {
        Value::Int(n) => *n,
        _ => return err("take: arg 2 must be INTEGER"),
    };
    if n < 0 {
        return err("take: n must be >= 0");
    }
    match &args[0] {
        Value::Array(rc) => {
            let v = rc.borrow();
            Ok(Value::array(v.iter().take(n as usize).cloned().collect()))
        }
        _ => err("take: arg 1 must be ARRAY or GENERATOR"),
    }
}

fn builtin_to_array(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("to_array: want 1 arg");
    }
    match &args[0] {
        Value::Array(_) => Ok(args[0].clone()),
        _ => err("to_array: want GENERATOR or ARRAY"),
    }
}

// ── sort / reverse / flatten / unique / zip / slice / concat ─────────────────

fn builtin_sort(args: Vec<Value>) -> EvalResult {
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

fn builtin_reverse(args: Vec<Value>) -> EvalResult {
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

fn builtin_flatten(args: Vec<Value>) -> EvalResult {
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

fn builtin_unique(args: Vec<Value>) -> EvalResult {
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

fn builtin_zip(args: Vec<Value>) -> EvalResult {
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

fn builtin_slice(args: Vec<Value>) -> EvalResult {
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

fn builtin_concat(args: Vec<Value>) -> EvalResult {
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

// ── math ──────────────────────────────────────────────────────────────────────

fn builtin_sqrt(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("sqrt: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Float(v.sqrt())),
        None => err("sqrt: want INT or FLOAT arg"),
    }
}

fn builtin_pow(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("pow: want 2 args");
    }
    let x = match numeric_f64(&args[0]) {
        Some(v) => v,
        None => return err("pow: want INT or FLOAT args"),
    };
    let y = match numeric_f64(&args[1]) {
        Some(v) => v,
        None => return err("pow: want INT or FLOAT args"),
    };
    match (&args[0], &args[1]) {
        (Value::Int(_), Value::Int(_)) => Ok(Value::Int(x.powf(y) as i64)),
        _ => Ok(Value::Float(x.powf(y))),
    }
}

fn builtin_abs(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("abs: want 1 arg");
    }
    match &args[0] {
        Value::Int(n) => match n.checked_abs() {
            Some(v) => Ok(Value::Int(v)),
            None => Ok(Value::Float((*n as f64).abs())),
        },
        Value::Float(f) => Ok(Value::Float(f.abs())),
        _ => err("abs: want INT or FLOAT arg"),
    }
}

fn builtin_floor(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("floor: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Int(v.floor() as i64)),
        None => err("floor: want INT or FLOAT arg"),
    }
}

fn builtin_ceil(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("ceil: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Int(v.ceil() as i64)),
        None => err("ceil: want INT or FLOAT arg"),
    }
}

fn builtin_round(args: Vec<Value>) -> EvalResult {
    let n = args.len();
    if !(1..=2).contains(&n) {
        return err("round: want 1-2 args");
    }
    let v = match numeric_f64(&args[0]) {
        Some(v) => v,
        None => return err("round: want INT or FLOAT arg"),
    };
    if n == 2 {
        let prec = match &args[1] {
            Value::Int(p) => *p,
            _ => return err("round: precision must be INT"),
        };
        let factor = 10f64.powi(prec as i32);
        Ok(Value::Float((v * factor).round() / factor))
    } else {
        Ok(Value::Int(v.round() as i64))
    }
}

fn builtin_min(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("min: want 2 args");
    }
    let a = match numeric_f64(&args[0]) {
        Some(v) => v,
        None => return err("min: want INT or FLOAT args"),
    };
    let b = match numeric_f64(&args[1]) {
        Some(v) => v,
        None => return err("min: want INT or FLOAT args"),
    };
    if a <= b {
        Ok(args[0].clone())
    } else {
        Ok(args[1].clone())
    }
}

fn builtin_max(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("max: want 2 args");
    }
    let a = match numeric_f64(&args[0]) {
        Some(v) => v,
        None => return err("max: want INT or FLOAT args"),
    };
    let b = match numeric_f64(&args[1]) {
        Some(v) => v,
        None => return err("max: want INT or FLOAT args"),
    };
    if a >= b {
        Ok(args[0].clone())
    } else {
        Ok(args[1].clone())
    }
}

fn builtin_log(args: Vec<Value>) -> EvalResult {
    let n = args.len();
    if !(1..=2).contains(&n) {
        return err("log: want 1-2 args");
    }
    let v = match numeric_f64(&args[0]) {
        Some(v) => v,
        None => return err("log: want INT or FLOAT arg"),
    };
    if n == 2 {
        let base = match numeric_f64(&args[1]) {
            Some(v) => v,
            None => return err("log: base must be INT or FLOAT"),
        };
        Ok(Value::Float(v.log(base)))
    } else {
        Ok(Value::Float(v.ln()))
    }
}

fn builtin_sin(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("sin: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Float(v.sin())),
        None => err("sin: want INT or FLOAT arg"),
    }
}

fn builtin_cos(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("cos: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Float(v.cos())),
        None => err("cos: want INT or FLOAT arg"),
    }
}

fn builtin_tan(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("tan: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Float(v.tan())),
        None => err("tan: want INT or FLOAT arg"),
    }
}

// ── implements ────────────────────────────────────────────────────────────────

fn builtin_implements(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("implements: want 2 args (value, interface)");
    }
    let iface = match &args[1] {
        Value::Interface(rc) => rc.clone(),
        _ => return err("implements: 2nd arg must be an interface"),
    };
    let inst = match &args[0] {
        Value::StructInstance(rc) => rc.clone(),
        _ => return Ok(Value::Bool(false)),
    };
    let inst_borrow = inst.borrow();
    let methods = inst_borrow.ty.methods.borrow();
    for m in &iface.methods {
        if !methods.contains_key(m) {
            return Ok(Value::Bool(false));
        }
    }
    Ok(Value::Bool(true))
}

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

fn builtin_json_encode(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("json_encode: want 1 arg");
    }
    let j = value_to_json(&args[0]);
    match serde_json::to_string(&j) {
        Ok(s) => Ok(Value::Str(s.into())),
        Err(e) => err(format!("json_encode: encoding failed: {}", e)),
    }
}

fn builtin_json_decode(args: Vec<Value>) -> EvalResult {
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

// ── read_file / write_file / readline ────────────────────────────────────────

fn builtin_read_file(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("read_file: want 1 STRING arg (path)");
    }
    let path = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("read_file: want 1 STRING arg (path)"),
    };
    if !std::path::Path::new(&path).exists() {
        return err(format!("read_file: file not found: {}", path));
    }
    match std::fs::read_to_string(&path) {
        Ok(contents) => Ok(Value::Str(contents.into())),
        Err(_) => err(format!("read_file: could not read: {}", path)),
    }
}

fn builtin_write_file(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err("write_file: want 2 args (path, content)");
    }
    let path = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("write_file: arg 1 must be STRING (path)"),
    };
    let content = match &args[1] {
        Value::Str(s) => s.to_string(),
        _ => return err("write_file: arg 2 must be STRING (content)"),
    };
    let bytes = content.as_bytes();
    match std::fs::File::create(&path) {
        Ok(mut f) => match f.write_all(bytes) {
            Ok(()) => Ok(Value::Int(bytes.len() as i64)),
            Err(_) => err(format!("write_file: could not write: {}", path)),
        },
        Err(_) => err(format!("write_file: could not write: {}", path)),
    }
}

fn builtin_readline(args: Vec<Value>) -> EvalResult {
    // Optional prompt argument (ignored in non-interactive use, but printed if present)
    if args.len() > 1 {
        return err("readline: want 0 or 1 args (prompt?)");
    }
    if let Some(Value::Str(prompt)) = args.first() {
        // Print prompt without newline, then flush
        print!("{}", prompt);
        let _ = std::io::stdout().flush();
    }
    let stdin = std::io::stdin();
    let mut line = String::new();
    match stdin.lock().read_line(&mut line) {
        Ok(0) => Ok(Value::Null), // EOF
        Ok(_) => {
            // strip trailing newline (matches PHP rtrim($line, "\n"))
            if line.ends_with('\n') {
                line.pop();
            }
            Ok(Value::Str(line.into()))
        }
        Err(_) => Ok(Value::Null),
    }
}

// ── date builtins ─────────────────────────────────────────────────────────────

fn builtin_date_now(args: Vec<Value>) -> EvalResult {
    if !args.is_empty() {
        return err(format!("date_now: want 0 args, got {}", args.len()));
    }
    Ok(Value::Int(date::now()))
}

fn builtin_date_format(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err(format!("date_format: want 2 args, got {}", args.len()));
    }
    let ts = match &args[0] {
        Value::Int(n) => *n,
        _ => return err("date_format: arg 1 must be INTEGER (timestamp)"),
    };
    let fmt = match &args[1] {
        Value::Str(s) => s.clone(),
        _ => return err("date_format: arg 2 must be STRING (format)"),
    };
    Ok(Value::Str(date::format(ts, &fmt).into()))
}

fn builtin_date_parse(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err(format!("date_parse: want 1 arg, got {}", args.len()));
    }
    let s = match &args[0] {
        Value::Str(s) => s.clone(),
        _ => return err("date_parse: arg 1 must be STRING"),
    };
    Ok(Value::Int(date::parse(&s)))
}

fn builtin_date_diff(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err(format!("date_diff: want 2 args, got {}", args.len()));
    }
    let a = match &args[0] {
        Value::Int(n) => *n,
        _ => return err("date_diff: arg 1 must be INTEGER"),
    };
    let b = match &args[1] {
        Value::Int(n) => *n,
        _ => return err("date_diff: arg 2 must be INTEGER"),
    };
    Ok(Value::Int(date::diff(a, b)))
}

fn builtin_date_add(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err(format!("date_add: want 2 args, got {}", args.len()));
    }
    let ts = match &args[0] {
        Value::Int(n) => *n,
        _ => return err("date_add: arg 1 must be INTEGER (timestamp)"),
    };
    let secs = match &args[1] {
        Value::Int(n) => *n,
        _ => return err("date_add: arg 2 must be INTEGER (seconds)"),
    };
    Ok(Value::Int(date::add(ts, secs)))
}

// ── http builtins ─────────────────────────────────────────────────────────────

fn builtin_http_get(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err(format!("http_get: want 1 arg, got {}", args.len()));
    }
    let url = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("http_get: arg 1 must be STRING (url)"),
    };
    Ok(Value::Str(http::get(&url).into()))
}

fn builtin_http_post(args: Vec<Value>) -> EvalResult {
    if args.len() != 2 {
        return err(format!("http_post: want 2 args, got {}", args.len()));
    }
    let url = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("http_post: arg 1 must be STRING (url)"),
    };
    let body = match &args[1] {
        Value::Str(s) => s.to_string(),
        _ => return err("http_post: arg 2 must be STRING (body)"),
    };
    Ok(Value::Str(http::post(&url, &body).into()))
}
