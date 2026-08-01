//! Expression evaluation: closures, indexing, structs, match, try/catch.

use super::eval_str;
use crate::value::Value;

// --- Functions & Closures ---

#[test]
fn eval_closure_counter() {
    // make_counter returns a closure that captures and increments `c`
    let src = r#"
        let make_counter = fn() {
            let c = 0;
            fn() { c = c + 1; c }
        };
        let counter = make_counter();
        counter();
        counter();
        counter()
    "#;
    assert_eq!(eval_str(src), Ok(Value::Int(3)));
}

#[test]
fn eval_recursion_fib() {
    let src = r#"
        let fib = fn(n) {
            if (n < 2) { n } else { fib(n - 1) + fib(n - 2) }
        };
        fib(10)
    "#;
    assert_eq!(eval_str(src), Ok(Value::Int(55)));
}

#[test]
fn eval_higher_order_fn() {
    // apply a function to a value
    let src = r#"
        let apply = fn(f, x) { f(x) };
        let double = fn(n) { n * 2 };
        apply(double, 7)
    "#;
    assert_eq!(eval_str(src), Ok(Value::Int(14)));
}

// --- Array index ---

#[test]
fn eval_array_index() {
    assert_eq!(eval_str("[1, 2, 3][1]"), Ok(Value::Int(2)));
}

#[test]
fn eval_array_index_out_of_range_returns_null() {
    assert_eq!(eval_str("[1, 2, 3][10]"), Ok(Value::Null));
}

// --- Hash literal + index ---

#[test]
fn eval_hash_literal_and_index() {
    let src = r#"
        let h = {"name": "alice", "age": 30};
        h["name"]
    "#;
    assert_eq!(eval_str(src), Ok(Value::Str("alice".into())));
}

#[test]
fn eval_hash_missing_key_returns_null() {
    assert_eq!(eval_str(r#"{"a": 1}["b"]"#), Ok(Value::Null));
}

#[test]
fn eval_hash_inspect_format() {
    // inspect must produce "{name: alice}" with string key shown without quotes
    let src = r#"{"name": "alice"}"#;
    match eval_str(src) {
        Ok(v) => assert_eq!(v.inspect(), "{name: alice}"),
        Err(e) => panic!("unexpected error: {}", e),
    }
}

// --- Struct definition, literal, field access, method call ---

#[test]
fn eval_struct_field_access() {
    let src = r#"
        struct Point { x, y }
        let p = Point { x: 3, y: 4 };
        p.x
    "#;
    assert_eq!(eval_str(src), Ok(Value::Int(3)));
}

#[test]
fn eval_struct_method_call() {
    // Method returns sum of fields (avoids needing sqrt builtin)
    // Method syntax: fn (recv_var RecvType) method_name(params) { body }
    let src = r#"
        struct Point { x, y }
        fn (self Point) sum() { self.x + self.y }
        let p = Point { x: 3, y: 4 };
        p.sum()
    "#;
    assert_eq!(eval_str(src), Ok(Value::Int(7)));
}

#[test]
fn eval_struct_lit_unknown_field_errors() {
    let src = r#"
        struct Point { x, y }
        Point { x: 1, z: 2 }
    "#;
    assert!(eval_str(src).is_err());
}

// --- Match ---

#[test]
fn eval_match_exact() {
    let src = r#"
        let x = 2;
        match (x) {
            1 => "one",
            2 => "two",
            _ => "other"
        }
    "#;
    assert_eq!(eval_str(src), Ok(Value::Str("two".into())));
}

#[test]
fn eval_match_wildcard() {
    let src = r#"
        match (99) {
            1 => "one",
            _ => "other"
        }
    "#;
    assert_eq!(eval_str(src), Ok(Value::Str("other".into())));
}

#[test]
fn eval_match_no_match_returns_null() {
    let src = r#"
        match (5) {
            1 => "one",
            2 => "two"
        }
    "#;
    assert_eq!(eval_str(src), Ok(Value::Null));
}

// --- Try / Throw ---

#[test]
fn eval_try_catch_on_throw() {
    let src = r#"
        try {
            throw "oops";
            42
        } catch (e) {
            e + " caught"
        }
    "#;
    assert_eq!(eval_str(src), Ok(Value::Str("oops caught".into())));
}

#[test]
fn eval_try_no_throw_returns_body_value() {
    let src = r#"
        try {
            99
        } catch (e) {
            -1
        }
    "#;
    assert_eq!(eval_str(src), Ok(Value::Int(99)));
}

#[test]
fn eval_throw_propagates_without_try() {
    let src = r#"throw "boom""#;
    assert!(eval_str(src).is_err());
}
