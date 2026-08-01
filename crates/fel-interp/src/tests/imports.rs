//! `import` resolution against the real `stdlib/` and `packages/` trees.

use crate::Engine;

fn engine_with_real_stdlib() -> Engine {
    // Locate the repo stdlib/ using CARGO_MANIFEST_DIR at compile time.
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let stdlib = manifest.join("../../stdlib");
    Engine::with_stdlib_dir(stdlib)
}

fn engine_with_real_dirs() -> Engine {
    // Locate both stdlib/ and packages/ using CARGO_MANIFEST_DIR at compile time.
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let stdlib = manifest.join("../../stdlib");
    let packages = manifest.join("../../packages");
    Engine::with_dirs(stdlib, packages)
}

fn run_capture_with_pkgs(src: &str) -> String {
    engine_with_real_dirs()
        .run_capture(src)
        .expect("should not error")
}

fn run_source_with_pkgs(src: &str) -> Result<String, String> {
    engine_with_real_dirs().run_capture(src)
}

#[test]
fn stdlib_string_upper_via_import() {
    // stdlib/string.fel wraps builtins; use string.upper which calls upper().
    let engine = engine_with_real_stdlib();
    let out = engine
        .run_capture(r#"import "stdlib/string"; display(string.upper("hello"));"#)
        .expect("should not error");
    assert_eq!(out, "HELLO\n");
}

#[test]
fn stdlib_math_pi_via_import() {
    // stdlib/math.fel exposes math.pi as a float literal.
    let engine = engine_with_real_stdlib();
    let out = engine
        .run_capture(r#"import "stdlib/math"; display(to_str(math.pi));"#)
        .expect("should not error");
    // 3.14159265358979 stored as Float; display via to_str then display
    assert!(out.starts_with("3.14159"), "unexpected output: {}", out);
}

#[test]
fn package_import_missing_errors_with_message() {
    let engine = engine_with_real_stdlib();
    let err = engine
        .run_capture(r#"import "nonexistent_pkg_xyz";"#)
        .expect_err("missing package import should error");
    assert!(
        err.contains("package not found"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn import_date_package_runs() {
    // date.add is deterministic
    let out = run_capture_with_pkgs("import \"date\"\ndisplay(date.add(1000, 1));");
    assert_eq!(out, "1001\n");
    // date.format with a fixed timestamp
    let out2 =
        run_capture_with_pkgs("import \"date\"\ndisplay(date.format(1735689600, \"Y-m-d\"));");
    assert_eq!(out2, "2025-01-01\n");
}

#[test]
fn import_unknown_package_errors() {
    let r = run_source_with_pkgs("import \"nonexistent_pkg\"\n");
    assert!(r.unwrap_err().contains("package not found"));
}
