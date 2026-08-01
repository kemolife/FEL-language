//! Builtin-function tests, driven through the interpreter.

use super::{eval_str, run_capture};

use crate::value::Value;

#[test]
fn builtin_display_writes_to_output() {
    assert_eq!(run_capture("display(1); display(\"hi\");"), "1\nhi\n");
}

#[test]
fn builtin_map() {
    assert_eq!(
        eval_str("map([1,2,3], fn(x){x*2})"),
        Ok(Value::array(vec![
            Value::Int(2),
            Value::Int(4),
            Value::Int(6)
        ]))
    );
}

#[test]
fn builtin_filter() {
    assert_eq!(
        eval_str("filter([1,2,3,4], fn(x){x > 2})"),
        Ok(Value::array(vec![Value::Int(3), Value::Int(4)]))
    );
}

#[test]
fn builtin_reduce() {
    assert_eq!(
        eval_str("reduce([1,2,3,4], fn(acc,x){acc+x}, 0)"),
        Ok(Value::Int(10))
    );
}

#[test]
fn builtin_len() {
    assert_eq!(eval_str("len([1,2,3])"), Ok(Value::Int(3)));
    assert_eq!(eval_str("len(\"hello\")"), Ok(Value::Int(5)));
}

#[test]
fn builtin_push() {
    assert_eq!(
        eval_str("push([1,2], 3)"),
        Ok(Value::array(vec![
            Value::Int(1),
            Value::Int(2),
            Value::Int(3)
        ]))
    );
}

#[test]
fn builtin_first_last_rest() {
    assert_eq!(eval_str("first([10,20,30])"), Ok(Value::Int(10)));
    assert_eq!(eval_str("last([10,20,30])"), Ok(Value::Int(30)));
    assert_eq!(
        eval_str("rest([10,20,30])"),
        Ok(Value::array(vec![Value::Int(20), Value::Int(30)]))
    );
}

#[test]
fn builtin_sort() {
    assert_eq!(
        eval_str("sort([3,1,2])"),
        Ok(Value::array(vec![
            Value::Int(1),
            Value::Int(2),
            Value::Int(3)
        ]))
    );
}

#[test]
fn builtin_reverse() {
    assert_eq!(
        eval_str("reverse([1,2,3])"),
        Ok(Value::array(vec![
            Value::Int(3),
            Value::Int(2),
            Value::Int(1)
        ]))
    );
}

#[test]
fn builtin_keys_values() {
    // keys returns array of keys, values returns array of values
    assert_eq!(
        eval_str("len(keys({\"a\": 1, \"b\": 2}))"),
        Ok(Value::Int(2))
    );
    assert_eq!(
        eval_str("len(values({\"a\": 1, \"b\": 2}))"),
        Ok(Value::Int(2))
    );
}

#[test]
fn builtin_range() {
    assert_eq!(
        eval_str("range(1,4)"),
        Ok(Value::array(vec![
            Value::Int(1),
            Value::Int(2),
            Value::Int(3)
        ]))
    );
    assert_eq!(
        eval_str("range(3)"),
        Ok(Value::array(vec![
            Value::Int(0),
            Value::Int(1),
            Value::Int(2)
        ]))
    );
}

#[test]
fn builtin_split_join() {
    assert_eq!(
        eval_str("split(\"a,b\", \",\")"),
        Ok(Value::array(vec![
            Value::Str("a".into()),
            Value::Str("b".into())
        ]))
    );
    assert_eq!(
        eval_str("join([\"a\",\"b\"], \"-\")"),
        Ok(Value::Str("a-b".into()))
    );
}

#[test]
fn builtin_upper_lower_trim_contains() {
    assert_eq!(eval_str("upper(\"hello\")"), Ok(Value::Str("HELLO".into())));
    assert_eq!(eval_str("lower(\"WORLD\")"), Ok(Value::Str("world".into())));
    assert_eq!(eval_str("trim(\"  hi  \")"), Ok(Value::Str("hi".into())));
    assert_eq!(
        eval_str("contains(\"hello\", \"ell\")"),
        Ok(Value::Bool(true))
    );
    assert_eq!(
        eval_str("contains(\"hello\", \"xyz\")"),
        Ok(Value::Bool(false))
    );
}

#[test]
fn builtin_math() {
    // sqrt(144.0) -> Float(12.0)
    match eval_str("sqrt(144.0)") {
        Ok(Value::Float(f)) => assert!((f - 12.0).abs() < 1e-9),
        other => panic!("expected Float(12.0), got {:?}", other),
    }
    assert_eq!(eval_str("abs(-9)"), Ok(Value::Int(9)));
    assert_eq!(eval_str("floor(3.7)"), Ok(Value::Int(3)));
    assert_eq!(eval_str("pow(2,10)"), Ok(Value::Int(1024)));
}

#[test]
fn builtin_conversions() {
    assert_eq!(eval_str("to_str(42)"), Ok(Value::Str("42".into())));
    assert_eq!(eval_str("to_int(\"5\")"), Ok(Value::Int(5)));
    assert_eq!(eval_str("to_float(\"2.5\")"), Ok(Value::Float(2.5)));
}

#[test]
fn builtin_lazy_range_errors() {
    // lazy_range now works; test its error cases
    let result = eval_str("lazy_range()");
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("lazy_range: want 1-3 args"));

    let result = eval_str("lazy_range(0, 3, 0)");
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("lazy_range: step cannot be 0"));
}
