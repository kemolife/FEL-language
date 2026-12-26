//! Spec-as-source: a Markdown spec describes one pure function, and its examples
//! and invariants become the tests that generated code must pass.
//!
//! The format is documented in `docs/specs/format.md`.

mod build;
mod expr;
mod harness;
mod lock;
mod parse;
mod process;
mod prompt;
mod provider;
mod rules;
mod signature;
mod verify;

pub use build::{module_path, Builder, Outcome};
pub use expr::Node;
pub use lock::{Entry, Lock};
pub use parse::parse;
pub use provider::{ClaudeCli, Generation, Provider, Request};
pub use signature::{Param, Scalar, Signature, Ty};
pub use verify::{Failure, Gate, Place, Report, Workspace};

/// A problem in a spec file. `line` and `col` are 1-based; `col` counts characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.message)
    }
}

/// One example or invariant. Examples have no `vars`.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub line: usize,
    pub source: String,
    pub vars: Vec<Param>,
    pub expr: Node,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub signature: Signature,
    pub prose: String,
    pub examples: Vec<Check>,
    pub invariants: Vec<Check>,
}
