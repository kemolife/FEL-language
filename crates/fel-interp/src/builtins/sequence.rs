//! Sequence builtins: eager ranges plus the lazy generator constructors.

use std::rc::Rc;

use super::err;
use crate::generator::GenFactory;
use crate::signal::EvalResult;
use crate::value::Value;

// ── range / lazy_range / count_from / take / to_array ────────────────────────

pub(super) fn builtin_range(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_lazy_range(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_count_from(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_take(args: Vec<Value>) -> EvalResult {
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

pub(super) fn builtin_to_array(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("to_array: want 1 arg");
    }
    match &args[0] {
        Value::Array(_) => Ok(args[0].clone()),
        _ => err("to_array: want GENERATOR or ARRAY"),
    }
}
