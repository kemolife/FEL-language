use crate::lock::sha256;
use crate::rules::{MACROS, STD_MODULES};
use crate::signature::{Signature, Ty};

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

/// Changes whenever the wording of the prompts does.
pub(crate) fn version() -> String {
    let sig = Signature {
        name: "f".into(),
        params: Vec::new(),
        ret: Ty::INT,
    };
    sha256(&[system(), first("", &sig)].concat())
}
