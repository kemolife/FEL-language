//! Features written as rules. The checker looks at every possible case, so it finds
//! each gap and contradiction between the rules, every time.

mod arms;
mod ast;
mod check;
mod diff;
mod doc;
mod embed;
mod guards;
mod parse;
mod rust;
mod table;
#[cfg(test)]
mod tests;
mod ts;

pub use ast::{
    Case, Cond, Decision, Expr, Feature, Input, List, Lit, Never, Round, Rule, Type, Used, Words,
};
pub use check::check;
pub use diff::diff;
pub use doc::{markdown, markdown_words};
pub use embed::from_markdown;
pub use guards::guards;
pub use rust::{rust, rust_words};
pub use ts::{typescript, typescript_words};

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

/// Parses and checks a feature that does not `use` shared lists.
pub fn load(text: &str) -> Result<Feature, Vec<Problem>> {
    load_with(text, &|_| Err("there are no shared lists here".into()))
}

/// Parses and checks a feature. `find` gets the name after `use` and returns its lists.
pub fn load_with(
    text: &str,
    find: &dyn Fn(&str) -> Result<Words, String>,
) -> Result<Feature, Vec<Problem>> {
    check(parse::parse(text, find).map_err(|p| vec![p])?)
}

/// Parses and checks a file with shared lists.
pub fn load_words(text: &str) -> Result<Words, Vec<Problem>> {
    check::check_words(parse::parse_words(text).map_err(|p| vec![p])?)
}
