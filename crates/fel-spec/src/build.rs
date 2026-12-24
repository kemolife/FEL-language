use crate::lock::{sha256, Entry, Lock};
use crate::provider::{Provider, Request};
use crate::verify::{Report, Workspace};
use crate::{prompt, Spec};
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_MODEL: &str = "sonnet";
const TARGET: &str = "rust";

pub struct Builder<'a> {
    pub provider: &'a dyn Provider,
    /// `None` keeps the model in the lockfile, or uses the default for a new spec.
    pub model: Option<String>,
    pub workspace: Workspace,
    /// Never call the model. Fail if anything is out of date.
    pub locked: bool,
    /// Generate again even if nothing changed, and overwrite edited files.
    pub force: bool,
}

#[derive(Debug)]
pub enum Outcome {
    UpToDate {
        path: PathBuf,
    },
    Built {
        path: PathBuf,
        model: String,
    },
    /// The code did not pass the gates. Nothing was written.
    Rejected(Report),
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
}

impl Builder<'_> {
    /// Generates the module for a spec, unless the lockfile shows that nothing
    /// changed. `source` is the text that `spec` came from.
    pub fn build(&self, path: &Path, source: &str, spec: &Spec) -> Result<Outcome, String> {
        let files = Files::new(path, spec);
        let name = &spec.signature.name;
        let entry = Lock::read(&files.lock)?.specs.remove(name);
        if let Some(e) = &entry {
            if e.spec != files.spec_name && path.with_file_name(&e.spec).exists() {
                return Err(format!("`{name}` is already generated from {}", e.spec));
            }
        }
        let current = read_optional(&files.module)?;
        let stale = self.stale_reason(source, &files, entry.as_ref(), current.as_deref());
        if self.locked {
            return match stale {
                None => Ok(Outcome::UpToDate { path: files.module }),
                Some(why) => Err(format!("{}: {why}", files.module.display())),
            };
        }
        if !self.force {
            if stale.is_none() {
                return Ok(Outcome::UpToDate { path: files.module });
            }
            let known = entry.as_ref().map(|e| e.code_sha256.as_str());
            if current.is_some_and(|c| Some(sha256(&c).as_str()) != known) {
                return Err(format!(
                    "{} was not written by the last build; use --force to overwrite it",
                    files.module.display()
                ));
            }
        }

        let model = self
            .model
            .clone()
            .or_else(|| entry.as_ref().map(|e| e.model.clone()))
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());
        let answer = self.provider.generate(&Request {
            system: &prompt::system(),
            prompt: &prompt::first(source, &spec.signature),
            model: &model,
        })?;
        let report = self.workspace.verify(spec, &answer.code)?;
        if !report.passed() {
            return Ok(Outcome::Rejected(report));
        }
        let text = with_header(&files.spec_name, &report.code);
        let requested_model = match (&self.model, entry) {
            (None, Some(e)) => e.requested_model,
            _ => model,
        };
        let entry = Entry {
            spec: files.spec_name,
            spec_sha256: sha256(source),
            prompt_sha256: prompt::version(),
            target: TARGET.to_string(),
            requested_model,
            model: answer.model.clone(),
            code_sha256: sha256(&text),
        };
        write_file(&files.module, &text)?;
        self.workspace.exclusive("lockfile", || {
            let mut lock = Lock::read(&files.lock)?;
            lock.specs.insert(name.clone(), entry);
            write_file(&files.lock, &lock.text())
        })?;
        Ok(Outcome::Built {
            path: files.module,
            model: answer.model,
        })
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
        } else {
            None
        }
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
