//! What a change of the rules does, as cases instead of lines.

use crate::ast::*;
use crate::doc::cond;
use crate::table::{axes, find, outcome, reach, sample, summary, text, Outcome, Val};

/// Lines that describe every case with a new result. Empty if behavior is the same.
/// Both features must have passed the checker.
pub fn diff(old: &Feature, new: &Feature) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut inputs = old.inputs.clone();
    for i in &new.inputs {
        match inputs.iter_mut().find(|o| o.name == i.name) {
            None => {
                out.push(format!("new input `{}`", i.name));
                inputs.push(i.clone());
            }
            Some(o) => match (&mut o.ty, &i.ty) {
                (Type::Choice(a), Type::Choice(b)) => {
                    for option in b {
                        if !a.contains(option) {
                            out.push(format!("new option `{option}` of `{}`", i.name));
                            a.push(option.clone());
                        }
                    }
                }
                (a, b) if a == b => {}
                _ => return Err(format!("the type of `{}` changed", i.name)),
            },
        }
    }
    for i in &old.inputs {
        match new.inputs.iter().find(|n| n.name == i.name) {
            None => out.push(format!("removed input `{}`", i.name)),
            Some(n) => {
                if let (Type::Choice(a), Type::Choice(b)) = (&i.ty, &n.ty) {
                    for option in a.iter().filter(|o| !b.contains(o)) {
                        out.push(format!("removed option `{option}` of `{}`", i.name));
                    }
                }
            }
        }
    }
    for d in &new.decisions {
        if !old.decisions.iter().any(|o| o.name == d.name) {
            out.push(format!("new decision `{}`", d.name));
        }
    }
    for before in &old.decisions {
        let Some(after) = new.decisions.iter().find(|d| d.name == before.name) else {
            out.push(format!("removed decision `{}`", before.name));
            continue;
        };
        let mut parts = reach(&old.decisions, before);
        parts.extend(reach(&new.decisions, after));
        let axes = axes(&inputs, &parts)?;
        let changes = summary(&axes, |p| {
            let env = |name: &str| sample(&axes, p, name);
            // a removed option is listed above
            if !known(new, &env) {
                return None;
            }
            let b = result(new, after, &env);
            // `is not` can decide a new option that nobody thought about
            if !known(old, &env) {
                return Some(("new case".into(), b));
            }
            let a = result(old, before, &env);
            (a != b).then_some((a, b))
        });
        for (when, (a, b)) in changes {
            out.push(format!("{}: {a} -> {b}\n    when {when}", before.name));
        }
    }
    // without these lines a review would miss that a promise is gone
    let same = |n: &Never, all: &[Never]| all.iter().find(|o| o.title == n.title).cloned();
    for n in &old.nevers {
        match same(n, &new.nevers) {
            None => out.push(format!("removed never \"{}\"", n.title)),
            Some(o) if cond(&o.when) != cond(&n.when) => out.push(format!(
                "never \"{}\": when {} -> when {}",
                n.title,
                cond(&n.when),
                cond(&o.when)
            )),
            Some(_) => {}
        }
    }
    for n in &new.nevers {
        if same(n, &old.nevers).is_none() {
            out.push(format!("new never \"{}\"", n.title));
        }
    }
    Ok(out)
}

fn known(f: &Feature, env: &dyn Fn(&str) -> Option<Val>) -> bool {
    f.inputs.iter().all(|i| match (&i.ty, env(&i.name)) {
        (Type::Choice(o), Some(Val::Choice(c))) => o.contains(&c),
        _ => true,
    })
}

fn result(f: &Feature, d: &Decision, env: &dyn Fn(&str) -> Option<Val>) -> String {
    // a name can be an input in one version and a decision in the other
    let inputs = |name: &str| {
        let own = f.inputs.iter().any(|i| i.name == name);
        own.then(|| env(name)).flatten()
    };
    match outcome(d, &|n| find(&f.decisions, &inputs, n)) {
        Outcome::Rules(r) => text(&d.rules[r[0]].then),
        _ => "nothing".into(),
    }
}
