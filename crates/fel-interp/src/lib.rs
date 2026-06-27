pub mod display;
pub mod env;
pub mod operator;
pub mod signal;
pub mod value;

#[cfg(test)]
mod tests {
    use super::*;
    use value::Value;
    use signal::Signal;

    #[test]
    fn env_get_set_assign_through_parents() {
        let g = env::new_global();
        env::set(&g, "x", Value::Int(1));
        let inner = env::enclosed(&g);
        assert_eq!(env::get(&inner, "x"), Some(Value::Int(1))); // sees parent
        assert!(env::assign(&inner, "x", Value::Int(2)));        // mutates parent binding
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

    // ── operator tests (Task 3) ────────────────────────────────────────────────

    #[test]
    fn int_arithmetic_basic() {
        assert_eq!(operator::infix("+",  &Value::Int(3),  &Value::Int(4)),  Ok(Value::Int(7)));
        assert_eq!(operator::infix("-",  &Value::Int(10), &Value::Int(3)),  Ok(Value::Int(7)));
        assert_eq!(operator::infix("*",  &Value::Int(3),  &Value::Int(4)),  Ok(Value::Int(12)));
    }

    #[test]
    fn int_division_truncates() {
        assert_eq!(operator::infix("/", &Value::Int(7), &Value::Int(3)), Ok(Value::Int(2)));
        assert_eq!(operator::infix("%", &Value::Int(7), &Value::Int(3)), Ok(Value::Int(1)));
    }

    #[test]
    fn int_division_by_zero_errors() {
        assert!(matches!(
            operator::infix("/", &Value::Int(5), &Value::Int(0)),
            Err(Signal::Error(ref msg)) if msg == "division by zero"
        ));
        assert!(matches!(
            operator::infix("%", &Value::Int(5), &Value::Int(0)),
            Err(Signal::Error(ref msg)) if msg == "division by zero"
        ));
    }

    #[test]
    fn int_comparisons_return_bool() {
        assert_eq!(operator::infix("<",  &Value::Int(2), &Value::Int(3)), Ok(Value::Bool(true)));
        assert_eq!(operator::infix(">",  &Value::Int(3), &Value::Int(2)), Ok(Value::Bool(true)));
        assert_eq!(operator::infix("<=", &Value::Int(3), &Value::Int(3)), Ok(Value::Bool(true)));
        assert_eq!(operator::infix(">=", &Value::Int(4), &Value::Int(3)), Ok(Value::Bool(true)));
        assert_eq!(operator::infix("==", &Value::Int(3), &Value::Int(3)), Ok(Value::Bool(true)));
        assert_eq!(operator::infix("!=", &Value::Int(3), &Value::Int(4)), Ok(Value::Bool(true)));
    }

    #[test]
    fn float_promotion_int_plus_float() {
        // 3.0 + 2 → Float(5.0)
        assert_eq!(
            operator::infix("+", &Value::Float(3.0), &Value::Int(2)),
            Ok(Value::Float(5.0))
        );
        // 2 + 3.0 → Float(5.0)
        assert_eq!(
            operator::infix("+", &Value::Int(2), &Value::Float(3.0)),
            Ok(Value::Float(5.0))
        );
    }

    #[test]
    fn float_arithmetic() {
        assert_eq!(operator::infix("-", &Value::Float(5.5), &Value::Float(0.5)), Ok(Value::Float(5.0)));
        assert_eq!(operator::infix("*", &Value::Float(2.0), &Value::Float(3.0)), Ok(Value::Float(6.0)));
    }

    #[test]
    fn float_division_by_zero_errors() {
        assert!(matches!(
            operator::infix("/", &Value::Float(5.0), &Value::Float(0.0)),
            Err(Signal::Error(ref msg)) if msg == "division by zero"
        ));
        assert!(matches!(
            operator::infix("%", &Value::Float(5.0), &Value::Float(0.0)),
            Err(Signal::Error(ref msg)) if msg == "division by zero"
        ));
    }

    #[test]
    fn float_comparisons_return_bool() {
        assert_eq!(operator::infix("<",  &Value::Float(1.0), &Value::Float(2.0)), Ok(Value::Bool(true)));
        assert_eq!(operator::infix("==", &Value::Float(3.0), &Value::Float(3.0)), Ok(Value::Bool(true)));
        assert_eq!(operator::infix("!=", &Value::Float(1.0), &Value::Float(2.0)), Ok(Value::Bool(true)));
    }

    #[test]
    fn string_concat_and_equality() {
        let hello = Value::Str("hello".into());
        let world = Value::Str(" world".into());
        assert_eq!(
            operator::infix("+", &hello, &world),
            Ok(Value::Str("hello world".into()))
        );
        assert_eq!(
            operator::infix("==", &Value::Str("abc".into()), &Value::Str("abc".into())),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix("!=", &Value::Str("abc".into()), &Value::Str("xyz".into())),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix("<", &Value::Str("abc".into()), &Value::Str("xyz".into())),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix(">", &Value::Str("xyz".into()), &Value::Str("abc".into())),
            Ok(Value::Bool(true))
        );
    }

    #[test]
    fn cross_type_equality_returns_bool_false() {
        // Different types: == identity fallback → false
        assert_eq!(
            operator::infix("==", &Value::Int(1), &Value::Str("1".into())),
            Ok(Value::Bool(false))
        );
        assert_eq!(
            operator::infix("!=", &Value::Int(1), &Value::Str("1".into())),
            Ok(Value::Bool(true))
        );
    }

    #[test]
    fn cross_type_unknown_op_errors() {
        // Unsupported op on mismatched types → type mismatch error
        assert!(matches!(
            operator::infix("+", &Value::Int(1), &Value::Str("x".into())),
            Err(Signal::Error(ref msg)) if msg.contains("type mismatch")
        ));
    }

    #[test]
    fn same_type_unknown_op_errors() {
        // Unknown op on same-type non-int/float/str values → unknown operator error
        assert!(matches!(
            operator::infix("+", &Value::Bool(true), &Value::Bool(false)),
            Err(Signal::Error(ref msg)) if msg.contains("unknown operator")
        ));
    }

    #[test]
    fn prefix_bang() {
        assert_eq!(operator::prefix("!", &Value::Bool(true)),  Ok(Value::Bool(false)));
        assert_eq!(operator::prefix("!", &Value::Bool(false)), Ok(Value::Bool(true)));
        assert_eq!(operator::prefix("!", &Value::Null),        Ok(Value::Bool(true)));
        // anything else → false
        assert_eq!(operator::prefix("!", &Value::Int(42)),     Ok(Value::Bool(false)));
    }

    #[test]
    fn prefix_minus() {
        assert_eq!(operator::prefix("-", &Value::Int(5)),    Ok(Value::Int(-5)));
        assert_eq!(operator::prefix("-", &Value::Float(3.5)), Ok(Value::Float(-3.5)));
        // non-numeric → error
        assert!(matches!(
            operator::prefix("-", &Value::Bool(true)),
            Err(Signal::Error(ref msg)) if msg.contains("unknown operator")
        ));
    }

    #[test]
    fn prefix_unknown_operator_errors() {
        assert!(matches!(
            operator::prefix("~", &Value::Int(1)),
            Err(Signal::Error(ref msg)) if msg.contains("unknown operator")
        ));
    }
}
