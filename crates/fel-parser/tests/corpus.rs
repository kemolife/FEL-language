use fel_parser::parse;
use std::path::PathBuf;

/// Sample programs that together use the whole syntax.
fn programs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/programs")
}

#[test]
fn every_program_parses_without_errors() {
    let dir = programs_dir();
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).expect("programs dir exists") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("fel") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        let (_program, errors) = parse(&src);
        assert!(
            errors.is_empty(),
            "parse errors in {:?}: {:?}",
            path.file_name().unwrap(),
            errors
        );
        checked += 1;
    }
    assert!(
        checked >= 14,
        "expected to check >=14 programs, got {}",
        checked
    );
}

#[test]
fn program_ast_snapshots() {
    let dir = programs_dir();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("fel"))
        .collect();
    entries.sort();

    for path in entries {
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let (program, errors) = parse(&src);
        assert!(errors.is_empty(), "errors in {}: {:?}", name, errors);
        insta::assert_snapshot!(format!("ast_{}", name), program.to_string());
    }
}
