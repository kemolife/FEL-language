//! Lazy sequences and user-defined generators.

use super::{eval_str, run_capture};
use crate::generator;

#[test]
fn lazy_range_via_take_and_to_array() {
    // lazy_range(0,5) → take 3 → [0, 1, 2]; to_array(lazy_range(100,103)) → [100, 101, 102]
    assert_eq!(
        run_capture("display(take(lazy_range(0,5), 3));"),
        "[0, 1, 2]\n"
    );
    assert_eq!(
        run_capture("display(to_array(lazy_range(100,103)));"),
        "[100, 101, 102]\n"
    );
}

#[test]
fn count_from_is_infinite_but_take_bounds_it() {
    assert_eq!(
        run_capture("display(take(count_from(1), 4));"),
        "[1, 2, 3, 4]\n"
    );
    assert_eq!(
        run_capture("display(take(count_from(0, 2), 5));"),
        "[0, 2, 4, 6, 8]\n"
    );
}

#[test]
fn for_in_over_lazy_range() {
    assert_eq!(
        run_capture("for (n in lazy_range(0,3)) { display(n); }"),
        "0\n1\n2\n"
    );
}

#[test]
fn lazy_range_is_reiterable() {
    // same generator value looped twice → same sequence twice
    assert_eq!(
        run_capture(
            "let r = lazy_range(0,2); for (x in r) { display(x); } for (x in r) { display(x); }"
        ),
        "0\n1\n0\n1\n"
    );
}

#[test]
fn take_on_array_still_works() {
    assert_eq!(
        run_capture("display(take([10,20,30,40], 2));"),
        "[10, 20]\n"
    );
}

// ── Task 3: user generator tests (G-Task 3) ──────────────────────────────

#[test]
fn user_generator_finite() {
    // squares(n): yields i*i for i in 1..=n
    let src = "let squares = fn(n) { let i = 1; while (i <= n) { yield i * i; i = i + 1; } }; display(to_array(squares(4)));";
    assert_eq!(run_capture(src), "[1, 4, 9, 16]\n");
}

#[test]
fn user_generator_infinite_take() {
    let src = "let naturals = fn() { let i = 0; while (true) { yield i; i = i + 1; } }; display(to_array(take(naturals(), 5)));";
    assert_eq!(run_capture(src), "[0, 1, 2, 3, 4]\n");
}

#[test]
fn contains_yield_detection() {
    use generator::contains_yield;

    // Parse "fn() { yield 1; }" and extract the function body.
    // contains_yield on the body should be true.
    let (prog, errs) = fel_parser::parse("fn() { yield 1; }");
    assert!(errs.is_empty(), "parse errors: {:?}", errs);
    let func_body = match &prog.stmts[0] {
        fel_ast::Stmt::Expr { expr, .. } => match expr {
            fel_ast::Expr::Func { body, .. } => body,
            _ => panic!("expected Func expr"),
        },
        _ => panic!("expected Expr stmt"),
    };
    assert!(
        contains_yield(func_body),
        "direct yield inside function body should be detected"
    );

    // A function whose body contains a nested fn that yields:
    // "fn() { fn() { yield 1; } }" — outer body should NOT detect yield
    let (prog2, errs2) = fel_parser::parse("fn() { fn() { yield 1; }; }");
    assert!(errs2.is_empty(), "parse errors: {:?}", errs2);
    let outer_body = match &prog2.stmts[0] {
        fel_ast::Stmt::Expr { expr, .. } => match expr {
            fel_ast::Expr::Func { body, .. } => body,
            _ => panic!("expected Func expr"),
        },
        _ => panic!("expected Expr stmt"),
    };
    assert!(
        !contains_yield(outer_body),
        "yield inside nested Func should NOT be detected at outer level"
    );

    // Empty block — no yield
    let empty_block = fel_ast::Block { stmts: vec![] };
    assert!(
        !contains_yield(&empty_block),
        "empty block should not contain yield"
    );
}

#[test]
fn yield_outside_generator_errors() {
    let r = eval_str("yield 5");
    assert!(r.unwrap_err().contains("yield outside of a generator"));
}

// Regression test: nested generators must not corrupt the yielder stack.
// Before the fix, the inner generator's suspended yielder stayed on top of
// the thread-local stack, so the outer generator's `yield x` called suspend
// on the WRONG (already-suspended) coroutine → undefined behavior / crash.
// After the fix, each `yield` pops its own yielder, suspends, then pushes it
// back, keeping the invariant "top of stack = currently-running coroutine".
#[test]
fn nested_generator_outer_yields_from_inner() {
    let src = r#"
        let inner = fn() { let i = 0; while (i < 3) { yield i; i = i + 1; } };
        let outer = fn() { for (x in inner()) { yield x * 10; } };
        display(to_array(outer()));
    "#;
    assert_eq!(run_capture(src), "[0, 10, 20]\n");
}
