use clap::Subcommand;
use fel_spec::{Failure, Place, Spec, Workspace};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Subcommand)]
pub enum SpecCmd {
    /// Validate spec files.
    Check {
        #[arg(required = true)]
        specs: Vec<PathBuf>,
    },
    /// Check a Rust module against the examples in a spec.
    Test {
        spec: PathBuf,
        /// The module to check.
        #[arg(long)]
        code: PathBuf,
    },
}

pub fn run(cmd: SpecCmd) -> ExitCode {
    let ok = match cmd {
        SpecCmd::Check { specs } => check(&specs),
        SpecCmd::Test { spec, code } => report_errors(test(&spec, &code)),
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Reads a spec, printing every problem it has.
fn load(path: &Path) -> Option<Spec> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", path.display());
            return None;
        }
    };
    match fel_spec::parse(&text) {
        Ok(spec) => Some(spec),
        Err(problems) => {
            for p in problems {
                eprintln!("{}:{p}", path.display());
            }
            None
        }
    }
}

fn check(paths: &[PathBuf]) -> bool {
    let mut ok = true;
    for path in paths {
        match load(path) {
            Some(spec) => println!(
                "{}: ok ({} examples, {} invariants)",
                path.display(),
                spec.examples.len(),
                spec.invariants.len()
            ),
            None => ok = false,
        }
    }
    ok
}

fn report_errors(result: Result<bool, String>) -> bool {
    result.unwrap_or_else(|e| {
        eprintln!("error: {e}");
        false
    })
}

/// The scratch directory for a spec: `.fel` beside it.
fn workspace(spec: &Path) -> Result<Workspace, String> {
    Workspace::new(spec.with_file_name(".fel"))
}

fn print_failure(f: &Failure, spec: &Path, code: &Path) {
    match f.place {
        Place::Spec(line) => eprint!("{}:{line}: ", spec.display()),
        Place::Module(line) => eprint!("{}:{line}: ", code.display()),
        Place::Unknown => {}
    }
    eprintln!("{} failed: {}", f.gate, f.message);
}

fn test(path: &Path, code_path: &Path) -> Result<bool, String> {
    let Some(spec) = load(path) else {
        return Ok(false);
    };
    let code = std::fs::read_to_string(code_path)
        .map_err(|e| format!("cannot read {}: {e}", code_path.display()))?;
    let report = workspace(path)?.verify(&spec, &code)?;
    for f in &report.failures {
        print_failure(f, path, code_path);
    }
    if report.passed() {
        println!("{}: passed", code_path.display());
    }
    Ok(report.passed())
}
