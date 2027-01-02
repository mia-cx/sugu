//! Typed, structured IR shared by the interpreter and the C emitter.
//!
//! Every operand is a variable or a constant, and every operation stores its
//! result in a variable. A backend executes statements in order and evaluates
//! nothing implicitly, so source evaluation order survives unchanged.

use std::alloc::Layout;
use std::collections::BTreeMap;
use std::rc::Rc;

pub use crate::diag::Span;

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

/// Fields coexist, while cases share storage and can have no payload.
#[derive(Debug)]
pub enum Members {
    Fields(Vec<(String, Ty)>),
    Cases(Vec<(String, Option<Ty>)>),
}

/// A named type has the same identity and layout through every import alias.
#[derive(Debug)]
pub struct Definition {
    pub module: Rc<str>,
    pub name: String,
    pub members: Members,
    layout: Layout,
    pub depth: usize,
    pub move_only: bool,
    owns_collection: bool,
    owns_foreign: bool,
    has_text: bool,
    pub fingerprint: crate::interface::Fingerprint,
    pub(crate) interpreter_bytes: std::cell::OnceCell<usize>,
}

// Shared payload types can occur on exponentially many paths through an enum.
impl PartialEq for Definition {
    fn eq(&self, other: &Self) -> bool {
        self.fingerprint == other.fingerprint
    }
}
impl Eq for Definition {}

impl Definition {
    pub fn new(module: Rc<str>, name: String, members: Members, move_only: bool) -> Self {
        let mut layout = Layout::new::<()>();
        let mut key = format!("{module}::{name} {move_only}").into_bytes();
        match &members {
            Members::Fields(fields) => {
                for (field, ty) in fields {
                    key.extend_from_slice(format!(" {field}: {ty}").as_bytes());
                    layout = layout.extend(ty.layout()).unwrap().0;
                }
            }
            Members::Cases(cases) => {
                key.extend_from_slice(b" enum");
                for (case, payload) in cases {
                    key.extend_from_slice(format!(" {case}").as_bytes());
                    if let Some(ty) = payload {
                        key.extend_from_slice(format!("({ty})").as_bytes());
                        let item = ty.layout();
                        layout = Layout::from_size_align(
                            layout.size().max(item.size()),
                            layout.align().max(item.align()),
                        )
                        .unwrap();
                    }
                }
                layout = Layout::new::<u32>().extend(layout).unwrap().0;
            }
        }
        let mut depth = 1;
        let mut owns_collection = false;
        let mut owns_foreign = members.contents().next().is_none() && members.cases().is_empty();
        let mut has_text = false;
        for ty in members.contents() {
            depth = depth.max(ty.depth() + 1);
            owns_collection |= ty.owns_collection();
            owns_foreign |= ty.owns_foreign();
            has_text |= ty.has_text();
            ty.visit_named(&mut |child| key.extend_from_slice(&child.fingerprint));
        }
        Self {
            module,
            name,
            members,
            move_only,
            layout: layout.pad_to_align(),
            depth,
            owns_collection,
            owns_foreign,
            has_text,
            fingerprint: crate::cache::sha256(&[&key]),
            interpreter_bytes: Default::default(),
        }
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// Whether only the host can look into it. Every other type has members.
    pub fn is_foreign(&self) -> bool {
        self.members.fields().is_empty() && self.members.cases().is_empty()
    }
}

impl Members {
    /// The types whose layouts affect this declaration.
    pub fn contents(&self) -> impl Iterator<Item = &Ty> {
        self.fields()
            .iter()
            .map(|(_, ty)| ty)
            .chain(self.cases().iter().filter_map(|(_, ty)| ty.as_ref()))
    }

    pub fn fields(&self) -> &[(String, Ty)] {
        match self {
            Members::Fields(fields) => fields,
            Members::Cases(_) => &[],
        }
    }

    pub fn cases(&self) -> &[(String, Option<Ty>)] {
        match self {
            Members::Cases(cases) => cases,
            Members::Fields(_) => &[],
        }
    }
}

/// Result has a payload for the error and mostly one for the success. Option's second alternative, None, has no payload.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Variants {
    /// `None` for `Nothing`, which only a result can have.
    pub value: Option<Ty>,
    pub error: Option<Ty>,
}

