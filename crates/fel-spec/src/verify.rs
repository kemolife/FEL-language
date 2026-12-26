//! Runs a module through the gates: source rules, format, build, lint, tests.

use crate::lock::sha256;
use crate::process::{self, End, Output, MAX_OUTPUT};
use crate::{harness, rules, Spec};
use std::fs::{self, File, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const MANIFEST: &str = "\
[package]
name = \"fel-verify\"
version = \"0.0.0\"
edition = \"2021\"
publish = false

[lib]
doctest = false

[workspace]
members = [\"runner\"]
";

/// A separate crate, so that the module cannot use the test dependencies.
const RUNNER_MANIFEST: &str = "\
[package]
name = \"fel-verify-runner\"
version = \"0.0.0\"
edition = \"2021\"
publish = false

[dependencies]
fel-verify = { path = \"..\" }
proptest = { version = \"=1.12.0\", default-features = false, features = [\"std\"] }
";

const LOCKFILE: &str = include_str!("../template/Cargo.lock");

/// Changes whenever the code that decides if a module passes does.
pub(crate) fn version() -> String {
    let parts = [
        include_str!("expr.rs"),
        include_str!("harness.rs"),
        include_str!("rules.rs"),
        include_str!("signature.rs"),
        include_str!("verify.rs"),
        include_str!("../template/property.rs"),
        include_str!("../template/support.rs"),
        LOCKFILE,
    ];
    sha256(&parts.concat())
}

const MAX_MESSAGE: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Rules,
    Format,
    Build,
    Lint,
    Tests,
}

impl std::fmt::Display for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Gate::Rules => "source rules",
            Gate::Format => "format",
            Gate::Build => "build",
            Gate::Lint => "clippy",
            Gate::Tests => "tests",
        })
    }
}

/// Where a failure was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Spec(usize),
    Module(usize),
    /// The message itself says where.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub gate: Gate,
    pub place: Place,
    pub message: String,
}

/// The result of the gates. Later gates do not run after one fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The module, formatted if it got that far.
    pub code: String,
    pub failures: Vec<Failure>,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// A scratch directory, normally `.fel`, that git ignores.
pub struct Workspace {
    dir: PathBuf,
    pub compile_timeout: Duration,
    pub test_timeout: Duration,
}

impl Workspace {
    /// Nothing is written until the first build or test.
    pub fn new(dir: impl Into<PathBuf>) -> Result<Self, String> {
        let dir = dir.into();
        let dir = std::path::absolute(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Workspace {
            dir,
            compile_timeout: Duration::from_secs(300),
            test_timeout: Duration::from_secs(30),
        })
    }

