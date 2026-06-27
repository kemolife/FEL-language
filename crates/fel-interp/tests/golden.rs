// Golden run-tests: execute each example .fel program through the Rust
// interpreter and assert the stdout byte-matches the PHP interpreter reference.
//
// Golden strings were captured with:
//     php bin/fel examples/<name>.fel 2>/dev/null
// (the `2>/dev/null` drops the unrelated PHP amqp startup warning on stderr).
//
// DO NOT edit the golden strings — they are the PHP reference.
// Fix interpreter/builtins/formatting if a mismatch is found.

use fel_interp::Engine;

fn stdlib_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../stdlib")
}

fn examples_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
}

fn run_example(name: &str) -> Result<String, String> {
    let path = examples_dir().join(format!("{}.fel", name));
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
    let engine = Engine::with_stdlib_dir(stdlib_dir());
    engine.run_capture(&src)
}

// ── Golden strings (PHP reference output) ────────────────────────────────────

const GOLDEN_01_HELLO: &str = "\
Hello from FEL!
The year is 2026
7 + 3  = 10
7 - 3  = 4
7 * 3  = 21
7 / 3  = 2
7 % 3  = 1
counter = 2
";

const GOLDEN_02_FIBONACCI: &str = "\
Recursive Fibonacci (first 10):
0 -> 0
1 -> 1
2 -> 1
3 -> 2
4 -> 3
5 -> 5
6 -> 8
7 -> 13
8 -> 21
9 -> 34

Iterative Fibonacci (first 10):
0 -> 0
1 -> 1
2 -> 1
3 -> 2
4 -> 3
5 -> 5
6 -> 8
7 -> 13
8 -> 21
9 -> 34
";

const GOLDEN_03_FIZZBUZZ: &str = "\
1
2
Fizz
4
Buzz
Fizz
7
8
Fizz
Buzz
11
Fizz
13
14
FizzBuzz
16
17
Fizz
19
Buzz
";

const GOLDEN_04_HIGHER_ORDER: &str = "\
Numbers: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
Doubled: [2, 4, 6, 8, 10, 12, 14, 16, 18, 20]
Squared: [1, 4, 9, 16, 25, 36, 49, 64, 81, 100]
Evens:   [2, 4, 6, 8, 10]
Sum:     55
Product: 3628800
Sum of squares of evens: 220
";

const GOLDEN_05_STRINGS: &str = "Original:  '  The quick brown fox  '\n\
trim:      'The quick brown fox'\n\
upper:       THE QUICK BROWN FOX  \n\
lower:       the quick brown fox  \n\
split:     [The, quick, brown, fox]\n\
word count: 4\n\
join (-):  The-quick-brown-fox\n\
contains 'fox'?  true\n\
contains 'cat'?  false\n\
\n\
--- stdlib/string ---\n\
replace:     hello FEL\n\
repeat:      ==========\n\
starts_with: true\n\
ends_with:   true\n";

const GOLDEN_06_DATA: &str = "\
--- Users ---
ALICE: age 30, Berlin
BOB: age 25, Lisbon
CAROL: age 35, Berlin

--- Scores sorted (high to low) ---
Carol: 95
Alice: 88
Bob: 72

All cities:    [Berlin, Lisbon, Berlin, Oslo, Lisbon]
Unique cities: [Berlin, Lisbon, Oslo]
Sorted cities: [Berlin, Berlin, Lisbon, Lisbon, Oslo]
";

const GOLDEN_07_CLOSURES: &str = "\
counter() -> 1
counter() -> 2
counter() -> 3
other()   -> 1
counter() -> 4

add5(10)   -> 15
add100(10) -> 110
";

const GOLDEN_08_MATH: &str = "\
pi = 3.1415926535898
e  = 2.718281828459
sqrt(2)  = 1.4142135623731
sqrt(144)= 12.0
2 ^ 10   = 1024
Circle area (r=5) = 78.539816339745
Hypotenuse of 3-4 triangle = 5.0
floor(3.7) = 3
ceil(3.2)  = 4
round(3.5) = 4
abs(-9)    = 9
";

