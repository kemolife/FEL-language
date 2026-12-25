//! A feature: what is given, what is decided, and the rules that decide it.

#[derive(Debug, Clone)]
pub struct Feature {
    pub name: String,
    pub about: String,
    /// The file with shared lists, from `use`.
    pub words: Option<Used>,
    pub inputs: Vec<Input>,
    pub decisions: Vec<Decision>,
    pub nevers: Vec<Never>,
}

#[derive(Debug, Clone)]
pub struct Used {
    pub name: String,
    pub line: usize,
}

/// Lists of options that several features share.
#[derive(Debug, Clone)]
pub struct Words {
    pub name: String,
    pub about: String,
    pub lists: Vec<List>,
}

#[derive(Debug, Clone)]
pub struct List {
    pub name: String,
    /// Empty if the file does not explain it. The same for inputs and decisions.
    pub about: String,
    pub options: Vec<String>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Input {
    pub name: String,
    pub about: String,
    pub ty: Type,
    /// The name of a shared list, if the options come from one.
    pub list: Option<String>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Int,
    /// Stored in cents.
    Money,
    Choice(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct Decision {
    pub name: String,
    pub about: String,
    pub ty: Type,
    /// The name of a shared list, if the options come from one.
    pub list: Option<String>,
    pub rules: Vec<Rule>,
    pub cases: Vec<Case>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub name: String,
    /// `None` for a rule that always applies.
    pub when: Option<Cond>,
    pub then: Expr,
    pub because: String,
    pub overrides: Vec<String>,
    pub line: usize,
}

/// A confirmed example. Inputs that it leaves out may have any value.
#[derive(Debug, Clone)]
pub struct Case {
    pub title: String,
    pub given: Vec<(String, Lit)>,
    pub then: Lit,
    pub line: usize,
}

/// Something that must not happen, whatever the rules are.
#[derive(Debug, Clone)]
pub struct Never {
    pub title: String,
    pub when: Cond,
    pub line: usize,
}

/// There is no `not` and no comparison between two inputs. Every number is only
/// compared with constants, so the checker can look at all cases.
#[derive(Debug, Clone)]
pub enum Cond {
    Is(String, Lit),
    IsNot(String, Lit),
    /// Both ends are included. `None` is no limit.
    Range(String, Option<Lit>, Option<Lit>),
    And(Box<Cond>, Box<Cond>),
    Or(Box<Cond>, Box<Cond>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Lit {
    Int(i64),
    Money(i64),
    Choice(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Lit(Lit),
    Input(String),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    /// Division by a positive constant.
    Div(Box<Expr>, i64, Round),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Round {
    Down,
    Up,
}
