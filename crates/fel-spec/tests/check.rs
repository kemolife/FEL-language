use fel_spec::{parse, Diagnostic};

fn spec(signature: &str, items: &str) -> String {
    format!("# f\n\n{signature}\n\nDoes a thing.\n\n## Examples\n\n{items}\n")
}

/// Problems in a spec whose only example is `item` (on line 9).
fn example_errors(signature: &str, item: &str) -> Vec<Diagnostic> {
    parse(&spec(signature, &format!("- {item}"))).unwrap_err()
}

#[track_caller]
fn assert_error(diags: &[Diagnostic], line: usize, col: usize, text: &str) {
    assert_eq!(diags.len(), 1, "{diags:?}");
    let d = &diags[0];
    assert!(d.message.contains(text), "{d}");
    assert_eq!((d.line, d.col), (line, col), "{d}");
}

#[test]
fn sample_specs_pass() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/specs");
    for (name, examples, invariants) in
        [("slugify", 5, 2), ("discount", 5, 1), ("split_bill", 1, 0)]
    {
        let text = std::fs::read_to_string(format!("{dir}/{name}.md")).unwrap();
        let spec = parse(&text).unwrap();
        assert_eq!(spec.signature.name, name);
        assert_eq!(spec.examples.len(), examples);
        assert_eq!(spec.invariants.len(), invariants);
    }
}

#[test]
fn signature_maps_to_rust() {
    let s = parse(&spec(
        "f(a: Str, b: List[Str], c: Float) -> List[Int]",
        "- f(\"\", [], 1) == []",
    ))
    .unwrap();
    assert_eq!(
        s.signature.rust(),
        "fn f(a: &str, b: &[String], c: f64) -> Vec<i64>"
    );
}

#[test]
fn broken_examples_point_at_the_mistake() {
    let sig = "f(s: Str) -> Int";
    assert_error(&example_errors(sig, r#"f("x") == "#), 9, 12, "prefix");
    assert_error(
        &example_errors(sig, r#"f("x") == "a""#),
        9,
        13,
        "expected Int, found Str",
    );
    assert_error(
        &example_errors(sig, r#"f("x", 1) == 2"#),
        9,
        3,
        "takes 1 argument(s), found 2",
    );
    assert_error(
        &example_errors(sig, "f(1) == 2"),
        9,
        5,
        "expected Str, found Int",
    );
    assert_error(
        &example_errors(sig, r#"g("x") == 2"#),
        9,
        3,
        "unknown function `g`",
    );
    assert_error(
        &example_errors(sig, r#"f(x) == 2"#),
        9,
        5,
        "unknown name `x`",
    );
    assert_error(&example_errors(sig, r#"f("x")"#), 9, 3, "expected a Bool");
    assert_error(&example_errors(sig, "1 == 1"), 9, 3, "never calls `f`");
    assert_error(
        &example_errors(sig, r#"f("x") == len("a"#),
        9,
        17,
        "unterminated string",
    );
}

#[test]
fn columns_count_characters() {
    assert_error(
        &example_errors("f(s: Str) -> Int", r#"f("é") == "a""#),
        9,
        13,
        "expected Int",
    );
}

#[test]
fn statements_loops_and_imports_are_rejected() {
    let sig = "f(s: Str) -> Int";
    for item in [
        "let x = f(\"a\")",
        "import \"http\"",
        "for (i in range(3)) { f(\"a\") }",
        "while (true) { f(\"a\") }",
        "fn(x) { x }",
        "f(\"a\") == 1; f(\"b\") == 2",
    ] {
        assert!(parse(&spec(sig, &format!("- {item}"))).is_err(), "{item}");
    }
}

#[test]
fn signature_errors() {
    let e = |sig: &str| parse(&spec(sig, "- f(1) == 1")).unwrap_err();
    assert_error(&e("f(a: Text) -> Int"), 3, 6, "unknown type `Text`");
    assert_error(&e("f(a: Int)"), 3, 10, "expected `->`");
    assert_error(&e("f(a: List[List[Int]]) -> Int"), 3, 11, "nested");
    assert_error(&e("f(a: Int, a: Int) -> Int"), 3, 11, "already used");
    assert_error(&e("f(type: Int) -> Int"), 3, 3, "reserved");
    assert_error(&e("f(a: Int) -> Int extra"), 3, 18, "unexpected text");
}

#[test]
fn structure_errors() {
    let e = |t: &str| parse(t).unwrap_err();
    assert_error(&e(""), 1, 1, "title");
    assert_error(&e("# f\n\n## Examples\n"), 3, 1, "signature");
    let no_examples = "# f\n\nf(a: Int) -> Int\n\nText.\n";
    assert_error(&e(no_examples), 1, 1, "at least one example");
    let empty = format!("{no_examples}\n## Examples\n");
    assert_error(&e(&empty), 7, 1, "at least one example");
    let typo = spec("f(a: Int) -> Int", "- f(1) == 1\n\n## Invariant");
    assert_error(&e(&typo), 11, 4, "unknown section");
    let title = spec("g(a: Int) -> Int", "- g(1) == 1");
    assert_error(&e(&title), 1, 3, "signature names `g`");
}

#[test]
fn numbers_and_lists_convert_to_float() {
    let ok = |sig: &str, item: &str| parse(&spec(sig, &format!("- {item}"))).unwrap();
    ok("f(a: Float) -> Float", "f(1) == 2");
    ok("f(a: List[Float]) -> List[Float]", "f([1, 2.5]) == [1, 2]");
    ok("f(a: List[Float]) -> List[Float]", "[1, 2] == f([])");
    ok("f(a: List[Str]) -> Int", "f([]) == 0 && f([\"a\"]) != 0");
}

#[test]
fn invariants() {
    let e = |item: &str| {
        let items = format!("- f(1) == 1\n\n## Invariants\n\n- {item}");
        parse(&spec("f(a: Int) -> Int", &items))
    };
    let ok = e("for a: Int, b: Int, a > b || f(a) <= f(b)").unwrap();
    assert_eq!(ok.invariants[0].vars.len(), 2);
    assert_error(&e("f(1) == 1").unwrap_err(), 13, 3, "starts with `for");
    assert_error(
        &e("for a: Int f(a) == a").unwrap_err(),
        13,
        14,
        "expected `,`",
    );
    assert_error(
        &e("for a: Int, f(z) == 1").unwrap_err(),
        13,
        17,
        "unknown name `z`",
    );
    assert_error(
        &e("for a: Int, b: Int, c: Int, d: Int, f(a) == 1").unwrap_err(),
        13,
        31,
        "at most 3",
    );
}

#[test]
fn every_problem_is_reported() {
    let text = spec("f(a: Int) -> Int", "- f(1, 2) == 1\n- f(\"a\") == 1");
    assert_eq!(parse(&text).unwrap_err().len(), 2);
}

#[test]
fn floats_must_be_finite() {
    let huge = format!("{}.0", "9".repeat(400));
    let item = format!("- f(1.0) == {huge}");
    let e = parse(&spec("f(a: Float) -> Float", &item)).unwrap_err();
    assert_error(&e, 9, 13, "too large for a Float");
}
