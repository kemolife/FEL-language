//! A checked feature as a TypeScript module. It gives the same answers as the Rust one.

use crate::ast::*;
use crate::check::order;
use crate::rust::{list_of, own_lists, pascal, shared};
use crate::table::{asks_about, needs};
use std::fmt::Write;

/// `Err` for a feature with numbers: a JavaScript number cannot hold every `Int`.
pub fn typescript(f: &Feature, source: &str) -> Result<String, String> {
    let mut out = format!(
        "// Compiled by `fel feature build` from {source}. Edit the feature, not this file.\n// {}\n",
        f.about
    );
    let inputs = f.inputs.iter().map(|i| (&i.name, &i.ty));
    for (name, ty) in inputs.chain(f.decisions.iter().map(|d| (&d.name, &d.ty))) {
        if !matches!(ty, Type::Choice(_)) {
            return Err(format!(
                "`{name}` is a number, and TypeScript modules only support options yet"
            ));
        }
    }
    if let Some(w) = &f.words {
        let names = shared(f).join(", ");
        let _ = writeln!(
            out,
            "\nimport type {{ {names} }} from './{}';\nexport type {{ {names} }};",
            w.name
        );
    }
    for (name, options) in own_lists(f) {
        list(&mut out, &pascal(name), options);
    }
    if f.decisions
        .iter()
        .any(|d| steps(d).iter().any(|(_, c)| c.is_some()))
    {
        // plain strings: TypeScript would narrow the unions and refuse a later comparison
        out.push_str(
            "\nconst is = (value: string, option: string): boolean => value === option;\n",
        );
    }
    for d in &f.decisions {
        decision(&mut out, f, d);
    }
    Ok(out)
}

/// The rules in the order to try them. The last one has no condition, because every
/// case has a rule.
fn steps(d: &Decision) -> Vec<(&Rule, Option<&Cond>)> {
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

/// Shared lists as a TypeScript module, next to the modules of the features.
pub fn typescript_words(w: &Words, source: &str) -> String {
    let mut out = format!(
        "// Compiled by `fel feature build` from {source}. Edit the lists there, not in this file.\n// {}\n",
        w.about
    );
    for l in &w.lists {
        list(&mut out, &l.name, &l.options);
    }
    out
}

fn list(out: &mut String, name: &str, options: &[String]) {
    let options: Vec<String> = options.iter().map(|o| format!("'{o}'")).collect();
    let _ = writeln!(out, "\nexport type {name} = {};", options.join(" | "));
}

fn ty(f: &Feature, name: &str) -> String {
    list_of(f, name).map_or_else(|| pascal(name), Into::into)
}

fn decision(out: &mut String, f: &Feature, d: &Decision) {
    let name = pascal(&d.name);
    let _ = writeln!(out, "\nexport interface {name}Input {{");
    for i in needs(f, d) {
        let _ = writeln!(out, "  {}: {};", i.name, ty(f, &i.name));
    }
    let steps = steps(d);
    let conditional = steps.iter().any(|(_, c)| c.is_some());
    let input = if conditional { "input" } else { "_input" };
    let _ = writeln!(
        out,
        "}}\n\nexport function {}({input}: {name}Input): {} {{",
        function(&d.name),
        ty(f, &d.name)
    );
    for e in &f.decisions {
        if steps
            .iter()
            .filter_map(|(_, c)| *c)
            .any(|c| asks_about(c, &e.name))
        {
            let _ = writeln!(
                out,
                "  const {} = {}(input);",
                local(&e.name),
                function(&e.name)
            );
        }
    }
    for (r, when) in steps {
        let Expr::Lit(Lit::Choice(value)) = &r.then else {
            unreachable!("checked types")
        };
        let _ = writeln!(out, "  // {}: {}", r.name, r.because);
        let _ = match when {
            Some(c) => writeln!(out, "  if ({}) return '{value}';", cond(c, f)),
            None => writeln!(out, "  return '{value}';"),
        };
    }
    out.push_str("}\n");
}

fn cond(c: &Cond, f: &Feature) -> String {
    let test = |n: &str, l: &Lit| {
        let Lit::Choice(option) = l else {
            unreachable!("there are no numbers")
        };
        if f.inputs.iter().any(|i| i.name == n) {
            format!("is(input.{n}, '{option}')")
        } else {
            format!("is({}, '{option}')", local(n))
        }
    };
    let side = |c: &Cond, and: bool| match c {
        Cond::Or(..) if and => format!("({})", cond(c, f)),
        Cond::And(..) if !and => format!("({})", cond(c, f)),
        _ => cond(c, f),
    };
    match c {
        Cond::Is(n, l) => test(n, l),
        Cond::IsNot(n, l) => format!("!{}", test(n, l)),
        Cond::Range(..) => unreachable!("there are no numbers"),
        Cond::And(a, b) => format!("{} && {}", side(a, true), side(b, true)),
        Cond::Or(a, b) => format!("{} || {}", side(a, false), side(b, false)),
    }
}

fn camel(name: &str) -> String {
    let name = pascal(name);
    name[..1].to_ascii_lowercase() + &name[1..]
}

fn local(name: &str) -> String {
    format!("{}Value", camel(name))
}

fn function(name: &str) -> String {
    const TAKEN: &[&str] = &[
        "arguments",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "eval",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "function",
        "if",
        "implements",
        "import",
        "in",
        // the parameter
        "input",
        "instanceof",
        "interface",
        "let",
        "new",
        "null",
        "package",
        "private",
        "protected",
        "public",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typeof",
        "var",
        "void",
        "while",
        "with",
        "yield",
    ];
    let name = camel(name);
    if TAKEN.contains(&name.as_str()) {
        name + "_"
    } else {
        name
    }
}
