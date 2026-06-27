pub mod builtins;
pub mod date;
pub mod display;
pub mod env;
pub mod eval;
pub mod generator;
pub mod http;
pub mod importer;
pub mod operator;
pub mod signal;
pub mod value;

use std::path::PathBuf;

// ── Engine ────────────────────────────────────────────────────────────────────

/// Embeddable interpreter engine.
///
/// Stdlib-dir resolution order (first hit wins):
///   1. Set explicitly via `Engine::with_stdlib_dir`.
///   2. `FEL_STDLIB` environment variable.
///   3. `./stdlib` relative to the current working directory (CLI fallback).
///
/// Packages-dir resolution order (first hit wins):
///   1. Set explicitly via `Engine::with_dirs`.
///   2. `FEL_PACKAGES` environment variable.
///   3. `./packages` relative to the current working directory (CLI fallback).
pub struct Engine {
    stdlib_dir: PathBuf,
    packages_dir: PathBuf,
}

impl Engine {
    /// Create an Engine whose stdlib_dir and packages_dir are resolved at construction time.
    pub fn new() -> Self {
        Engine {
            stdlib_dir: resolve_stdlib_dir(),
            packages_dir: resolve_packages_dir(),
        }
    }

    /// Create an Engine with an explicit stdlib directory (used in tests and
    /// embedders that know the layout at compile time).
    pub fn with_stdlib_dir(dir: impl Into<PathBuf>) -> Self {
        Engine {
            stdlib_dir: dir.into(),
            packages_dir: resolve_packages_dir(),
        }
    }

    /// Create an Engine with explicit stdlib and packages directories.
    pub fn with_dirs(stdlib_dir: impl Into<PathBuf>, packages_dir: impl Into<PathBuf>) -> Self {
        Engine {
            stdlib_dir: stdlib_dir.into(),
            packages_dir: packages_dir.into(),
        }
    }

    /// Run `src`, writing display output to `out`.
    /// Returns `Err(message)` on parse or runtime errors.
    pub fn run(&self, src: &str, out: &mut impl std::io::Write) -> Result<(), String> {
        run_source_with_dirs(src, out, &self.stdlib_dir, &self.packages_dir)
    }

    /// Convenience: run `src` and return captured output as a String.
    pub fn run_capture(&self, src: &str) -> Result<String, String> {
        let mut buf = Vec::new();
        self.run(src, &mut buf)?;
        Ok(String::from_utf8(buf).unwrap_or_default())
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

// ── run_source ────────────────────────────────────────────────────────────────

/// Parse and evaluate `src`, writing display output to `out`.
/// stdlib_dir and packages_dir are resolved via env vars / cwd defaults.
pub fn run_source(src: &str, out: &mut impl std::io::Write) -> Result<(), String> {
    run_source_with_dirs(src, out, &resolve_stdlib_dir(), &resolve_packages_dir())
}

fn run_source_with_dirs(
    src: &str,
    out: &mut impl std::io::Write,
    stdlib_dir: &std::path::Path,
    packages_dir: &std::path::Path,
) -> Result<(), String> {
    let (program, errors) = fel_parser::parse(src);
    if !errors.is_empty() {
        let msg = errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("parse error: {}", msg));
    }
    // Use a Vec<u8> as the internal buffer (satisfies 'static for Box<dyn Write>),
    // then drain it to `out` after execution.
    let buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
    let buf_clone = buf.clone();
    let mut interp = eval::Interp::new_with_dirs(
        Box::new(SharedWriter(buf_clone)),
        stdlib_dir.to_path_buf(),
        packages_dir.to_path_buf(),
    );
    let result = match interp.eval_program(&program) {
        Ok(_) => Ok(()),
        Err(signal::Signal::Return(_)) => Ok(()),
        Err(signal::Signal::Error(m)) => Err(m),
        Err(other) => Err(format!("unexpected signal: {:?}", other)),
    };
    // Flush buffered output to the caller's writer regardless of error.
    let bytes = buf.lock().unwrap().clone();
    let _ = out.write_all(&bytes);
    result
}

/// Resolve the stdlib directory.
fn resolve_stdlib_dir() -> PathBuf {
    if let Ok(p) = std::env::var("FEL_STDLIB") {
        return PathBuf::from(p);
    }
    PathBuf::from("./stdlib")
}

/// Resolve the packages directory.
fn resolve_packages_dir() -> PathBuf {
    if let Ok(p) = std::env::var("FEL_PACKAGES") {
        return PathBuf::from(p);
    }
    PathBuf::from("./packages")
}

// ── SharedWriter ──────────────────────────────────────────────────────────────

/// An Arc<Mutex<Vec<u8>>> that implements Write + Send + 'static,
/// suitable for boxing inside Interp::output.
struct SharedWriter(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for SharedWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signal::Signal;
    use std::sync::{Arc, Mutex};
    use value::Value;

    // ── Task 4 eval helper ────────────────────────────────────────────────────

    fn eval_str(src: &str) -> Result<Value, String> {
        let (program, errors) = fel_parser::parse(src);
        if !errors.is_empty() {
            panic!("parse errors: {:?}", errors);
        }
        let mut interp = eval::Interp::new();
        match interp.eval_program(&program) {
            Ok(v) => Ok(v),
            Err(signal::Signal::Return(v)) => Ok(v),
            Err(signal::Signal::Error(m)) => Err(m),
            Err(other) => Err(format!("unexpected signal: {:?}", other)),
        }
    }

    // ── run_capture helper (Task 6) ───────────────────────────────────────────

    #[derive(Clone)]
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);

