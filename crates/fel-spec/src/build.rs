use crate::lock::{sha256, Entry, Lock};
use crate::prompt::Base;
use crate::provider::{Provider, Request};
use crate::verify::{Place, Report, Workspace};
use crate::{prompt, verify, Spec};
use serde_json::json;
use similar::{ChangeTag, TextDiff};
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_MODEL: &str = "sonnet";
const TARGET: &str = "rust";
const CHECKS_CHANGED: &str = "this version of `fel` has different checks";

pub struct Builder<'a> {
    pub provider: &'a dyn Provider,
    /// `None` keeps the model in the lockfile, or uses the default for a new spec.
    pub model: Option<String>,
    pub workspace: Workspace,
    /// Never call the model. Fail if anything is out of date.
    pub locked: bool,
    /// Generate again even if nothing changed, and overwrite edited files.
    pub force: bool,
    /// Do not show the model the current module.
    pub fresh: bool,
    /// How many times to ask the model, at least once.
    pub max_attempts: usize,
}

#[derive(Debug)]
pub enum Outcome {
    UpToDate {
        path: PathBuf,
    },
    Built {
        path: PathBuf,
        model: String,
        attempts: usize,
        /// Lines added plus lines removed, if there was a module before.
        changed_lines: Option<usize>,
    },
    /// Only the checks in `fel` changed, and the current module passes the new ones.
    Rechecked {
        path: PathBuf,
    },
    /// No attempt passed the gates. The previous module and lock entry are unchanged.
    Rejected {
        attempts: Vec<Report>,
        /// The model returned code that had already failed.
        repeated: bool,
        /// The directory with the attempts.
        log: PathBuf,
    },
}

/// The files that belong to one spec.
struct Files {
    spec_name: String,
    module: PathBuf,
    lock: PathBuf,
}

/// Where the module for a spec goes: `generated/NAME.rs` beside the spec.
pub fn module_path(spec_path: &Path, spec: &Spec) -> PathBuf {
    let module = format!("{}.rs", spec.signature.name);
    spec_path.with_file_name("generated").join(module)
}

impl Files {
    fn new(spec_path: &Path, spec: &Spec) -> Self {
        let name = spec_path.file_name().unwrap_or_default();
        Files {
            spec_name: name.to_string_lossy().into_owned(),
            module: module_path(spec_path, spec),
            lock: spec_path.with_file_name("fel-spec.lock"),
        }
    }

    /// The lockfile entry and the module of the last build.
    fn read(&self, name: &str) -> Result<(Option<Entry>, Option<String>), String> {
        let entry = Lock::read(&self.lock)?.specs.remove(name);
        Ok((entry, read_optional(&self.module)?))
    }

    fn record(&self, name: &str, entry: Entry) -> Result<(), String> {
        let mut lock = Lock::read(&self.lock)?;
        lock.specs.insert(name.to_string(), entry);
        write_file(&self.lock, &lock.text())
    }
}

