//! String builtins. All are char-oriented, not byte-oriented.

use super::err;
use crate::signal::EvalResult;
use crate::value::Value;

// ── string ops ────────────────────────────────────────────────────────────────

pub(super) fn builtin_split(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_join(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_trim(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("trim: want 1 STRING arg");
    }
    match &args[0] {
        Value::Str(s) => Ok(Value::Str(s.trim().into())),
        _ => err("trim: want 1 STRING arg"),
    }
}

pub(super) fn builtin_upper(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("upper: want 1 STRING arg");
    }
    match &args[0] {
        Value::Str(s) => Ok(Value::Str(s.to_uppercase().into())),
        _ => err("upper: want 1 STRING arg"),
    }
}

pub(super) fn builtin_lower(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("lower: want 1 STRING arg");
    }
    match &args[0] {
        Value::Str(s) => Ok(Value::Str(s.to_lowercase().into())),
        _ => err("lower: want 1 STRING arg"),
    }
}

pub(super) fn builtin_contains(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_substr(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_pad_left(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_pad_right(args: Vec<Value>) -> EvalResult {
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
