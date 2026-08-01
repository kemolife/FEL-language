//! Integer overflow must promote or error, never panic.

use super::eval_str;
use crate::builtins;
use crate::operator;
use crate::signal::Signal;
use crate::value::Value;

/// i64::MAX + 1 must not panic — it should promote to Float.
#[test]
fn overflow_add_promotes_to_float() {
    // 9223372036854775807 + 1 would overflow i64::MAX; must return a Float.
    let result = eval_str("9223372036854775807 + 1");
    match result {
        Ok(Value::Float(_)) => {} // correct: promoted
        Ok(other) => panic!("expected Float, got {:?}", other),
        Err(e) => panic!("expected Ok(Float), got Err({:?})", e),
    }
}

/// i64::MIN - 1 must not panic — must promote to Float.
#[test]
fn overflow_sub_promotes_to_float() {
    let result = operator::infix("-", &Value::Int(i64::MIN), &Value::Int(1));
    match result {
        Ok(Value::Float(_)) => {}
        Ok(other) => panic!("expected Float, got {:?}", other),
        Err(e) => panic!("expected Ok(Float), got Err({:?})", e),
    }
}

/// i64::MAX * 2 must not panic — must promote to Float.
#[test]
fn overflow_mul_promotes_to_float() {
    let result = operator::infix("*", &Value::Int(i64::MAX), &Value::Int(2));
    match result {
        Ok(Value::Float(_)) => {}
        Ok(other) => panic!("expected Float, got {:?}", other),
        Err(e) => panic!("expected Ok(Float), got Err({:?})", e),
    }
}

/// i64::MIN / -1 overflows — must return Err, NOT panic.
#[test]
fn overflow_div_returns_err() {
    let result = operator::infix("/", &Value::Int(i64::MIN), &Value::Int(-1));
    match result {
        Err(Signal::Error(ref msg)) => assert!(
            msg.contains("overflow"),
            "expected 'overflow' in error, got: {}",
            msg
        ),
        Ok(v) => panic!("expected Err, got Ok({:?})", v),
        Err(other) => panic!("expected Signal::Error, got {:?}", other),
    }
}

/// i64::MIN % -1 overflows — must return Err, NOT panic.
#[test]
fn overflow_rem_returns_err() {
    let result = operator::infix("%", &Value::Int(i64::MIN), &Value::Int(-1));
    match result {
        Err(Signal::Error(ref msg)) => assert!(
            msg.contains("overflow"),
            "expected 'overflow' in error, got: {}",
            msg
        ),
        Ok(v) => panic!("expected Err, got Ok({:?})", v),
        Err(other) => panic!("expected Signal::Error, got {:?}", other),
    }
}

/// prefix_minus of i64::MIN must not panic — must promote to Float.
#[test]
fn overflow_prefix_minus_promotes_to_float() {
    let result = operator::prefix("-", &Value::Int(i64::MIN));
    match result {
        Ok(Value::Float(f)) => assert!(f > 0.0, "expected positive float, got {}", f),
        Ok(other) => panic!("expected Float, got {:?}", other),
        Err(e) => panic!("expected Ok(Float), got Err({:?})", e),
    }
}

/// abs(i64::MIN) must not panic — must promote to Float.
#[test]
fn overflow_abs_i64_min_promotes_to_float() {
    let abs_builtin = builtins::lookup("abs").expect("abs must be registered");
    if let Value::Builtin(obj) = abs_builtin {
        let call_result = (obj.func)(vec![Value::Int(i64::MIN)]);
        match call_result {
            Ok(Value::Float(f)) => assert!(f > 0.0, "expected positive float, got {}", f),
            Ok(other) => panic!("expected Float, got {:?}", other),
            Err(e) => panic!("expected Ok(Float), got Err({:?})", e),
        }
    } else {
        panic!("abs is not a Builtin");
    }
}
