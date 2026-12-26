use crate::expr;
use crate::signature::{parse_signature, At, Cursor, Param, Signature};
use crate::{Check, Diagnostic, Spec};

const MAX_VARS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd)]
enum Section {
    Prose,
    Examples,
    Invariants,
}

/// Parses a spec file, or returns every problem found in it.
pub fn parse(text: &str) -> Result<Spec, Vec<Diagnostic>> {
    let mut diags = Diagnostics(Vec::new());
    let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l));
    let mut next_non_empty = || lines.find(|(_, l)| !l.trim().is_empty());

    let title = match next_non_empty() {
        Some((n, l)) if l.starts_with("# ") => (n, l[2..].trim()),
        found => {
            let line = found.map_or(1, |(n, _)| n);
            diags.add(line, 1, "expected a title such as `# function_name`");
            return Err(diags.0);
        }
    };
    let signature = match next_non_empty() {
        Some((n, l)) if !l.starts_with('#') => match parse_signature(l.trim_end()) {
            Ok(sig) => sig,
            Err((at, message)) => {
                let hint = "; the signature looks like `name(arg: Str) -> Int`";
                diags.at(n, l, at, &format!("{message}{hint}"));
                return Err(diags.0);
            }
        },
        found => {
            let line = found.map_or(title.0 + 1, |(n, _)| n);
            diags.add(
                line,
                1,
                "expected a signature such as `name(arg: Str) -> Int`",
            );
            return Err(diags.0);
        }
    };
    if title.1 != signature.name {
        let message = format!(
            "the title is `{}` but the signature names `{}`",
            title.1, signature.name
        );
        diags.add(title.0, 3, &message);
    }

    let mut section = Section::Prose;
    let mut examples_heading = None;
    let mut fenced = false;
    let mut prose = Vec::new();
    let mut examples = Vec::new();
    let mut invariants = Vec::new();
    for (n, line) in lines {
        if section == Section::Prose && line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if !fenced && line.starts_with("## ") {
            let next = match line[3..].trim() {
                "Examples" => Section::Examples,
                "Invariants" => Section::Invariants,
                other => {
                    let message =
                        format!("unknown section `{other}`; use `Examples` or `Invariants`");
                    diags.add(n, 4, &message);
                    continue;
                }
            };
            if next <= section {
                diags.add(n, 4, "this section is repeated or out of order");
            }
            if next == Section::Examples {
                examples_heading = Some(n);
            }
            section = next;
            continue;
        }
        if section == Section::Prose {
            prose.push(line);
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        let Some(item) = line.strip_prefix("- ") else {
            diags.add(n, 1, "expected an item that starts with `- `");
            continue;
        };
        let parsed = match section {
            Section::Examples => example(item, &signature),
            _ => invariant(item, &signature),
        };
        match parsed {
            Ok((vars, expr)) => {
                let check = Check {
                    line: n,
                    source: item.trim().to_string(),
                    vars,
                    expr,
                };
                if section == Section::Examples {
                    examples.push(check);
                } else {
                    invariants.push(check);
                }
            }
            Err((at, message)) => diags.at(n, line, at + 2, &message),
        }
    }
    let prose = prose.join("\n").trim().to_string();
    if prose.is_empty() {
        diags.add(title.0, 1, "the spec has no description");
    }
    if examples.is_empty() && diags.0.is_empty() {
        let line = examples_heading.unwrap_or(title.0);
        diags.add(line, 1, "a spec needs at least one example");
    }
    if !diags.0.is_empty() {
        return Err(diags.0);
    }
    Ok(Spec {
        signature,
        prose,
        examples,
        invariants,
    })
}

type Parsed = (Vec<Param>, expr::Node);

fn example(item: &str, sig: &Signature) -> At<Parsed> {
    Ok((Vec::new(), expr::check(item, sig, &[])?))
}

fn invariant(item: &str, sig: &Signature) -> At<Parsed> {
    let mut c = Cursor::new(item, 0);
    if !c.eat("for ") {
        return Err((0, "an invariant starts with `for name: Type,`".into()));
    }
    let mut vars: Vec<Param> = Vec::new();
    loop {
        c.skip_spaces();
        let start = c.pos;
        let var = c.param()?;
        if var.name == sig.name || vars.iter().any(|v| v.name == var.name) {
            return Err((start, format!("`{}` is already used", var.name)));
        }
        vars.push(var);
        if vars.len() > MAX_VARS {
            return Err((start, format!("at most {MAX_VARS} variables are allowed")));
        }
        if !c.eat(",") {
            return Err((c.pos, "expected `,`".into()));
        }
        // `name:` starts another variable; anything else is the expression.
        let mut ahead = Cursor::new(item, c.pos);
        if ahead.name().is_err() || !ahead.eat(":") {
            break;
        }
    }
    c.skip_spaces();
    let node = expr::check(c.rest(), sig, &vars).map_err(|(at, m)| (at + c.pos, m))?;
    Ok((vars, node))
}

struct Diagnostics(Vec<Diagnostic>);

impl Diagnostics {
    fn add(&mut self, line: usize, col: usize, message: &str) {
        self.0.push(Diagnostic {
            line,
            col,
            message: message.to_string(),
        });
    }

    /// Adds a problem at a byte offset into `text`.
    fn at(&mut self, line: usize, text: &str, offset: usize, message: &str) {
        let col = text.char_indices().take_while(|(i, _)| *i < offset).count();
        self.add(line, col + 1, message);
    }
}
