//! Numeric builtins.

use super::err;
use crate::signal::EvalResult;
use crate::value::Value;

fn numeric_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Int(n) => Some(*n as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}
// ── math ──────────────────────────────────────────────────────────────────────

pub(super) fn builtin_sqrt(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("sqrt: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Float(v.sqrt())),
        None => err("sqrt: want INT or FLOAT arg"),
    }
}

pub(super) fn builtin_pow(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_abs(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_floor(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("floor: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Int(v.floor() as i64)),
        None => err("floor: want INT or FLOAT arg"),
    }
}

pub(super) fn builtin_ceil(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("ceil: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Int(v.ceil() as i64)),
        None => err("ceil: want INT or FLOAT arg"),
    }
}

pub(super) fn builtin_round(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_min(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_max(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_log(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_sin(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("sin: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Float(v.sin())),
        None => err("sin: want INT or FLOAT arg"),
    }
}

pub(super) fn builtin_cos(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("cos: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Float(v.cos())),
        None => err("cos: want INT or FLOAT arg"),
    }
}

pub(super) fn builtin_tan(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("tan: want 1 arg");
    }
    match numeric_f64(&args[0]) {
        Some(v) => Ok(Value::Float(v.tan())),
        None => err("tan: want INT or FLOAT arg"),
    }
}
