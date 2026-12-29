//! A feature inside a Markdown document: the `fel` blocks are the feature, the rest is for people.

use crate::Problem;

const STARTS: [&str; 7] = ["feature", "use", "given", "decide", "rule", "case", "never"];

struct Fence {
    mark: char,
    len: usize,
    line: usize,
    /// Is it a `fel` block?
    fel: bool,
    /// Did the block already have a line with content?
    started: bool,
}

/// The `fel` blocks of a Markdown document. All other lines become empty, so the line numbers stay.
///
/// A rule that people see but `fel` does not, or the other way round, is an error.
pub fn from_markdown(text: &str) -> Result<String, Vec<Problem>> {
    let mut out = String::new();
    let mut problems = Vec::new();
    let mut fence: Option<Fence> = None;
    let mut comment = false;
    let mut blocks = 0;
    for (i, row) in text.lines().enumerate() {
        let line = i + 1;
        let mut problem = |message: String| problems.push(Problem { line, message });
        let mut rule = "";
        if let Some(f) = &mut fence {
            if closes(row, f) {
                fence = None;
            } else if f.fel {
                rule = row;
                let content = row.trim();
                if !f.started && !content.is_empty() && !content.starts_with("//") {
                    f.started = true;
                    if !STARTS.contains(&first_word(content)) {
                        problem(format!(
                            "a `fel` block has to start with one of these words: {}",
                            STARTS.join(", ")
                        ));
                    }
                }
            } else if looks_like_rule(row) {
                problem("this looks like a rule, but the block is not marked as `fel`".into());
            }
        } else {
            let hidden = comment;
            comment = comment_after(row, comment);
            if let Some(f) = opens(row, line) {
                if f.fel {
                    blocks += 1;
                    if hidden {
                        problem(
                            "this `fel` block is in an HTML comment, so readers do not see it"
                                .into(),
                        );
                    }
                }
                fence = Some(f);
            } else if looks_like_rule(row) {
                problem("this looks like a rule, but it is not in a `fel` block".into());
            }
        }
        out.push_str(rule);
        out.push('\n');
    }
    if let Some(f) = fence {
        problems.push(Problem {
            line: f.line,
            message: "this block has no end".into(),
        });
    }
    if blocks == 0 && problems.is_empty() {
        problems.push(Problem {
            line: 1,
            message: "there is no `fel` block in this document".into(),
        });
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// The marks at the start of a fence, and the text after them.
fn marks(row: &str) -> Option<(char, usize, &str)> {
    let row = row.trim();
    let mark = row.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = row.trim_start_matches(mark);
    let len = row.len() - rest.len();
    (len >= 3).then_some((mark, len, rest.trim()))
}

fn opens(row: &str, line: usize) -> Option<Fence> {
    let (mark, len, info) = marks(row)?;
    if mark == '`' && info.contains('`') {
        return None; // code inside a sentence
    }
    Some(Fence {
        mark,
        len,
        line,
        fel: info.split_whitespace().next() == Some("fel"),
        started: false,
    })
}

fn closes(row: &str, f: &Fence) -> bool {
    marks(row).is_some_and(|(mark, len, rest)| mark == f.mark && len >= f.len && rest.is_empty())
}

/// Is the text after this line in an HTML comment?
fn comment_after(row: &str, mut inside: bool) -> bool {
    let mut rest = row;
    while let Some(at) = rest.find(if inside { "-->" } else { "<!--" }) {
        rest = &rest[at + 3..];
        inside = !inside;
    }
    inside
}

fn first_word(s: &str) -> &str {
    s.split(|c: char| !c.is_ascii_lowercase())
        .next()
        .unwrap_or("")
}

/// A line that is hardly ever a sentence: `rule name`, `case "title"`, `never "title"`, `given name:`, `decide name:`
fn looks_like_rule(row: &str) -> bool {
    let row =
        row.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '>' | '-' | '*' | '+'));
    let Some((word, rest)) = row.split_once(' ') else {
        return false;
    };
    let rest = rest.trim();
    let name = rest
        .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
        .unwrap_or(rest.len());
    let after = rest[name..].trim();
    match word {
        "case" | "never" => rest.starts_with('"'),
        "given" | "decide" => name > 0 && after.starts_with(':'),
        "rule" => {
            name > 0 && (after.is_empty() || matches!(first_word(after), "when" | "overrides"))
        }
        _ => false,
    }
}
