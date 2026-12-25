//! Text to [`Feature`].

use crate::ast::*;
use crate::Problem;

const RESERVED: &[&str] = &[
    "feature",
    "given",
    "decide",
    "rule",
    "when",
    "then",
    "because",
    "overrides",
    "case",
    "never",
    "and",
    "or",
    "is",
    "not",
    "from",
    "to",
    "rounded",
    "up",
    "down",
];

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    Int(i64),
    Money(i64),
    Str(String),
    Sym(&'static str),
    End,
}

impl Tok {
    fn show(&self) -> String {
        match self {
            Tok::Word(w) => format!("`{w}`"),
            Tok::Int(n) => format!("`{n}`"),
            Tok::Money(n) => format!("`{}`", money(*n)),
            Tok::Str(_) => "a text in quotes".into(),
            Tok::Sym(s) => format!("`{s}`"),
            Tok::End => "the end of the file".into(),
        }
    }
}

/// `1050` as `10.50`
pub(crate) fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let n = cents.unsigned_abs();
    format!("{sign}{}.{:02}", n / 100, n % 100)
}

type Res<T> = Result<T, Problem>;

fn err<T>(line: usize, message: impl Into<String>) -> Res<T> {
    Err(Problem {
        line,
        message: message.into(),
    })
}

fn lex(text: &str) -> Res<Vec<(Tok, usize)>> {
    let mut out = Vec::new();
    for (i, row) in text.lines().enumerate() {
        let line = i + 1;
        let mut rest = row.trim_start();
        while let Some(c) = rest.chars().next() {
            if rest.starts_with("//") {
                break;
            }
            let len = if c.is_ascii_lowercase() {
                let len = rest
                    .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
                    .unwrap_or(rest.len());
                out.push((Tok::Word(rest[..len].into()), line));
                len
            } else if c.is_ascii_uppercase() {
                // only the type names start with a capital letter
                let len = rest
                    .find(|c: char| !c.is_ascii_alphanumeric())
                    .unwrap_or(rest.len());
                out.push((Tok::Word(rest[..len].into()), line));
                len
            } else if c.is_ascii_digit() {
                let len = rest
                    .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                    .unwrap_or(rest.len());
                out.push((number(&rest[..len], line)?, line));
                len
            } else if c == '"' {
                let Some(end) = rest[1..].find('"') else {
                    return err(line, "this text has no closing quote");
                };
                out.push((Tok::Str(rest[1..=end].into()), line));
                end + 2
            } else if let Some(s) = [
                ">=", "<=", ">", "<", ":", "|", ",", "(", ")", "=", "+", "-", "*", "/",
            ]
            .into_iter()
            .find(|s| rest.starts_with(s))
            {
                out.push((Tok::Sym(s), line));
                s.len()
            } else {
                return err(line, format!("unexpected character `{c}`"));
            };
            rest = rest[len..].trim_start();
        }
    }
    let last = text.lines().count().max(1);
    out.push((Tok::End, last));
    Ok(out)
}

fn number(s: &str, line: usize) -> Res<Tok> {
    let tok = match s.split_once('.') {
        None => s.parse().ok().map(Tok::Int),
        Some((whole, cents)) if cents.len() == 2 && !cents.contains('.') => {
            format!("{whole}{cents}").parse().ok().map(Tok::Money)
        }
        Some(_) => {
            return err(
                line,
                format!("write an amount with two decimals, not `{s}`"),
            )
        }
    };
    tok.map_or_else(|| err(line, format!("`{s}` is too large")), Ok)
}

struct Parser {
    toks: Vec<(Tok, usize)>,
    at: usize,
    /// Shared lists that a type may name.
    lists: Vec<List>,
}

/// Finds the shared lists that a feature names after `use`.
pub type Find<'a> = &'a dyn Fn(&str) -> Result<Words, String>;

pub fn parse(text: &str, find: Find) -> Res<Feature> {
    parser(text)?.feature(find)
}

pub fn parse_words(text: &str) -> Res<Words> {
    parser(text)?.words()
}

fn parser(text: &str) -> Res<Parser> {
    Ok(Parser {
        toks: lex(text)?,
        at: 0,
        lists: Vec::new(),
    })
}

