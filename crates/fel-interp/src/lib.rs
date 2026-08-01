pub mod builtins;
pub mod date;
pub mod display;
pub mod env;
pub mod eval;
pub mod generator;
pub mod http;
pub mod importer;
pub mod operator;
pub mod signal;
pub mod value;

use std::path::PathBuf;

// ── Engine ────────────────────────────────────────────────────────────────────

/// Embeddable interpreter engine.
///
/// Stdlib-dir resolution order (first hit wins):
///   1. Set explicitly via `Engine::with_stdlib_dir`.
///   2. `FEL_STDLIB` environment variable.
///   3. `./stdlib` relative to the current working directory (CLI fallback).
///
/// Packages-dir resolution order (first hit wins):
///   1. Set explicitly via `Engine::with_dirs`.
///   2. `FEL_PACKAGES` environment variable.
///   3. `./packages` relative to the current working directory (CLI fallback).
pub struct Engine {
    stdlib_dir: PathBuf,
    packages_dir: PathBuf,
}

impl Engine {
    /// Create an Engine whose stdlib_dir and packages_dir are resolved at construction time.
    pub fn new() -> Self {
        Engine {
            stdlib_dir: resolve_stdlib_dir(),
            packages_dir: resolve_packages_dir(),
        }
    }

    /// Create an Engine with an explicit stdlib directory (used in tests and
    /// embedders that know the layout at compile time).
    pub fn with_stdlib_dir(dir: impl Into<PathBuf>) -> Self {
        Engine {
            stdlib_dir: dir.into(),
            packages_dir: resolve_packages_dir(),
        }
    }

    /// Create an Engine with explicit stdlib and packages directories.
    pub fn with_dirs(stdlib_dir: impl Into<PathBuf>, packages_dir: impl Into<PathBuf>) -> Self {
        Engine {
            stdlib_dir: stdlib_dir.into(),
            packages_dir: packages_dir.into(),
        }
    }

    /// Run `src`, writing display output to `out`.
    /// Returns `Err(message)` on parse or runtime errors.
    pub fn run(&self, src: &str, out: &mut impl std::io::Write) -> Result<(), String> {
        run_source_with_dirs(src, out, &self.stdlib_dir, &self.packages_dir)
    }

    /// Convenience: run `src` and return captured output as a String.
    pub fn run_capture(&self, src: &str) -> Result<String, String> {
        let mut buf = Vec::new();
        self.run(src, &mut buf)?;
        Ok(String::from_utf8(buf).unwrap_or_default())
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

// ── run_source ────────────────────────────────────────────────────────────────

/// Parse and evaluate `src`, writing display output to `out`.
/// stdlib_dir and packages_dir are resolved via env vars / cwd defaults.
pub fn run_source(src: &str, out: &mut impl std::io::Write) -> Result<(), String> {
    run_source_with_dirs(src, out, &resolve_stdlib_dir(), &resolve_packages_dir())
}

fn run_source_with_dirs(
    src: &str,
    out: &mut impl std::io::Write,
    stdlib_dir: &std::path::Path,
    packages_dir: &std::path::Path,
) -> Result<(), String> {
    let (program, errors) = fel_parser::parse(src);
    if !errors.is_empty() {
        let msg = errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("parse error: {}", msg));
    }
    // Buffer output internally (a shared Vec<u8> satisfies 'static for
    // Box<dyn Write>), then drain it to `out` after execution.
    let buf = SharedWriter::new();
    let mut interp = eval::Interp::new_with_dirs(
        Box::new(buf.clone()),
        stdlib_dir.to_path_buf(),
        packages_dir.to_path_buf(),
    );
    let result = match interp.eval_program(&program) {
        Ok(_) => Ok(()),
        Err(signal::Signal::Return(_)) => Ok(()),
        Err(signal::Signal::Error(m)) => Err(m),
        Err(other) => Err(format!("unexpected signal: {:?}", other)),
    };
    // Flush buffered output to the caller's writer regardless of error.
    let _ = out.write_all(&buf.bytes());
    result
}

/// Resolve the stdlib directory.
fn resolve_stdlib_dir() -> PathBuf {
    if let Ok(p) = std::env::var("FEL_STDLIB") {
        return PathBuf::from(p);
    }
    PathBuf::from("./stdlib")
}

/// Resolve the packages directory.
fn resolve_packages_dir() -> PathBuf {
    if let Ok(p) = std::env::var("FEL_PACKAGES") {
        return PathBuf::from(p);
    }
    PathBuf::from("./packages")
}

// ── SharedWriter ──────────────────────────────────────────────────────────────

/// An `Arc<Mutex<Vec<u8>>>` that implements `Write + Send + 'static`, so it can
/// be boxed into `Interp::output` while the spawner keeps a handle to read the
/// bytes back out.
#[derive(Clone)]
pub(crate) struct SharedWriter(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl SharedWriter {
    pub(crate) fn new() -> Self {
        SharedWriter(std::sync::Arc::new(std::sync::Mutex::new(Vec::new())))
    }

    /// Snapshot of everything written so far.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }
}

impl std::io::Write for SharedWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
