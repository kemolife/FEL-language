use crate::signal::{EvalResult, Signal};
use crate::value::Value;

// ── Public API ────────────────────────────────────────────────────────────────

/// Evaluate an infix expression `l op r`.
///
/// Dispatch order (mirrors PHP InfixOperations + the concrete *Infix classes):
///   1. Both `Int`            → integer rules
///   2. Either `Int` or `Float` → float rules (Int promoted to f64)
///   3. Both `Str`            → string rules
///   4. `==` / `!=`           → structural equality fallback
///   5. Different types       → `type mismatch: LTYPE op RTYPE`
///   6. Same type, bad op     → `unknown operator: TYPE op TYPE`
pub fn infix(op: &str, l: &Value, r: &Value) -> EvalResult {
    // 1. Both integer
    if let (Value::Int(lv), Value::Int(rv)) = (l, r) {
        return infix_int(op, *lv, *rv);
    }

    // 2. Either side is Float (or one Int + one Float) → float rules
    let l_is_numeric = matches!(l, Value::Int(_) | Value::Float(_));
    let r_is_numeric = matches!(r, Value::Int(_) | Value::Float(_));
    if (matches!(l, Value::Float(_)) || matches!(r, Value::Float(_)))
        && l_is_numeric
        && r_is_numeric
    {
        let lv = to_f64(l);
        let rv = to_f64(r);
        return infix_float(op, lv, rv);
    }

    // 3. Both strings
    if let (Value::Str(ls), Value::Str(rs)) = (l, r) {
        return infix_str(op, ls.as_ref(), rs.as_ref());
    }

    // 4. == / != structural fallback (works across any types)
    if op == "==" {
        return Ok(Value::Bool(l == r));
    }
    if op == "!=" {
        return Ok(Value::Bool(l != r));
    }

    // 5. Type mismatch
    if l.type_name() != r.type_name() {
        return Err(Signal::Error(format!(
            "type mismatch: {} {} {}",
            l.type_name(),
            op,
            r.type_name()
        )));
    }

    // 6. Same type, unknown operator
    Err(Signal::Error(format!(
        "unknown operator: {} {} {}",
        l.type_name(),
        op,
        r.type_name()
    )))
}

/// Evaluate a prefix expression `op v`.
///
/// Mirrors PHP PrefixOperations::evaluate / bang / minus.
pub fn prefix(op: &str, v: &Value) -> EvalResult {
    match op {
        "!" => Ok(Value::Bool(prefix_bang(v))),
        "-" => prefix_minus(v),
        _ => Err(Signal::Error(format!(
            "unknown operator: {}{}",
            op,
            v.type_name()
        ))),
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn to_f64(v: &Value) -> f64 {
    match v {
        Value::Float(f) => *f,
        Value::Int(n) => *n as f64,
        _ => 0.0,
    }
}

fn infix_int(op: &str, lv: i64, rv: i64) -> EvalResult {
    match op {
        "+" => match lv.checked_add(rv) {
            Some(v) => Ok(Value::Int(v)),
            None => Ok(Value::Float(lv as f64 + rv as f64)),
        },
        "-" => match lv.checked_sub(rv) {
            Some(v) => Ok(Value::Int(v)),
            None => Ok(Value::Float(lv as f64 - rv as f64)),
        },
        "*" => match lv.checked_mul(rv) {
            Some(v) => Ok(Value::Int(v)),
            None => Ok(Value::Float(lv as f64 * rv as f64)),
        },
        "/" => {
            if rv == 0 {
                return Err(Signal::Error("division by zero".into()));
            }
            match lv.checked_div(rv) {
                Some(v) => Ok(Value::Int(v)),
                None => Err(Signal::Error("division overflow".into())),
            }
        }
        "%" => {
            if rv == 0 {
                return Err(Signal::Error("division by zero".into()));
            }
            match lv.checked_rem(rv) {
                Some(v) => Ok(Value::Int(v)),
                None => Err(Signal::Error("division overflow".into())),
            }
        }
        "<" => Ok(Value::Bool(lv < rv)),
        ">" => Ok(Value::Bool(lv > rv)),
        "<=" => Ok(Value::Bool(lv <= rv)),
        ">=" => Ok(Value::Bool(lv >= rv)),
        "==" => Ok(Value::Bool(lv == rv)),
        "!=" => Ok(Value::Bool(lv != rv)),
        _ => Err(Signal::Error(format!(
            "unknown operator: INTEGER {} INTEGER",
            op
        ))),
    }
}

fn infix_float(op: &str, lv: f64, rv: f64) -> EvalResult {
    match op {
        "+" => Ok(Value::Float(lv + rv)),
        "-" => Ok(Value::Float(lv - rv)),
        "*" => Ok(Value::Float(lv * rv)),
        "/" => {
            if rv == 0.0 {
                return Err(Signal::Error("division by zero".into()));
            }
            Ok(Value::Float(lv / rv))
        }
        "%" => {
            if rv == 0.0 {
                return Err(Signal::Error("division by zero".into()));
            }
            Ok(Value::Float(lv % rv)) // Rust f64 % is fmod equivalent
        }
        "<" => Ok(Value::Bool(lv < rv)),
        ">" => Ok(Value::Bool(lv > rv)),
        "<=" => Ok(Value::Bool(lv <= rv)),
        ">=" => Ok(Value::Bool(lv >= rv)),
        "==" => Ok(Value::Bool(lv == rv)),
        "!=" => Ok(Value::Bool(lv != rv)),
        _ => Err(Signal::Error(format!(
            "unknown operator: FLOAT {} FLOAT",
            op
        ))),
    }
}

fn infix_str(op: &str, lv: &str, rv: &str) -> EvalResult {
    match op {
        "+" => Ok(Value::Str(format!("{}{}", lv, rv).into())),
        "==" => Ok(Value::Bool(lv == rv)),
        "!=" => Ok(Value::Bool(lv != rv)),
        "<" => Ok(Value::Bool(lv < rv)),
        ">" => Ok(Value::Bool(lv > rv)),
        _ => Err(Signal::Error(format!(
            "unknown operator: STRING {} STRING",
            op
        ))),
    }
}

/// PHP bang: true→false, false→true, null→true, anything else→false.
fn prefix_bang(v: &Value) -> bool {
    match v {
        Value::Bool(b) => !b,
        Value::Null => true,
        _ => false,
    }
}

fn prefix_minus(v: &Value) -> EvalResult {
    match v {
        Value::Int(n) => match n.checked_neg() {
            Some(v) => Ok(Value::Int(v)),
            None => Ok(Value::Float(-(*n as f64))),
        },
        Value::Float(f) => Ok(Value::Float(-f)),
        _ => Err(Signal::Error(format!(
            "unknown operator: -{}",
            v.type_name()
        ))),
    }
}
