//! A checked feature as a Rust module. The same feature always gives the same text.

use crate::ast::*;
use crate::check::order;
use crate::table::{asks_about, needs};
use std::fmt::Write;

/// Every case has a rule, so the last one needs no condition.
pub fn rust(f: &Feature, source: &str) -> String {
    let mut out = format!(
        "// Compiled by `fel feature build` from {source}. Edit the feature, not this file.\n\n//! {}\n",
        f.about
    );
    if let Some(w) = &f.words {
        let _ = writeln!(
            out,
            "\npub use super::{}::{{{}}};",
            field(&w.name),
            shared(f).join(", ")
        );
    }
    for (name, options) in own_lists(f) {
        list(&mut out, &type_name(name), options);
    }
    for d in &f.decisions {
        decision(&mut out, f, d);
    }
    out
}

/// Shared lists as a Rust module, next to the modules of the features.
pub fn rust_words(w: &Words, source: &str) -> String {
    let mut out = format!(
        "// Compiled by `fel feature build` from {source}. Edit the lists there, not in this file.\n\n//! {}\n",
        w.about
    );
    for l in &w.lists {
        list(&mut out, &l.name, &l.options);
    }
    out
}

fn list(out: &mut String, name: &str, options: &[String]) {
    let _ = writeln!(
        out,
        "\n#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum {name} {{"
    );
    for o in options {
        let _ = writeln!(out, "    {},", variant(o));
    }
    out.push_str("}\n");
}

/// The shared lists that a feature uses, by name.
pub(crate) fn shared(f: &Feature) -> Vec<&str> {
    let lists = f.inputs.iter().filter_map(|i| i.list.as_deref());
    let mut names: Vec<&str> = lists
        .chain(f.decisions.iter().filter_map(|d| d.list.as_deref()))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// The lists that a feature declares itself.
pub(crate) fn own_lists(f: &Feature) -> Vec<(&String, &Vec<String>)> {
    let inputs = f.inputs.iter().map(|i| (&i.name, &i.ty, &i.list));
    let decisions = f.decisions.iter().map(|d| (&d.name, &d.ty, &d.list));
    inputs
        .chain(decisions)
        .filter_map(|(name, ty, list)| match (ty, list) {
            (Type::Choice(options), None) => Some((name, options)),
            _ => None,
        })
        .collect()
}

/// The shared list behind an input or a decision.
pub(crate) fn list_of<'a>(f: &'a Feature, name: &str) -> Option<&'a str> {
    let input = f.inputs.iter().find(|i| i.name == name);
    let decision = f.decisions.iter().find(|d| d.name == name);
    let list = input
        .map(|i| &i.list)
        .or_else(|| decision.map(|d| &d.list))?;
    list.as_deref()
}

/// A struct with the inputs that this decision needs, and nothing else.
fn decision(out: &mut String, f: &Feature, d: &Decision) {
    let name = input_name(d);
    let _ = writeln!(
        out,
        "\n#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct {name} {{"
    );
    for i in needs(f, d) {
        if i.ty == Type::Money {
            out.push_str("    /// In cents\n");
        }
        let _ = writeln!(
            out,
            "    pub {}: {},",
            field(&i.name),
            ty(f, &i.name, &i.ty)
        );
    }
    let _ = writeln!(out, "}}\n\nimpl {name} {{");
    if d.ty == Type::Money {
        out.push_str("    /// In cents\n");
    }
    let _ = writeln!(
        out,
        "    pub fn {}(&self) -> {} {{",
        field(&d.name),
        ty(f, &d.name, &d.ty)
    );
    let steps = steps(d);
    for e in &f.decisions {
        let mut conds = steps.iter().filter_map(|(_, c)| *c);
        if !conds.any(|c| asks_about(c, &e.name)) {
            continue;
        }
        let fields: Vec<String> = needs(f, e)
            .iter()
            .map(|i| format!("{0}: self.{0}", field(&i.name)))
            .collect();
        let _ = writeln!(
            out,
            "        let {} = {} {{ {} }}.{}();",
            field(&e.name),
            input_name(e),
            fields.join(", "),
            field(&e.name)
        );
    }
    for (r, when) in steps {
        let _ = writeln!(out, "        // {}: {}", r.name, r.because);
        let value = value(&r.then, d, f);
        let _ = match when {
            Some(c) => writeln!(
                out,
                "        if {} {{\n            return {value};\n        }}",
                cond(c, f)
            ),
            None => writeln!(out, "        {value}"),
        };
    }
    out.push_str("    }\n}\n");
}

/// The rules in the order to try them. The last one has no condition, because every
/// case has a rule.
pub(crate) fn steps(d: &Decision) -> Vec<(&Rule, Option<&Cond>)> {
    let rules = order(d).expect("the feature was checked");
    let last = rules.len() - 1;
    let end = rules.iter().position(|r| r.when.is_none()).unwrap_or(last);
    rules
        .into_iter()
        .enumerate()
        .take(end + 1)
        .map(|(i, r)| (r, r.when.as_ref().filter(|_| i < last)))
        .collect()
}

