use fel_token::TokenType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scalar {
    Int,
    Float,
    Bool,
    Str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ty {
    Scalar(Scalar),
    List(Scalar),
}

impl Ty {
    pub const INT: Ty = Ty::Scalar(Scalar::Int);
    pub const FLOAT: Ty = Ty::Scalar(Scalar::Float);
    pub const BOOL: Ty = Ty::Scalar(Scalar::Bool);
    pub const STR: Ty = Ty::Scalar(Scalar::Str);

    /// The Rust type of an owned value.
    pub fn rust_owned(self) -> String {
        match self {
            Ty::Scalar(s) => s.rust().to_string(),
            Ty::List(s) => format!("Vec<{}>", s.rust()),
        }
    }

    /// The Rust type of an argument.
    pub fn rust_arg(self) -> String {
        match self {
            Ty::STR => "&str".to_string(),
            Ty::Scalar(s) => s.rust().to_string(),
            Ty::List(s) => format!("&[{}]", s.rust()),
        }
    }

    pub fn is_copy(self) -> bool {
        !matches!(self, Ty::STR | Ty::List(_))
    }
}

impl Scalar {
    fn rust(self) -> &'static str {
        match self {
            Scalar::Int => "i64",
            Scalar::Float => "f64",
            Scalar::Bool => "bool",
            Scalar::Str => "String",
        }
    }
}

impl std::fmt::Display for Scalar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ty::Scalar(s) => write!(f, "{s}"),
            Ty::List(s) => write!(f, "List[{s}]"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: Ty,
}

impl Signature {
    /// The Rust function signature, without `pub` or a body.
    pub fn rust(&self) -> String {
        let params: Vec<String> = self
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, p.ty.rust_arg()))
            .collect();
        format!(
            "fn {}({}) -> {}",
            self.name,
            params.join(", "),
            self.ret.rust_owned()
        )
    }

    /// The Rust type of a pointer to this function.
    pub fn rust_fn_pointer(&self) -> String {
        let args: Vec<String> = self.params.iter().map(|p| p.ty.rust_arg()).collect();
        format!("fn({}) -> {}", args.join(", "), self.ret.rust_owned())
    }
}

/// An error at a byte offset into the text being read.
pub(crate) type At<T> = Result<T, (usize, String)>;

/// Reads names, types and punctuation from one line.
pub(crate) struct Cursor<'a> {
    text: &'a str,
    pub pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(text: &'a str, pos: usize) -> Self {
        Cursor { text, pos }
    }

    pub fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    pub fn skip_spaces(&mut self) {
        self.pos += self.rest().len() - self.rest().trim_start().len();
    }

    pub fn eat(&mut self, token: &str) -> bool {
        self.skip_spaces();
        let found = self.rest().starts_with(token);
        if found {
            self.pos += token.len();
        }
        found
    }

    fn expect(&mut self, token: &str) -> At<()> {
        if self.eat(token) {
            Ok(())
        } else {
            Err((self.pos, format!("expected `{token}`")))
        }
    }

    fn word(&mut self) -> (usize, &'a str) {
        self.skip_spaces();
        let start = self.pos;
        let rest = self.rest();
        let len = rest
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(rest.len());
        self.pos += len;
        (start, &rest[..len])
    }

    pub fn name(&mut self) -> At<String> {
        let (start, word) = self.word();
        check_name(word).map_err(|m| (start, m))?;
        Ok(word.to_string())
    }

    pub fn param(&mut self) -> At<Param> {
        let name = self.name()?;
        self.expect(":")?;
        Ok(Param {
            name,
            ty: self.ty()?,
        })
    }

    fn ty(&mut self) -> At<Ty> {
        let (start, word) = self.word();
        if word != "List" {
            return Ok(Ty::Scalar(scalar(start, word)?));
        }
        self.expect("[")?;
        let (start, word) = self.word();
        if word == "List" {
            return Err((start, "lists cannot be nested".into()));
        }
        let item = scalar(start, word)?;
        self.expect("]")?;
        Ok(Ty::List(item))
    }
}

fn scalar(at: usize, word: &str) -> At<Scalar> {
    match word {
        "Int" => Ok(Scalar::Int),
        "Float" => Ok(Scalar::Float),
        "Bool" => Ok(Scalar::Bool),
        "Str" => Ok(Scalar::Str),
        "" => Err((at, "expected a type".into())),
        other => Err((
            at,
            format!("unknown type `{other}`; use Int, Float, Bool, Str or List[...]"),
        )),
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("expected a name".into());
    }
    let snake_case = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !snake_case {
        return Err(format!("`{name}` must be lowercase snake_case"));
    }
    let fel_ident = fel_lexer::tokenize(name)[0].ty == TokenType::Ident;
    if name == "len" || !fel_ident || syn::parse_str::<syn::Ident>(name).is_err() {
        return Err(format!("`{name}` is a reserved word"));
    }
    Ok(())
}

pub(crate) fn parse_signature(line: &str) -> At<Signature> {
    let mut c = Cursor::new(line, 0);
    let name = c.name()?;
    c.expect("(")?;
    let mut params: Vec<Param> = Vec::new();
    if !c.eat(")") {
        loop {
            c.skip_spaces();
            let start = c.pos;
            let p = c.param()?;
            if p.name == name || params.iter().any(|q| q.name == p.name) {
                return Err((start, format!("`{}` is already used", p.name)));
            }
            params.push(p);
            if c.eat(")") {
                break;
            }
            if !c.eat(",") {
                return Err((c.pos, "expected `,` or `)`".into()));
            }
        }
    }
    c.expect("->")?;
    let ret = c.ty()?;
    c.skip_spaces();
    if !c.rest().is_empty() {
        return Err((c.pos, "unexpected text after the signature".into()));
    }
    Ok(Signature { name, params, ret })
}
