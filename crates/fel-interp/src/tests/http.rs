//! HTTP builtins.

use crate::http;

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