impl Variants {
    pub fn option(value: Ty) -> Self {
        Self {
            value: Some(value),
            error: None,
        }
    }

    pub fn result(value: Option<Ty>, error: Ty) -> Self {
        Self {
            value,
            error: Some(error),
        }
    }

    pub fn payloads(&self) -> impl Iterator<Item = &Ty> {
        self.value.iter().chain(&self.error)
    }

    pub fn payload(&self, ok: bool) -> Option<&Ty> {
        if ok { &self.value } else { &self.error }.as_ref()
    }

    /// How the type is written when `spell` writes the types in it.
    pub fn spelled(&self, spell: impl Fn(&Ty) -> String) -> String {
        let value = self.value.as_ref().map_or("Nothing".into(), &spell);
        match &self.error {
            Some(error) => format!("Result<{value}, {}>", spell(error)),
            None => format!("Option<{value}>"),
        }
    }

    pub fn tag(&self, ok: bool) -> &'static str {
        match (self.error.is_some(), ok) {
            (true, true) => "Ok",
            (true, false) => "Err",
            (false, true) => "Some",
            (false, false) => "None",
        }
    }
}

/// Keys are always Int or String. The value may itself own collections.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct MapTypes {
    pub key: Ty,
    pub value: Ty,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Int,
    /// A finite binary64 number.
    Float,
    Bool,
    String,
    Array(Rc<Ty>),
    Map(Rc<MapTypes>),
    Variant(Rc<Variants>),
    Named(Rc<Definition>),
}

impl Ty {
    /// Only a whole owner can supply a value of this type.
    pub fn move_only(&self) -> bool {
        match self {
            Ty::Array(_) | Ty::Map(_) => true,
            Ty::Variant(types) => types.payloads().any(Ty::move_only),
            Ty::Named(def) => def.move_only,
            _ => false,
        }
    }

    /// Order is the runtime tag, including for built-in results and options.
    pub fn case_count(&self) -> usize {
        match self {
            Ty::Variant(_) => 2,
            Ty::Named(def) => def.members.cases().len(),
            _ => 0,
        }
    }

    pub fn case(&self, index: usize) -> (&str, Option<&Ty>) {
        match self {
            Ty::Variant(types) => (types.tag(index == 0), types.payload(index == 0)),
            Ty::Named(def) => {
                let (name, payload) = &def.members.cases()[index];
                (name, payload.as_ref())
            }
            _ => unreachable!("a case belongs to a tagged type"),
        }
    }

    /// Whether it is a `Map<String, String>`, which stands for files in a test.
    pub fn maps_text(&self) -> bool {
        matches!(self, Ty::Map(types) if types.key == Ty::String && types.value == Ty::String)
    }

    /// Whether it is an `Array<process::Call>`, which stands for programs in a test.
    pub fn lists_calls(&self) -> bool {
        matches!(self, Ty::Array(item) if matches!(&**item, Ty::Named(def)
            if &*def.module == "std::process" && def.name == "Call"))
    }

    pub fn plain_enum(&self) -> bool {
        matches!(self, Ty::Named(def) if !def.move_only && !def.members.cases().is_empty()
            && def.members.cases().iter().all(|(_, payload)| payload.is_none()))
    }

    pub fn needs_drop(&self) -> bool {
        self.owns_collection() || self.has_text() || self.owns_foreign()
    }

    /// Whether a value of the host is in it, which has to go as soon as its owner ends.
    fn owns_foreign(&self) -> bool {
        match self {
            Ty::Array(item) => item.owns_foreign(),
            Ty::Map(types) => types.value.owns_foreign(),
            Ty::Variant(types) => types.payloads().any(Ty::owns_foreign),
            Ty::Named(def) => def.owns_foreign,
            Ty::Int | Ty::Float | Ty::Bool | Ty::String => false,
        }
    }

    /// Native calls return a large variant's tag in a register and write its
    /// payload directly into a fresh slot in the caller.
    pub fn split_return(&self) -> bool {
        matches!(self, Ty::Variant(_)) && self.layout().size() > 2 * size_of::<u64>()
    }

