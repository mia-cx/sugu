//! Untyped syntax tree produced by the parser.

use crate::diag::Span;
use crate::ir::Mode;

/// One source file, which is one module.
pub struct File {
    pub imports: Vec<Import>,
    pub types: Vec<TypeDecl>,
    pub functions: Vec<FnDecl>,
    /// Each `test "name" { ... }`, as a function without parameters.
    pub tests: Vec<FnDecl>,
}

/// `import a::b` or `import a::b as c`. Later phases resolve `name` to `path`;
/// nothing after checking knows the name a file chose.
pub struct Import {
    pub path: Vec<String>,
    pub span: Span,
    /// What this file calls the module: the alias, or else the last segment.
    pub name: String,
    pub name_span: Span,
}

pub struct TypeDecl {
    pub move_only: bool,
    pub keyword_byte: usize,
    pub export: Option<Span>,
    pub docs: Option<String>,
    pub name: String,
    pub span: Span,
    pub is_enum: bool,
    /// Only the interface of a host module can leave it out.
    pub has_body: bool,
    pub members: Vec<Member>,
}

pub struct Member {
    pub name: String,
    pub span: Span,
    pub docs: Option<String>,
    /// Only an enum case can omit the type.
    pub ty: Option<TypeName>,
}

pub struct FnDecl {
    /// Tokens from fn through the closing brace, excluding layout.
    pub tokens: usize,
    /// Where the function is marked as public to other modules, if it is.
    pub export: Option<Span>,
    /// The `///` lines above it, joined by newlines.
    pub docs: Option<String>,
    pub name: String,
    /// The function's name, not the start of its declaration.
    pub span: Span,
    pub params: Vec<Param>,
    pub ret: Option<TypeName>,
    /// The services after `needs`, if the function names them.
    pub needs: Option<Vec<(String, Span)>>,
    pub body: Vec<Stmt>,
}

pub struct Param {
    pub mode: Mode,
    pub name: String,
    pub span: Span,
    pub ty: TypeName,
}

/// A type as written; the checker resolves it.
pub enum TypeName {
    Named(Callee),
    Array(Box<TypeName>),
    Map(Box<[TypeName; 2]>, Span),
    Result(Box<[TypeName; 2]>, Span),
    Option(Box<TypeName>, Span),
}

impl TypeName {
    pub fn span(&self) -> Span {
        match self {
            Self::Named(name) => name.span,
            Self::Array(item) => item.span(),
            Self::Map(_, span) | Self::Result(_, span) | Self::Option(_, span) => *span,
        }
    }

    pub fn visit<'a>(&'a self, f: &mut impl FnMut(&'a Callee)) {
        match self {
            Self::Named(name) => f(name),
            Self::Array(item) | Self::Option(item, _) => item.visit(f),
            Self::Map(pair, _) | Self::Result(pair, _) => pair.iter().for_each(|ty| ty.visit(f)),
        }
    }
}

pub struct Arm {
    pub name: String,
    pub span: Span,
    pub binding: Option<(String, Span)>,
    pub body: Vec<Stmt>,
}

pub enum Stmt {
    Let {
        name: String,
        span: Span,
        ty: Option<TypeName>,
        value: Expr,
    },
    Assign {
        target: Box<Expr>,
        /// For `x += 1`, which operator and where it stands.
        update: Option<(BinOp, Span)>,
        value: Expr,
    },
    Match {
        input: Arg,
        arms: Vec<Arm>,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        /// `else if` is an else body holding one `If`.
        else_body: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    For {
        name: String,
        span: Span,
        over: Over,
        body: Vec<Stmt>,
    },
    /// `provide {Input = value, FileRead = &files} { ... }`, only in tests.
    Provide {
        services: Vec<((String, Span), Arg)>,
        body: Vec<Stmt>,
    },
    Jump(Jump),
    Return {
        span: Span,
        value: Option<Expr>,
    },
    Expr(Expr),
}

/// An expression. `span` points at the operator for unary and binary
/// expressions and at the start of a call, so runtime panics name the
/// operation that failed.
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    /// Levels of expression below this one; 0 for a leaf. The parser bounds it
    /// so the recursive passes stay off the end of the host stack.
    pub height: u32,
    /// Evaluating this expression might change an earlier operand.
    pub may_write: bool,
}

impl Expr {
    /// Peel off selectors and return them in evaluation order.
    pub fn projection(&self) -> (&Expr, Vec<&Expr>) {
        let mut base = self;
        let mut selectors = Vec::new();
        while let ExprKind::Field(inner, _) | ExprKind::Index(inner, _) = &base.kind {
            selectors.push(base);
            base = inner;
        }
        selectors.reverse();
        (base, selectors)
    }
}

/// A loop jump, on its own or after `try … else`.
#[derive(Clone, Copy)]
pub enum Jump {
    Break(Span),
    Continue(Span),
}

/// What to do if a `try` fails.
pub enum Instead {
    /// `Err(...)` or `None`, which fails like the `try`.
    Fail {
        reason: Option<(String, Span)>,
        value: Expr,
    },
    /// `return`, with any value that the function can give back.
    Return {
        reason: Option<(String, Span)>,
        value: Option<Expr>,
    },
    Jump(Jump),
}

/// What a `for` loop runs over.
pub enum Over {
    /// `from..to`, without `to` itself.
    Range(Expr, Expr),
    /// A borrowed array or map, with an optional name for each map value.
    Each(Arg, Option<(String, Span)>),
}

/// A string with values in it, as in `"\(n) files"`: the text before each value, the value,
/// and the text after the last one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holes<T> {
    pub values: Vec<(String, T)>,
    pub last: String,
}

pub enum ExprKind {
    Int(i32),
    /// The bits of a decimal number.
    Float(u64),
    Bool(bool),
    None,
    Str(String),
    /// Boxed, because a larger `Expr` overflows a 2 MiB host stack.
    Holes(Box<Holes<Expr>>),
    Var(String, usize),
    Move(String),
    Array(Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, String),
    /// `.age` or `.person.age` as an argument: a field of each element.
    Selector(Vec<(String, Span)>),
    Try(Box<Expr>, Option<Box<Instead>>),
    Case {
        ty: Box<Callee>,
        case: Box<(String, Span)>,
        value: Option<Box<Expr>>,
    },
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// The callee is boxed because the parser holds an `Expr` in every
    /// recursive frame, and a larger one overflows a 2 MiB host stack.
    Call {
        callee: Box<Callee>,
        args: Vec<Arg>,
    },
}

/// A local name, imported function (`m#f`) or imported type (`m::T`).
pub struct Callee {
    pub is_type: bool,
    pub qualifier: Option<(String, Span)>,
    pub name: String,
    /// The name after any qualifier.
    pub span: Span,
}

pub struct Arg {
    pub mode: Mode,
    pub name: Option<(String, Span)>,
    pub value: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
    /// The value of an option, or another one.
    Fallback,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::And => "and",
            BinOp::Or => "or",
            BinOp::Fallback => "??",
        }
    }
}
