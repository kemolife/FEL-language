//! Names, types, gaps, contradictions, dead rules and confirmed cases.

use crate::ast::*;
use crate::rust::{input_name, type_name};
use crate::table::{
    asks_about, axes, bits, each, eval, find, holds, outcome, reach, sample, show, summary, text,
    val, Axis, Outcome, Val,
};
use crate::Problem;
use std::collections::BTreeSet;

/// Checks shared lists on their own.
pub fn check_words(w: Words) -> Result<Words, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut problem = |line, message| problems.push(Problem { line, message });
    if w.lists.is_empty() {
        problem(1, "there are no lists: add a `type`".into());
    }
    for (i, l) in w.lists.iter().enumerate() {
        if w.lists[..i].iter().any(|o| o.name == l.name) {
            problem(l.line, format!("`{}` is declared twice", l.name));
        }
        if ["Int", "Money"].contains(&l.name.as_str()) || type_name(&l.name) != l.name {
            problem(l.line, format!("`{}` already has a meaning", l.name));
        }
        for o in repeated(&l.options) {
            problem(l.line, format!("the option `{o}` is listed twice"));
        }
    }
    if problems.is_empty() {
        Ok(w)
    } else {
        Err(problems)
    }
}

fn repeated(options: &[String]) -> Vec<&String> {
    let mut seen = BTreeSet::new();
    options.iter().filter(|o| !seen.insert(*o)).collect()
}

/// Returns the feature with every name resolved, or everything that is wrong with it.
pub fn check(mut f: Feature) -> Result<Feature, Vec<Problem>> {
    let mut c = Checker {
        inputs: f.inputs.clone(),
        decided: Vec::new(),
        used: BTreeSet::new(),
        problems: Vec::new(),
    };
    c.names(&f);
    for d in &mut f.decisions {
        c.decision(d);
        c.decided.push((d.name.clone(), d.ty.clone()));
    }
    // an input that only a `never` asks about still changes nothing
    let used = c.used.clone();
    for (i, n) in f.nevers.iter().enumerate() {
        if f.nevers[..i].iter().any(|o| o.title == n.title) {
            c.problem(n.line, format!("there are two `never \"{}\"`", n.title));
        }
        c.cond(n.line, &n.when);
    }
    c.used = used;
    if c.problems.is_empty() {
        for i in &f.inputs {
            if !c.used.contains(&i.name) {
                c.problem(i.line, format!("no rule uses `{}`", i.name));
            }
        }
        let mut broken = BTreeSet::new();
        for d in &f.decisions {
            // a gap in one decision would come back in every decision that asks about it
            let parts = reach(&f.decisions, d);
            if parts.iter().any(|p| broken.contains(p.name.as_str())) {
                continue;
            }
            let before = c.problems.len();
            c.cover(&f.decisions, d);
            if c.problems.len() > before {
                broken.insert(d.name.as_str());
            }
        }
        for n in &f.nevers {
            c.never(&f.decisions, n, &broken);
        }
    }
    if c.problems.is_empty() {
        Ok(f)
    } else {
        c.problems.sort_by_key(|p| p.line);
        Err(c.problems)
    }
}

struct Checker {
    inputs: Vec<Input>,
    /// Decisions above the current one.
    decided: Vec<(String, Type)>,
    used: BTreeSet<String>,
    problems: Vec<Problem>,
}

fn kind(ty: &Type) -> &'static str {
    match ty {
        Type::Int => "a whole number",
        Type::Money => "an amount like `10.00`",
        Type::Choice(_) => "one of its options",
    }
}

impl Checker {
    fn problem(&mut self, line: usize, message: String) {
        self.problems.push(Problem { line, message });
    }

    fn names(&mut self, f: &Feature) {
        if f.decisions.is_empty() {
            self.problem(1, "the feature decides nothing: add a `decide`".into());
        }
        let mut seen = BTreeSet::new();
        let all = f.inputs.iter().map(|i| (&i.name, &i.ty, i.line));
        for (name, ty, line) in all.chain(f.decisions.iter().map(|d| (&d.name, &d.ty, d.line))) {
            if !seen.insert(name) {
                self.problem(line, format!("`{name}` is declared twice"));
            }
            if let Type::Choice(options) = ty {
                for o in repeated(options) {
                    self.problem(line, format!("the option `{o}` is listed twice"));
                }
            }
        }
        self.type_names(f);
    }