    pub fn owns_collection(&self) -> bool {
        match self {
            Ty::Array(_) | Ty::Map(_) => true,
            Ty::Variant(types) => types.payloads().any(Ty::owns_collection),
            Ty::Named(def) => def.owns_collection,
            _ => false,
        }
    }

    pub fn has_text(&self) -> bool {
        match self {
            Ty::String => true,
            Ty::Named(def) => def.has_text,
            Ty::Array(item) => item.has_text(),
            Ty::Map(types) => types.key.has_text() || types.value.has_text(),
            Ty::Variant(types) => types.payloads().any(Ty::has_text),
            _ => false,
        }
    }

    pub fn depth(&self) -> usize {
        match self {
            Ty::Array(item) => item.depth() + 1,
            Ty::Map(types) => types.value.depth() + 1,
            Ty::Variant(types) => types.payloads().map(Ty::depth).max().unwrap() + 1,
            Ty::Named(def) => def.depth,
            _ => 0,
        }
    }

    /// Visit both alternatives before computing interface and cache dependencies.
    pub fn visit_named(&self, visit: &mut impl FnMut(&Definition)) {
        match self {
            Ty::Array(item) => item.visit_named(visit),
            Ty::Map(types) => types.value.visit_named(visit),
            Ty::Variant(types) => types.payloads().for_each(|ty| ty.visit_named(visit)),
            Ty::Named(def) => visit(def),
            _ => {}
        }
    }

    /// The space a value takes in native programs on 64-bit machines, as a C
    /// compiler lays it out.
    pub fn layout(&self) -> Layout {
        match self {
            Ty::Int => Layout::new::<i32>(),
            Ty::Float => Layout::new::<f64>(),
            Ty::Bool => Layout::new::<bool>(),
            Ty::String | Ty::Array(_) => Layout::new::<[u64; 2]>(),
            // Entry buffer, length, capacity, root, oldest, newest and free list.
            Ty::Map(_) => Layout::new::<[u64; 4]>(),
            Ty::Variant(types) => {
                let [a, b] = [true, false]
                    .map(|ok| types.payload(ok).map_or(Layout::new::<()>(), Ty::layout));
                let payload =
                    Layout::from_size_align(a.size().max(b.size()), a.align().max(b.align()))
                        .unwrap();
                Layout::new::<bool>()
                    .extend(payload)
                    .unwrap()
                    .0
                    .pad_to_align()
            }
            Ty::Named(def) => def.layout,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Ty::Int => "Int",
            Ty::Float => "Float",
            Ty::Bool => "Bool",
            Ty::String => "String",
            Ty::Array(_) => "Array",
            Ty::Map(_) => "Map",
            Ty::Variant(types) if types.error.is_some() => "Result",
            Ty::Variant(_) => "Option",
            Ty::Named(def) => &def.name,
        }
    }
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if let Ty::Variant(types) = self {
            return f.write_str(&types.spelled(Ty::to_string));
        }
        if let Ty::Array(item) = self {
            return write!(f, "Array<{item}>");
        }
        if let Ty::Map(types) = self {
            return write!(f, "Map<{}, {}>", types.key, types.value);
        }
        if let Ty::Named(def) = self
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

impl Module {
    /// If no module creates text, even functions that accept strings can
    /// omit reference counting.
    pub(crate) fn computes_text(&self) -> bool {
        fn creates(stmts: &[Stmt]) -> bool {
            stmts.iter().any(|stmt| match stmt {
                Stmt::Assign {
                    value: Rvalue::Text(op, _),
                    ..
                } => op.result() == Ty::String,
                Stmt::Assign {
                    value: Rvalue::ReadInput { .. } | Rvalue::ReadFile(..) | Rvalue::ProgramText { .. },
                    ..
                } => true,
                Stmt::If {
                    then_body,
                    else_body,
                    ..
                } => creates(then_body) || creates(else_body),
                Stmt::Match { arms, .. } => arms.iter().any(|arm| creates(&arm.body)),
                Stmt::Loop(body) => creates(body),
                _ => false,
            })
        }
        // Arguments that aren't UTF-8 become new text.
        let arguments = |main: &Function| !main.param_modes.is_empty();
        self.functions.get("main").is_some_and(arguments)
            || self.functions.values().any(|f| creates(&f.body))
    }
}

/// A checked file with its own function definitions and literal pool.
#[derive(Debug, PartialEq, Eq)]
pub struct Module {
    /// Includes unused declarations whose imported fields must stay valid.
    pub types: BTreeMap<String, Rc<Definition>>,
    pub functions: BTreeMap<Rc<str>, Function>,
    /// String literal contents, indexed by `StrId`. Shared so a running
    /// program can hand a literal around without copying it.
    pub strings: Vec<Rc<str>>,
}

/// A function's canonical identity, independent of aliases and declaration order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Symbol {
    pub module: Rc<str>,
    pub name: Rc<str>,
}

