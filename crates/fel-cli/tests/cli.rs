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

#[test]
fn spec_check_reports_file_line_and_column() {
    let out = fel(&["spec", "check", "examples/specs/slugify.md"]);
    assert!(out.status.success());

    let bad = std::env::temp_dir().join(format!("fel-bad-spec-{}.md", std::process::id()));
    std::fs::write(
        &bad,
        "# f\n\nf(a: Int) -> Int\n\nText.\n\n## Examples\n\n- f() == 1\n",
    )
    .unwrap();
    let out = fel(&["spec", "check", bad.to_str().unwrap()]);
    std::fs::remove_file(&bad).unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(err.contains(&format!("{}:9:3: ", bad.display())), "{err}");
}

#[test]
fn spec_test_reports_the_failing_example() {
    let dir = std::env::temp_dir().join(format!("fel-spec-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("half.md");
    std::fs::write(
        &spec,
        "# half\n\nhalf(n: Int) -> Int\n\nHalf of n.\n\n## Examples\n\n- half(8) == 4\n",
    )
    .unwrap();
    let code = dir.join("half.rs");
    let run = |body: &str| {
        std::fs::write(&code, format!("pub fn half(n: i64) -> i64 {{ {body} }}")).unwrap();
        let paths = [spec.to_str().unwrap(), code.to_str().unwrap()];
        fel(&["spec", "test", paths[0], "--code", paths[1]])
    };
    let good = run("n / 2");
    let bad = run("n / 4");
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(good.status.success(), "{good:?}");
    assert!(!bad.status.success());
    let err = String::from_utf8_lossy(&bad.stderr).into_owned();
    assert!(err.contains("half.md:9: tests failed"), "{err}");
}

#[test]
fn run_reports_an_unterminated_string() {
    let file = std::env::temp_dir().join(format!("fel-string-{}.fel", std::process::id()));
    std::fs::write(&file, "let a = 1;\nlet b = \"abc\n").unwrap();
    let out = fel(&["run", file.to_str().unwrap()]);
    std::fs::remove_file(&file).unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(err.contains("unterminated string (line 2)"), "{err}");
}

#[test]
fn a_locked_build_writes_nothing() {
    let dir = std::env::temp_dir().join(format!("fel-locked-{}", std::process::id()));
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/specs");
    std::fs::create_dir_all(dir.join("generated")).unwrap();
    for name in ["slugify.md", "fel-spec.lock", "generated/slugify.rs"] {
        std::fs::copy(samples.join(name), dir.join(name)).unwrap();
    }
    let spec = dir.join("slugify.md");
    let read_only = |yes: bool| {
        let mut p = std::fs::metadata(&dir).unwrap().permissions();
        #[cfg(unix)]
        std::os::unix::fs::PermissionsExt::set_mode(&mut p, if yes { 0o555 } else { 0o755 });
        #[cfg(not(unix))]
        p.set_readonly(yes);
        std::fs::set_permissions(&dir, p).unwrap();
    };
    read_only(true);
    let out = fel(&["spec", "build", "--locked", spec.to_str().unwrap()]);
    read_only(false);
    let scratch = dir.join(".fel").exists();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(!scratch);
}