    fn create(&self) -> std::io::Result<()> {
        fs::create_dir_all(self.dir.join("crate/src"))?;
        fs::create_dir_all(self.dir.join("crate/runner/src"))?;
        write_if_changed(&self.dir.join(".gitignore"), "*\n")
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A directory for the files of a model call, outside any project settings.
    pub fn model_dir(&self) -> PathBuf {
        self.dir.join("model")
    }

    /// Runs every gate. `Err` means that the gates could not run at all.
    pub fn verify(&self, spec: &Spec, code: &str) -> Result<Report, String> {
        let mut report = Report {
            code: code.to_string(),
            failures: Vec::new(),
        };
        for (line, message) in rules::check(code, &spec.signature.name) {
            report.failures.push(Failure {
                gate: Gate::Rules,
                place: Place::Module(line),
                message,
            });
        }
        if !report.passed() {
            return Ok(report);
        }

        // One run at a time: they share a crate and a target directory.
        self.exclusive("gates", || self.run_gates(spec, code, report))
    }

    /// Runs `work` while no other process holds the same lock.
    pub(crate) fn exclusive<T>(
        &self,
        name: &str,
        work: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        self.create()
            .map_err(|e| format!("cannot create {}: {e}", self.dir.display()))?;
        let path = self.dir.join(format!("{name}.lock"));
        let guard = File::create(path).map_err(|e| e.to_string())?;
        match guard.try_lock() {
            Err(TryLockError::WouldBlock) => {
                eprintln!("waiting for another `fel spec` in {}", self.dir.display());
                guard.lock().map_err(|e| e.to_string())?;
            }
            other => other.map_err(|e| e.to_string())?,
        }
        work()
    }

    fn run_gates(&self, spec: &Spec, code: &str, mut report: Report) -> Result<Report, String> {
        let krate = self.dir.join("crate");
        let write = |name: &str, text: &str| {
            write_if_changed(&krate.join(name), text)
                .map_err(|e| format!("cannot write {name}: {e}"))
        };
        write("Cargo.toml", MANIFEST)?;
        // Empty files stop the tools from using settings of a parent directory.
        write("rustfmt.toml", "")?;
        write("clippy.toml", "")?;
        write("src/lib.rs", &harness::library(spec))?;
        write("runner/Cargo.toml", RUNNER_MANIFEST)?;
        write("runner/src/main.rs", &harness::program(spec))?;
        write("Cargo.lock", LOCKFILE)?;
        write("src/module.rs", code)?;

        let format = self.tool("rustfmt", &["--edition", "2021", "src/module.rs"])?;
        if let Some(message) = format {
            report.failures.push(unplaced(Gate::Format, message));
            return Ok(report);
        }
        report.code = fs::read_to_string(krate.join("src/module.rs")).map_err(|e| e.to_string())?;

        let common = ["--quiet", "--locked", "--color", "never"];
        let build = [&["check", "--lib"], &common[..]].concat();
        let lint = [&["clippy", "--lib"], &common[..], &["--", "-D", "warnings"]].concat();
        for (gate, args) in [(Gate::Build, build), (Gate::Lint, lint)] {
            if let Some(message) = self.tool("cargo", &args)? {
                report.failures.push(unplaced(gate, message));
                return Ok(report);
            }
        }
        if let Some(message) = self.tool(
            "cargo",
            &[&["build", "-p", "fel-verify-runner"], &common[..]].concat(),
        )? {
            return Err(format!("the generated tests do not compile:\n{message}"));
        }
        report.failures = self.run_tests()?;
        Ok(report)
    }

    /// Runs a tool in the crate. Returns its output if it fails.
    fn tool(&self, program: &str, args: &[&str]) -> Result<Option<String>, String> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .env("CARGO_TARGET_DIR", self.dir.join("target"))
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env_remove("RUSTC_WRAPPER")
            .env_remove("RUSTC_WORKSPACE_WRAPPER");
        let out = self.run(cmd, self.compile_timeout)?;
        match out.end {
            End::Exit(s) if s.success() => Ok(None),
            End::Exit(_) if out.stderr.contains("is not installed") => Err(out.stderr),
            End::Exit(_) => Ok(Some(shorten(out.stderr.trim()))),
            End::OutOfTime => Ok(Some(format!(
                "`{program} {}` took longer than {:?}",
                args[0], self.compile_timeout
            ))),
            End::TooMuchOutput => Ok(Some(format!(
                "`{program} {}` printed more than {MAX_OUTPUT} bytes",
                args[0]
            ))),
        }
    }

    fn run_tests(&self) -> Result<Vec<Failure>, String> {
        let exe = format!(
            "target/debug/fel-verify-runner{}",
            std::env::consts::EXE_SUFFIX
        );
        let mut cmd = Command::new(self.dir.join(exe));
        cmd.env_clear();
        let out = self.run(cmd, self.test_timeout)?;
        let mut failures = Vec::new();
        let mut fail = |line: usize, message: String| {
            failures.push(Failure {
                gate: Gate::Tests,
                place: Place::Spec(line),
                message,
            })
        };
        let mut current = 0;
        let mut done = false;
        for text in out.stdout.lines() {
            let mut words = text.splitn(3, ' ');
            let word = words.next().unwrap_or_default();
            let line = words.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            match word {
                "run" => current = line,
                "fail" => fail(line, shorten(words.next().unwrap_or_default())),
                "done" => done = true,
                _ => {}
            }
        }
        if !done {
            let message = match out.end {
                End::OutOfTime => format!("still running after {:?}", self.test_timeout),
                End::TooMuchOutput => format!("printed more than {MAX_OUTPUT} bytes"),
                End::Exit(status) => format!("the test program crashed ({status})"),
            };
            fail(current, message);
        }
        Ok(failures)
    }

    fn run(&self, mut cmd: Command, limit: Duration) -> Result<Output, String> {
        cmd.current_dir(self.dir.join("crate"));
        process::run(&mut cmd, &self.dir, "", limit)
    }
}

fn unplaced(gate: Gate, message: String) -> Failure {
    Failure {
        gate,
        place: Place::Unknown,
        message,
    }
}

fn shorten(text: &str) -> String {
    match text.char_indices().nth(MAX_MESSAGE) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_string(),
    }
}

fn write_if_changed(path: &Path, text: &str) -> std::io::Result<()> {
    if fs::read(path).is_ok_and(|old| old == text.as_bytes()) {
        return Ok(());
    }
    File::create(path)?.write_all(text.as_bytes())
}
