use fel_token::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: Option<Expr>, // None == `_` wildcard
    pub result: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Let {
        name: String,
        value: Option<Expr>,
        span: Span,
    },
    Assign {
        name: String,
        value: Expr,
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Throw {
        value: Expr,
        span: Span,
    },
    Import {
        path: String,
        span: Span,
    },
    StructDef {
        name: String,
        fields: Vec<String>,
        span: Span,
    },
    InterfaceDef {
        name: String,
        methods: Vec<String>,
        span: Span,
    },
    MethodDef {
        recv_var: String,
        recv_type: String,
        name: String,
        params: Vec<String>,
        body: Block,
        span: Span,
    },
    Expr {
        expr: Expr,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Ident(String, Span),
    Int(i64, String, Span),
    Float(f64, String, Span),
    Str(String, Span),
    Bool(bool, Span),
    Null(Span),
    Prefix {
        op: String,
        right: Box<Expr>,
        span: Span,
    },
    Infix {
        op: String,
        left: Box<Expr>,
        right: Box<Expr>,
        span: Span,
    },
    If {
        cond: Box<Expr>,
        then: Block,
        alt: Option<Block>,
        span: Span,
    },
    While {
        cond: Box<Expr>,
        body: Block,
        span: Span,
    },
    ForIn {
        var: String,
        iter: Box<Expr>,
        body: Block,
        span: Span,
    },
    Func {
        params: Vec<String>,
        body: Block,
        span: Span,
    },
    Call {
        func: Box<Expr>,
        args: Vec<Expr>,
        span: Span,
    },
    Array {
        elements: Vec<Expr>,
        span: Span,
    },
    Hash {
        pairs: Vec<(Expr, Expr)>,
        span: Span,
    },
    Index {
        left: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },
    StructLit {
        type_name: String,
        fields: Vec<(String, Expr)>,
        span: Span,
    },
    Match {
        subject: Box<Expr>,
        arms: Vec<MatchArm>,
        span: Span,
    },
    Yield {
        value: Box<Expr>,
        span: Span,
    },
    Try {
        body: Block,
        catch_var: String,
        handler: Block,
        span: Span,
    },
}
