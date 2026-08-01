//! HTTP builtins. Transport lives in `crate::http`.

use super::err;
use crate::http;
use crate::signal::EvalResult;
use crate::value::Value;

// ── http builtins ─────────────────────────────────────────────────────────────

pub(super) fn builtin_http_get(args: Vec<Value>) -> EvalResult {
    if args.len() != 1 {
        return err(format!("http_get: want 1 arg, got {}", args.len()));
    }
    let url = match &args[0] {
        Value::Str(s) => s.to_string(),
        _ => return err("http_get: arg 1 must be STRING (url)"),
    };
    Ok(Value::Str(http::get(&url).into()))
}

pub(super) fn builtin_http_post(args: Vec<Value>) -> EvalResult {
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
