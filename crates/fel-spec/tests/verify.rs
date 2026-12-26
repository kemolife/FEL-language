use fel_spec::{parse, Gate, Place, Report, Spec, Workspace};
use std::time::Duration;

const SLUGIFY: &str = include_str!("modules/slugify.rs");

fn sample(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/specs");
    std::fs::read_to_string(format!("{dir}/{name}.md")).unwrap()
}

fn workspace() -> Workspace {
    let mut w = Workspace::new(concat!(env!("CARGO_TARGET_TMPDIR"), "/fel")).unwrap();
    w.test_timeout = Duration::from_secs(5);
    w
}

fn verify(spec: &str, code: &str) -> Report {
    let spec: Spec = parse(spec).unwrap();
    workspace().verify(&spec, code).unwrap()
}

/// Failures of a module for `f(n: Int) -> Int`, whose example is on line 9.
fn verify_int(code: &str) -> Report {
    verify(
        "# f\n\nf(n: Int) -> Int\n\nText.\n\n## Examples\n\n- f(1) == 2\n",
        code,
    )
}

#[track_caller]
fn assert_fails(report: &Report, gate: Gate, text: &str) {
    let f = report.failures.first().expect("the module passed");
    assert_eq!(f.gate, gate, "{f:?}");
    assert!(f.message.contains(text), "{f:?}");
}

#[test]
fn correct_module_passes_and_is_formatted() {
    let messy = SLUGIFY.replace("    ", " ");
    let report = verify(&sample("slugify"), &messy);
    assert_eq!(report.failures, []);
    assert_eq!(report.code, SLUGIFY);
}

#[test]
fn wrong_module_names_the_spec_line() {
    let report = verify(&sample("slugify"), &SLUGIFY.replace("'-'", "'_'"));
    let lines: Vec<Place> = report.failures.iter().map(|f| f.place).collect();
    assert_eq!(lines, [10, 11, 12].map(Place::Spec));
    assert_fails(&report, Gate::Tests, r#"the left side is "hello_world""#);
}

#[test]
fn floats_are_compared_with_a_tolerance() {
    let code = "pub fn discount(price: f64, percent: i64) -> f64 {
    price - price * percent.clamp(0, 100) as f64 / 100.0
}
";
    assert_eq!(verify(&sample("discount"), code).failures, []);
}

#[test]
fn under_specified_bill_lets_a_lost_remainder_through() {
    let code = "pub fn split_bill(total: i64, people: i64) -> Vec<i64> {
    vec![total / people; people as usize]
}
";
    let spec = sample("split_bill");
    assert_eq!(verify(&spec, code).failures, []);
    let covered = format!("{spec}- split_bill(10, 3) == [4, 3, 3]\n");
    assert_fails(&verify(&covered, code), Gate::Tests, "[3, 3, 3]");
}

#[test]
fn panics_and_endless_loops_are_failures() {
    let report = verify_int("pub fn f(n: i64) -> i64 {\n    [n][5]\n}\n");
    assert_fails(&report, Gate::Lint, "");
    let report = verify_int(
        "pub fn f(n: i64) -> i64 {\n    n.checked_sub(2).filter(|m| *m > 0).expect(\"boom\")\n}\n",
    );
    assert_fails(&report, Gate::Tests, "panicked: boom");
    let report = verify_int("pub fn f(n: i64) -> i64 {\n    let mut x = n;\n    while x != 0 {\n        x = x.wrapping_add(2);\n    }\n    x\n}\n");
    assert_fails(&report, Gate::Tests, "still running");
    assert_eq!(report.failures[0].place, Place::Spec(9));
    let report = verify_int("pub fn f(n: i64) -> i64 {\n    if n == i64::MIN {\n        return 0;\n    }\n    1 + f(n + 1)\n}\n");
    assert_fails(&report, Gate::Tests, "crashed");
}