    /// The names of the types in the compiled module must differ.
    fn type_names(&mut self, f: &Feature) {
        let mut own: Vec<(String, usize)> = Vec::new();
        let mut shared = BTreeSet::new();
        let inputs = f.inputs.iter().map(|i| (&i.name, &i.ty, &i.list, i.line));
        let decisions = f
            .decisions
            .iter()
            .map(|d| (&d.name, &d.ty, &d.list, d.line));
        for (name, ty, list, line) in inputs.chain(decisions) {
            match (list, ty) {
                (Some(l), _) => {
                    shared.insert(l.clone());
                }
                (None, Type::Choice(_)) => own.push((type_name(name), line)),
                _ => {}
            }
        }
        own.extend(f.decisions.iter().map(|d| (input_name(d), d.line)));
        if let (Some(w), true) = (&f.words, shared.is_empty()) {
            self.problem(w.line, format!("nothing uses a list of `{}`", w.name));
        }
        for (name, line) in own {
            if !shared.insert(name.clone()) {
                self.problem(
                    line,
                    format!("two types would get the name `{name}`: use another name here"),
                );
            }
        }
    }

    fn input(&mut self, line: usize, name: &str) -> Option<Type> {
        self.used.insert(name.into());
        let ty = self.inputs.iter().find(|i| i.name == name);
        let ty = ty.map(|i| i.ty.clone());
        if ty.is_none() {
            self.problem(
                line,
                format!("`{name}` is not a `given` input or an earlier decision"),
            );
        }
        ty
    }

    /// The type of a name in a condition: an input or an earlier decision.
    fn subject(&mut self, line: usize, name: &str) -> Option<Type> {
        match self.decided.iter().find(|(n, _)| n == name) {
            Some((_, ty @ Type::Choice(_))) => Some(ty.clone()),
            Some(_) => {
                self.problem(
                    line,
                    format!(
                        "a condition cannot ask about `{name}`: it is a number, not a list of options"
                    ),
                );
                None
            }
            None => self.input(line, name),
        }
    }

    /// Checks that a value belongs to a type.
    fn fits(&mut self, line: usize, what: &str, ty: &Type, lit: &Lit) {
        match (ty, lit) {
            (Type::Int, Lit::Int(_)) | (Type::Money, Lit::Money(_)) => {}
            (Type::Choice(o), Lit::Choice(c)) if o.contains(c) => {}
            (Type::Choice(o), _) => self.problem(line, format!("`{what}` is {}", list(o, " or "))),
            _ => self.problem(line, format!("`{what}` needs {}", kind(ty))),
        }
    }

    fn cond(&mut self, line: usize, c: &Cond) {
        match c {
            Cond::Is(n, l) | Cond::IsNot(n, l) => {
                if let Some(ty) = self.subject(line, n) {
                    self.fits(line, n, &ty, l);
                }
            }
            Cond::Range(n, low, high) => {
                let Some(ty) = self.subject(line, n) else {
                    return;
                };
                for l in low.iter().chain(high) {
                    self.fits(line, n, &ty, l);
                }
                if let (Some(Lit::Int(a) | Lit::Money(a)), Some(Lit::Int(b) | Lit::Money(b))) =
                    (low, high)
                {
                    if a > b {
                        self.problem(line, format!("the range of `{n}` is empty"));
                    }
                }
            }
            Cond::And(a, b) | Cond::Or(a, b) => {
                self.cond(line, a);
                self.cond(line, b);
            }
        }
    }

    /// The type of a calculation: `Int` or `Money`.
    fn expr(&mut self, line: usize, e: &Expr) -> Option<Type> {
        match e {
            Expr::Lit(Lit::Int(_)) => Some(Type::Int),
            Expr::Lit(Lit::Money(_)) => Some(Type::Money),
            Expr::Lit(Lit::Choice(_)) => None,
            Expr::Input(n) if self.decided.iter().any(|(d, _)| d == n) => {
                self.problem(
                    line,
                    format!("a calculation cannot use the decision `{n}` yet"),
                );
                None
            }
            Expr::Input(n) => match self.input(line, n)? {
                Type::Choice(_) => {
                    self.problem(line, format!("`{n}` is not a number"));
                    None
                }
                ty => Some(ty),
            },
            Expr::Add(a, b) | Expr::Sub(a, b) => {
                let (a, b) = (self.expr(line, a)?, self.expr(line, b)?);
                if a != b {
                    self.problem(line, "cannot add or subtract an amount and a number".into());
                    return None;
                }
                Some(a)
            }
            Expr::Mul(a, b) => match (self.expr(line, a)?, self.expr(line, b)?) {
                (Type::Money, Type::Money) => {
                    self.problem(line, "cannot multiply two amounts".into());
                    None
                }
                (Type::Int, Type::Int) => Some(Type::Int),
                _ => Some(Type::Money),
            },
            Expr::Div(a, ..) => self.expr(line, a),
        }
    }