impl Parser {
    fn cur(&self) -> &Tok {
        &self.toks[self.at].0
    }

    fn line(&self) -> usize {
        self.toks[self.at].1
    }

    fn next(&mut self) -> Tok {
        let t = self.cur().clone();
        if self.at + 1 < self.toks.len() {
            self.at += 1;
        }
        t
    }

    fn eat_word(&mut self, w: &str) -> bool {
        let found = matches!(self.cur(), Tok::Word(x) if x == w);
        if found {
            self.next();
        }
        found
    }

    fn eat(&mut self, s: &str) -> bool {
        let found = matches!(self.cur(), Tok::Sym(x) if *x == s);
        if found {
            self.next();
        }
        found
    }

    fn expected<T>(&self, what: &str) -> Res<T> {
        err(
            self.line(),
            format!("expected {what}, found {}", self.cur().show()),
        )
    }

    fn word(&mut self, w: &str) -> Res<()> {
        if self.eat_word(w) {
            Ok(())
        } else {
            self.expected(&format!("`{w}`"))
        }
    }

    fn name(&mut self, what: &str) -> Res<String> {
        match self.cur() {
            Tok::Word(w)
                if !RESERVED.contains(&w.as_str()) && w.starts_with(|c: char| c.is_lowercase()) =>
            {
                let w = w.clone();
                self.next();
                Ok(w)
            }
            _ => self.expected(what),
        }
    }

    fn text(&mut self, what: &str) -> Res<String> {
        match self.cur().clone() {
            Tok::Str(s) if !s.trim().is_empty() => {
                self.next();
                Ok(s)
            }
            _ => self.expected(what),
        }
    }

    /// The optional explanation after a type.
    fn about(&mut self) -> Res<String> {
        match self.cur() {
            Tok::Str(_) => self.text("an explanation in quotes"),
            _ => Ok(String::new()),
        }
    }

    /// Without an explanation of its own, a name gets the one of its shared list.
    fn about_or_list(&mut self, list: Option<&str>) -> Res<String> {
        let own = self.about()?;
        let shared = self.lists.iter().find(|l| Some(l.name.as_str()) == list);
        Ok(match shared {
            Some(l) if own.is_empty() => l.about.clone(),
            _ => own,
        })
    }

    fn words(&mut self) -> Res<Words> {
        self.word("words")?;
        let mut w = Words {
            name: self.name("the name of the file")?,
            about: self.text("a description in quotes")?,
            lists: Vec::new(),
        };
        while *self.cur() != Tok::End {
            let line = self.line();
            self.word("type")?;
            let name = match self.cur() {
                Tok::Word(n) if n.starts_with(|c: char| c.is_ascii_uppercase()) => n.clone(),
                _ => return self.expected("a name that starts with a capital letter"),
            };
            self.next();
            if !self.eat(":") {
                return self.expected("`:`");
            }
            let options = self.options()?;
            let about = self.about()?;
            w.lists.push(List {
                name,
                about,
                options,
                line,
            });
        }
        Ok(w)
    }

