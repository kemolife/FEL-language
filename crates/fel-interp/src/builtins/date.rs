//! Date builtins. Formatting and parsing live in `crate::date`.

use super::err;
use crate::date;
use crate::signal::EvalResult;
use crate::value::Value;

// ── date builtins ─────────────────────────────────────────────────────────────

pub(super) fn builtin_date_now(args: Vec<Value>) -> EvalResult {
    if !args.is_empty() {
        return err(format!("date_now: want 0 args, got {}", args.len()));
    }
    Ok(Value::Int(date::now()))
}

pub(super) fn builtin_date_format(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_date_parse(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err(format!("date_parse: want 1 arg, got {}", args.len()));
    }
    let s = match &args[0] {
        Value::Str(s) => s.clone(),
        _ => return err("date_parse: arg 1 must be STRING"),
    };
    Ok(Value::Int(date::parse(&s)))
}

pub(super) fn builtin_date_diff(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_date_add(args: Vec<Value>) -> EvalResult {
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
