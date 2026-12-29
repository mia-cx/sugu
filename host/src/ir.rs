//! Typed, structured IR shared by the interpreter and the C emitter.
//!
//! Every operand is a variable or a constant, and every operation stores its
//! result in a variable. A backend executes statements in order and evaluates
//! nothing implicitly, so source evaluation order survives unchanged.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::diag::Span;

pub type HostId = usize;
pub type LocalId = usize;
pub type StrId = usize;

/// Zero-based displacement from the function name. After a newline the
/// column starts over, regardless of the declaration's indentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offset {
    lines: u32,
    columns: u32,
}

impl Offset {
    pub(crate) fn between(origin: Span, span: Span) -> Self {
        let lines = span.line - origin.line;
        let columns = span.col - if lines == 0 { origin.col } else { 1 };
        Self { lines, columns }
    }

    /// Resolves an operation's position in the current source file.
    pub fn at(self, origin: Span) -> Span {
        Span {
            line: origin.line + self.lines,
            col: self.columns + if self.lines == 0 { origin.col } else { 1 },
        }
    }
}

/// The defining module and field order travel with the type, including
/// across aliases. The interpreter and native targets use the same indices.
#[derive(Debug, PartialEq, Eq)]
pub struct Struct {
    pub module: Rc<str>,
    pub name: String,
    pub fields: Vec<(String, Ty)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Int,
    Bool,
    String,
    Struct(Rc<Struct>),
}

impl Ty {
    pub fn name(&self) -> &str {
        match self {
            Ty::Int => "Int",
            Ty::Bool => "Bool",
            Ty::String => "String",
            Ty::Struct(def) => &def.name,
        }
    }
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if let Ty::Struct(def) = self
            && !def.module.is_empty()
        {
            write!(f, "{}::", def.module)?;
        }
        f.write_str(self.name())
    }
}

pub struct Program {
    /// Canonical module paths, with the empty path for a standalone file.
    pub modules: BTreeMap<Rc<str>, Module>,
    /// Host functions the program was checked against, indexed by `HostId`.
    pub hosts: Vec<HostSig>,
    /// `fn main()`, when compiled as a program rather than a library.
    pub main: Option<Symbol>,
}

/// A checked file with its own function definitions and literal pool.
#[derive(Debug, PartialEq, Eq)]
pub struct Module {
    pub functions: BTreeMap<Rc<str>, Function>,
    /// String literal contents, indexed by `StrId`. Shared so a running
    /// program can hand a literal around without copying it.
    pub strings: Vec<Rc<str>>,
}

/// A function's canonical identity, independent of aliases and declaration order.
#[derive(Debug, PartialEq, Eq)]
pub struct Symbol {
    pub module: Rc<str>,
    pub name: Rc<str>,
}

/// The signature of a function the embedding application provides.
#[derive(Clone)]
pub struct HostSig {
    pub name: String,
    pub params: Vec<Ty>,
    /// `None` for functions that return no value.
    pub ret: Option<Ty>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Function {
    /// Whether other modules may call it.
    pub exported: bool,
    /// File position of the name, shared by all operations in this function.
    pub origin: Span,
    /// Parameters occupy the first locals, in declaration order.
    pub param_modes: Vec<Mode>,
    pub locals: Vec<Local>,
    /// `None` for functions that return no value.
    pub ret: Option<Ty>,
    /// One target per Sugu call site, in this function's own numbering.
    pub callees: Vec<Symbol>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Local {
    /// Source name, or a description for compiler temporaries.
    pub name: String,
    pub ty: Ty,
}

/// The function a call runs: one defined in the program, or one the host
/// registered.
#[derive(Debug, PartialEq, Eq)]
pub enum Callee {
    /// Index into the calling function's `callees`.
    Fn(usize),
    Host(HostId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    Local(LocalId),
    Int(i32),
    Bool(bool),
    Str(StrId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Value,
    Read,
    Mut,
}

impl Mode {
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Value => "",
            Self::Read => "&",
            Self::Mut => "&mut ",
        }
    }
}

/// A local or one of its scalar fields. Only call arguments can borrow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub root: LocalId,
    pub field: Option<usize>,
}

impl Place {
    pub fn overlaps(self, other: Self) -> bool {
        self.root == other.root
            && (self.field.is_none() || other.field.is_none() || self.field == other.field)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Argument {
    Value(Operand),
    Borrow { place: Place, mutable: bool },
}

impl Argument {
    pub fn value(self) -> Operand {
        let Self::Value(value) = self else {
            unreachable!("constructors and hosts only receive values")
        };
        value
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Rvalue {
    Use(Operand),
    Struct {
        def: Rc<Struct>,
        fields: Vec<Operand>,
    },
    Field {
        base: LocalId,
        index: usize,
    },
    Binary {
        op: BinOp,
        lhs: Operand,
        rhs: Operand,
        span: Offset,
    },
    Neg {
        operand: Operand,
        span: Offset,
    },
    Not(Operand),
    Call {
        callee: Callee,
        args: Vec<Argument>,
        span: Offset,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Stmt {
    Assign {
        dst: LocalId,
        value: Rvalue,
    },
    SetField {
        base: LocalId,
        index: usize,
        value: Operand,
    },
    /// A call whose result, if any, is discarded.
    Call {
        callee: Callee,
        args: Vec<Argument>,
        span: Offset,
    },
    /// All arguments have been evaluated before any bytes are written.
    Print(Vec<Operand>),
    If {
        cond: Operand,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    /// Repeats until a `Break` or `Return`.
    Loop(Vec<Stmt>),
    /// Leaves the innermost `Loop`.
    Break,
    Return(Option<Operand>),
}

/// Operations on `Int` (arithmetic, ordering) and on `Int` or `Bool`
/// (equality). `and` and `or` lower to `If`.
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
}

impl Function {
    pub fn operand_ty(&self, operand: Operand) -> Ty {
        match operand {
            Operand::Local(id) => self.locals[id].ty.clone(),
            Operand::Int(_) => Ty::Int,
            Operand::Bool(_) => Ty::Bool,
            Operand::Str(_) => Ty::String,
        }
    }
}

/// The deepest stack of simultaneously active calls, counting `main`. Both
/// lanes panic with `call depth limit exceeded` beyond it.
pub const MAX_CALL_DEPTH: u32 = 10_000;

/// Runtime panic messages shared by every lane.
pub const PANIC_OVERFLOW: &str = "integer overflow";
pub const PANIC_DIVIDE_BY_ZERO: &str = "division by zero";
pub const PANIC_CALL_DEPTH: &str = "call depth limit exceeded";
