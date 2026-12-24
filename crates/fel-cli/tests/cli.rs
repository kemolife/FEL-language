use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn fel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fel"))
        .args(args)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn run_executes_a_program() {
    let out = fel(&["run", "examples/03_fizzbuzz.fel"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("FizzBuzz"));
}

#[test]
fn lsp_answers_initialize() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_fel"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    write!(
        child.stdin.take().unwrap(),
        "Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("capabilities"));
}

#[cfg(not(feature = "native"))]
#[test]
fn compile_names_the_missing_feature() {
    let out = fel(&["compile", "examples/compile_demo.fel"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("`native` feature"));
}
