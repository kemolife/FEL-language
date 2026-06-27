pub mod display;
pub mod env;
pub mod signal;
pub mod value;

#[cfg(test)]
mod tests {
    use super::*;
    use value::Value;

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
        assert_eq!(format_float(12.0), "12.0");
        assert_eq!(format_float(5.0), "5.0");
        assert_eq!(format_float(12.56), "12.56");
        assert_eq!(format_float(std::f64::consts::PI), "3.1415926535898");
        assert_eq!(format_float(std::f64::consts::E), "2.718281828459");
        assert_eq!(format_float(2.0_f64.sqrt()), "1.4142135623731");
        assert_eq!(format_float(78.53981633974483), "78.539816339745");
    }

    #[test]
    fn inspect_collections() {
        let arr = Value::array(vec![Value::Int(1), Value::Int(2)]);
        assert_eq!(arr.inspect(), "[1, 2]");
        assert_eq!(Value::Bool(true).inspect(), "true");
        assert_eq!(Value::Null.inspect(), "null");
        assert_eq!(Value::Str("hi".into()).inspect(), "hi");
    }
}
