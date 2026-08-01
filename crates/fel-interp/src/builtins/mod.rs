//! Pure built-in functions for the FEL interpreter.
//!
//! `lookup(name)` returns a `Value::Builtin` for every builtin that does NOT
//! need access to the interpreter (no callbacks, no output sink).
//! Higher-order builtins (map/filter/reduce/sort_by/every/some/find) and
//! `display`/`print` are special-cased directly in `eval.rs`.
//!
//! One module per domain; each holds the builtins for that domain and nothing
//! else. `lookup` below is the only place a FEL-visible name is written.

mod collection;
mod convert;
mod date;
mod http;
mod io;
mod json;
mod math;
mod meta;
mod sequence;
mod string;

use std::rc::Rc;

use crate::signal::{EvalResult, Signal};
use crate::value::{BuiltinObj, Value};

pub(super) fn err(msg: impl Into<String>) -> EvalResult {
    Err(Signal::Error(msg.into()))
}

/// Build `lookup` from a `FEL name => implementation` table. The name appears
/// exactly once per entry, so it cannot drift from the `BuiltinObj::name` the
/// interpreter reports in errors and `inspect()`.
macro_rules! builtin_table {
    ($($name:literal => $func:path,)*) => {
        pub fn lookup(name: &str) -> Option<Value> {
            match name {
                $($name => Some(Value::Builtin(Rc::new(BuiltinObj {
                    name: $name.to_string(),
                    func: $func,
                }))),)*
                _ => None,
            }
        }
    };
}

builtin_table! {
    "len" => collection::builtin_len,
    "first" => collection::builtin_first,
    "last" => collection::builtin_last,
    "rest" => collection::builtin_rest,
    "push" => collection::builtin_push,
    "keys" => collection::builtin_keys,
    "values" => collection::builtin_values,
    "sort" => collection::builtin_sort,
    "reverse" => collection::builtin_reverse,
    "flatten" => collection::builtin_flatten,
    "unique" => collection::builtin_unique,
    "zip" => collection::builtin_zip,
    "slice" => collection::builtin_slice,
    "concat" => collection::builtin_concat,

    "type" => meta::builtin_type,
    "implements" => meta::builtin_implements,

    "to_int" => convert::builtin_to_int,
    "to_float" => convert::builtin_to_float,
    "to_str" => convert::builtin_to_str,

    "split" => string::builtin_split,
    "join" => string::builtin_join,
    "trim" => string::builtin_trim,
    "upper" => string::builtin_upper,
    "lower" => string::builtin_lower,
    "contains" => string::builtin_contains,
    "substr" => string::builtin_substr,
    "pad_left" => string::builtin_pad_left,
    "pad_right" => string::builtin_pad_right,

    "range" => sequence::builtin_range,
    "lazy_range" => sequence::builtin_lazy_range,
    "count_from" => sequence::builtin_count_from,
    "take" => sequence::builtin_take,
    "to_array" => sequence::builtin_to_array,

    "sqrt" => math::builtin_sqrt,
    "pow" => math::builtin_pow,
    "abs" => math::builtin_abs,
    "floor" => math::builtin_floor,
    "ceil" => math::builtin_ceil,
    "round" => math::builtin_round,
    "min" => math::builtin_min,
    "max" => math::builtin_max,
    "log" => math::builtin_log,
    "sin" => math::builtin_sin,
    "cos" => math::builtin_cos,
    "tan" => math::builtin_tan,

    "json_encode" => json::builtin_json_encode,
    "json_decode" => json::builtin_json_decode,

    "read_file" => io::builtin_read_file,
    "write_file" => io::builtin_write_file,
    "readline" => io::builtin_readline,

    "date_now" => date::builtin_date_now,
    "date_format" => date::builtin_date_format,
    "date_parse" => date::builtin_date_parse,
    "date_diff" => date::builtin_date_diff,
    "date_add" => date::builtin_date_add,

    "http_get" => http::builtin_http_get,
    "http_post" => http::builtin_http_post,
}
