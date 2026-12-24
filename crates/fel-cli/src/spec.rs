use clap::Subcommand;
use fel_spec::Spec;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Subcommand)]
pub enum SpecCmd {
    /// Validate spec files.
    Check {
        #[arg(required = true)]
        specs: Vec<PathBuf>,
    },
}

pub fn run(cmd: SpecCmd) -> ExitCode {
    let ok = match cmd {
        SpecCmd::Check { specs } => check(&specs),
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
