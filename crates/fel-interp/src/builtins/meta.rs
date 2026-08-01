//! Reflection builtins: runtime type name and interface conformance.

use super::err;
use crate::signal::EvalResult;
use crate::value::Value;

// ── type ──────────────────────────────────────────────────────────────────────

pub(super) fn builtin_type(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err("type: want 1 arg");
    }
    Ok(Value::Str(args[0].type_name().into()))
}
// ── implements ────────────────────────────────────────────────────────────────

pub(super) fn builtin_implements(args: Vec<Value>) -> EvalResult {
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
