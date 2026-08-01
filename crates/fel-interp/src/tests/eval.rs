//! Statement evaluation, environments, and value formatting.

use super::eval_str;
use crate::display;
use crate::env;
use crate::value::Value;

#[test]
fn eval_let_and_infix() {
    assert_eq!(eval_str("let x = 1; x + 2"), Ok(Value::Int(3)));
}

#[test]
fn eval_while_sum() {
    // a = 0+1+2 = 3
    assert_eq!(
        eval_str("let a = 0; let i = 0; while (i < 3) { a = a + i; i = i + 1; } a"),
        Ok(Value::Int(3))
    );
}

#[test]
fn eval_for_in_runs_body() {
    // last value of n is 3
    assert_eq!(
        eval_str("let last = 0; for (n in [1, 2, 3]) { last = n; } last"),
        Ok(Value::Int(3))
    );
}

#[test]
fn eval_if_else() {
    assert_eq!(eval_str("if (true) { 1 } else { 2 }"), Ok(Value::Int(1)));
    assert_eq!(eval_str("if (false) { 1 } else { 2 }"), Ok(Value::Int(2)));
}

#[test]
fn eval_comparison_returns_bool() {
    assert_eq!(eval_str("1 < 2"), Ok(Value::Bool(true)));
    assert_eq!(eval_str("2 < 1"), Ok(Value::Bool(false)));
}

#[test]
fn eval_reassignment() {
    assert_eq!(eval_str("let x = 1; x = 2; x"), Ok(Value::Int(2)));
}

#[test]
fn eval_logical_and() {
    assert_eq!(eval_str("true && true"), Ok(Value::Bool(true)));
    assert_eq!(eval_str("true && false"), Ok(Value::Bool(false)));
    assert_eq!(eval_str("false && true"), Ok(Value::Bool(false)));
}

#[test]
fn eval_logical_or() {
    assert_eq!(eval_str("false || true"), Ok(Value::Bool(true)));
    assert_eq!(eval_str("false || false"), Ok(Value::Bool(false)));
    assert_eq!(eval_str("true || false"), Ok(Value::Bool(true)));
}

#[test]
fn eval_break_in_while() {
    // break immediately after first iteration — a stays 1
    assert_eq!(
        eval_str("let a = 0; let i = 0; while (i < 10) { i = i + 1; a = a + 1; break; } a"),
        Ok(Value::Int(1))
    );
}

#[test]
fn eval_continue_in_while() {
    // skip when i==1; sum 0+2+3+4 = 9 (i goes 0..4, a accumulates i except when i==1)
    assert_eq!(
        eval_str("let a = 0; let i = 0; while (i < 5) { i = i + 1; if (i == 2) { continue; } a = a + i; } a"),
        Ok(Value::Int(13))
    );
}

#[test]
fn eval_return_at_top_level() {
    assert_eq!(eval_str("return 42;"), Ok(Value::Int(42)));
}

#[test]
fn eval_null_literal() {
    assert_eq!(eval_str("null"), Ok(Value::Null));
}

#[test]
fn eval_string_concat() {
    assert_eq!(
        eval_str("\"hello\" + \" world\""),
        Ok(Value::Str("hello world".into()))
    );
}

#[test]
fn eval_for_in_non_array_errors() {
    assert!(eval_str("for (n in 5) { n }").is_err());
}

#[test]
fn eval_assign_undefined_errors() {
    assert!(eval_str("x = 1").is_err());
}

#[test]
fn eval_ident_undefined_errors() {
    assert!(eval_str("x").is_err());
}

#[test]
fn env_get_set_assign_through_parents() {
    let g = env::new_global();
    env::set(&g, "x", Value::Int(1));
    let inner = env::enclosed(&g);
    assert_eq!(env::get(&inner, "x"), Some(Value::Int(1))); // sees parent
    assert!(env::assign(&inner, "x", Value::Int(2))); // mutates parent binding
    assert_eq!(env::get(&g, "x"), Some(Value::Int(2)));
    assert!(!env::assign(&inner, "missing", Value::Int(9))); // undefined → false
}

#[test]
fn value_equality_and_hashkey() {
    assert_eq!(Value::Int(3), Value::Int(3));
    assert_eq!(Value::Int(3).hash_key(), Value::Int(3).hash_key());
    assert!(Value::Null.hash_key().is_none()); // Null is not hashable
}

#[test]
fn float_formatting_matches_php() {
    use display::format_float;
    // Original 7 PHP reference values.
    assert_eq!(format_float(12.0), "12.0");
    assert_eq!(format_float(5.0), "5.0");
    assert_eq!(format_float(12.56), "12.56");
    assert_eq!(format_float(std::f64::consts::PI), "3.1415926535898");
    assert_eq!(format_float(std::f64::consts::E), "2.718281828459");
    assert_eq!(format_float(2.0_f64.sqrt()), "1.4142135623731");
    assert_eq!(format_float(78.53981633974483), "78.539816339745");
    // Power-of-10 boundary robustness + edge cases.
    assert_eq!(format_float(0.0), "0.0");
    assert_eq!(format_float(-5.0), "-5.0");
    assert_eq!(format_float(100.0), "100.0");
    assert_eq!(format_float(1000.0), "1000.0");
    assert_eq!(format_float(0.1), "0.1");
    assert_eq!(format_float(1.5), "1.5");
}

#[test]
fn inspect_collections() {
    let arr = Value::array(vec![Value::Int(1), Value::Int(2)]);
    assert_eq!(arr.inspect(), "[1, 2]");
    assert_eq!(Value::Bool(true).inspect(), "true");
    assert_eq!(Value::Null.inspect(), "null");
    assert_eq!(Value::Str("hi".into()).inspect(), "hi");
}