pub(crate) fn input_name(d: &Decision) -> String {
    format!("{}Input", pascal(&d.name))
}

fn ty(f: &Feature, name: &str, ty: &Type) -> String {
    match ty {
        Type::Int | Type::Money => "i64".into(),
        Type::Choice(_) => list_of(f, name).map_or_else(|| type_name(name), Into::into),
    }
}

fn cond(c: &Cond, f: &Feature) -> String {
    let test = |n: &str, op: &str, l: &Lit| {
        let own = if f.inputs.iter().any(|i| i.name == n) {
            "self."
        } else {
            ""
        };
        format!("{own}{} {op} {}", field(n), lit(l, n, f))
    };
    // brackets only where `&&` and `||` meet
    let side = |c: &Cond, and: bool| match c {
        Cond::Or(..) if and => format!("({})", cond(c, f)),
        Cond::And(..) if !and => format!("({})", cond(c, f)),
        _ => cond(c, f),
    };
    match c {
        Cond::Is(n, l) => test(n, "==", l),
        Cond::IsNot(n, l) => test(n, "!=", l),
        Cond::Range(n, Some(a), Some(b)) => {
            format!(
                "({}..={}).contains(&self.{})",
                lit(a, n, f),
                lit(b, n, f),
                field(n)
            )
        }
        Cond::Range(n, Some(a), None) => test(n, ">=", a),
        Cond::Range(n, None, Some(b)) => test(n, "<=", b),
        Cond::Range(_, None, None) => "true".into(),
        Cond::And(a, b) => format!("{} && {}", side(a, true), side(b, true)),
        Cond::Or(a, b) => format!("{} || {}", side(a, false), side(b, false)),
    }
}

fn lit(l: &Lit, owner: &str, f: &Feature) -> String {
    match l {
        Lit::Int(n) | Lit::Money(n) => n.to_string(),
        Lit::Choice(c) => {
            let list = list_of(f, owner).map_or_else(|| type_name(owner), Into::into);
            format!("{list}::{}", variant(c))
        }
    }
}

/// Calculations use `i128` and stop with a panic if the result is not an `i64`.
fn value(e: &Expr, d: &Decision, f: &Feature) -> String {
    match e {
        Expr::Lit(l) => lit(l, &d.name, f),
        Expr::Input(n) => format!("self.{}", field(n)),
        _ => format!(
            "i64::try_from({}).expect(\"{} is out of range\")",
            wide(e),
            d.name
        ),
    }
}

fn wide(e: &Expr) -> String {
    let inner = |e: &Expr| match e {
        Expr::Add(..) | Expr::Sub(..) => format!("({})", wide(e)),
        _ => wide(e),
    };
    match e {
        Expr::Lit(Lit::Int(n) | Lit::Money(n)) if *n < 0 => format!("({n}_i128)"),
        Expr::Lit(Lit::Int(n) | Lit::Money(n)) => format!("{n}_i128"),
        Expr::Lit(Lit::Choice(_)) => unreachable!("checked types"),
        Expr::Input(n) => format!("i128::from(self.{})", field(n)),
        Expr::Add(a, b) => format!("{} + {}", wide(a), wide(b)),
        Expr::Sub(a, b) => format!("{} - {}", wide(a), inner(b)),
        Expr::Mul(a, b) => format!("{} * {}", inner(a), inner(b)),
        // for a positive divisor this rounds down, below zero too
        Expr::Div(a, by, Round::Down) => format!("{}.div_euclid({by})", group(a)),
        Expr::Div(a, by, Round::Up) => format!("({} + {}).div_euclid({by})", wide(a), by - 1),
    }
}

/// Brackets only around something that is not a single call.
fn group(e: &Expr) -> String {
    match e {
        Expr::Input(_) => wide(e),
        _ => format!("({})", wide(e)),
    }
}

pub(crate) fn pascal(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| {
                f.to_ascii_uppercase().to_string() + c.as_str()
            })
        })
        .collect()
}

pub(crate) fn type_name(name: &str) -> String {
    match pascal(name).as_str() {
        // names that the module itself uses
        n @ ("Self" | "Debug" | "Clone" | "Copy" | "PartialEq" | "Eq") => format!("{n}Kind"),
        n => n.into(),
    }
}

fn variant(name: &str) -> String {
    match pascal(name).as_str() {
        "Self" => "Self_".into(),
        n => n.into(),
    }
}

fn field(name: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do",
        "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in",
        "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
        "return", "static", "struct", "trait", "true", "try", "type", "typeof", "unsafe",
        "unsized", "use", "virtual", "where", "while", "yield",
    ];
    match name {
        "self" | "super" | "crate" => format!("{name}_"),
        n if KEYWORDS.contains(&n) => format!("r#{n}"),
        n => n.into(),
    }
}
