//! All the cases of a decision. Numbers are cut into ranges at the constants they
//! are compared with: inside one range every rule gives the same answer.

use crate::ast::*;
use crate::parse::money;
use std::collections::BTreeSet;

/// More combinations than this are too many to check, and to understand.
const LIMIT: usize = 200_000;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Val {
    Num(i64),
    Choice(String),
}

pub(crate) fn val(lit: &Lit) -> Val {
    match lit {
        Lit::Int(n) | Lit::Money(n) => Val::Num(*n),
        Lit::Choice(c) => Val::Choice(c.clone()),
    }
}

pub(crate) struct Axis {
    pub name: String,
    values: Values,
}

enum Values {
    Choice(Vec<String>),
    Num {
        ranges: Vec<(i64, i64)>,
        money: bool,
    },
}

pub(crate) enum Spelled<'a> {
    Options(Vec<&'a str>),
    /// `i64::MIN` and `i64::MAX` are no limit.
    Ranges(Vec<(i64, i64)>),
}

/// Ranges that follow each other as one range.
fn merge(ranges: &[(i64, i64)], set: &[usize]) -> Vec<(i64, i64)> {
    let mut merged: Vec<(i64, i64)> = Vec::new();
    for &i in set {
        let (low, high) = ranges[i];
        match merged.last_mut() {
            Some(last) if last.1.checked_add(1) == Some(low) => last.1 = high,
            _ => merged.push((low, high)),
        }
    }
    merged
}

impl Axis {
    pub fn len(&self) -> usize {
        match &self.values {
            Values::Choice(o) => o.len(),
            Values::Num { ranges, .. } => ranges.len(),
        }
    }

    /// One value that stands for the whole range.
    pub fn sample(&self, i: usize) -> Val {
        match &self.values {
            Values::Choice(o) => Val::Choice(o[i].clone()),
            Values::Num { ranges, .. } => match ranges[i] {
                (i64::MIN, high) => Val::Num(high),
                (low, _) => Val::Num(low),
            },
        }
    }

    /// The names of these options, or the ranges of these numbers.
    pub fn spell(&self, set: &[usize]) -> Spelled<'_> {
        match &self.values {
            Values::Choice(o) => Spelled::Options(set.iter().map(|&i| o[i].as_str()).collect()),
            Values::Num { ranges, .. } => Spelled::Ranges(merge(ranges, set)),
        }
    }

    fn describe(&self, set: &[usize]) -> String {
        let name = &self.name;
        match &self.values {
            Values::Choice(o) => {
                let names: Vec<_> = set.iter().map(|&i| o[i].as_str()).collect();
                format!("{name} is {}", names.join(" or "))
            }
            Values::Num { ranges, money: m } => {
                let show = |n| if *m { money(n) } else { n.to_string() };
                let parts: Vec<_> = merge(ranges, set)
                    .into_iter()
                    .map(|(low, high)| match (low, high) {
                        (i64::MIN, i64::MAX) => format!("{name} is anything"),
                        (i64::MIN, h) => format!("{name} <= {}", show(h)),
                        (l, i64::MAX) => format!("{name} >= {}", show(l)),
                        (l, h) if l == h => format!("{name} is {}", show(l)),
                        (l, h) => format!("{name} from {} to {}", show(l), show(h)),
                    })
                    .collect();
                parts.join(" or ")
            }
        }
    }
}

/// A decision and the earlier decisions that its rules ask about, at any depth.
pub(crate) fn reach<'a>(all: &'a [Decision], d: &'a Decision) -> Vec<&'a Decision> {
    let mut out = vec![d];
    let mut at = 0;
    while at < out.len() {
        let mut names = BTreeSet::new();
        for c in out[at].rules.iter().filter_map(|r| r.when.as_ref()) {
            asks(c, &mut names);
        }
        for d in all.iter().filter(|d| names.contains(d.name.as_str())) {
            if !out.iter().any(|o| o.name == d.name) {
                out.push(d);
            }
        }
        at += 1;
    }
    out
}

