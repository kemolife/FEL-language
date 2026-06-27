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
}