impl Builder<'_> {
    /// Generates the module for a spec, unless the lockfile shows that nothing
    /// changed. `source` is the text that `spec` came from.
    pub fn build(&self, path: &Path, source: &str, spec: &Spec) -> Result<Outcome, String> {
        let files = Files::new(path, spec);
        let name = &spec.signature.name;
        let (entry, current) = files.read(name)?;
        let stale = self.stale_reason(source, &files, entry.as_ref(), current.as_deref());
        match stale {
            None if !self.force => Ok(Outcome::UpToDate { path: files.module }),
            Some(why) if self.locked => Err(format!("{}: {why}", files.module.display())),
            // One build at a time: they share the files in the workspace and the lockfile.
            _ => self
                .workspace
                .exclusive("build", || self.generate(path, source, spec, files)),
        }
    }

    fn generate(
        &self,
        path: &Path,
        source: &str,
        spec: &Spec,
        files: Files,
    ) -> Result<Outcome, String> {
        let name = &spec.signature.name;
        // Another build may have finished while this one waited.
        let (entry, current) = files.read(name)?;
        if let Some(e) = &entry {
            if e.spec != files.spec_name && path.with_file_name(&e.spec).exists() {
                return Err(format!("`{name}` is already generated from {}", e.spec));
            }
        }
        let stale = self.stale_reason(source, &files, entry.as_ref(), current.as_deref());
        let known = entry.as_ref().map(|e| e.code_sha256.as_str());
        let edited = |c: Option<&str>| c.is_some_and(|c| Some(sha256(c).as_str()) != known);
        // An edited module never passed the gates, so it is not a base to work from.
        let base = match (&current, &entry) {
            (Some(code), Some(e)) if !self.fresh && !edited(Some(code)) => Some(Base {
                code: without_header(code).to_string(),
                spec_diff: read_optional(&self.old_spec(&e.spec_sha256))?
                    .map(|old| diff(&old, source)),
            }),
            _ => None,
        };
        if !self.force {
            if stale.is_none() {
                return Ok(Outcome::UpToDate { path: files.module });
            }
            if edited(current.as_deref()) {
                return Err(format!(
                    "{} was not written by the last build; use --force to overwrite it",
                    files.module.display()
                ));
            }
        }

        let mut attempts: Vec<Report> = Vec::new();
        if let (Some(CHECKS_CHANGED), false, Some(code), Some(entry)) =
            (stale, self.force, &current, &entry)
        {
            let code = without_header(code);
            let report = self.workspace.verify(spec, code)?;
            if report.passed() {
                // A new rustfmt may format it differently.
                let text = with_header(&files.spec_name, &report.code);
                let entry = Entry {
                    verifier_sha256: verify::version(),
                    code_sha256: sha256(&text),
                    ..entry.clone()
                };
                write_file(&files.module, &text)?;
                files.record(name, entry)?;
                return Ok(Outcome::Rechecked { path: files.module });
            }
            if !self.fresh {
                // The model sees why the current module does not pass any more.
                attempts.push(report);
            }
        }
        let earlier = attempts.len();

        let model = self
            .model
            .clone()
            .or_else(|| entry.as_ref().map(|e| e.model.clone()))
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());
        let log = AttemptLog::new(self.workspace.dir(), name)?;
        let (report, answered_by) = loop {
            let answer = self.provider.generate(&Request {
                system: &prompt::system(),
                prompt: &prompt::next(source, spec, base.as_ref(), &attempts),
                model: &model,
            })?;
            let report = self.workspace.verify(spec, &answer.code)?;
            log.write(attempts.len() - earlier + 1, &answer.model, &report)?;
            if report.passed() {
                break (report, answer.model);
            }
            let repeated = attempts.iter().any(|a| a.code == report.code);
            attempts.push(report);
            if repeated || attempts.len() - earlier >= self.max_attempts {
                attempts.drain(..earlier);
                return Ok(Outcome::Rejected {
                    attempts,
                    repeated,
                    log: log.dir,
                });
            }
        };
        let text = with_header(&files.spec_name, &report.code);
        let requested_model = match (&self.model, entry) {
            (None, Some(e)) => e.requested_model,
            _ => model,
        };
        let entry = Entry {
            spec: files.spec_name.clone(),
            spec_sha256: sha256(source),
            prompt_sha256: prompt::version(),
            verifier_sha256: verify::version(),
            target: TARGET.to_string(),
            requested_model,
            model: answered_by.clone(),
            code_sha256: sha256(&text),
        };
        let changed_lines = current.map(|old| changed_lines(&old, &text));
        write_file(&self.old_spec(&entry.spec_sha256), source)?;
        write_file(&files.module, &text)?;
        files.record(name, entry)?;
        Ok(Outcome::Built {
            path: files.module,
            model: answered_by,
            attempts: attempts.len() - earlier + 1,
            changed_lines,
        })
    }

    /// Where a spec that was built is kept, so that a later build can show its changes.
    fn old_spec(&self, sha256: &str) -> PathBuf {
        self.workspace
            .dir()
            .join("specs")
            .join(format!("{sha256}.md"))
    }

    /// Why the module has to be generated again, or `None` if it is up to date.
    fn stale_reason(
        &self,
        source: &str,
        files: &Files,
        entry: Option<&Entry>,
        current: Option<&str>,
    ) -> Option<&'static str> {
        let Some(entry) = entry else {
            return Some("not in the lockfile");
        };
        let Some(current) = current else {
            return Some("the generated file is missing");
        };
        let other_model = |m: &String| *m != entry.requested_model && *m != entry.model;
        if sha256(current) != entry.code_sha256 {
            Some("the generated file was edited")
        } else if sha256(source) != entry.spec_sha256 {
            Some("the spec changed")
        } else if entry.spec != files.spec_name {
            Some("the spec file was renamed")
        } else if entry.prompt_sha256 != prompt::version() || entry.target != TARGET {
            Some("this version of `fel` uses a different prompt")
        } else if self.model.as_ref().is_some_and(other_model) {
            Some("a different model was asked for")
        } else if entry.verifier_sha256 != verify::version() {
            Some(CHECKS_CHANGED)
        } else {
            None
        }
    }
}

/// Saves every attempt of the last build of a spec, for reading later.
struct AttemptLog {
    dir: PathBuf,
}

impl AttemptLog {
    fn new(workspace: &Path, name: &str) -> Result<Self, String> {
        let dir = workspace.join("attempts").join(name);
        match fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("cannot clear {}: {e}", dir.display()))
            }
            _ => Ok(AttemptLog { dir }),
        }
    }

    fn write(&self, number: usize, model: &str, report: &Report) -> Result<(), String> {
        let failures: Vec<_> = report
            .failures
            .iter()
            .map(|f| {
                let (spec_line, module_line) = match f.place {
                    Place::Spec(n) => (Some(n), None),
                    Place::Module(n) => (None, Some(n)),
                    Place::Unknown => (None, None),
                };
                json!({
                    "gate": f.gate.to_string(),
                    "spec_line": spec_line,
                    "module_line": module_line,
                    "message": f.message,
                })
            })
            .collect();
        let attempt = json!({
            "attempt": number,
            "model": model,
            "passed": report.passed(),
            "failures": failures,
            "code": report.code,
        });
        write_file(
            &self.dir.join(format!("{number}.json")),
            &format!("{attempt:#}\n"),
        )
    }
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn with_header(spec_name: &str, code: &str) -> String {
    format!(
        "// Generated by `fel spec build` from {spec_name}. Edit the spec, not this file.\n\n{code}"
    )
}

fn without_header(text: &str) -> &str {
    match text.split_once("\n\n") {
        Some((header, code)) if header.starts_with("// Generated by") => code,
        _ => text,
    }
}

fn diff(old: &str, new: &str) -> String {
    let diff = TextDiff::from_lines(old, new);
    diff.unified_diff().context_radius(1).to_string()
}

fn changed_lines(old: &str, new: &str) -> usize {
    TextDiff::from_lines(old, new)
        .iter_all_changes()
        .filter(|c| c.tag() != ChangeTag::Equal)
        .count()
}

/// Writes a file in one step, so that a crash cannot leave half of it.
fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let write = || {
        fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, text)?;
        fs::rename(&temporary, path)
    };
    write().map_err(|e| format!("cannot write {}: {e}", path.display()))
}