/// The inputs that can change the result of a decision.
pub(crate) fn needs<'a>(f: &'a Feature, d: &Decision) -> Vec<&'a Input> {
    let mut names = BTreeSet::new();
    for r in reach(&f.decisions, d).iter().flat_map(|d| &d.rules) {
        if let Some(c) = &r.when {
            asks(c, &mut names);
        }
        reads(&r.then, &mut names);
    }
    f.inputs
        .iter()
        .filter(|i| names.contains(i.name.as_str()))
        .collect()
}

pub(crate) fn asks_about(c: &Cond, name: &str) -> bool {
    let mut names = BTreeSet::new();
    asks(c, &mut names);
    names.contains(name)
}

fn asks<'a>(c: &'a Cond, names: &mut BTreeSet<&'a str>) {
    match c {
        Cond::Is(n, _) | Cond::IsNot(n, _) | Cond::Range(n, ..) => {
            names.insert(n);
        }
        Cond::And(a, b) | Cond::Or(a, b) => {
            asks(a, names);
            asks(b, names);
        }
    }
}

fn reads<'a>(e: &'a Expr, names: &mut BTreeSet<&'a str>) {
    match e {
        Expr::Lit(_) => {}
        Expr::Input(n) => {
            names.insert(n);
        }
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) => {
            reads(a, names);
            reads(b, names);
        }
        Expr::Div(a, ..) => reads(a, names),
    }
}

/// The inputs that the rules look at. `decisions` must include the ones they ask about.
pub(crate) fn axes(inputs: &[Input], decisions: &[&Decision]) -> Result<Vec<Axis>, String> {
    let axes = all_axes(inputs, decisions);
    let size = axes.iter().fold(1usize, |n, a| n.saturating_mul(a.len()));
    if size > LIMIT {
        return Err(format!(
            "the rules combine too many inputs ({size} cases); split the decision"
        ));
    }
    Ok(axes)
}

/// The same without a limit, for code that does not look at every combination.
pub(crate) fn all_axes(inputs: &[Input], decisions: &[&Decision]) -> Vec<Axis> {
    let mut axes = Vec::new();
    for input in inputs {
        let mut used = false;
        let mut cuts = BTreeSet::new();
        for rule in decisions.iter().flat_map(|d| &d.rules) {
            if let Some(c) = &rule.when {
                cut(c, &input.name, &mut used, &mut cuts);
            }
        }
        if !used {
            continue;
        }
        let values = match &input.ty {
            Type::Choice(o) => Values::Choice(o.clone()),
            ty => {
                cuts.remove(&i64::MIN);
                let mut ranges = Vec::new();
                let mut low = i64::MIN;
                for c in cuts {
                    ranges.push((low, c - 1));
                    low = c;
                }
                ranges.push((low, i64::MAX));
                Values::Num {
                    ranges,
                    money: *ty == Type::Money,
                }
            }
        };
        axes.push(Axis {
            name: input.name.clone(),
            values,
        });
    }
    axes
}

fn cut(c: &Cond, name: &str, used: &mut bool, cuts: &mut BTreeSet<i64>) {
    let mut range = |low: Option<i64>, high: Option<i64>| {
        *used = true;
        cuts.extend(low);
        cuts.extend(high.and_then(|h| h.checked_add(1)));
    };
    let num = |l: &Lit| match l {
        Lit::Int(n) | Lit::Money(n) => Some(*n),
        Lit::Choice(_) => None,
    };
    match c {
        Cond::Is(n, l) | Cond::IsNot(n, l) if n == name => range(num(l), num(l)),
        Cond::Range(n, l, h) if n == name => {
            range(l.as_ref().and_then(num), h.as_ref().and_then(num))
        }
        Cond::And(a, b) | Cond::Or(a, b) => {
            cut(a, name, used, cuts);
            cut(b, name, used, cuts);
        }
        _ => {}
    }
}

