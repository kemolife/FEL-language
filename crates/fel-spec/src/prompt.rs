use crate::lock::sha256;
use crate::rules::{MACROS, STD_MODULES};
use crate::signature::{Signature, Ty};
use crate::verify::{Failure, Gate, Place, Report};
use crate::Spec;

pub(crate) fn system() -> String {
    format!(
        "You write one Rust module that implements a spec. Return the whole module as `code`.

- Follow every sentence of the spec, including cases that no example shows.
- Define exactly the public function you are asked for. Private helpers are fine.
- Edition 2021, no dependencies, no `unsafe`, no tests, no `main`.
- The code must pass clippy with warnings as errors.
- It must not panic or overflow for any input that the spec allows.
- The result must depend only on the arguments. Do not rely on `HashMap` order.
- Only these `std` modules may be used: {}.
- Only these macros may be used: {}.
- The only attributes allowed are derive, inline, must_use and doc comments.",
        STD_MODULES.join(", "),
        MACROS.join(", ")
    )
}

pub(crate) fn first(source: &str, sig: &Signature) -> String {
    format!(
        "Implement `pub {}`.\n\n<spec>\n{}\n</spec>\n",
        sig.rust(),
        source.trim()
    )
}

/// Asks for a corrected module after the last of `attempts` failed.
pub(crate) fn repair(source: &str, spec: &Spec, attempts: &[Report]) -> String {
    let mut text = first(source, &spec.signature);
    let Some((last, earlier)) = attempts.split_last() else {
        return text;
    };
    text.push_str("\nYour last attempt failed. Fix the module and return all of it.\n");
    text.push_str(&format!("\n<module>\n{}\n</module>\n", last.code.trim()));
    text.push_str("\n<failures>\n");
    for f in &last.failures {
        text.push_str(&format!("{}\n", describe(f, spec)));
    }
    text.push_str("</failures>\n");
    if !earlier.is_empty() {
        text.push_str(
            "\nEarlier attempts failed like this. Do not bring these back.\n\n<earlier>\n",
        );
        for f in earlier.iter().filter_map(|a| a.failures.first()) {
            let line = describe(f, spec);
            let short: String = line
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(300)
                .collect();
            text.push_str(&format!("{short}\n"));
        }
        text.push_str("</earlier>\n");
    }
    text
}

fn describe(f: &Failure, spec: &Spec) -> String {
    let place = match f.place {
        Place::Module(line) => format!(" (module line {line})"),
        Place::Spec(line) => {
            let mut checks = spec.examples.iter().chain(&spec.invariants);
            let check = checks.find(|c| c.line == line);
            check.map_or(String::new(), |c| format!(" (`{}`)", c.source))
        }
        Place::Unknown => String::new(),
    };
    format!("- {}{place}: {}", f.gate, f.message)
}

/// Changes whenever the wording of the prompts does.
pub(crate) fn version() -> String {
    let sig = Signature {
        name: "f".into(),
        params: Vec::new(),
        ret: Ty::INT,
    };
    let spec = Spec {
        signature: sig,
        prose: String::new(),
        examples: Vec::new(),
        invariants: Vec::new(),
    };
    let failed = Report {
        code: String::new(),
        failures: vec![Failure {
            gate: Gate::Tests,
            place: Place::Module(1),
            message: String::new(),
        }],
    };
    let attempts = [failed.clone(), failed];
    sha256(&[system(), repair("", &spec, &attempts)].concat())
}