    fn decision(&mut self, d: &mut Decision) {
        let names: Vec<String> = d.rules.iter().map(|r| r.name.clone()).collect();
        for (i, r) in d.rules.iter_mut().enumerate() {
            if names[..i].contains(&r.name) {
                self.problem(r.line, format!("there are two rules `{}`", r.name));
            }
            for o in &r.overrides {
                if !names.contains(o) || *o == r.name {
                    self.problem(r.line, format!("`{}` cannot override `{o}`", r.name));
                }
            }
            if let Some(c) = &r.when {
                self.cond(r.line, c);
            }
            if let Type::Choice(_) = d.ty {
                // here a single word is an option, not an input
                let lit = match &r.then {
                    Expr::Input(w) => Lit::Choice(w.clone()),
                    Expr::Lit(l) => l.clone(),
                    _ => Lit::Int(0),
                };
                self.fits(r.line, &d.name, &d.ty, &lit);
                r.then = Expr::Lit(lit);
            } else if let Some(ty) = self.expr(r.line, &r.then) {
                if bits(&r.then) > 126 {
                    self.problem(r.line, "this calculation multiplies too many inputs".into());
                }
                if ty != d.ty {
                    self.problem(r.line, format!("`{}` needs {}", d.name, kind(&d.ty)));
                }
            }
        }
        if order(d).is_none() {
            self.problem(d.line, "rules override each other in a circle".into());
        }
        for c in &d.cases {
            for (i, (name, lit)) in c.given.iter().enumerate() {
                if c.given[..i].iter().any(|(n, _)| n == name) {
                    self.problem(c.line, format!("the case gives `{name}` twice"));
                }
                match self.inputs.iter().find(|i| i.name == *name) {
                    Some(i) => self.fits(c.line, name, &i.ty.clone(), lit),
                    None => self.problem(c.line, format!("`{name}` is not a `given` input")),
                }
            }
            self.fits(c.line, &d.name, &d.ty, &c.then);
        }
    }

    /// Looks at every case of a decision.
    fn cover(&mut self, all: &[Decision], d: &Decision) {
        let axes = match axes(&self.inputs, &reach(all, d)) {
            Ok(a) => a,
            Err(m) => return self.problem(d.line, m),
        };
        let at = |p: &[usize]| outcome(d, &|n| find(all, &|n| sample(&axes, p, n), n));
        let gaps = summary(&axes, |p| (at(p) == Outcome::Missing).then_some(()));
        for (when, ()) in gaps {
            self.problem(
                d.line,
                format!("no rule decides `{}`\n  when {when}", d.name),
            );
        }
        for (j, second) in d.rules.iter().enumerate() {
            for (i, first) in d.rules[..j].iter().enumerate() {
                if first.then == second.then {
                    continue;
                }
                let both = summary(&axes, |p| match at(p) {
                    Outcome::Conflict(r) => (r.contains(&i) && r.contains(&j)).then_some(()),
                    _ => None,
                });
                let Some((when, ())) = both.first() else {
                    continue;
                };
                let side = |r: &Rule| {
                    format!(
                        "\n    `{}` gives {}: \"{}\" (line {})",
                        r.name,
                        text(&r.then),
                        r.because,
                        r.line
                    )
                };
                self.problem(
                    second.line,
                    format!(
                        "`{}` and `{}` disagree\n  when {when}{}{}",
                        first.name,
                        second.name,
                        side(first),
                        side(second)
                    ),
                );
            }
        }
        let mut winners = BTreeSet::new();
        let sizes: Vec<usize> = axes.iter().map(Axis::len).collect();
        each(&sizes, |p| {
            if let Outcome::Rules(w) | Outcome::Conflict(w) = at(p) {
                winners.extend(w);
            }
        });
        for (i, r) in d.rules.iter().enumerate() {
            if !winners.contains(&i) {
                self.problem(
                    r.line,
                    format!("the rule `{}` never decides anything", r.name),
                );
            }
        }
        for c in &d.cases {
            if let Err(m) = confirm(all, d, c, &axes) {
                self.problem(c.line, format!("case \"{}\": {m}", c.title));
            }
        }
    }

