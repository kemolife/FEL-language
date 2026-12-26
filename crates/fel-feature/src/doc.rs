//! A checked feature as a Markdown page, for people who do not read the rules themselves.

use crate::ast::*;
use crate::table::text;
use std::fmt::Write;

pub fn markdown(f: &Feature, source: &str) -> String {
    let mut out = head(&f.name, &f.about, source);
    out.push_str("\n## What is known\n\n| Input | Values | Meaning |\n|---|---|---|\n");
    for i in &f.inputs {
        row(&mut out, &[&i.name, &values(&i.ty), &i.about]);
    }
    if !f.nevers.is_empty() {
        out.push_str("\n## What never happens\n\n| Never | When |\n|---|---|\n");
        for n in &f.nevers {
            row(&mut out, &[&n.title, &cond(&n.when)]);
        }
    }
    for d in &f.decisions {
        let _ = writeln!(out, "\n## {}\n", title(&d.name));
        if !d.about.is_empty() {
            let _ = writeln!(out, "{}\n", plain(&d.about));
        }
        let _ = writeln!(out, "Possible results: {}.\n", values(&d.ty));
        out.push_str("| Rule | When | Result | Why |\n|---|---|---|---|\n");
        for r in &d.rules {
            let mut name = title(&r.name);
            if !r.overrides.is_empty() {
                let others: Vec<String> = r.overrides.iter().map(|o| title(o)).collect();
                let _ = write!(name, " (wins over: {})", others.join(", "));
            }
            let when = r.when.as_ref().map_or_else(|| "always".into(), cond);
            row(&mut out, &[&name, &when, &text(&r.then), &r.because]);
        }
        if !d.cases.is_empty() {
            out.push_str("\nConfirmed cases:\n\n| Case | When | Result |\n|---|---|---|\n");
        }
        for c in &d.cases {
            let given: Vec<String> = c
                .given
                .iter()
                .map(|(name, l)| format!("{name} is {}", lit(l)))
                .collect();
            let when = if given.is_empty() {
                "always".into()
            } else {
                given.join(", ")
            };
            row(&mut out, &[&c.title, &when, &lit(&c.then)]);
        }
    }
    out
}

pub fn markdown_words(w: &Words, source: &str) -> String {
    let mut out = head(&w.name, &w.about, source);
    out.push_str("\n| List | Options | Meaning |\n|---|---|---|\n");
    for l in &w.lists {
        row(&mut out, &[&l.name, &l.options.join(", "), &l.about]);
    }
    out
}

fn head(name: &str, about: &str, source: &str) -> String {
    format!(
        "<!-- Compiled by `fel feature build` from {source}. Edit that file, not this page. -->\n\n# {}\n\n{}\n",
        title(name),
        plain(about)
    )
}

fn row(out: &mut String, cells: &[&str]) {
    let cells: Vec<String> = cells.iter().map(|c| plain(c)).collect();
    let _ = writeln!(out, "| {} |", cells.join(" | "));
}

/// Text that cannot end a table cell or start an HTML tag.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek();
        match c {
            '|' => out.push_str("\\|"),
            '<' if next.is_some_and(|n| n.is_ascii_alphabetic() || "/!?".contains(*n)) => {
                out.push_str("&lt;");
            }
            _ => out.push(c),
        }
    }
    out
}

/// `gold_client` as `Gold client`
fn title(name: &str) -> String {
    let name = name.replace('_', " ");
    name[..1].to_ascii_uppercase() + &name[1..]
}

fn values(ty: &Type) -> String {
    match ty {
        Type::Int => "a whole number".into(),
        Type::Money => "an amount".into(),
        Type::Choice(o) => o.join(", "),
    }
}

fn lit(l: &Lit) -> String {
    text(&Expr::Lit(l.clone()))
}

/// A condition as it is written in a feature.
pub(crate) fn cond(c: &Cond) -> String {
    let side = |c: &Cond| match c {
        Cond::Or(..) if options(c).is_none() => format!("({})", cond(c)),
        _ => cond(c),
    };
    match c {
        Cond::Is(n, l) => format!("{n} is {}", lit(l)),
        Cond::IsNot(n, l) => format!("{n} is not {}", lit(l)),
        Cond::Range(n, Some(a), Some(b)) => format!("{n} from {} to {}", lit(a), lit(b)),
        Cond::Range(n, Some(a), None) => format!("{n} >= {}", lit(a)),
        Cond::Range(n, None, Some(b)) => format!("{n} <= {}", lit(b)),
        Cond::Range(n, None, None) => format!("{n} is anything"),
        Cond::And(a, b) => format!("{} and {}", side(a), side(b)),
        Cond::Or(a, b) => match options(c) {
            Some((n, o)) => format!("{n} is {}", o.join(" or ")),
            None => format!("{} or {}", cond(a), cond(b)),
        },
    }
}

/// `a is x or a is y` as `a` and its options.
fn options(c: &Cond) -> Option<(&str, Vec<String>)> {
    match c {
        Cond::Is(n, l @ Lit::Choice(_)) => Some((n, vec![lit(l)])),
        Cond::Or(a, b) => {
            let ((n, mut left), (m, right)) = (options(a)?, options(b)?);
            left.extend(right);
            (n == m).then_some((n, left))
        }
        _ => None,
    }
}
