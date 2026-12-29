use clap::Subcommand;
use fel_feature::{Feature, Problem, Words};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Subcommand)]
pub enum FeatureCmd {
    /// Look for gaps and contradictions in the rules. Also checks `.words.fel` files.
    Check {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Compile a feature to a Rust module. `--out` with `.ts` gives TypeScript, with `.md` a page to read.
    /// Never calls a model.
    Build {
        file: PathBuf,
        /// Defaults to the standard output.
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Write nothing; fail if the file in `--out` is not up to date.
        #[arg(long, requires = "out")]
        check: bool,
    },
    /// Show the rules whose result somebody could change by mistake: no `case` or `never` would fail.
    Guards {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Show every case that gets another result in the new version. Takes two features or two folders.
    Diff { old: PathBuf, new: PathBuf },
}

pub fn run(cmd: FeatureCmd) -> ExitCode {
    let result = match cmd {
        FeatureCmd::Check { files } => {
            let errors: Vec<String> = files.iter().filter_map(|f| check(f).err()).collect();
            if errors.is_empty() {
                Ok(())
            } else {
                Err(errors.join("\n"))
            }
        }
        FeatureCmd::Build { file, out, check } => build(&file, out, check),
        FeatureCmd::Guards { files } => files.iter().try_for_each(|f| guards(f)),
        FeatureCmd::Diff { old, new } => diff(&old, &new),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Shared lists are in `NAME.words.fel`, next to the features that use them.
const WORDS: &str = ".words.fel";
/// A feature is a file of its own, or the `fel` blocks of a Markdown document.
const FEATURES: [&str; 2] = [".feature.fel", ".feature.md"];

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("error: cannot read {}: {e}", path.display()))
}

fn report(path: &Path, problems: &[Problem]) -> String {
    let lines: Vec<String> = problems
        .iter()
        .map(|p| format!("{}:{}: {}", path.display(), p.line, p.message))
        .collect();
    lines.join("\n")
}

fn load(path: &Path) -> Result<Feature, String> {
    let find = |name: &str| load_words(&path.with_file_name(format!("{name}{WORDS}")));
    let mut text = read(path)?;
    if path.extension().is_some_and(|e| e == "md") {
        text = fel_feature::from_markdown(&text).map_err(|p| report(path, &p))?;
    }
    fel_feature::load_with(&text, &find).map_err(|p| report(path, &p))
}

fn load_words(path: &Path) -> Result<Words, String> {
    let words = fel_feature::load_words(&read(path)?).map_err(|p| report(path, &p))?;
    let file = name(path);
    if file.strip_suffix(WORDS) != Some(&words.name) {
        return Err(format!(
            "{}:1: `words {}` must be in a file with the name `{}{WORDS}`",
            path.display(),
            words.name,
            words.name
        ));
    }
    Ok(words)
}

fn check(path: &Path) -> Result<(), String> {
    if name(path).ends_with(WORDS) {
        let words = load_words(path)?;
        println!("{}: ok ({} lists)", path.display(), words.lists.len());
        return Ok(());
    }
    let f = load(path)?;
    let rules: usize = f.decisions.iter().map(|d| d.rules.len()).sum();
    let cases: usize = f.decisions.iter().map(|d| d.cases.len()).sum();
    println!(
        "{}: ok ({rules} rules, {cases} cases, {} nevers)",
        path.display(),
        f.nevers.len()
    );
    Ok(())
}

fn guards(path: &Path) -> Result<(), String> {
    if name(path).ends_with(WORDS) {
        return Ok(()); // shared lists have no rules
    }
    let f = load(path)?;
    let found = fel_feature::guards(&f);
    if found.is_empty() {
        println!("{}: every rule is guarded", path.display());
    } else {
        println!("{}", report(path, &found));
    }
    Ok(())
}

fn compile(path: &Path, target: &str) -> Result<String, String> {
    let source = name(path);
    if source.ends_with(WORDS) {
        let words = load_words(path)?;
        return Ok(match target {
            "ts" => fel_feature::typescript_words(&words, &source),
            "md" => fel_feature::markdown_words(&words, &source),
            _ => fel_feature::rust_words(&words, &source),
        });
    }
    let feature = load(path)?;
    match target {
        "ts" => fel_feature::typescript(&feature, &source)
            .map_err(|e| format!("{}: {e}", path.display())),
        "md" => Ok(fel_feature::markdown(&feature, &source)),
        _ => Ok(fel_feature::rust(&feature, &source)),
    }
}

fn build(path: &Path, out: Option<PathBuf>, check: bool) -> Result<(), String> {
    if let Some(out) = &out {
        if out
            .canonicalize()
            .ok()
            .is_some_and(|o| Some(o) == path.canonicalize().ok())
        {
            return Err(format!("error: {} is the feature itself", out.display()));
        }
    }
    let target = out.as_ref().and_then(|o| o.extension()?.to_str());
    let code = compile(path, target.unwrap_or("rs"))?;
    match out {
        None => print!("{code}"),
        Some(out) if check => {
            if std::fs::read_to_string(&out).ok() != Some(code) {
                return Err(format!(
                    "{0}: not up to date, run `fel feature build {1} -o {0}`",
                    out.display(),
                    path.display()
                ));
            }
            println!("{}: up to date", out.display());
        }
        Some(out) => {
            std::fs::write(&out, code)
                .map_err(|e| format!("error: cannot write {}: {e}", out.display()))?;
            println!("{}: compiled", out.display());
        }
    }
    Ok(())
}

fn diff(old: &Path, new: &Path) -> Result<(), String> {
    let changes = if old.is_dir() && new.is_dir() {
        diff_folders(old, new)?
    } else {
        compare(old, new)?
    };
    if changes.is_empty() {
        println!("no change in behavior");
    }
    for c in changes {
        println!("{c}");
    }
    Ok(())
}

fn compare(old: &Path, new: &Path) -> Result<Vec<String>, String> {
    if [old, new].iter().any(|p| name(p).ends_with(WORDS)) {
        return Err("error: shared lists change behavior through the features that use them: compare the folders".into());
    }
    fel_feature::diff(&load(old)?, &load(new)?).map_err(|e| format!("error: {e}"))
}

/// Compares the features with the same name, also when one of them moved to Markdown.
fn diff_folders(old: &Path, new: &Path) -> Result<Vec<String>, String> {
    let list = |dir: &Path| -> Result<BTreeMap<String, String>, String> {
        let error = |e| format!("error: cannot read {}: {e}", dir.display());
        let mut names = BTreeMap::new();
        for entry in std::fs::read_dir(dir).map_err(error)? {
            let name = entry.map_err(error)?.file_name();
            let name = name.to_string_lossy();
            let Some(feature) = FEATURES.iter().find_map(|end| name.strip_suffix(end)) else {
                continue;
            };
            if let Some(other) = names.insert(feature.to_owned(), name.clone().into_owned()) {
                return Err(format!(
                    "error: {} has both {other} and {name}",
                    dir.display()
                ));
            }
        }
        Ok(names)
    };
    let (before, after) = (list(old)?, list(new)?);
    let mut out = Vec::new();
    for feature in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        match (before.get(feature), after.get(feature)) {
            (Some(was), Some(file)) => {
                let changes = compare(&old.join(was), &new.join(file))?;
                if !changes.is_empty() {
                    out.push(format!("{file}:"));
                    out.extend(
                        changes
                            .iter()
                            .map(|c| format!("  {}", c.replace('\n', "\n  "))),
                    );
                }
            }
            (Some(was), None) => out.push(format!("{was}: removed feature")),
            (None, Some(file)) => {
                load(&new.join(file))?;
                out.push(format!("{file}: new feature"));
            }
            (None, None) => {}
        }
    }
    Ok(out)
}
