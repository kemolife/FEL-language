use std::path::PathBuf;
use std::process::Command;

fn tool_present(name: &str) -> bool {
    Command::new(name).arg("--version").output().is_ok()
}

#[test]
fn spike_links_and_runs_printing_42() {
    if !tool_present("cc") {
        eprintln!("skipping: no cc linker");
        return;
    }
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let obj = out_dir.join("spike.o");
    fel_compiler::build_spike_object(&obj).expect("emit object");

    // Locate the fel-runtime staticlib built by cargo for this profile.
    // It lives under target/<profile>/libfel_runtime.a (deps dir on some setups).
    let runtime = find_runtime_staticlib().expect("libfel_runtime.a built");

    let bin = out_dir.join("spike_bin");
    let status = Command::new("cc")
        .arg(&obj)
        .arg(&runtime)
        .arg("-o")
        .arg(&bin)
        .status()
        .expect("link");
    assert!(status.success(), "link failed");

    let output = Command::new(&bin).output().expect("run");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "42\n");
}

/// Search the cargo target dir for libfel_runtime.a.
///
/// Cargo versions differ on where CARGO_TARGET_TMPDIR lives:
///   - Newer: target/tmp/  (flat, no profile subdir)
///   - Older: target/<profile>/tmp/<crate>/
///
/// We walk up from the tmp dir checking common profile names as well, so the
/// finder works under both layouts.
fn find_runtime_staticlib() -> Option<PathBuf> {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    // Walk up to 4 parent directories and check each level plus profile siblings.
    let mut dir = tmp.as_path();
    for _ in 0..4 {
        // Check the current dir directly and in deps/.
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
        match dir.parent() {
            Some(p) => dir = p,
            None => break,
        }
    }
    None
}