const GOLDEN_10_JSON: &str = r#"Raw JSON:
{"name": "Alice", "age": 30, "languages": ["FEL", "PHP"]}

Decoded fields:
name:      Alice
age:       30
languages: [FEL, PHP]

Re-encoded JSON:
{"name":"Alice","age":31,"languages":["FEL","PHP"],"active":true}

Encoded report:
{"total":3,"items":["a","b","c"]}
"#;

const GOLDEN_13_STRUCTS: &str = "\
p.x = 3
dist = 5.0
scaled.y = 8
true
";

const GOLDEN_14_CONTROL_FLOW: &str = "\
sum of odds 1..10 = 25
negative
zero
positive
two
many
";

// ── Tests ─────────────────────────────────────────────────────────────────────

#[test]
fn golden_01_hello() {
    let got = run_example("01_hello").expect("01_hello should not error");
    assert_eq!(got, GOLDEN_01_HELLO, "01_hello mismatch");
}

#[test]
fn golden_02_fibonacci() {
    let got = run_example("02_fibonacci").expect("02_fibonacci should not error");
    assert_eq!(got, GOLDEN_02_FIBONACCI, "02_fibonacci mismatch");
}

#[test]
fn golden_03_fizzbuzz() {
    let got = run_example("03_fizzbuzz").expect("03_fizzbuzz should not error");
    assert_eq!(got, GOLDEN_03_FIZZBUZZ, "03_fizzbuzz mismatch");
}

#[test]
fn golden_04_higher_order() {
    let got = run_example("04_higher_order").expect("04_higher_order should not error");
    assert_eq!(got, GOLDEN_04_HIGHER_ORDER, "04_higher_order mismatch");
}

#[test]
fn golden_05_strings() {
    let got = run_example("05_strings").expect("05_strings should not error");
    assert_eq!(got, GOLDEN_05_STRINGS, "05_strings mismatch");
}

#[test]
fn golden_06_data() {
    let got = run_example("06_data").expect("06_data should not error");
    assert_eq!(got, GOLDEN_06_DATA, "06_data mismatch");
}

#[test]
fn golden_07_closures() {
    let got = run_example("07_closures").expect("07_closures should not error");
    assert_eq!(got, GOLDEN_07_CLOSURES, "07_closures mismatch");
}

#[test]
fn golden_08_math() {
    let got = run_example("08_math").expect("08_math should not error");
    assert_eq!(got, GOLDEN_08_MATH, "08_math mismatch");
}

#[test]
fn golden_10_json() {
    let got = run_example("10_json").expect("10_json should not error");
    assert_eq!(got, GOLDEN_10_JSON, "10_json mismatch");
}

#[test]
fn golden_13_structs() {
    let got = run_example("13_structs").expect("13_structs should not error");
    assert_eq!(got, GOLDEN_13_STRUCTS, "13_structs mismatch");
}

#[test]
fn golden_14_control_flow() {
    let got = run_example("14_control_flow").expect("14_control_flow should not error");
    assert_eq!(got, GOLDEN_14_CONTROL_FLOW, "14_control_flow mismatch");
}

// ── Generator examples: must error with "generators not yet supported" ────────

#[test]
fn golden_11_generators_errors_with_not_supported() {
    let result = run_example("11_generators");
    match result {
        Err(msg) => assert!(
            msg.contains("generators not yet supported"),
            "expected 'generators not yet supported' in error, got: {}",
            msg
        ),
        Ok(out) => panic!(
            "11_generators should have errored with 'generators not yet supported', but succeeded with output:\n{}",
            out
        ),
    }
}

#[test]
fn golden_15_generators_errors_errors_with_not_supported() {
    let result = run_example("15_generators_errors");
    match result {
        Err(msg) => assert!(
            msg.contains("generators not yet supported"),
            "expected 'generators not yet supported' in error, got: {}",
            msg
        ),
        Ok(out) => panic!(
            "15_generators_errors should have errored with 'generators not yet supported', but succeeded with output:\n{}",
            out
        ),
    }
}
