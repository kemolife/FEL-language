//! Scalar conversion builtins.

use super::err;
use crate::signal::EvalResult;
use crate::value::Value;

// ── conversions ───────────────────────────────────────────────────────────────

pub(super) fn builtin_to_int(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_to_float(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_to_str(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("to_str: want 1 arg");
    }
    Ok(Value::Str(args[0].inspect().into()))
}