    /// Looks for a case that a `never` forbids.
    fn never(&mut self, all: &[Decision], n: &Never, broken: &BTreeSet<&str>) {
        // a decision that asks what the `never` asks, to look at the same inputs
        let probe = Decision {
            name: String::new(),
            about: String::new(),
            ty: Type::Int,
            list: None,
            rules: vec![Rule {
                name: String::new(),
                when: Some(n.when.clone()),
                then: Expr::Lit(Lit::Int(0)),
                because: String::new(),
                overrides: Vec::new(),
                line: n.line,
            }],
            cases: Vec::new(),
            line: n.line,
        };
        let asked: Vec<&Decision> = all
            .iter()
            .filter(|d| asks_about(&n.when, &d.name))
            .collect();
        if asked.is_empty() {
            let m =
                "asks only about inputs, and rules cannot prevent an input: ask about a decision";
            return self.problem(n.line, format!("never \"{}\": {m}", n.title));
        }
        let parts = reach(all, &probe);
        if parts.iter().any(|d| broken.contains(d.name.as_str())) {
            return;
        }
        // with decisions as free as inputs: a condition that fails even then checks nothing
        let mut free = self.inputs.clone();
        free.extend(asked.iter().map(|d| Input {
            name: d.name.clone(),
            about: String::new(),
            ty: d.ty.clone(),
            list: None,
            line: d.line,
        }));
        let (free, axes) = match (axes(&free, &[&probe]), axes(&self.inputs, &parts)) {
            (Ok(f), Ok(a)) => (f, a),
            (Err(m), _) | (_, Err(m)) => return self.problem(n.line, m),
        };
        let sizes: Vec<usize> = free.iter().map(Axis::len).collect();
        let mut possible = false;
        each(&sizes, |p| {
            possible = possible
                || holds(&n.when, &|name| {
                    sample(&free, p, name).expect("every name in the condition has an axis")
                });
        });
        if !possible {
            let m = "the condition contradicts itself, so it checks nothing";
            return self.problem(n.line, format!("never \"{}\": {m}", n.title));
        }
        // the rules that lead there, one for each decision in the condition
        let found = summary(&axes, |p| {
            let env = |name: &str| find(all, &|n| sample(&axes, p, n), name);
            holds(&n.when, &env).then(|| {
                let rule = |d: &&Decision| match outcome(d, &env) {
                    Outcome::Rules(r) => r[0],
                    _ => unreachable!("gaps and conflicts are in `broken`"),
                };
                asked.iter().map(rule).collect::<Vec<usize>>()
            })
        });
        for (when, rules) in found {
            let mut m = format!("never \"{}\": but it happens\n  when {when}", n.title);
            for (d, r) in asked.iter().zip(rules) {
                let r = &d.rules[r];
                m += &format!(
                    "\n    `{}` is {}: the rule `{}` (line {})",
                    d.name,
                    text(&r.then),
                    r.name,
                    r.line
                );
            }
            self.problem(n.line, m);
        }
    }
}

/// Compares a case with the rules, for every value of the inputs it leaves out.
fn confirm(all: &[Decision], d: &Decision, c: &Case, axes: &[Axis]) -> Result<(), String> {
    let given = |name: &str| c.given.iter().find(|(n, _)| n == name).map(|(_, l)| val(l));
    let sizes: Vec<usize> = axes
        .iter()
        .map(|a| if given(&a.name).is_some() { 1 } else { a.len() })
        .collect();
    let mut result = Ok(());
    each(&sizes, |p| {
        if result.is_err() {
            return;
        }
        let inputs = |name: &str| given(name).or_else(|| sample(axes, p, name));
        let env = |name: &str| find(all, &inputs, name);
        // gaps and conflicts are reported on their own
        let Outcome::Rules(rules) = outcome(d, &env) else {
            return;
        };
        let rule = &d.rules[rules[0]];
        result = match eval(&rule.then, &given) {
            Err(name) => Err(format!("give `{name}`, because the result depends on it")),
            Ok(v) if v != val(&c.then) => Err(format!(
                "expected {}, but the rule `{}` gives {}",
                show(&val(&c.then), &d.ty),
                rule.name,
                show(&v, &d.ty)
            )),
            Ok(Val::Num(_) | Val::Choice(_)) => Ok(()),
        };
    });
    result
}

/// The rules with each one before the rules it overrides. `None` for a circle.
pub(crate) fn order(d: &Decision) -> Option<Vec<&Rule>> {
    let mut left: Vec<&Rule> = d.rules.iter().collect();
    let mut out = Vec::new();
    while !left.is_empty() {
        let free = left
            .iter()
            .position(|r| !left.iter().any(|o| o.overrides.contains(&r.name)))?;
        out.push(left.remove(free));
    }
    Some(out)
}

fn list(items: &[String], last: &str) -> String {
    let items: Vec<String> = items.iter().map(|i| format!("`{i}`")).collect();
    match items.split_last() {
        Some((end, rest)) if !rest.is_empty() => format!("{}{last}{end}", rest.join(", ")),
        _ => items.concat(),
    }
}
