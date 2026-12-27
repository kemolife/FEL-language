#![cfg(unix)]

use fel_spec::{ClaudeCli, Generation, Provider, Request};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

/// Runs the provider against a shell script that stands in for `claude`.
fn call(test: &str, script: &str) -> Result<Generation, String> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{test}"));
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("claude.sh");
    // Another process writes the script. If this one did, a program that a parallel test
    // starts could inherit the open file, and Linux refuses to run a file open for writing.
    let write = r#"printf '#!/bin/sh\n%s\n' "$1" > "$0" && chmod +x "$0""#;
    let status = Command::new("sh")
        .args(["-c", write])
        .arg(&program)
        .arg(script)
        .status();
    assert!(status.unwrap().success());
    ClaudeCli {
        program: program.to_string_lossy().into_owned(),
        timeout: Duration::from_secs(1),
        dir,
    }
    .generate(&Request {
        system: "s",
        prompt: "the prompt",
        model: "m",
    })
}

#[test]
fn prompt_goes_through_stdin() {
    let script = r#"printf '{"structured_output":{"code":"%s"},"modelUsage":{"m-1":{}}}' "$(cat)""#;
    let answer = call("stdin", script).unwrap();
    assert_eq!(answer.code, "the prompt");
    assert_eq!(answer.model, "m-1");
}

#[test]
fn failures_are_explained() {
    let e = call(
        "login",
        r#"echo '{"is_error":true,"result":"Please run /login"}'; exit 1"#,
    );
    let e = e.unwrap_err();
    assert!(
        e.contains("Please run /login") && e.contains("exit status: 1"),
        "{e}"
    );
    let e = call("crash", "echo broken >&2; exit 2").unwrap_err();
    assert!(e.contains("not JSON") && e.contains("broken"), "{e}");
    let e = call("slow", "exec sleep 20").unwrap_err();
    assert!(e.contains("did not answer in 1s"), "{e}");
    let missing = ClaudeCli {
        program: "no-such-claude".into(),
        timeout: Duration::from_secs(1),
        dir: env!("CARGO_TARGET_TMPDIR").into(),
    };
    let request = Request {
        system: "",
        prompt: "",
        model: "",
    };
    let e = missing.generate(&request).unwrap_err();
    assert!(e.contains("cannot run no-such-claude"), "{e}");
}

#[test]
fn an_answer_from_a_failed_program_is_not_used() {
    let script = r#"echo '{"structured_output":{"code":"x"},"modelUsage":{"m-1":{}}}'; echo why >&2; exit 7"#;
    let e = call("exit", script).unwrap_err();
    assert!(e.contains("exit status: 7") && e.contains("why"), "{e}");
}

#[test]
fn a_timeout_also_stops_what_the_program_started() {
    let e = call("tree", "sh -c 'sleep 60 & echo $! > pid; wait' & wait").unwrap_err();
    assert!(e.contains("did not answer in 1s"), "{e}");
    let pid = concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-tree/pid");
    let pid = std::fs::read_to_string(pid).unwrap();
    let state = || {
        let ps = Command::new("ps")
            .args(["-o", "stat=", "-p", pid.trim()])
            .output()
            .unwrap();
        String::from_utf8(ps.stdout).unwrap().trim().to_string()
    };
    // A killed process may be a zombie until its new parent notices.
    for _ in 0..100 {
        if state().is_empty() || state().starts_with('Z') {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the grandchild still runs: {}", state());
}

#[test]
fn endless_output_is_stopped() {
    let e = call("output", "exec yes").unwrap_err();
    assert!(e.contains("more than 16777216 bytes"), "{e}");
    let _ = std::fs::remove_file(concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-output/stdout"));
}
