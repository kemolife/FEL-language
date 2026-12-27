//! The rules of a decision as the arms of a `match` over everything they ask about.

use crate::ast::*;
use crate::table::{holds, Axis};

/// For each axis, the values that an arm accepts.
pub(crate) type Pattern = Vec<Vec<usize>>;

/// A condition as alternatives. No condition accepts everything.
pub(crate) fn patterns(c: Option<&Cond>, axes: &[Axis]) -> Vec<Pattern> {
    let all: Pattern = axes.iter().map(|a| (0..a.len()).collect()).collect();
    match c {
        None => vec![all],
        Some(c) => join(split(c, axes, &all)),
    }
}

fn split(c: &Cond, axes: &[Axis], all: &Pattern) -> Vec<Pattern> {
    match c {
        Cond::Or(a, b) => [split(a, axes, all), split(b, axes, all)].concat(),
        Cond::And(a, b) => {
            let right = split(b, axes, all);
            let left = split(a, axes, all);
            left.iter()
                .flat_map(|l| right.iter().filter_map(|r| both(l, r)))
                .collect()
        }
        Cond::Is(name, _) | Cond::IsNot(name, _) | Cond::Range(name, ..) => {
            let i = axes.iter().position(|a| a.name == *name);
            let i = i.expect("every name in a condition has an axis");
            let mut p = all.clone();
            p[i].retain(|&v| holds(c, &|_| axes[i].sample(v)));
            if p[i].is_empty() {
                vec![]
            } else {
                vec![p]
            }
        }
    }
}

/// The values that both patterns accept.
pub(crate) fn both(a: &Pattern, b: &Pattern) -> Option<Pattern> {
    let common = a.iter().zip(b).map(|(a, b)| {
        let set: Vec<usize> = a.iter().copied().filter(|v| b.contains(v)).collect();
        (!set.is_empty()).then_some(set)
    });
    common.collect()
}

/// Joins alternatives that differ in one place: `(A, C)` and `(B, C)` are `(A | B, C)`.
fn join(mut all: Vec<Pattern>) -> Vec<Pattern> {
    'again: loop {
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                let differ: Vec<usize> = (0..all[i].len())
                    .filter(|&k| all[i][k] != all[j][k])
                    .collect();
                if differ.len() < 2 {
                    let other = all.remove(j);
                    for k in differ {
                        all[i][k].extend(&other[k]);
                        all[i][k].sort_unstable();
                        all[i][k].dedup();
                    }
                    continue 'again;
                }
            }
        }
        return all;
    }
}

/// What none of the patterns accepts.
pub(crate) fn rest(axes: &[Axis], arms: &[Pattern]) -> Vec<Pattern> {
    let mut left = patterns(None, axes);
    for arm in arms {
        left = left.iter().flat_map(|p| without(p, arm)).collect();
    }
    join(left)
}

fn without(p: &Pattern, arm: &Pattern) -> Vec<Pattern> {
    if both(p, arm).is_none() {
        return vec![p.clone()];
    }
    let mut out = Vec::new();
    let mut inside = p.clone();
    for i in 0..p.len() {
        let (hit, missed): (Vec<usize>, Vec<usize>) =
            inside[i].iter().partition(|v| arm[i].contains(v));
        if !missed.is_empty() {
            let mut part = inside.clone();
            part[i] = missed;
            out.push(part);
        }
        inside[i] = hit;
    }
    out
}