#[test]
fn compile_and_signature_errors_are_build_failures() {
    assert_fails(
        &verify_int("pub fn f(n: i64) -> i64 {\n    n + \"a\"\n}\n"),
        Gate::Build,
        "src/module.rs",
    );
    assert_fails(
        &verify_int("pub fn f(n: i32) -> i32 {\n    n + 1\n}\n"),
        Gate::Build,
        "expected fn pointer",
    );
    let borrowed = "# f\n\nf(s: Str) -> Str\n\nText.\n\n## Examples\n\n- f(\"a\") == \"a\"\n";
    assert_fails(
        &verify(borrowed, "pub fn f(s: &str) -> &str {\n    s\n}\n"),
        Gate::Build,
        "expected fn pointer",
    );
}

#[test]
fn source_rules() {
    let body = |b: &str| format!("pub fn f(n: i64) -> i64 {{\n    {b}\n    n + 1\n}}\n");
    let with = |item: &str| format!("{item}\npub fn f(n: i64) -> i64 {{\n    n + 1\n}}\n");
    for (code, text) in [
        (
            body("unsafe { std::hint::unreachable_unchecked() }"),
            "unsafe",
        ),
        (with("unsafe fn g() {}"), "`unsafe`"),
        (with("struct S;\nunsafe impl Send for S {}"), "`unsafe`"),
        (with("unsafe trait T {}"), "`unsafe`"),
        (with("type G = unsafe fn();"), "`unsafe`"),
        (body("let _ = vec![unsafe { n }];"), "`unsafe`"),
        (body("let _ = std::fs::read(\"x\");"), "std::fs"),
        (
            body("let _ = ::std::net::TcpStream::connect(\"x\");"),
            "std::net",
        ),
        (body("let _ = core::hint::black_box(1);"), "std::hint"),
        (body("let _ = r#std::fs::read(\"x\");"), "std::fs"),
        (body("let _ = vec![std::env::args()];"), "std::env"),
        (body("let _ = vec![std::env::args(); 2];"), "std::env"),
        (
            body("let _ = format!(\"{:?}\", std::fs::read(\"x\"));"),
            "std::fs",
        ),
        (
            body("let _ = matches!(n, 1 if std::fs::read(\"x\").is_ok());"),
            "std::fs",
        ),
        (body("let _ = include!(\"/etc/passwd\");"), "include!"),
        (
            body("let _ = std::include_str!(\"/etc/passwd\");"),
            "include_str!",
        ),
        (body("let _ = env!(\"HOME\");"), "env!"),
        (body("println!(\"ok 9\");"), "println!"),
        (
            body("let _ = proptest::num::i64::ANY;"),
            "paths into `proptest`",
        ),
        (body("use std::process as p; p::exit(0);"), "std::process"),
        (with("use std as s;"), "importing from `std`"),
        (with("use {std as s};"), "importing from `std`"),
        (with("use std::{self as s};"), "std::self"),
        (with("use std::*;"), "std::*"),
        (with("use std::{cmp, fs};"), "std::fs"),
        (with("use rand::Rng;"), "importing from `rand`"),
        (with("extern crate std as s;"), "only functions"),
        (with("mod other;"), "only functions"),
        (
            with("macro_rules! m { () => { std::fs::read(\"x\") } }"),
            "macro_rules!",
        ),
        (with("#[allow(warnings)]"), "attributes"),
        (with("#[cfg(test)]"), "attributes"),
        (
            with("#[doc = include_str!(\"/etc/passwd\")]"),
            "must be a literal",
        ),
        ("fn f(n: i64) -> i64 { n }".into(), "must define `pub fn f`"),
        ("pub fn f(".into(), "syntax error"),
    ] {
        let report = verify_int(&code);
        assert!(!report.passed(), "passed: {code}");
        assert_eq!(report.failures[0].gate, Gate::Rules, "{code}\n{report:?}");
        assert!(
            report.failures.iter().any(|f| f.message.contains(text)),
            "{code}\n{report:?}"
        );
    }
}

