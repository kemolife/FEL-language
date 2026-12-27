//! Rules that somebody could change by mistake without any problem in `check`.

use crate::ast::*;
use crate::check::check;
use crate::table::text;
use crate::Problem;

/// Gives every rule each other result and checks the feature again. Returns the rules
/// where no case, `never` or other rule noticed it. The feature must have no problems.
pub fn guards(f: &Feature) -> Vec<Problem> {
    let mut out = Vec::new();
    for (i, d) in f.decisions.iter().enumerate() {
        for (j, r) in d.rules.iter().enumerate() {
            let unnoticed: Vec<String> = others(&d.ty, &r.then)
                .into_iter()
                .filter(|then| {
                    let mut changed = f.clone();
                    changed.decisions[i].rules[j].then = then.clone();
                    check(changed).is_ok()
                })
                .map(|then| format!("`{}`", text(&then)))
                .collect();
            if !unnoticed.is_empty() {
                out.push(Problem {
                    line: r.line,
                    message: format!(
                        "nothing guards the rule `{}`: `{}` could be {} instead of `{}`",
                        r.name,
                        d.name,
                        unnoticed.join(" or "),
                        text(&r.then)
                    ),
                });
            }
        }
    }
    out
}

/// The other options, or for a number the same calculation with a result that is one higher.
fn others(ty: &Type, then: &Expr) -> Vec<Expr> {
    let one = match ty {
        Type::Choice(options) => {
            let all = options.iter().map(|o| Expr::Lit(Lit::Choice(o.clone())));
            return all.filter(|e| e != then).collect();
        }
        Type::Int => Lit::Int(1),
        Type::Money => Lit::Money(1),
    };
    vec![Expr::Add(Box::new(then.clone()), Box::new(Expr::Lit(one)))]
}