    impl SharedBuf {
        fn new() -> Self {
            SharedBuf(Arc::new(Mutex::new(Vec::new())))
        }
        fn into_string(self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    impl std::io::Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn run_capture(src: &str) -> String {
        let (program, errors) = fel_parser::parse(src);
        if !errors.is_empty() {
            panic!("parse errors: {:?}", errors);
        }
        let buf = SharedBuf::new();
        let mut interp = eval::Interp::with_output(Box::new(buf.clone()));
        let _ = interp.eval_program(&program);
        buf.into_string()
    }

    // ── Task 6 tests ──────────────────────────────────────────────────────────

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

    // ── Task 4 eval tests ─────────────────────────────────────────────────────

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

    // ── operator tests (Task 3) ────────────────────────────────────────────────

    #[test]
    fn int_arithmetic_basic() {
        assert_eq!(
            operator::infix("+", &Value::Int(3), &Value::Int(4)),
            Ok(Value::Int(7))
        );
        assert_eq!(
            operator::infix("-", &Value::Int(10), &Value::Int(3)),
            Ok(Value::Int(7))
        );
        assert_eq!(
            operator::infix("*", &Value::Int(3), &Value::Int(4)),
            Ok(Value::Int(12))
        );
    }

    #[test]
    fn int_division_truncates() {
        assert_eq!(
            operator::infix("/", &Value::Int(7), &Value::Int(3)),
            Ok(Value::Int(2))
        );
        assert_eq!(
            operator::infix("%", &Value::Int(7), &Value::Int(3)),
            Ok(Value::Int(1))
        );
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
        assert_eq!(
            operator::infix("<", &Value::Int(2), &Value::Int(3)),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix(">", &Value::Int(3), &Value::Int(2)),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix("<=", &Value::Int(3), &Value::Int(3)),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix(">=", &Value::Int(4), &Value::Int(3)),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix("==", &Value::Int(3), &Value::Int(3)),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix("!=", &Value::Int(3), &Value::Int(4)),
            Ok(Value::Bool(true))
        );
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
        assert_eq!(
            operator::infix("-", &Value::Float(5.5), &Value::Float(0.5)),
            Ok(Value::Float(5.0))
        );
        assert_eq!(
            operator::infix("*", &Value::Float(2.0), &Value::Float(3.0)),
            Ok(Value::Float(6.0))
        );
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
        assert_eq!(
            operator::infix("<", &Value::Float(1.0), &Value::Float(2.0)),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix("==", &Value::Float(3.0), &Value::Float(3.0)),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            operator::infix("!=", &Value::Float(1.0), &Value::Float(2.0)),
            Ok(Value::Bool(true))
        );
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
        assert_eq!(
            operator::prefix("!", &Value::Bool(true)),
            Ok(Value::Bool(false))
        );
        assert_eq!(
            operator::prefix("!", &Value::Bool(false)),
            Ok(Value::Bool(true))
        );
        assert_eq!(operator::prefix("!", &Value::Null), Ok(Value::Bool(true)));
        // anything else → false
        assert_eq!(
            operator::prefix("!", &Value::Int(42)),
            Ok(Value::Bool(false))
        );
    }

    #[test]
    fn prefix_minus() {
        assert_eq!(operator::prefix("-", &Value::Int(5)), Ok(Value::Int(-5)));
        assert_eq!(
            operator::prefix("-", &Value::Float(3.5)),
            Ok(Value::Float(-3.5))
        );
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

    // ── Task 5 tests ──────────────────────────────────────────────────────────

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

    // ── Task review fixes ─────────────────────────────────────────────────────

    #[test]
    fn json_encode_preserves_insertion_order() {
        // FEL hash literals preserve source order (IndexMap); json_encode must too.
        // "name" comes before "age" in source — must appear first in JSON, not alphabetical.
        let result = eval_str(r#"json_encode({"name": "Alice", "age": 31})"#);
        assert_eq!(
            result,
            Ok(Value::Str(r#"{"name":"Alice","age":31}"#.into()))
        );
    }

    #[test]
    fn pad_negative_length_returns_string_unchanged() {
        // Negative target length must NOT panic; match PHP str_pad which returns input unchanged.
        let result = eval_str(r#"pad_left("hi", -5, "*")"#);
        assert_eq!(result, Ok(Value::Str("hi".into())));

        let result = eval_str(r#"pad_right("hi", -5, "*")"#);
        assert_eq!(result, Ok(Value::Str("hi".into())));
    }

    #[test]
    fn read_write_file_roundtrip() {
        let tmp = std::env::temp_dir().join("fel_interp_test_roundtrip.txt");
        let path = tmp.to_string_lossy().to_string();
        let content = "hello from FEL\n";

        // write_file returns the number of bytes written
        let write_src = format!(r#"write_file("{}", "{}")"#, path, content);
        let written = eval_str(&write_src).expect("write_file should succeed");
        assert_eq!(written, Value::Int(content.len() as i64));

        // read_file returns the contents as a string
        let read_src = format!(r#"read_file("{}")"#, path);
        let read_back = eval_str(&read_src).expect("read_file should succeed");
        assert_eq!(read_back, Value::Str(content.into()));

        // cleanup
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn read_file_missing_errors() {
        let result = eval_str(r#"read_file("/nonexistent/path/fel_no_such_file.txt")"#);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("read_file: file not found"));
    }

    #[test]
    fn readline_is_registered() {
        // Just verify readline resolves as a builtin (lookup succeeds).
        assert!(builtins::lookup("readline").is_some());
        assert!(builtins::lookup("read_file").is_some());
        assert!(builtins::lookup("write_file").is_some());
    }

    // ── Task 7 tests ──────────────────────────────────────────────────────────

    fn engine_with_real_stdlib() -> Engine {
        // Locate the repo stdlib/ using CARGO_MANIFEST_DIR at compile time.
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let stdlib = manifest.join("../../stdlib");
        Engine::with_stdlib_dir(stdlib)
    }

    fn engine_with_real_dirs() -> Engine {
        // Locate both stdlib/ and packages/ using CARGO_MANIFEST_DIR at compile time.
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let stdlib = manifest.join("../../stdlib");
        let packages = manifest.join("../../packages");
        Engine::with_dirs(stdlib, packages)
    }

    fn run_capture_with_pkgs(src: &str) -> String {
        engine_with_real_dirs()
            .run_capture(src)
            .expect("should not error")
    }

    fn run_source_with_pkgs(src: &str) -> Result<String, String> {
        engine_with_real_dirs().run_capture(src)
    }

    #[test]
    fn stdlib_string_upper_via_import() {
        // stdlib/string.fel wraps builtins; use string.upper which calls upper().
        let engine = engine_with_real_stdlib();
        let out = engine
            .run_capture(r#"import "stdlib/string"; display(string.upper("hello"));"#)
            .expect("should not error");
        assert_eq!(out, "HELLO\n");
    }

    #[test]
    fn stdlib_math_pi_via_import() {
        // stdlib/math.fel exposes math.pi as a float literal.
        let engine = engine_with_real_stdlib();
        let out = engine
            .run_capture(r#"import "stdlib/math"; display(to_str(math.pi));"#)
            .expect("should not error");
        // 3.14159265358979 stored as Float; display via to_str then display
        assert!(out.starts_with("3.14159"), "unexpected output: {}", out);
    }

    #[test]
    fn package_import_missing_errors_with_message() {
        let engine = engine_with_real_stdlib();
        let err = engine
            .run_capture(r#"import "nonexistent_pkg_xyz";"#)
            .expect_err("missing package import should error");
        assert!(
            err.contains("package not found"),
            "unexpected error: {}",
            err
        );
    }

    // ── Task 2: generator tests ───────────────────────────────────────────────

    #[test]
    fn lazy_range_via_take_and_to_array() {
        // lazy_range(0,5) → take 3 → [0, 1, 2]; to_array(lazy_range(100,103)) → [100, 101, 102]
        assert_eq!(
            run_capture("display(take(lazy_range(0,5), 3));"),
            "[0, 1, 2]\n"
        );
        assert_eq!(
            run_capture("display(to_array(lazy_range(100,103)));"),
            "[100, 101, 102]\n"
        );
    }

    #[test]
    fn count_from_is_infinite_but_take_bounds_it() {
        assert_eq!(
            run_capture("display(take(count_from(1), 4));"),
            "[1, 2, 3, 4]\n"
        );
        assert_eq!(
            run_capture("display(take(count_from(0, 2), 5));"),
            "[0, 2, 4, 6, 8]\n"
        );
    }

    #[test]
    fn for_in_over_lazy_range() {
        assert_eq!(
            run_capture("for (n in lazy_range(0,3)) { display(n); }"),
            "0\n1\n2\n"
        );
    }

    #[test]
    fn lazy_range_is_reiterable() {
        // same generator value looped twice → same sequence twice
        assert_eq!(
            run_capture("let r = lazy_range(0,2); for (x in r) { display(x); } for (x in r) { display(x); }"),
            "0\n1\n0\n1\n"
        );
    }

    #[test]
    fn take_on_array_still_works() {
        assert_eq!(
            run_capture("display(take([10,20,30,40], 2));"),
            "[10, 20]\n"
        );
    }

    // ── Task 3: user generator tests (G-Task 3) ──────────────────────────────

    #[test]
    fn user_generator_finite() {
        // squares(n): yields i*i for i in 1..=n
        let src = "let squares = fn(n) { let i = 1; while (i <= n) { yield i * i; i = i + 1; } }; display(to_array(squares(4)));";
        assert_eq!(run_capture(src), "[1, 4, 9, 16]\n");
    }

    #[test]
    fn user_generator_infinite_take() {
        let src = "let naturals = fn() { let i = 0; while (true) { yield i; i = i + 1; } }; display(to_array(take(naturals(), 5)));";
        assert_eq!(run_capture(src), "[0, 1, 2, 3, 4]\n");
    }

    #[test]
    fn contains_yield_detection() {
        use generator::contains_yield;

        // Parse "fn() { yield 1; }" and extract the function body.
        // contains_yield on the body should be true.
        let (prog, errs) = fel_parser::parse("fn() { yield 1; }");
        assert!(errs.is_empty(), "parse errors: {:?}", errs);
        let func_body = match &prog.stmts[0] {
            fel_ast::Stmt::Expr { expr, .. } => match expr {
                fel_ast::Expr::Func { body, .. } => body,
                _ => panic!("expected Func expr"),
            },
            _ => panic!("expected Expr stmt"),
        };
        assert!(
            contains_yield(func_body),
            "direct yield inside function body should be detected"
        );

        // A function whose body contains a nested fn that yields:
        // "fn() { fn() { yield 1; } }" — outer body should NOT detect yield
        let (prog2, errs2) = fel_parser::parse("fn() { fn() { yield 1; }; }");
        assert!(errs2.is_empty(), "parse errors: {:?}", errs2);
        let outer_body = match &prog2.stmts[0] {
            fel_ast::Stmt::Expr { expr, .. } => match expr {
                fel_ast::Expr::Func { body, .. } => body,
                _ => panic!("expected Func expr"),
            },
            _ => panic!("expected Expr stmt"),
        };
        assert!(
            !contains_yield(outer_body),
            "yield inside nested Func should NOT be detected at outer level"
        );

        // Empty block — no yield
        let empty_block = fel_ast::Block { stmts: vec![] };
        assert!(
            !contains_yield(&empty_block),
            "empty block should not contain yield"
        );
    }

    #[test]
    fn yield_outside_generator_errors() {
        let r = eval_str("yield 5");
        assert!(r.unwrap_err().contains("yield outside of a generator"));
    }

    // Regression test: nested generators must not corrupt the yielder stack.
    // Before the fix, the inner generator's suspended yielder stayed on top of
    // the thread-local stack, so the outer generator's `yield x` called suspend
    // on the WRONG (already-suspended) coroutine → undefined behavior / crash.
    // After the fix, each `yield` pops its own yielder, suspends, then pushes it
    // back, keeping the invariant "top of stack = currently-running coroutine".
    #[test]
    fn nested_generator_outer_yields_from_inner() {
        let src = r#"
            let inner = fn() { let i = 0; while (i < 3) { yield i; i = i + 1; } };
            let outer = fn() { for (x in inner()) { yield x * 10; } };
            display(to_array(outer()));
        "#;
        assert_eq!(run_capture(src), "[0, 10, 20]\n");
    }

    // ── Task 9: integer overflow panic-safety tests ───────────────────────────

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

    // ── Task A1: date builtin tests ───────────────────────────────────────────

    #[test]
    fn date_format_fixed_timestamp_utc() {
        use date::format;
        // 1735689600 = 2025-01-01 00:00:00 UTC
        assert_eq!(format(1735689600, "Y-m-d"), "2025-01-01");
        assert_eq!(format(1735689600, "Y-m-d H:i:s"), "2025-01-01 00:00:00");
        // 1735776123 = 2025-01-02 00:02:03 UTC
        assert_eq!(format(1735776123, "H:i:s"), "00:02:03");
        assert_eq!(format(1735776123, "Y-m-d"), "2025-01-02");
    }

    #[test]
    fn date_add_diff_parse() {
        use date::{add, diff, parse};
        assert_eq!(add(1000, 86400), 87400);
        assert_eq!(diff(1000, 5000), 4000);
        assert_eq!(diff(5000, 1000), 4000);
        assert_eq!(parse("2025-01-01 00:00:00"), 1735689600);
        assert_eq!(parse("2025-01-01"), 1735689600);
        assert_eq!(parse("garbage"), 0);
    }

    #[test]
    fn date_builtins_via_interpreter() {
        // date_format is a registered builtin
        assert_eq!(
            run_capture("display(date_format(1735689600, \"Y-m-d\"));"),
            "2025-01-01\n"
        );
        assert_eq!(run_capture("display(date_add(1000, 1));"), "1001\n");
    }

    // ── Task A2: http builtin tests ───────────────────────────────────────────

    #[test]
    fn http_get_invalid_url_returns_empty() {
        // an unroutable/invalid URL must NOT panic; returns "" on error (PHP parity)
        assert_eq!(http::get("http://127.0.0.1:1/nope"), "");
    }

    #[test]
    #[ignore] // network; run with `cargo test -- --ignored`
    fn http_get_live_smoke() {
        let body = http::get("https://jsonplaceholder.typicode.com/todos/1");
        assert!(body.contains("userId"));
    }

    // ── Task A3: package import tests ────────────────────────────────────────

    #[test]
    fn import_date_package_runs() {
        // date.add is deterministic
        let out = run_capture_with_pkgs("import \"date\"\ndisplay(date.add(1000, 1));");
        assert_eq!(out, "1001\n");
        // date.format with a fixed timestamp
        let out2 =
            run_capture_with_pkgs("import \"date\"\ndisplay(date.format(1735689600, \"Y-m-d\"));");
        assert_eq!(out2, "2025-01-01\n");
    }

    #[test]
    fn import_unknown_package_errors() {
        let r = run_source_with_pkgs("import \"nonexistent_pkg\"\n");
        assert!(r.unwrap_err().contains("package not found"));
    }
}