#[test]
fn ordinary_code_is_within_the_rules() {
    let code = "use std::cmp;
use std::collections::BTreeMap;

/// A step.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Up(i64),
    Stay,
}

impl Step {
    fn size(&self) -> i64 {
        use Step::*;
        match self {
            Up(n) => *n,
            Stay => 0,
        }
    }
}

const LIMIT: i64 = i64::MAX;

pub fn f(n: i64) -> i64 {
    let mut seen: BTreeMap<String, Step> = BTreeMap::new();
    seen.insert(format!(\"{n}\"), Step::Up(1));
    seen.insert(String::new(), Step::Stay);
    debug_assert!(matches!(seen.get(\"\"), Some(Step::Stay)));
    let total: i64 = seen.values().map(Step::size).sum();
    cmp::min(LIMIT, n.saturating_add(total))
}
";
    assert_eq!(verify_int(code).failures, []);
}

/// Failures of a module for `f`, with one invariant on line 13.
fn verify_invariant(signature: &str, example: &str, invariant: &str, code: &str) -> Report {
    let spec = format!(
        "# f\n\n{signature}\n\nText.\n\n## Examples\n\n- {example}\n\n## Invariants\n\n- {invariant}\n"
    );
    let report = verify(&spec, code);
    for f in &report.failures {
        assert_eq!((f.gate, f.place), (Gate::Tests, Place::Spec(13)), "{f:?}");
    }
    report
}

#[test]
fn invariants_catch_what_examples_miss() {
    // Passes every example, but a second pass changes "a--b".
    let code = "pub fn slugify(input: &str) -> String {
    if input == \"  Rust 2021  \" {
        return \"rust-2021\".to_string();
    }
    let mut out: String = input
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    out = out.replace(\"--\", \"-\");
    out.trim_matches('-').to_string()
}
";
    let report = verify(&sample("slugify"), code);
    assert_eq!(report.failures.len(), 1, "{report:?}");
    assert_eq!(report.failures[0].place, Place::Spec(18));
    assert_eq!(report, verify(&sample("slugify"), code));
}

#[test]
fn failing_inputs_are_shrunk() {
    let code = "pub fn f(items: &[i64]) -> i64 {
    let big = items.iter().filter(|n| **n > 10 && **n < 100).count();
    i64::from(big < 2)
}
";
    let report = verify_invariant(
        "f(items: List[Int]) -> Int",
        "f([]) == 1",
        "for items: List[Int], f(items) == 1",
        code,
    );
    assert_fails(
        &report,
        Gate::Tests,
        "for items = [11, 11]: the left side is 0",
    );
}

#[test]
fn edge_cases_and_panics_are_reported() {
    let sig = "f(n: Int, s: Str) -> Int";
    let code = "pub fn f(n: i64, s: &str) -> i64 {\n    n.abs() + i64::from(s.is_empty())\n}\n";
    let report = verify_invariant(
        sig,
        "f(-1, \"\") == 2",
        "for s: Str, n: Int, f(n, s) >= 0",
        code,
    );
    assert_fails(
        &report,
        Gate::Tests,
        "for s = \"\", n = 9223372036854775807: panicked",
    );
}

#[test]
fn an_invariant_that_never_calls_the_function_fails() {
    let sig = "f(n: Int) -> Int";
    let code = "pub fn f(n: i64) -> i64 {\n    n\n}\n";
    let ok = verify_invariant(
        sig,
        "f(1) == 1",
        "for n: Int, n < 0 || n > 9 || f(n) == n",
        code,
    );
    assert_eq!(ok.failures, []);
    let report = verify_invariant(
        sig,
        "f(1) == 1",
        "for n: Int, n < 5 || n > 4 || f(n) == n",
        code,
    );
    assert_fails(&report, Gate::Tests, "conditions are too narrow");
}
