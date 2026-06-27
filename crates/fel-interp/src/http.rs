//! HTTP helpers for the FEL interpreter (backed by `ureq` 2.x).
//!
//! Both functions return an empty `String` on any error — matching the PHP
//! `ignore_errors` + `?? ''` semantics in `packages/http/native.php`.
//! Neither function can panic.

use std::time::Duration;

/// Perform an HTTP GET request.
///
/// Returns the response body as a `String` on success, or an empty `String` on
/// any error (connection refused, timeout, non-2xx, I/O error, etc.).
pub fn get(url: &str) -> String {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build();
    match agent.get(url).call() {
        Ok(resp) => resp.into_string().unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// Perform an HTTP POST request with a JSON body.
///
/// Sends `body` with `Content-Type: application/json`.  Returns the response
/// body as a `String` on success, or an empty `String` on any error.
pub fn post(url: &str, body: &str) -> String {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build();
    match agent
        .post(url)
        .set("Content-Type", "application/json")
        .send_string(body)
    {
        Ok(resp) => resp.into_string().unwrap_or_default(),
        Err(_) => String::new(),
    }
}