pub(crate) fn holds(c: &Cond, env: &dyn Fn(&str) -> Val) -> bool {
    match c {
        Cond::Is(n, l) => env(n) == val(l),
        Cond::IsNot(n, l) => env(n) != val(l),
        Cond::Range(n, low, high) => {
            let Val::Num(n) = env(n) else { return false };
            let bound = |l: &Lit| match l {
                Lit::Int(n) | Lit::Money(n) => *n,
                Lit::Choice(_) => unreachable!("checked types"),
            };
            low.as_ref().is_none_or(|l| n >= bound(l))
                && high.as_ref().is_none_or(|h| n <= bound(h))
        }
        Cond::And(a, b) => holds(a, env) && holds(b, env),
        Cond::Or(a, b) => holds(a, env) || holds(b, env),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Outcome {
    Missing,
    /// Rules that apply together and disagree.
    Conflict(Vec<usize>),
    /// The rules that decide. They all give the same result.
    Rules(Vec<usize>),
}

pub(crate) fn outcome(d: &Decision, env: &dyn Fn(&str) -> Val) -> Outcome {
    let applies: Vec<usize> = (0..d.rules.len())
        .filter(|&i| d.rules[i].when.as_ref().is_none_or(|c| holds(c, env)))
        .collect();
    let wins: Vec<usize> = applies
        .iter()
        .copied()
        .filter(|&i| {
            !applies
                .iter()
                .any(|&j| d.rules[j].overrides.contains(&d.rules[i].name))
        })
        .collect();
    match wins.first() {
        None => Outcome::Missing,
        Some(&f) if wins.iter().all(|&i| d.rules[i].then == d.rules[f].then) => {
            Outcome::Rules(wins)
        }
        _ => Outcome::Conflict(wins),
    }
}

/// Calls `f` with every combination of the axes.
pub(crate) fn each(sizes: &[usize], mut f: impl FnMut(&[usize])) {
    let mut point = vec![0; sizes.len()];
    loop {
        f(&point);
        let Some(i) = (0..sizes.len()).rev().find(|&i| point[i] + 1 < sizes[i]) else {
            return;
        };
        point[i] += 1;
        point[i + 1..].fill(0);
    }
}

/// The value of an input at one point of the axes.
pub(crate) fn sample(axes: &[Axis], point: &[usize], name: &str) -> Option<Val> {
    let i = axes.iter().position(|a| a.name == name)?;
    Some(axes[i].sample(point[i]))
}

/// The value of an input, or of a decision that the rules ask about.
pub(crate) fn find(all: &[Decision], inputs: &dyn Fn(&str) -> Option<Val>, name: &str) -> Val {
    if let Some(v) = inputs(name) {
        return v;
    }
    let d = all.iter().find(|d| d.name == name);
    let d = d.expect("every name in a condition was checked");
    match outcome(d, &|n| find(all, inputs, n)) {
        Outcome::Rules(r) => match &d.rules[r[0]].then {
            Expr::Lit(l) => val(l),
            _ => unreachable!("rules only ask about decisions with options"),
        },
        _ => unreachable!("a decision is checked before the ones that ask about it"),
    }
}

/// Joins the cases with the same label into as few descriptions as it can.
pub(crate) fn summary<L: Clone + PartialEq>(
    axes: &[Axis],
    label: impl Fn(&[usize]) -> Option<L>,
) -> Vec<(String, L)> {
    let sizes: Vec<usize> = axes.iter().map(Axis::len).collect();
    let mut labels = Vec::new();
    each(&sizes, |p| labels.push(label(p)));
    let index = |p: &[usize]| p.iter().zip(&sizes).fold(0, |n, (i, s)| n * s + i);
    let mut covered = vec![false; labels.len()];
    let mut out = Vec::new();
    each(&sizes, |start| {
        let at = index(start);
        let Some(l) = &labels[at] else { return };
        if covered[at] {
            return;
        }
        // grow one case along each input while the label stays the same
        let mut sets: Vec<Vec<usize>> = start.iter().map(|&i| vec![i]).collect();
        let members = |sets: &[Vec<usize>]| {
            let lens: Vec<usize> = sets.iter().map(Vec::len).collect();
            let mut all = Vec::new();
            each(&lens, |p| {
                let point: Vec<usize> = p.iter().zip(sets).map(|(&i, s)| s[i]).collect();
                all.push(index(&point));
            });
            all
        };
        for dim in 0..sizes.len() {
            for v in 0..sizes[dim] {
                if v == start[dim] {
                    continue;
                }
                let mut slice = sets.clone();
                slice[dim] = vec![v];
                if members(&slice)
                    .iter()
                    .all(|&i| labels[i].as_ref() == Some(l))
                {
                    sets[dim].push(v);
                }
            }
            sets[dim].sort_unstable();
        }
        for i in members(&sets) {
            covered[i] = true;
        }
        let parts: Vec<String> = sets
            .iter()
            .zip(axes)
            .filter(|(s, a)| s.len() < a.len())
            .map(|(s, a)| a.describe(s))
            .collect();
        let text = if parts.is_empty() {
            "always".into()
        } else {
            parts.join(", ")
        };
        out.push((text, l.clone()));
    });
    out
}

/// How many bits a calculation can need. `eval` and the Rust module use `i128`.
pub(crate) fn bits(e: &Expr) -> u32 {
    match e {
        Expr::Lit(Lit::Int(n) | Lit::Money(n)) => 64 - n.unsigned_abs().leading_zeros(),
        Expr::Lit(Lit::Choice(_)) => 0,
        Expr::Input(_) => 64,
        Expr::Add(a, b) | Expr::Sub(a, b) => bits(a).max(bits(b)).saturating_add(1),
        Expr::Mul(a, b) => bits(a).saturating_add(bits(b)),
        Expr::Div(a, ..) => bits(a).saturating_add(1),
    }
}

/// `Err` holds the name of an input that `env` does not know.
pub(crate) fn eval(e: &Expr, env: &dyn Fn(&str) -> Option<Val>) -> Result<Val, String> {
    let num = |e: &Expr| match eval(e, env)? {
        Val::Num(n) => Ok::<_, String>(i128::from(n)),
        Val::Choice(_) => unreachable!("checked types"),
    };
    let n = match e {
        Expr::Lit(l) => return Ok(val(l)),
        Expr::Input(n) => return env(n).ok_or_else(|| n.clone()),
        Expr::Add(a, b) => num(a)? + num(b)?,
        Expr::Sub(a, b) => num(a)? - num(b)?,
        Expr::Mul(a, b) => num(a)? * num(b)?,
        Expr::Div(a, by, round) => {
            let (a, by) = (num(a)?, i128::from(*by));
            a.div_euclid(by) + i128::from(*round == Round::Up && a.rem_euclid(by) != 0)
        }
    };
    // the Rust module panics here; a case that needs such a number cannot be written
    Ok(Val::Num(i64::try_from(n).unwrap_or(if n < 0 {
        i64::MIN
    } else {
        i64::MAX
    })))
}

pub(crate) fn show(v: &Val, ty: &Type) -> String {
    match v {
        Val::Num(n) if *ty == Type::Money => money(*n),
        Val::Num(n) => n.to_string(),
        Val::Choice(c) => c.clone(),
    }
}

/// An expression as it is written in a feature.
pub(crate) fn text(e: &Expr) -> String {
    let inner = |e: &Expr| match e {
        Expr::Add(..) | Expr::Sub(..) => format!("({})", text(e)),
        _ => text(e),
    };
    match e {
        Expr::Lit(Lit::Money(n)) => money(*n),
        Expr::Lit(Lit::Int(n)) => n.to_string(),
        Expr::Lit(Lit::Choice(c)) => c.clone(),
        Expr::Input(n) => n.clone(),
        Expr::Add(a, b) => format!("{} + {}", text(a), text(b)),
        Expr::Sub(a, b) => format!("{} - {}", text(a), inner(b)),
        Expr::Mul(a, b) => format!("{} * {}", inner(a), inner(b)),
        Expr::Div(a, by, Round::Down) => format!("{} / {by} rounded down", inner(a)),
        Expr::Div(a, by, Round::Up) => format!("{} / {by} rounded up", inner(a)),
    }
}
