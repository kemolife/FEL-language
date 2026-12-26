use clap::Subcommand;
use fel_spec::{Builder, ClaudeCli, Failure, Outcome, Place, Spec, Workspace};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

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
        /// The module to check. Defaults to the generated one.
        #[arg(long)]
        code: Option<PathBuf>,
    },
    /// Generate the Rust modules for specs that changed, with the local Claude CLI.
    Build {
        #[arg(required = true)]
        specs: Vec<PathBuf>,
        /// Defaults to the model in the lockfile, or `sonnet` for a new spec.
        #[arg(long)]
        model: Option<String>,
        /// Never call the model. Fail if anything is out of date.
        #[arg(long, conflicts_with = "force")]
        locked: bool,
        /// Generate again even if nothing changed, and overwrite edited files.
        #[arg(long)]
        force: bool,
        /// Write the module from scratch, without showing the model the current one.
        #[arg(long)]
        fresh: bool,
        /// How many times to ask the model before giving up.
        #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u8).range(1..=10))]
        attempts: u8,
    },
}

pub fn run(cmd: SpecCmd) -> ExitCode {
    let ok = match cmd {
        SpecCmd::Check { specs } => check(&specs),
        SpecCmd::Test { spec, code } => report_errors(test(&spec, code)),
        SpecCmd::Build {
            specs,
            model,
            locked,
            force,
            fresh,
            attempts,
        } => {
            let mut ok = true;
            for spec in &specs {
                ok &= report_errors(build(spec, |provider, workspace| Builder {
                    provider,
                    model: model.clone(),
                    workspace,
                    locked,
                    force,
                    fresh,
                    max_attempts: attempts.into(),
                }));
            }
            ok
        }
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Reads a spec and its text, printing every problem it has.
fn load(path: &Path) -> Option<(String, Spec)> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", path.display());
            return None;
        }
    };
    match fel_spec::parse(&text) {
        Ok(spec) => Some((text, spec)),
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
            Some((_, spec)) => println!(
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

fn test(path: &Path, code_path: Option<PathBuf>) -> Result<bool, String> {
    let Some((_, spec)) = load(path) else {
        return Ok(false);
    };
    let code_path = code_path.unwrap_or_else(|| fel_spec::module_path(path, &spec));
    let code = std::fs::read_to_string(&code_path)
        .map_err(|e| format!("cannot read {}: {e}", code_path.display()))?;
    let report = workspace(path)?.verify(&spec, &code)?;
    for f in &report.failures {
        print_failure(f, path, &code_path);
    }
    if report.passed() {
        println!("{}: passed", code_path.display());
    }
    Ok(report.passed())
}

fn build(
    path: &Path,
    builder: impl for<'a> Fn(&'a ClaudeCli, Workspace) -> Builder<'a>,
) -> Result<bool, String> {
    let Some((source, spec)) = load(path) else {
        return Ok(false);
    };
    let workspace = workspace(path)?;
    let provider = ClaudeCli {
        // Lets tests and unusual installs point at another program.
        program: std::env::var("FEL_CLAUDE").unwrap_or_else(|_| "claude".to_string()),
        timeout: Duration::from_secs(300),
        dir: workspace.model_dir(),
    };
    match builder(&provider, workspace).build(path, &source, &spec)? {
        Outcome::UpToDate { path } => {
            println!("{}: up to date", path.display());
            Ok(true)
        }
        Outcome::Rechecked { path } => {
            println!("{}: passes the new checks", path.display());
            Ok(true)
        }
        Outcome::Built {
            path,
            model,
            attempts,
            changed_lines,
        } => {
            let changed = changed_lines.map_or(String::new(), |n| format!(", lines changed: {n}"));
            println!(
                "{}: built with {model} (attempts: {attempts}{changed})",
                path.display()
            );
            Ok(true)
        }
        Outcome::Rejected {
            attempts,
            repeated,
            log,
        } => {
            let last = attempts.last().map_or(&[][..], |a| &a.failures);
            for f in last {
                print_failure(f, path, Path::new("generated code"));
            }
            let why = if repeated {
                "the model repeated code that had already failed"
            } else {
                "no attempt passed"
            };
            eprintln!(
                "{}: {why} (attempts: {}); nothing was written. See {}",
                path.display(),
                attempts.len(),
                log.display()
            );
            Ok(false)
        }
    }
}
