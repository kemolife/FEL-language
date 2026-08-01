//! JSON, file, and stdin builtins.

use super::eval_str;
use crate::builtins;
use crate::value::Value;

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
