//! Measures how well generation works on the specs in `eval`.
//!
//! `cargo run -p fel-spec --example measure -- OUT_DIR [ROUNDS] [MODEL]`
//!
//! Every round builds each spec, changes it, builds it again from the current
//! module, and builds the changed spec from nothing for comparison. That is at least
//! 30 model calls a round. The hidden examples in `eval/NAME.json` are checked
//! afterwards. The model never sees them.

use fel_spec::{parse, Builder, ClaudeCli, Outcome, Spec, Workspace};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const WORKERS: usize = 3;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(
        args.next()
            .expect("usage: measure OUT_DIR [ROUNDS] [MODEL]"),
    );
    let rounds: usize = args.next().map_or(1, |n| n.parse().expect("ROUNDS"));
    let model = args.next();
    let eval = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval");
    let mut names: Vec<String> = std::fs::read_dir(&eval)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let jobs: Vec<(usize, &String)> = (1..=rounds)
        .flat_map(|r| names.iter().map(move |n| (r, n)))
        .collect();
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for worker in 0..WORKERS {
            let (next, results, jobs, out, eval, model) =
                (&next, &results, &jobs, &out, &eval, &model);
            s.spawn(move || {
                let scratch = out.join(format!("fel-{worker}"));
                while let Some((round, name)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let dir = out.join(format!("round-{round}")).join(name);
                    for result in measure(eval, name, model, &dir, &scratch) {
                        eprintln!("{round} {result}");
                        results.lock().unwrap().push(result);
                    }
                }
            });
        }
    });
    let results = results.into_inner().unwrap();
    std::fs::write(
        out.join("results.json"),
        format!("{:#}\n", Value::Array(results.clone())),
    )
    .unwrap();
    summary(&results);
}

fn measure(
    eval: &Path,
    name: &str,
    model: &Option<String>,
    dir: &Path,
    scratch: &Path,
) -> Vec<Value> {
    let source = std::fs::read_to_string(eval.join(format!("{name}.md"))).unwrap();
    let meta = std::fs::read_to_string(eval.join(format!("{name}.json"))).unwrap();
    let meta: Value = serde_json::from_str(&meta).unwrap();
    let mut changed = source.clone();
    for pair in meta["change"].as_array().unwrap() {
        changed = changed.replace(pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
    }
    let mut results = Vec::new();
    for (step, text, hidden, fresh) in [
        ("first", &source, &meta["hidden"], true),
        ("changed", &changed, &meta["changed_hidden"], false),
        ("changed-fresh", &changed, &meta["changed_hidden"], true),
    ] {
        // The fresh build must not see the module of the step before it, but its
        // diff is counted against the module of the first step.
        let path = dir.join(if step == "changed-fresh" {
            "fresh"
        } else {
            "kept"
        });
        std::fs::create_dir_all(path.join("generated")).unwrap();
        let module = path.join(format!("generated/{name}.rs"));
        let builder_scratch = Workspace::new(scratch).unwrap();
        let provider = ClaudeCli {
            program: "claude".into(),
            timeout: Duration::from_secs(300),
            dir: builder_scratch.model_dir(),
        };
        let builder = Builder {
            provider: &provider,
            model: model.clone(),
            workspace: builder_scratch,
            locked: false,
            force: true,
            fresh,
            max_attempts: 3,
        };
        let spec = parse(text).unwrap();
        let mut result = json!({
            "spec": name, "step": step, "level": meta["level"],
            "under_specified": meta["under_specified"],
        });
        match builder.build(&path.join(format!("{name}.md")), text, &spec) {
            Ok(Outcome::Built {
                attempts,
                changed_lines,
                model,
                ..
            }) => {
                let code = std::fs::read_to_string(&module).unwrap();
                std::fs::write(path.join(format!("{step}.rs")), &code).unwrap();
                result["passed"] = json!(true);
                result["attempts"] = json!(attempts);
                result["model"] = json!(model);
                result["changed_lines"] = json!(changed_lines);
                result["hidden_failures"] =
                    json!(check_hidden(&builder, &spec, text, hidden, &code));
            }
            Ok(Outcome::Rejected { attempts, .. }) => {
                result["passed"] = json!(false);
                result["attempts"] = json!(attempts.len());
                let last = attempts.last().unwrap();
                result["failures"] = json!(format!("{:?}", last.failures));
            }
            Ok(Outcome::UpToDate { .. } | Outcome::Rechecked { .. }) => unreachable!("force is on"),
            Err(e) => result["error"] = json!(e),
        }
        if step == "first" {
            // Give the fresh build the same starting module and lock entry.
            let fresh_dir = dir.join("fresh/generated");
            std::fs::create_dir_all(&fresh_dir).unwrap();
            let _ = std::fs::copy(&module, fresh_dir.join(format!("{name}.rs")));
        }
        let log = scratch.join("attempts").join(name);
        let _ = std::fs::rename(log, path.join(format!("attempts-{step}")));
        results.push(result);
    }
    results
}

/// Runs the gates with the hidden examples in place of the visible ones.
fn check_hidden(
    builder: &Builder,
    spec: &Spec,
    source: &str,
    hidden: &Value,
    code: &str,
) -> Vec<String> {
    let head = source.split("## Examples").next().unwrap();
    let items: Vec<&str> = hidden
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h.as_str().unwrap())
        .collect();
    let text = format!("{head}## Examples\n\n- {}\n", items.join("\n- "));
    let hidden = parse(&text).unwrap_or_else(|e| panic!("{}: {e:?}", spec.signature.name));
    let report = builder.workspace.verify(&hidden, code).unwrap();
    let source_of = |f: &fel_spec::Failure| {
        let found = hidden
            .examples
            .iter()
            .find(|c| f.place == fel_spec::Place::Spec(c.line));
        found.map_or(String::new(), |c| c.source.clone())
    };
    let failures = report.failures.iter();
    failures
        .map(|f| format!("{}: {}", source_of(f), f.message))
        .collect()
}

fn summary(results: &[Value]) {
    println!("| Specs | Step | Builds | Passed first try | Passed | Attempts per build | Failed a hidden example | Lines changed (mean) |");
    println!("|---|---|---|---|---|---|---|---|");
    for level in ["easy", "hard"] {
        for step in ["first", "changed", "changed-fresh"] {
            let rows: Vec<&Value> = results
                .iter()
                .filter(|r| r["level"] == level && r["step"] == step && r["error"].is_null())
                .collect();
            let count = |f: &dyn Fn(&Value) -> bool| rows.iter().filter(|r| f(r)).count();
            let passed = count(&|r| r["passed"] == true);
            let first = count(&|r| r["passed"] == true && r["attempts"] == 1);
            let hidden = count(&|r| {
                r["hidden_failures"]
                    .as_array()
                    .is_some_and(|h| !h.is_empty())
            });
            let mean = |key: &str| {
                let v: Vec<f64> = rows.iter().filter_map(|r| r[key].as_f64()).collect();
                if v.is_empty() {
                    "-".to_string()
                } else {
                    format!("{:.1}", v.iter().sum::<f64>() / v.len() as f64)
                }
            };
            println!(
                "| {level} | {step} | {} | {first} | {passed} | {} | {hidden} of {passed} | {} |",
                rows.len(),
                mean("attempts"),
                mean("changed_lines"),
            );
        }
    }
    let errors = results.iter().filter(|r| !r["error"].is_null()).count();
    println!("\nBuilds that could not run: {errors}");
}