    fn feature(&mut self, find: Find) -> Res<Feature> {
        self.word("feature")?;
        let mut f = Feature {
            name: self.name("the name of the feature")?,
            about: self.text("a description of the feature in quotes")?,
            words: None,
            inputs: Vec::new(),
            decisions: Vec::new(),
            nevers: Vec::new(),
        };
        let line = self.line();
        if self.eat_word("use") {
            let name = self.name("the name of a file with shared lists")?;
            match find(&name) {
                Ok(w) => self.lists = w.lists,
                Err(e) => return err(line, format!("cannot use `{name}`: {e}")),
            }
            f.words = Some(Used { name, line });
        }
        loop {
            let line = self.line();
            if self.eat_word("given") {
                if !f.decisions.is_empty() {
                    return err(line, "put every `given` before the first `decide`");
                }
                let name = self.name("the name of an input")?;
                let (ty, list) = self.ty()?;
                let about = self.about_or_list(list.as_deref())?;
                f.inputs.push(Input {
                    name,
                    about,
                    ty,
                    list,
                    line,
                });
            } else if self.eat_word("decide") {
                let name = self.name("the name of the decision")?;
                let (ty, list) = self.ty()?;
                let about = self.about_or_list(list.as_deref())?;
                f.decisions.push(Decision {
                    name,
                    about,
                    ty,
                    list,
                    rules: Vec::new(),
                    cases: Vec::new(),
                    line,
                });
            } else if self.eat_word("rule") {
                let rule = self.rule(line)?;
                match f.decisions.last_mut() {
                    Some(d) => d.rules.push(rule),
                    None => return err(line, "a rule needs a `decide` before it"),
                }
            } else if self.eat_word("case") {
                let case = self.case(line)?;
                match f.decisions.last_mut() {
                    Some(d) => d.cases.push(case),
                    None => return err(line, "a case needs a `decide` before it"),
                }
            } else if self.eat_word("never") {
                let title = self.text("a title in quotes")?;
                self.word("when")?;
                let when = self.or()?;
                f.nevers.push(Never { title, when, line });
            } else if *self.cur() == Tok::End {
                return Ok(f);
            } else {
                return self.expected("`given`, `decide`, `rule`, `case` or `never`");
            }
        }
    }

    /// A type, and the name of the shared list if it is one.
    fn ty(&mut self) -> Res<(Type, Option<String>)> {
        if !self.eat(":") {
            return self.expected("`:`");
        }
        if self.eat_word("Int") {
            return Ok((Type::Int, None));
        }
        if self.eat_word("Money") {
            return Ok((Type::Money, None));
        }
        if let Tok::Word(n) = self.cur().clone() {
            if n.starts_with(|c: char| c.is_ascii_uppercase()) {
                let Some(list) = self.lists.iter().find(|l| l.name == n) else {
                    return err(self.line(), format!("there is no shared list `{n}`"));
                };
                let ty = Type::Choice(list.options.clone());
                self.next();
                return Ok((ty, Some(n)));
            }
        }
        Ok((Type::Choice(self.options()?), None))
    }

    fn options(&mut self) -> Res<Vec<String>> {
        let mut options =
            vec![self.name("`Int`, `Money`, a shared list or options like `yes | no`")?];
        while self.eat("|") {
            options.push(self.name("one more option")?);
        }
        Ok(options)
    }

    fn rule(&mut self, line: usize) -> Res<Rule> {
        let name = self.name("the name of the rule")?;
        let mut overrides = Vec::new();
        if self.eat_word("overrides") {
            overrides.push(self.name("the name of a rule")?);
            while self.eat(",") {
                overrides.push(self.name("the name of a rule")?);
            }
        }
        let when = if self.eat_word("when") {
            Some(self.or()?)
        } else {
            None
        };
        self.word("then")?;
        let then = self.sum()?;
        self.word("because")?;
        let because = self.text("the reason in quotes")?;
        Ok(Rule {
            name,
            when,
            then,
            because,
            overrides,
            line,
        })
    }

    fn case(&mut self, line: usize) -> Res<Case> {
        let title = self.text("a title in quotes")?;
        let mut given = Vec::new();
        if self.eat_word("when") {
            loop {
                let name = self.name("the name of an input")?;
                self.word("is")?;
                given.push((name, self.lit()?));
                if !self.eat(",") {
                    break;
                }
            }
        }
        self.word("then")?;
        let then = self.lit()?;
        Ok(Case {
            title,
            given,
            then,
            line,
        })
    }

