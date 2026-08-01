use std::path::PathBuf;
use std::process::Command;

const GOLDEN: &str = "10\n4\n21\n2\n1\n12.56\n15\n1\n";

fn cc_present() -> bool {
    Command::new("cc").arg("--version").output().is_ok()
}

fn find_runtime() -> Option<PathBuf> {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let mut dir = tmp.as_path();
    for _ in 0..5 {
        if let Some(p) = dir.parent() {
            dir = p;
            for cand in [
                dir.join("libfel_runtime.a"),
                dir.join("deps").join("libfel_runtime.a"),
            ] {
                if cand.exists() {
                    return Some(cand);
                }
            }
            // Also check profile subdirs of the current dir (for flat target/ layout).
            for profile in ["debug", "release"] {
                for cand in [
                    dir.join(profile).join("libfel_runtime.a"),
                    dir.join(profile).join("deps").join("libfel_runtime.a"),
                ] {
                    if cand.exists() {
                        return Some(cand);
                    }
                }
            }
        }
    }
    None
}

#[test]
fn compile_demo_matches_php_golden() {
    if !cc_present() {
        eprintln!("skipping golden test: no cc linker");
        return;
    }
    let runtime = match find_runtime() {
        Some(p) => p,
        None => {
            eprintln!("skipping golden test: build fel-runtime first (cargo build -p fel-runtime)");
            return;
        }
    };

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let src = std::fs::read_to_string(root.join("examples/compile_demo.fel")).unwrap();

    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let obj = tmp.join("compile_demo.o");
    let bin = tmp.join("compile_demo_bin");

    fel_compiler::compile_to_object(&src, &obj).expect("compile to object");
    fel_compiler::link_executable(&obj, &bin, &runtime).expect("link");

    let out = Command::new(&bin).output().expect("run binary");
    assert_eq!(String::from_utf8_lossy(&out.stdout), GOLDEN);
}
