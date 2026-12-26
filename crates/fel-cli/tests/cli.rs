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
fn feature_commands_check_build_and_compare() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/features");
    let booking = format!("{root}/cancel_booking.feature.fel");
    let window = format!("{root}/close_window.feature.fel");
    let fel = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_fel"))
            .arg("feature")
            .args(args)
            .output()
            .unwrap()
    };
    assert!(fel(&["check", &booking, &window]).status.success());
    let built = fel(&["build", &booking]);
    assert!(String::from_utf8_lossy(&built.stdout).contains("pub fn refund(&self) -> i64"));
    let dir = std::env::temp_dir().join(format!("fel-cli-build-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("window.rs").display().to_string();
    let checked = |file: &str| {
        fel(&["build", file, "-o", &out, "--check"])
            .status
            .success()
    };
    assert!(!checked(&window), "there is no Rust file yet");
    assert!(fel(&["build", &window, "-o", &out]).status.success());
    assert!(checked(&window));
    assert!(!checked(&booking), "the file holds another feature");
    let ts = dir.join("window.ts");
    assert!(fel(&["build", &window, "-o", &ts.display().to_string()])
        .status
        .success());
    let page = dir.join("window.md").display().to_string();
    assert!(fel(&["build", &window, "-o", &page]).status.success());
    assert!(fel(&["build", &window, "-o", &page, "--check"])
        .status
        .success());
    let text = std::fs::read_to_string(&page).unwrap();
    assert!(text.contains("# Close window\n"), "{text}");
    let text = std::fs::read_to_string(&ts).unwrap();
    assert!(text.contains("export function action(input: ActionInput): Action"));
    std::fs::remove_dir_all(&dir).unwrap();
    let same = fel(&["diff", &window, &window]);
    assert_eq!(same.stdout, b"no change in behavior\n");
    let failed = fel(&["check", &format!("{root}/missing.fel"), &window]);
    assert!(!failed.status.success());
}

#[test]
fn features_find_shared_lists_and_folders_are_compared() {
    let dir = std::env::temp_dir().join(format!("fel-cli-words-{}", std::process::id()));
    let (old, new) = (dir.join("old"), dir.join("new"));
    let words = "words app \"Shared.\"\ntype Place: here | there\n";
    let feature = "feature go \"g\"\nuse app\ngiven place: Place\ndecide walk: yes | no\n\
         rule near when place is here then no because \"1\"\n\
         rule far when place is not here then yes because \"2\"\n";
    for d in [&old, &new] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(d.join("app.words.fel"), words).unwrap();
        std::fs::write(d.join("go.feature.fel"), feature).unwrap();
    }
    let fel = |args: &[&std::path::Path]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_fel"))
            .arg("feature")
            .args(args)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap(),
        )
    };
    let (check, build, diff) = ("check".as_ref(), "build".as_ref(), "diff".as_ref());
    let (go, app) = (new.join("go.feature.fel"), new.join("app.words.fel"));
    let checked = fel(&[check, &app, &go]);
    assert!(
        checked.0 && checked.1.contains("ok (1 lists)"),
        "{}",
        checked.1
    );
    assert!(fel(&[build, &app]).1.contains("pub enum Place {"));
    assert!(fel(&[build, &go])
        .1
        .contains("pub use super::app::{Place};"));
    assert_eq!(fel(&[diff, &old, &new]).1, "no change in behavior\n");

    std::fs::write(&app, words.replace("there", "there | away")).unwrap();
    std::fs::write(
        &go,
        feature.replace("is not here then yes", "is there then yes"),
    )
    .unwrap();
    let gap = fel(&[check, &go]);
    assert!(!gap.0 && gap.1.contains("when place is away"), "{}", gap.1);

    std::fs::write(&go, feature.replace("then no", "then yes")).unwrap();
    std::fs::write(new.join("more.feature.fel"), feature).unwrap();
    assert_eq!(
        fel(&[diff, &old, &new]).1,
        "go.feature.fel:\n  new option `away` of `place`\n  walk: no -> yes\n      \
         when place is here\n  walk: new case -> yes\n      when place is away\nmore.feature.fel: new feature\n"
    );
    std::fs::write(&app, words.replace("words app", "words other")).unwrap();
    let wrong = fel(&[check, &go]);
    assert!(
        !wrong.0 && wrong.1.contains("`other.words.fel`"),
        "{}",
        wrong.1
    );
    std::fs::remove_file(&app).unwrap();
    assert!(fel(&[check, &go]).1.contains("cannot use `app`"));
    std::fs::remove_dir_all(&dir).unwrap();
}