    fn or(&mut self) -> Res<Cond> {
        let mut left = self.and()?;
        while self.eat_word("or") {
            left = Cond::Or(Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }

    fn and(&mut self) -> Res<Cond> {
        let mut left = self.test()?;
        while self.eat_word("and") {
            left = Cond::And(Box::new(left), Box::new(self.test()?));
        }
        Ok(left)
    }

    /// `is a or b` lists options. In `is a or b is c`, `b` starts another condition.
    fn one_more_option(&self) -> bool {
        let tok = |i: usize| self.toks.get(self.at + i).map(|(t, _)| t);
        let word = matches!(tok(1), Some(Tok::Word(w)) if !RESERVED.contains(&w.as_str()));
        let starts = match tok(2) {
            Some(Tok::Word(w)) => w == "is" || w == "from",
            Some(Tok::Sym(s)) => [">=", "<=", ">", "<"].contains(s),
            _ => false,
        };
        matches!(tok(0), Some(Tok::Word(w)) if w == "or") && word && !starts
    }

    fn test(&mut self) -> Res<Cond> {
        if self.eat("(") {
            let c = self.or()?;
            return if self.eat(")") {
                Ok(c)
            } else {
                self.expected("`)`")
            };
        }
        let name = self.name("the name of an input")?;
        if self.eat_word("is") {
            let not = self.eat_word("not");
            let lit = self.lit()?;
            if not {
                return Ok(Cond::IsNot(name, lit));
            }
            let mut c = Cond::Is(name.clone(), lit);
            while self.one_more_option() {
                self.word("or")?;
                let next = Cond::Is(name.clone(), self.lit()?);
                c = Cond::Or(Box::new(c), Box::new(next));
            }
            return Ok(c);
        }
        if self.eat_word("from") {
            let low = self.lit()?;
            self.word("to")?;
            return Ok(Cond::Range(name, Some(low), Some(self.lit()?)));
        }
        for (sym, upper, step) in [
            (">=", false, 0),
            ("<=", true, 0),
            (">", false, 1),
            ("<", true, -1),
        ] {
            if self.eat(sym) {
                let line = self.line();
                let lit = match self.lit()? {
                    Lit::Int(n) => n.checked_add(step).map(Lit::Int),
                    Lit::Money(n) => n.checked_add(step).map(Lit::Money),
                    Lit::Choice(_) => return err(line, format!("`{sym}` needs a number")),
                };
                let Some(lit) = lit else {
                    return err(line, "no number can satisfy this");
                };
                return Ok(if upper {
                    Cond::Range(name, None, Some(lit))
                } else {
                    Cond::Range(name, Some(lit), None)
                });
            }
        }
        self.expected("`is`, `from`, `>=`, `<=`, `>` or `<`")
    }

    fn lit(&mut self) -> Res<Lit> {
        let sign = if self.eat("-") { -1 } else { 1 };
        match *self.cur() {
            Tok::Int(n) => {
                self.next();
                Ok(Lit::Int(sign * n))
            }
            Tok::Money(n) => {
                self.next();
                Ok(Lit::Money(sign * n))
            }
            _ if sign == 1 => Ok(Lit::Choice(self.name("a value")?)),
            _ => self.expected("a number"),
        }
    }

    fn sum(&mut self) -> Res<Expr> {
        let mut left = self.product()?;
        loop {
            if self.eat("+") {
                left = Expr::Add(Box::new(left), Box::new(self.product()?));
            } else if self.eat("-") {
                left = Expr::Sub(Box::new(left), Box::new(self.product()?));
            } else {
                return Ok(left);
            }
        }
    }

    fn product(&mut self) -> Res<Expr> {
        let mut left = self.atom()?;
        loop {
            if self.eat("*") {
                left = Expr::Mul(Box::new(left), Box::new(self.atom()?));
            } else if self.eat("/") {
                let by = match *self.cur() {
                    Tok::Int(n) if n > 0 => n,
                    _ => return self.expected("a whole number above 0"),
                };
                self.next();
                if !self.eat_word("rounded") {
                    return self.expected("`rounded down` or `rounded up` after a division");
                }
                let round = if self.eat_word("down") {
                    Round::Down
                } else {
                    self.word("up")?;
                    Round::Up
                };
                left = Expr::Div(Box::new(left), by, round);
            } else {
                return Ok(left);
            }
        }
    }

    fn atom(&mut self) -> Res<Expr> {
        if self.eat("(") {
            let e = self.sum()?;
            return if self.eat(")") {
                Ok(e)
            } else {
                self.expected("`)`")
            };
        }
        // whether a word is an input or an option is decided by the checker
        Ok(match self.lit()? {
            Lit::Choice(w) => Expr::Input(w),
            n => Expr::Lit(n),
        })
    }
}
