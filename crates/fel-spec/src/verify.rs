//! Runs a module through the gates: source rules, format, build, lint, tests.

use crate::{harness, rules, Spec};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const MANIFEST: &str = "\
[package]
name = \"fel-verify\"
version = \"0.0.0\"
edition = \"2021\"
publish = false

[lib]
doctest = false

[workspace]
";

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
    pub fn new(dir: impl Into<PathBuf>) -> Result<Self, String> {
        let dir = dir.into();
        let make = || {
            fs::create_dir_all(dir.join("crate/src"))?;
            write_if_changed(&dir.join(".gitignore"), "*\n")?;
            fs::canonicalize(&dir)
        };
        let dir = make().map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        Ok(Workspace {
            dir,
            compile_timeout: Duration::from_secs(300),
            test_timeout: Duration::from_secs(30),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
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
        let lock = File::create(self.dir.join("lock")).map_err(|e| e.to_string())?;
        lock.lock().map_err(|e| e.to_string())?;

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
        write("src/main.rs", &harness::program(spec))?;
        write("src/module.rs", code)?;

        let format = self.tool("rustfmt", &["--edition", "2021", "src/module.rs"])?;
        if let Some(message) = format {
            report.failures.push(unplaced(Gate::Format, message));
            return Ok(report);
        }
        report.code = fs::read_to_string(krate.join("src/module.rs")).map_err(|e| e.to_string())?;

        let color = ["--quiet", "--color", "never"];
        let build = [&["check", "--lib"], &color[..]].concat();
        let lint = [&["clippy", "--lib"], &color[..], &["--", "-D", "warnings"]].concat();
        for (gate, args) in [(Gate::Build, build), (Gate::Lint, lint)] {
            if let Some(message) = self.tool("cargo", &args)? {
                report.failures.push(unplaced(gate, message));
                return Ok(report);
            }
        }
        if let Some(message) = self.tool("cargo", &[&["build"], &color[..]].concat())? {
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
        match out.status {
            Some(s) if s.success() => Ok(None),
            Some(_) if out.stderr.contains("is not installed") => Err(out.stderr),
            Some(_) => Ok(Some(shorten(out.stderr.trim()))),
            None => Ok(Some(format!(
                "`{program} {}` took longer than {:?}",
                args[0], self.compile_timeout
            ))),
        }
    }

    fn run_tests(&self) -> Result<Vec<Failure>, String> {
        let exe = format!("target/debug/fel-verify{}", std::env::consts::EXE_SUFFIX);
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
            let message = match out.status {
                None => format!("still running after {:?}", self.test_timeout),
                Some(status) => format!("the test program crashed ({status})"),
            };
            fail(current, message);
        }
        Ok(failures)
    }

    /// Runs a command with a time limit. `status` is `None` if it ran out of time.
    fn run(&self, mut cmd: Command, limit: Duration) -> Result<Output, String> {
        let program = cmd.get_program().to_string_lossy().into_owned();
        // Files, because a full pipe would block the child.
        let (out, err) = (self.dir.join("stdout"), self.dir.join("stderr"));
        let create = |p: &Path| File::create(p).map_err(|e| e.to_string());
        let mut child = cmd
            .current_dir(self.dir.join("crate"))
            .stdin(Stdio::null())
            .stdout(create(&out)?)
            .stderr(create(&err)?)
            .spawn()
            .map_err(|e| format!("cannot run {program}: {e}"))?;
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break Some(status);
            }
            if start.elapsed() > limit {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let read = |p: &Path| {
            let bytes = fs::read(p).map_err(|e| e.to_string())?;
            Ok::<_, String>(String::from_utf8_lossy(&bytes).into_owned())
        };
        Ok(Output {
            status,
            stdout: read(&out)?,
            stderr: read(&err)?,
        })
    }
}

struct Output {
    status: Option<ExitStatus>,
    stdout: String,
    stderr: String,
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