/// The signature of a function the embedding application provides.
#[derive(Clone)]
pub struct HostSig {
    pub name: String,
    pub params: Vec<(Ty, Mode)>,
    /// `None` for functions that return no value.
    pub ret: Option<Ty>,
}

/// What a function uses outside the program, itself or through what it calls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Services(u8);

impl Services {
    pub(crate) fn bits(self) -> u8 {
        self.0
    }

    pub(crate) fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    pub const INPUT: Self = Self(1);
    pub const FILE_READ: Self = Self(2);
    pub const FILE_WRITE: Self = Self(4);
    pub const PROGRAMS: Self = Self(8);
    pub const JOBS: Self = Self(16);
    const NAMES: [(&str, Self); 5] = [
        ("Input", Self::INPUT),
        ("FileRead", Self::FILE_READ),
        ("FileWrite", Self::FILE_WRITE),
        ("Programs", Self::PROGRAMS),
        ("Jobs", Self::JOBS),
    ];

    pub fn named(name: &str) -> Option<Self> {
        let found = Self::NAMES.iter().find(|(known, _)| *known == name);
        found.map(|(_, service)| *service)
    }

    pub fn has(self, other: Self) -> bool {
        other.without(self).is_empty()
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

/// As written in source: `Input`.
impl std::fmt::Display for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let names = Self::NAMES.iter().filter(|(_, s)| self.0 & s.0 != 0);
        f.write_str(&names.map(|(name, _)| *name).collect::<Vec<_>>().join(", "))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Function {
    /// Whether other modules may call it.
    pub exported: bool,
    /// File position of the name, shared by all operations in this function.
    pub origin: Span,
    /// Whether this is made for one call of `json#decode`. The readers that it calls serve
    /// every call in the module, so they have no place in the source and stand at line 0. A
    /// panic in one of them is reported at the call that is running, which this one knows.
    pub stands_for_readers: bool,
    /// Parameters occupy the first locals, in declaration order.
    pub param_modes: Vec<Mode>,
    pub locals: Vec<Local>,
    /// `None` for functions that return no value.
    pub ret: Option<Ty>,
    pub needs: Services,
    /// One target per Sugu call site, in this function's own numbering.
    pub callees: Vec<Symbol>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Local {
    /// Source name, or a description for compiler temporaries.
    pub name: String,
    pub ty: Ty,
    /// A constructor used only to return. Native code writes its payload
    /// before releasing the other locals and returns this tag afterwards.
    pub return_failed: Option<bool>,
    /// First later local that may share this temporary's storage.
    /// Permanent slots, including parameters, use `LocalId::MAX`.
    pub reusable_from: LocalId,
}

/// The function a call runs: one defined in the program, or one the host
/// registered.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum Callee {
    /// Index into the calling function's `callees`.
    Fn(usize),
    Host(HostId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    Local(LocalId),
    /// Transfer the contents of an owned slot, leaving it uninitialized.
    Take(LocalId),
    Int(i32),
    /// The bits, so that operands can be compared.
    Float(u64),
    Bool(bool),
    Str(StrId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Field(usize),
    /// An alias in the matching arm of a borrowed value.
    Payload(usize),
    /// An array index or the map slot already found by a lookup or loop.
    Index(Operand, Offset),
}

/// A local followed by selectors, from the owner to the selected value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub root: LocalId,
    pub path: Vec<Step>,
}

impl Place {
    pub fn overlaps(&self, other: &Self) -> bool {
        if self.root != other.root {
            return false;
        }
        for (lhs, rhs) in self.path.iter().zip(&other.path) {
            match (lhs, rhs) {
                (Step::Field(a), Step::Field(b)) if a == b => {}
                (Step::Field(_), Step::Field(_)) => return false,
                // Lowering saves every written index in a local of its own. Two places
                // share one only through the name of a loop, for the same element.
                (Step::Index(Operand::Local(a), _), Step::Index(Operand::Local(b), _))
                    if a == b => {}
                // Different indices may still be equal.
                _ => return true,
            }
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Argument {
    Value(Operand),
    Borrow { place: Place, mutable: bool },
}

impl Argument {
    pub fn value(&self) -> Operand {
        let Self::Value(value) = self else {
            unreachable!("constructors and hosts only receive values")
        };
        *value
    }
}

/// Text operations read their inputs in place. Only those returning a string
/// create storage, even when the input itself was computed.
#[derive(Debug, PartialEq, Eq, Hash)]
pub enum TextOp {
    Len(Operand),
    ByteAt(Operand, Operand),
    Slice(Operand, Operand, Operand),
    Join(Place, Operand),
    FromInt(Operand),
    /// The character with this number, or `�` for a number without one.
    Encode(Operand),
    /// The text that `print` shows.
    FromFloat(Operand),
    /// A Float with this many digits after the point.
    Fixed(Operand, Operand),
    Concat(Operand, Operand),
    Equal(Operand, Operand, bool),
    /// Whether the first text comes before the second, by their bytes, is this.
    Less(Operand, Operand, bool),
}

impl TextOp {
    pub fn result(&self) -> Ty {
        match self {
            Self::Len(_) | Self::ByteAt(..) => Ty::Int,
            Self::Equal(..) | Self::Less(..) => Ty::Bool,
            Self::Slice(..)
            | Self::Join(..)
            | Self::FromInt(_)
            | Self::Encode(_)
            | Self::FromFloat(_)
            | Self::Fixed(..)
            | Self::Concat(..) => Ty::String,
        }
    }
}

/// A lookup resolves a key once. Borrows and iteration use the resulting
/// slot while the map is reserved, so they never need to search again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MapOp {
    Has(Operand),
    Get(Operand),
    GetOr(Operand, Operand),
    Remove(Operand),
    /// Return the slot or panic at the subscript.
    Index(Operand),
    /// First and Next return -1 at the end of insertion order.
    First,
    Next(Operand),
    Key(Operand),
}

/// What takes one number and gives a Float, or takes a Float and gives a whole number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatOp {
    FromInt,
    Round,
    Floor,
    Ceil,
    Sqrt,
}

impl FloatOp {
    /// What it takes and gives.
    pub fn types(self) -> (Ty, Ty) {
        match self {
            Self::FromInt => (Ty::Int, Ty::Float),
            Self::Round | Self::Floor | Self::Ceil => (Ty::Float, Ty::Int),
            Self::Sqrt => (Ty::Float, Ty::Float),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub enum Rvalue {
    Use(Operand),
    Variant {
        ty: Ty,
        tag: usize,
        value: Option<Operand>,
    },
    Text(TextOp, Offset),
    Float(FloatOp, Operand, Offset),
    /// The Float that a text spells, or a number that says why it doesn't.
    ReadFloat(Operand, Offset),
    /// One line or the entire unread text. Both give None at EOF.
    ReadInput {
        all: bool,
        span: Offset,
    },
    /// The text of the file with this name, or a number that says why not.
    ReadFile(Operand, Offset),
    /// Gives a file a text. The error is a number that says why not.
    WriteFile {
        name: Operand,
        text: Operand,
        overwrite: bool,
        span: Offset,
    },
    /// Runs a program to its end. Gives its status or a number that says why not. What
    /// it wrote waits for two `ProgramText`.
    RunProgram {
        name: Operand,
        args: Place,
        span: Offset,
    },
    /// Takes what the last program wrote to its output, or to its error output.
    ProgramText {
        errors: bool,
        span: Offset,
    },
    EmptyArray(Ty, Offset),
    EmptyMap(Rc<MapTypes>, Offset),
    Map {
        place: Place,
        op: MapOp,
        span: Offset,
    },
    Len(Place),
    CopyArray {
        place: Place,
        span: Offset,
    },
    Remove {
        place: Place,
        index: Operand,
        span: Offset,
    },
    Struct {
        def: Rc<Definition>,
        fields: Vec<Operand>,
    },
    Field(Place),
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
        /// The old destination can still be in use during the call, as
        /// in `slot = next(&mut slot)`. Native output needs a fresh slot.
        reassign: bool,
    },
}

/// How the selected arm gets its payload before the body runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MatchMode {
    /// Alias the payload in place, keeping the source read-only.
    Borrow,
    /// Copy the payload, leaving the source available for reassignment.
    Copy,
    /// Consume an owned temporary, including when a fallback ignores it.
    Take,
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct MatchArm {
    /// None is the last, fallback arm.
    pub tag: Option<usize>,
    /// The local for a copied or transferred payload. A borrow uses Step::Payload.
    pub binding: Option<LocalId>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub enum Stmt {
    Match {
        source: Place,
        mode: MatchMode,
        arms: Vec<MatchArm>,
    },
    /// Evaluate the tag and bind only the active alternative to its fresh slot.
    Unpack {
        value: Operand,
        tag: LocalId,
        payloads: [Option<LocalId>; 2],
    },
    /// Check the saved indices at the argument, before evaluating later ones.
    CheckBorrow(Place),
    /// Interpreter-only test assertion. Reads both owners in place.
    CompareOwned {
        values: [Place; 2],
        ty: Ty,
        field: String,
        span: Offset,
    },
    /// Interpreter-only: ends a test because a `try` in it got no value. `error` is what
    /// it got instead, or nothing for `None`.
    Fail {
        error: Option<LocalId>,
        span: Offset,
    },
    /// Exchanges two elements of an array in place.
    Swap {
        place: Place,
        a: Operand,
        b: Operand,
        span: Offset,
    },
    Push {
        place: Place,
        value: Operand,
        span: Offset,
    },
    /// Insert a key or replace its value without changing its position.
    Insert {
        place: Place,
        key: Operand,
        value: Operand,
        span: Offset,
    },
    /// Release any storage this local still owns and clear the slot.
    Drop(LocalId),
    Assign {
        dst: LocalId,
        value: Rvalue,
    },
    SetField {
        place: Place,
        value: Operand,
    },
    /// Give the old value to a fresh local and leave the slot initialized.
    Replace {
        dst: LocalId,
        place: Place,
        next: Operand,
    },
    /// A call whose result, if any, is discarded.
    Call {
        callee: Callee,
        args: Vec<Argument>,
        span: Offset,
    },
    /// All arguments have been evaluated before any bytes are written.
    Print {
        values: Vec<Operand>,
        /// Whether they go to standard error.
        error: bool,
    },
    /// Everything in the body reads this text as its input, its files from one map and
    /// writes them to another or the same. Programs give what stands in a list of calls,
    /// which must all happen. Only in tests.
    Provide {
        text: Option<Operand>,
        files: Option<Place>,
        written: Option<Place>,
        calls: Option<Place>,
        body: Vec<Stmt>,
        span: Offset,
    },
    If {
        cond: Operand,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    /// Repeats until a `Break` or `Return`.
    Loop(Vec<Stmt>),
    /// Leaves the innermost `Loop`.
    Break,
    /// Starts the next round of the innermost loop.
    Continue,
    Return(Option<Operand>),
}

/// Operations on `Int` (arithmetic, ordering) and on `Int` or `Bool`
/// (equality). `and` and `or` lower to `If`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// First reason this function needs an allocator, including implicit cleanup.
    pub fn allocation(&self) -> Option<Span> {
        self.allocation_in(&self.body)
    }

    fn allocation_in(&self, stmts: &[Stmt]) -> Option<Span> {
        stmts.iter().find_map(|stmt| match stmt {
            Stmt::Push { span, .. } | Stmt::Insert { span, .. } => Some(span.at(self.origin)),
            Stmt::Drop(id) if self.locals[*id].ty.owns_collection() => Some(self.origin),
            // These build text, a scalar decode only for an error. Point at the source call
            // because what the compiler adds is hidden from --no-alloc.
            Stmt::Assign {
                value:
                    Rvalue::Call {
                        callee: Callee::Fn(id),
                        span,
                        ..
                    },
                ..
            } if ["0decode", "0fromCodePoint"]
                .iter()
                .any(|name| self.callees[*id].name.starts_with(name)) =>
            {
                Some(span.at(self.origin))
            }
            // Growing an array and sorting a map can allocate without returning a value.
            Stmt::Call {
                callee: Callee::Fn(id),
                span,
                ..
            } if ["0append", "0insert", "0sortKeys", "0sortValues"]
                .iter()
                .any(|name| self.callees[*id].name.starts_with(name)) =>
            {
                Some(span.at(self.origin))
            }
            Stmt::Assign {
                value: Rvalue::Text(op, span),
                ..
            } if op.result() == Ty::String => Some(span.at(self.origin)),
            Stmt::Assign {
                value:
                    Rvalue::ReadInput { span, .. }
                    | Rvalue::ReadFile(_, span)
                    | Rvalue::ProgramText { span, .. },
                ..
            } => Some(span.at(self.origin)),
            // Storing through a borrow releases the caller's old value even
            // when the callee never owns a local collection.
            Stmt::Assign { dst, value } if self.locals[*dst].ty.owns_collection() => {
                Some(match value {
                    Rvalue::EmptyArray(_, span)
                    | Rvalue::EmptyMap(_, span)
                    | Rvalue::Map { span, .. }
                    | Rvalue::CopyArray { span, .. }
                    | Rvalue::Call { span, .. }
                    | Rvalue::Remove { span, .. } => span.at(self.origin),
                    _ => self.origin,
                })
            }
            // The validator checks that the stored value has the selected type.
            Stmt::SetField { value, .. } if self.operand_ty(*value).owns_collection() => {
                Some(self.origin)
            }
            Stmt::Replace { dst, .. } if self.locals[*dst].ty.owns_collection() => {
                Some(self.origin)
            }
            Stmt::If {
                then_body,
                else_body,
                ..
            } => self
                .allocation_in(then_body)
                .or_else(|| self.allocation_in(else_body)),
            Stmt::Match { arms, .. } => arms.iter().find_map(|arm| self.allocation_in(&arm.body)),
            Stmt::Loop(body) => self.allocation_in(body),
            _ => None,
        })
    }

    /// The bytes a call keeps for its locals, and for the arguments and result of
    /// the largest call it makes. A C compiler usually needs less.
    pub fn frame(&self) -> usize {
        const POINTER: usize = size_of::<u64>();
        let aligned = |size: usize| size.next_multiple_of(POINTER);
        let modes = self
            .param_modes
            .iter()
            .map(Some)
            .chain(std::iter::repeat(None));
        let locals = self
            .locals
            .iter()
            .zip(modes)
            .map(|(local, mode)| match mode {
                Some(Mode::Read | Mode::Mut) => POINTER,
                _ if local.return_failed.is_some() => 0,
                _ => aligned(local.ty.layout().size()),
            });
        let size = |arg: &Argument| match *arg {
            Argument::Value(value) => aligned(self.operand_ty(value).layout().size()),
            Argument::Borrow { .. } => POINTER,
        };
        let result = |dst: LocalId| aligned(self.locals[dst].ty.layout().size());
        let passed = |stmt: &Stmt| match stmt {
            Stmt::Call { args, .. } => args.iter().map(size).sum(),
            // The result may need a place of its own before it is copied to `dst`.
            Stmt::Assign {
                dst,
                value: Rvalue::Call { args, reassign, .. },
            } => {
                let extra = if self.locals[*dst].ty.split_return() {
                    POINTER + if *reassign { result(*dst) } else { 0 }
                } else {
                    result(*dst)
                };
                args.iter().map(size).sum::<usize>() + extra
            }
            // The native array helper takes the element by value. A constructor
            // or removal into a borrow also has no local to hold that value.
            Stmt::Push { value, .. } => aligned(self.operand_ty(*value).layout().size()),
            Stmt::Insert { key, value, .. } => {
                aligned(self.operand_ty(*key).layout().size())
                    + aligned(self.operand_ty(*value).layout().size())
            }
            Stmt::Assign {
                dst,
                value: Rvalue::Map { op, .. },
            } => {
                let fallback = if let MapOp::GetOr(_, value) = op {
                    aligned(self.operand_ty(*value).layout().size())
                } else {
                    0
                };
                fallback + result(*dst)
            }
            Stmt::Assign {
                dst,
                value:
                    Rvalue::ReadInput { .. }
                    | Rvalue::ReadFile(..)
                    | Rvalue::WriteFile { .. }
                    | Rvalue::RunProgram { .. }
                    | Rvalue::ProgramText { .. }
                    | Rvalue::ReadFloat(..),
            } => result(*dst),
            Stmt::Assign {
                dst,
                value: Rvalue::Struct { .. } | Rvalue::Variant { .. } | Rvalue::Remove { .. },
            } if self.param_modes.get(*dst) == Some(&Mode::Mut) => result(*dst),
            _ => 0,
        };
        let output = if self.ret.as_ref().is_some_and(Ty::split_return) {
            POINTER
        } else {
            0
        };
        output + locals.sum::<usize>() + most_passed(&self.body, &passed)
    }

    pub fn operand_ty(&self, operand: Operand) -> Ty {
        match operand {
            Operand::Local(id) | Operand::Take(id) => self.locals[id].ty.clone(),
            Operand::Int(_) => Ty::Int,
            Operand::Float(_) => Ty::Float,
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
pub const PANIC_FLOAT: &str = "float overflow";
pub const PANIC_ROOT: &str = "square root of a negative number";
pub const PANIC_DIGITS: &str = "digits out of range";
pub const PANIC_CALL_DEPTH: &str = "call depth limit exceeded";
pub const PANIC_STACK: &str = "out of stack space";
pub const PANIC_INDEX: &str = "index out of range";
pub const PANIC_KEY: &str = "key not found";
pub const PANIC_INPUT: &str = "cannot read input";
pub const PANIC_STATUS: &str = "exit status out of range";
pub const PANIC_MEMORY: &str = "out of memory";
pub const PANIC_SLICE: &str = "slice out of range";
pub const PANIC_BOUNDARY: &str = "slice splits a character";

/// The most bytes one struct may take.
pub const MAX_STRUCT: usize = 4 << 10;
/// The most bytes one function may keep for its variables, intermediate values
/// and the arguments it passes.
pub const MAX_FRAME: usize = 64 << 10;
/// Up to this size, `MAX_CALL_DEPTH` alone keeps calls within the stack, so they
/// skip a check that would make them a quarter slower.
///
/// C compilers have taken up to 2.5 times as much as `Function::frame` says. This leaves
/// room for that below `SMALL_CALL`, and the fuzzer compares both in every program it builds.
pub const SMALL_FRAME: usize = 96;
/// The stack that a call of a small function takes at the very most, with what
/// the C compiler adds for registers and alignment.
pub const SMALL_CALL: usize = 256;

/// The largest size among the calls in these statements.
fn most_passed(stmts: &[Stmt], size: &impl Fn(&Stmt) -> usize) -> usize {
    let most = stmts.iter().map(|stmt| match stmt {
        Stmt::If {
            then_body,
            else_body,
            ..
        } => most_passed(then_body, size).max(most_passed(else_body, size)),
        Stmt::Match { arms, .. } => arms
            .iter()
            .map(|arm| most_passed(&arm.body, size))
            .max()
            .unwrap_or(0),
        Stmt::Loop(body) => most_passed(body, size),
        _ => size(stmt),
    });
    most.max().unwrap_or(0)
}
