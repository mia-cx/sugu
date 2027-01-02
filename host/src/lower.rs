//! Type checking and lowering from the syntax tree to IR, in one pass.
//!
//! Evaluate in source order. Save a variable's value before a later call
//! can change it, even when named arguments put it last in the final call.

use crate::gather::Gather;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::ast::{self, Arg, Expr, ExprKind, FnDecl, TypeName};
use crate::builtins::{Array, Float, Map, String as Text};
use crate::diag::{Code, Diagnostic, Span};
use crate::interface::{Interface, Signature};
use crate::ir::{
    Argument, BinOp, Callee, Definition, FloatOp, Function, HostSig, Local, LocalId, MAX_FRAME,
    MapOp, MatchMode, Mode, Module, Offset, Operand, Place, Rvalue, Services, Step, Stmt, Symbol,
    TextOp, Ty, Variants,
};

mod decode;
pub(crate) mod jobs;

const ENUM_WITH_VALUES: &str =
    "only a copyable enum whose cases carry no values shows its name. Use `match` instead";

/// Boxed, because every nested expression keeps room for one on the stack.
/// `None` means a call into a module that has errors of its own, which can't be
/// checked and isn't a mistake here.
type LResult<T> = Result<T, Option<Box<Diagnostic>>>;

/// What each module publishes, or `None` when its errors keep it from publishing.
pub type Interfaces = BTreeMap<Rc<str>, Option<Interface>>;

/// All names in scope for the functions of one file. An imported module
/// contributes only its interface, even if its source is available.
struct Scope<'a> {
    path: &'a Rc<str>,
    types: Types<'a>,
    functions: BTreeMap<Rc<str>, Option<Signature>>,
    hosts: Vec<(&'a str, Signature)>,
    jobs: bool,
}

/// Functions every program has. No other function or type may take their names.
pub const PRELUDE: [&str; 8] = [
    "print",
    "printError",
    "expect",
    "replace",
    "Ok",
    "Err",
    "Some",
    "Map",
];

/// Keep array lengths distinct from integer fields named `length`.
pub const EXPECT_LENGTH: usize = 3;

/// What `expect` calls in the end, by the type it compares. The arguments are the
/// actual value, the expected one, and the name of the field they come from.
pub fn expectations() -> Vec<HostSig> {
    let compare = |ty: Ty| HostSig {
        name: format!("expect {ty}"),
        params: [ty.clone(), ty, Ty::String]
            .map(|ty| (ty, Mode::Value))
            .into(),
        ret: None,
    };
    let mut length = compare(Ty::Int);
    length.name = "expect length".into();
    vec![
        compare(Ty::Int),
        compare(Ty::Bool),
        compare(Ty::String),
        length,
        compare(Ty::Float),
    ]
}

/// The name of a function in a host module among all host functions. A script can't write
/// it, so it never hides a function of the script.
pub fn host_function(module: &str, name: &str) -> String {
    format!("{module}#{name}")
}

/// The name a test has among the functions of its module. No source can call it.
pub fn test_name(name: &str) -> String {
    format!("test {name}")
}

/// The name of the test, if this is one.
pub fn test_in(function: &str) -> Option<&str> {
    function.strip_prefix("test ")
}

/// Checks one module independently of all other bodies. The list of errors is
/// empty when all that keeps it from compiling is a broken import.
pub fn module(
    path: &Rc<str>,
    file: &ast::File,
    interfaces: &Interfaces,
    hosts: &[HostSig],
    require_main: bool,
    tests: bool,
) -> Result<Module, Vec<Diagnostic>> {
    checked(path, file, interfaces, hosts, require_main, tests, None)
}

pub(crate) fn checked(
    path: &Rc<str>,
    file: &ast::File,
    interfaces: &Interfaces,
    hosts: &[HostSig],
    require_main: bool,
    tests: bool,
    repeats: Option<&mut crate::repeat::Index>,
) -> Result<Module, Vec<Diagnostic>> {
    let decls = &file.functions;
    let mut errors = Vec::new();
    let mut imports = BTreeMap::new();
    for import in &file.imports {
        let target = import.path.join("::");
        if let Some(pair) = interfaces.get_key_value(target.as_str()) {
            imports.insert(import.name.as_str(), pair);
        } else {
            errors.push(Diagnostic::new(
                Code::UnknownModule,
                import.span,
                format!("no module named `{target}`"),
            ));
            // Calls into it add nothing to this error. The rest is checked.
            imports.insert(import.name.as_str(), (path, &None));
        }
    }
    // Publication already diagnosed broken exports. Their imports are
    // independent, but checking their signatures again would repeat errors.
    if matches!(interfaces.get(path), Some(None)) {
        return Err(errors);
    }
    let mut types = match Types::new(path.clone(), file, false, hosts, interfaces) {
        Ok(types) => types,
        Err(found) => {
            errors.extend(found);
            return Err(errors);
        }
    };
    types.imports = imports;
    let mut valid = true;
    let mut sigs = BTreeMap::new();
    for (index, decl) in decls.iter().enumerate() {
        let sig = match signature(decl, &decls[..index], hosts, &types) {
            Ok(sig) => Some(sig),
            Err(Some(error)) => {
                valid = false;
                errors.push(*error);
                continue;
            }
            // Remember the function's name even if a broken import hides its
            // parameter types. Other bodies can still be checked.
            Err(None) => None,
        };
        sigs.insert(Rc::from(decl.name.as_str()), sig);
    }
    if require_main {
        match decls.iter().find(|f| f.name == "main") {
            None => {
                let start = Span { line: 1, col: 1 };
                let message = "the program has no `fn main()`";
                errors.push(Diagnostic::new(Code::MissingMain, start, message));
            }
            Some(main) => {
                if let Some(Some(sig)) = sigs.get("main")
                    && !starts_program(sig)
                {
                    let message = "`main` takes nothing or one `Array<String>`, and returns nothing, an Int, or a `Result<Nothing, String>` or `Result<Int, String>`";
                    errors.push(Diagnostic::new(Code::InvalidMain, main.span, message));
                }
            }
        }
    }
    if tests {
        for (index, test) in file.tests.iter().enumerate() {
            let earlier = &file.tests[..index];
            if let Some(first) = earlier.iter().find(|first| first.name == test.name) {
                let message = format!("line {} has a test with this name", first.span.line);
                errors.push(Diagnostic::new(Code::DuplicateName, test.span, message));
            }
        }
    }
    if !valid {
        return Err(errors);
    }

    // Host parameters have no names, so calls fill them by position.
    let hosts = hosts
        .iter()
        .map(|host| {
            (
                host.name.as_str(),
                Signature {
                    modes: host.params.iter().map(|(_, mode)| *mode).collect(),
                    params: (1..)
                        .zip(&host.params)
                        .map(|(position, (ty, _))| (format!("#{position}"), ty.clone()))
                        .collect(),
                    ret: host.ret.clone(),
                    needs: Services::default(),
                },
            )
        })
        .gather();
    let scope = Scope {
        path,
        jobs: types.has_jobs(),
        types,
        functions: sigs,
        hosts,
    };
    let mut strings = Vec::new();
    let mut built_ins = Vec::new();
    let mut functions = BTreeMap::new();
    let mut uses = BTreeMap::new();
    let mut complete = true;
    for decl in decls {
        let (name, sig) = scope.functions.get_key_value(decl.name.as_str()).unwrap();
        let Some(sig) = sig else {
            complete = false;
            continue;
        };
        match lower_function(&scope, decl, sig, &mut strings, &mut built_ins, false) {
            Ok((function, used)) => {
                functions.insert(name.clone(), function);
                uses.insert(name.clone(), used);
            }
            Err(error) => {
                complete = false;
                errors.extend(error.map(|error| *error));
            }
        }
    }
    let nothing = Signature {
        params: Vec::new(),
        modes: Vec::new(),
        ret: None,
        needs: Services::default(),
    };
    for test in file.tests.iter().filter(|_| tests) {
        match lower_function(&scope, test, &nothing, &mut strings, &mut built_ins, true) {
            Ok((function, used)) => {
                let name: Rc<str> = test_name(&test.name).into();
                functions.insert(name.clone(), function);
                uses.insert(name, used);
            }
            Err(error) => {
                complete = false;
                errors.extend(error.map(|error| *error));
            }
        }
    }
    let main = scope.functions.get("main").and_then(Option::as_ref);
    if let Some(main) =
        main.filter(|main| require_main && complete && starts_program(main) && may_fail(main))
    {
        let span = decls
            .iter()
            .find(|f| f.name == "main")
            .expect("it has a signature")
            .span;
        let (function, used) = lower_start(&scope, main, span, &mut strings, &mut built_ins);
        functions.insert(START.into(), function);
        uses.insert(START.into(), used);
    }
    if complete {
        // A broken body hides what it uses, so the others would get false errors.
        if scope.jobs {
            jobs::check(&uses)?;
        }
        errors.extend(settle_needs(file, tests, &uses, &mut functions));
    }
    if !complete || !errors.is_empty() {
        return Err(errors);
    }
    if let Some(index) = repeats {
        // Generated helpers have a source position in their name. Compare what
        // was requested instead, including the field selected for sorting.
        let helpers: BTreeMap<_, _> = built_ins
            .iter()
            .map(|b| (built_in_name(b), (&b.name, &b.key, &b.types)))
            .gather();
        index.record(path, file, &functions, &helpers);
    }
    decode::lower(
        &scope,
        interfaces,
        &mut strings,
        &mut functions,
        &mut built_ins,
    )
    .map_err(|d| vec![d])?;
    // One can call another, which then stands behind it.
    let mut done = 0;
    while done < built_ins.len() {
        let function = lower_built_in(&scope, done, &mut strings, &mut built_ins);
        functions.insert(built_in_name(&built_ins[done]), function);
        done += 1;
    }
    Ok(Module {
        functions,
        strings,
        types: scope.types.local,
    })
}

/// Whether a program can start with a `main` like this.
fn starts_program(main: &Signature) -> bool {
    let arguments = matches!((main.params.as_slice(), main.modes.as_slice()),
        ([(_, Ty::Array(item))], [Mode::Value]) if **item == Ty::String);
    let returns = matches!(main.ret, None | Some(Ty::Int)) || may_fail(main);
    (main.params.is_empty() || arguments) && returns
}

/// Whether `main` returns `Result<Nothing, String>` or `Result<Int, String>`.
fn may_fail(main: &Signature) -> bool {
    matches!(&main.ret, Some(Ty::Variant(types))
        if matches!(types.value, None | Some(Ty::Int)) && types.error == Some(Ty::String))
}

/// No source can write this name. A program whose `main` may fail starts here.
pub(crate) const START: &str = "0main";

/// The function that a program starts with, in its main module.
pub(crate) fn entry(functions: &BTreeMap<Rc<str>, Function>) -> &'static str {
    match functions.contains_key(START) {
        true => START,
        false => "main",
    }
}

/// Calls `main`, says what went wrong and turns it into the exit status.
fn lower_start(
    scope: &Scope,
    main: &Signature,
    span: Span,
    strings: &mut Vec<Rc<str>>,
    built_ins: &mut Vec<BuiltIn>,
) -> (Function, Vec<Use>) {
    let (takes, gives) = match main.params.is_empty() {
        true => ("", ""),
        false => ("args: Array<String>", "move args"),
    };
    // A `main` that chooses its status keeps 1 for what it found.
    let (ok, failed) = match &main.ret {
        Some(Ty::Variant(types)) if types.value.is_some() => ("Ok(status) => return status", 2),
        _ => ("Ok => return 0", 1),
    };
    let source = format!(
        "fn start({takes}) -> Int {{
            match main({gives}) {{
                {ok}
                Err(message) => {{
                    printError(message)
                    return {failed}
                }}
            }}
        }}"
    );
    let mut tokens = crate::lexer::lex(&source);
    for token in &mut tokens {
        token.span = span;
    }
    let file = crate::parser::parse(tokens).expect("it parses");
    let decl = &file.functions[0];
    let sig = signature(decl, &[], &[], &scope.types);
    let sig = sig.unwrap_or_else(|_| unreachable!("it has plain types"));
    match lower_function(scope, decl, &sig, strings, built_ins, false) {
        Ok(lowered) => lowered,
        Err(error) => unreachable!("it fits every such `main`: {error:?}"),
    }
}

/// One place in a function that may use a service.
struct Use {
    /// What the callee is called, for messages.
    name: String,
    /// A function of this module, whose needs may not be known yet.
    local: Option<Rc<str>>,
    callback: Option<jobs::Callback>,
    services: Services,
    /// What `provide` blocks around it give.
    provided: Services,
    span: Span,
}

impl Use {
    fn services(&self, functions: &BTreeMap<Rc<str>, Function>) -> Services {
        let local = self.local.as_ref().map(|name| functions[name].needs);
        let all = self.services.with(local.unwrap_or_default());
        all.without(self.provided)
    }
}

/// Works out what every function needs, and compares it with what they declare.
fn settle_needs(
    file: &ast::File,
    tests: bool,
    uses: &BTreeMap<Rc<str>, Vec<Use>>,
    functions: &mut BTreeMap<Rc<str>, Function>,
) -> Vec<Diagnostic> {
    // Start where a service is used, and go from there to every caller.
    let mut callers: BTreeMap<&Rc<str>, Vec<(&Rc<str>, Services)>> = BTreeMap::new();
    let mut open = Vec::new();
    for (name, uses) in uses {
        for used in uses {
            if let Some(callee) = &used.local {
                callers
                    .entry(callee)
                    .or_default()
                    .push((name, used.provided));
            }
            open.push((name, used.services.without(used.provided)));
        }
    }
    while let Some((name, services)) = open.pop() {
        let function = functions.get_mut(name).expect("lowered with its uses");
        let new = services.without(function.needs);
        if new.is_empty() {
            continue;
        }
        function.needs = function.needs.with(new);
        let callers = callers.get(name).into_iter().flatten();
        open.extend(callers.map(|(caller, provided)| (*caller, new.without(*provided))));
    }
    let mut errors = Vec::new();
    for decl in &file.functions {
        let name = decl.name.as_str();
        let needs = functions[name].needs;
        let named = |(service, _): &(String, Span)| Services::named(service).unwrap_or_default();
        let declared = decl.needs.iter().flatten();
        let declared = declared.fold(Services::default(), |all, s| all.with(named(s)));
        let missing = needs.without(declared);
        if !missing.is_empty() && (decl.export.is_some() || decl.needs.is_some()) {
            let through = uses[name]
                .iter()
                .find(|used| !used.services(functions).without(declared).is_empty())
                .expect("a need comes from somewhere");
            let message = format!(
                "`{name}` needs {missing} to call `{}`. Write `needs {{{needs}}}` before its body",
                through.name
            );
            errors.push(Diagnostic::new(Code::MissingNeeds, decl.span, message));
            continue;
        }
        let unused = decl.needs.iter().flatten();
        let mut unused = unused.filter(|s| !named(s).without(needs).is_empty());
        if let Some((service, span)) = unused.next() {
            let message = format!("`{name}` doesn't use {service}");
            errors.push(Diagnostic::new(Code::UnusedNeeds, *span, message));
        }
    }
    for test in file.tests.iter().filter(|_| tests) {
        let uses = &uses[test_name(&test.name).as_str()];
        let open = |used: &&Use| !used.services(functions).is_empty();
        if let Some(used) = uses.iter().find(open) {
            let needed = used.services(functions);
            let examples = [
                (Services::INPUT, "Input = \"a line\\n\""),
                (Services::FILE_READ, "FileRead = &files"),
                (Services::FILE_WRITE, "FileWrite = &mut files"),
                (Services::PROGRAMS, "Programs = &calls"),
            ];
            let examples = examples.iter().filter(|(service, _)| needed.has(*service));
            let example = examples
                .map(|(_, given)| *given)
                .collect::<Vec<_>>()
                .join(", ");
            let message = format!(
                "`{}` needs {}, and a test has to provide it, as in `provide {{{example}}} {{ ... }}`",
                used.name,
                used.services(functions)
            );
            errors.push(Diagnostic::new(Code::MissingNeeds, used.span, message));
        }
    }
    errors
}

pub(crate) fn signature(
    decl: &FnDecl,
    earlier: &[FnDecl],
    hosts: &[HostSig],
    types: &Types,
) -> LResult<Signature> {
    if PRELUDE.contains(&decl.name.as_str()) {
        let message = format!(
            "`{}` is a prelude function and cannot be redefined",
            decl.name
        );
        return Err(error(Code::DuplicateName, decl.span, message));
    }
    if hosts.iter().any(|host| host.name == decl.name) {
        let message = format!("`{}` is a host function and cannot be redefined", decl.name);
        return Err(error(Code::DuplicateName, decl.span, message));
    }
    if let Some(first) = earlier.iter().find(|d| d.name == decl.name) {
        let message = format!(
            "function `{}` is already defined on line {}",
            decl.name, first.span.line
        );
        return Err(error(Code::DuplicateName, decl.span, message));
    }
    let mut params: Vec<(String, Ty)> = Vec::new();
    for param in &decl.params {
        if params.iter().any(|(name, _)| *name == param.name) {
            let message = format!("parameter `{}` is declared twice", param.name);
            return Err(error(Code::DuplicateName, param.span, message));
        }
        params.push((param.name.clone(), types.resolve(&param.ty)?));
    }
    let ret = decl.ret.as_ref().map(|ty| types.resolve(ty)).transpose()?;
    let modes = decl.params.iter().map(|p| p.mode).collect();
    let mut needs = Services::default();
    for service in decl.needs.iter().flatten() {
        let found = service_named(service, types.has_jobs())?;
        if needs.with(found) == needs {
            let message = format!("`{}` is named twice", service.0);
            return Err(error(Code::DuplicateName, service.1, message));
        }
        needs = needs.with(found);
    }
    Ok(Signature {
        params,
        modes,
        ret,
        needs,
    })
}

fn service_named((name, span): &(String, Span), jobs: bool) -> LResult<Services> {
    Services::named(name)
        .filter(|s| jobs || *s != Services::JOBS)
        .ok_or_else(|| {
            let options = if jobs {
                "`Input`, `FileRead`, `FileWrite`, `Programs` and `Jobs`"
            } else {
                "`Input`, `FileRead`, `FileWrite` and `Programs`"
            };
            error(
                Code::UnknownService,
                *span,
                format!("no service is called `{name}`. There are {options}"),
            )
        })
}

pub(crate) struct Types<'a> {
    pub local: BTreeMap<String, Rc<Definition>>,
    /// While publishing, distinguish a private type from a misspelling.
    private: Option<BTreeSet<&'a str>>,
    imports: BTreeMap<&'a str, (&'a Rc<str>, &'a Option<Interface>)>,
    /// What `T`, `K` and `V` stand for in a built-in function.
    given: Vec<(&'static str, Ty)>,
}

pub(crate) fn scalar(name: &str) -> Option<Ty> {
    match name {
        "Int" => Some(Ty::Int),
        "Float" => Some(Ty::Float),
        "Bool" => Some(Ty::Bool),
        "String" => Some(Ty::String),
        _ => None,
    }
}

impl<'a> Types<'a> {
    fn has_jobs(&self) -> bool {
        self.imports
            .values()
            .any(|(path, _)| path.as_ref() == jobs::MODULE)
    }

    pub fn new(
        path: Rc<str>,
        file: &'a ast::File,
        public_only: bool,
        hosts: &[HostSig],
        interfaces: &Interfaces,
    ) -> Result<Self, Vec<Diagnostic>> {
        let local = crate::structs::resolve([(&path, file)], interfaces, public_only, hosts)
            .remove(&path)
            .unwrap()?;
        Ok(Self::from_local(file, public_only, local))
    }

    pub fn from_local(
        file: &'a ast::File,
        public_only: bool,
        local: crate::structs::Definitions,
    ) -> Self {
        let private = public_only.then(|| {
            file.types
                .iter()
                .filter(|d| d.export.is_none())
                .map(|d| d.name.as_str())
                .gather::<BTreeSet<_>>()
        });
        Self {
            local,
            private,
            imports: BTreeMap::new(),
            given: Vec::new(),
        }
    }

    pub fn bind(&mut self, alias: &'a str, path: &'a Rc<str>, interface: &'a Option<Interface>) {
        self.imports.insert(alias, (path, interface));
    }

    fn import(&self, alias: &str, at: Span) -> LResult<(&'a Rc<str>, &'a Interface)> {
        let Some(&(path, interface)) = self.imports.get(alias) else {
            return Err(error(
                Code::UnimportedModule,
                at,
                format!("no import names a module `{alias}`"),
            ));
        };
        Ok((path, interface.as_ref().ok_or(None)?))
    }

    fn resolve(&self, ty: &TypeName) -> LResult<Ty> {
        crate::structs::resolve_type(ty, 0, &mut |name, _| self.named(name))
    }

    fn named(&self, ty: &ast::Callee) -> LResult<Ty> {
        let name = &ty.name;
        if let Some((alias, at)) = &ty.qualifier {
            let (path, interface) = self.import(alias, *at)?;
            let Some(export) = interface.types.iter().find(|s| s.def.name == *name) else {
                if interface.export(name).is_some() {
                    return Err(error(
                        Code::WrongExportKind,
                        ty.span,
                        format!("`{name}` is a function. Call it as `{alias}#{name}(...)`"),
                    ));
                }
                return Err(error(
                    Code::NotExported,
                    ty.span,
                    format!("module `{path}` does not export a type named `{name}`"),
                ));
            };
            return Ok(Ty::Named(export.def.clone()));
        }
        if let Some((_, ty)) = self.given.iter().find(|(given, _)| given == name) {
            return Ok(ty.clone());
        }
        if let Some(ty) = scalar(name) {
            return Ok(ty);
        }
        if let Some(def) = self.local.get(name) {
            return Ok(Ty::Named(def.clone()));
        }
        if self
            .private
            .as_ref()
            .is_some_and(|names| names.contains(name.as_str()))
        {
            return Err(error(
                Code::PrivateType,
                ty.span,
                format!("export the type `{name}` before using it in a public signature"),
            ));
        }
        Err(error(
            Code::UnknownType,
            ty.span,
            format!("unknown type `{name}`"),
        ))
    }

    fn constructor(&self, callee: &ast::Callee) -> bool {
        callee.is_type
            || (callee.qualifier.is_none()
                && (self.local.contains_key(&callee.name)
                    || matches!(callee.name.as_str(), "Ok" | "Err" | "Some")))
    }
}

fn field(ty: &Ty, name: &str, span: Span) -> LResult<(usize, Ty)> {
    if let Ty::Named(def) = ty
        && let Some((index, (_, ty))) = def
            .members
            .fields()
            .iter()
            .enumerate()
            .find(|(_, (n, _))| n == name)
    {
        return Ok((index, ty.clone()));
    }
    Err(error(
        Code::UnknownField,
        span,
        format!("{ty} has no field `{name}`"),
    ))
}

fn indexed(ty: Ty, span: Span) -> LResult<Ty> {
    match ty {
        Ty::Array(item) => Ok((*item).clone()),
        Ty::Map(types) => Ok(types.value.clone()),
        Ty::String => Err(error(
            Code::TypeMismatch,
            span,
            "use `String#byteAt(text, index)` to read a UTF-8 byte",
        )),
        _ => Err(error(
            Code::TypeMismatch,
            span,
            format!("cannot index {ty}"),
        )),
    }
}

/// A function of `built_ins.sg` for one call.
#[derive(Clone, PartialEq)]
struct BuiltIn {
    name: String,
    types: Vec<(&'static str, Ty)>,
    /// The field that `sortBy` looks at.
    key: String,
    /// Where the call stands, for whatever goes wrong in it.
    at: Span,
}

const LISTS: &str = include_str!("built_ins.sg");

/// No source can write a name that begins with a digit, and C only sees it after others.
/// The place of the call makes it unique, so another call that comes or goes, as for
/// `sugu test --faults`, changes nothing about it.
fn built_in_name(BuiltIn { name, at, .. }: &BuiltIn) -> Rc<str> {
    format!("0{name}{}x{}", at.line, at.col).into()
}

pub(crate) fn built_in(name: &str) -> bool {
    name.starts_with('0')
}

/// The name to call it by. It is made once, however often it calls itself.
fn request(built_ins: &mut Vec<BuiltIn>, function: BuiltIn) -> Rc<str> {
    let name = built_in_name(&function);
    if !built_ins.contains(&function) {
        built_ins.push(function);
    }
    name
}

/// Lowers a function of `built_ins.sg` as if this module had written it for its own types.
fn lower_built_in(
    scope: &Scope,
    index: usize,
    strings: &mut Vec<Rc<str>>,
    built_ins: &mut Vec<BuiltIn>,
) -> Function {
    let function = built_ins[index].clone();
    let zero = match &function.types[..] {
        [(_, Ty::Float)] => "0.0",
        _ => "0",
    };
    let mut source = LISTS.replace("ZERO", zero);
    if function.name == "insert" {
        let value = if function.types[0].1.move_only() {
            "move value"
        } else {
            "value"
        };
        source = source.replace("VALUE", value);
    }
    // The text is only complete with a field, but the others don't look at one.
    if !function.key.is_empty() {
        source = source.replace("KEY", &function.key);
    }
    let mut tokens = crate::lexer::lex(&source);
    for token in &mut tokens {
        token.span = function.at;
    }
    let file = crate::parser::parse(tokens).expect("`built_ins.sg` parses");
    // Nothing that the module declares or imports may get in the way of the names in here.
    let mut types = Types {
        local: BTreeMap::new(),
        private: None,
        imports: BTreeMap::new(),
        given: function.types.clone(),
    };
    for (name, ty) in &function.types {
        if let Ty::Named(def) = ty {
            types.local.insert(name.to_string(), def.clone());
        }
    }
    let sigs = file.functions.iter().map(|decl| {
        // The types of one function mean nothing to another.
        let sig = signature(decl, &[], &[], &types).ok();
        (Rc::from(decl.name.as_str()), sig)
    });
    let scope = Scope {
        path: scope.path,
        functions: sigs.gather(),
        types,
        hosts: Vec::new(),
        jobs: false,
    };
    let decl = file
        .functions
        .iter()
        .find(|decl| decl.name == function.name);
    let decl = decl.expect("a function of `built_ins.sg`");
    let sig = scope.functions[function.name.as_str()].as_ref();
    let sig = sig.expect("its types are given");
    let mut lower = FnLower::new(&scope, decl, sig, strings, built_ins, false);
    lower.built_in = Some(function);
    match lower.finish(decl) {
        Ok((function, _)) => function,
        Err(error) => unreachable!("`built_ins.sg` fits these types: {error:?}"),
    }
}

fn lower_function(
    scope: &Scope,
    decl: &FnDecl,
    sig: &Signature,
    strings: &mut Vec<Rc<str>>,
    built_ins: &mut Vec<BuiltIn>,
    test: bool,
) -> LResult<(Function, Vec<Use>)> {
    if test && !checks_something(&decl.body) {
        let message = "this test has no `expect`, so it cannot fail";
        return Err(error(Code::UselessTest, decl.span, message));
    }
    FnLower::new(scope, decl, sig, strings, built_ins, test).finish(decl)
}

/// A structural check: nothing after these statements in the same block runs.
/// `break` and `continue` only stand in loops, which never count, so for a whole
/// function this means that it returns: a block returns when it contains a `return`, or an
/// `if` whose branches both return. Loops never count.
fn always_returns(stmts: &[ast::Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        ast::Stmt::Return { .. } | ast::Stmt::Jump(_) => true,
        ast::Stmt::Match { arms, .. } => arms.iter().all(|arm| always_returns(&arm.body)),
        ast::Stmt::Provide { body, .. } => always_returns(body),
        ast::Stmt::If {
            then_body,
            else_body,
            ..
        } => always_returns(then_body) && always_returns(else_body),
        ast::Stmt::Let { .. }
        | ast::Stmt::Assign { .. }
        | ast::Stmt::While { .. }
        | ast::Stmt::For { .. }
        | ast::Stmt::Expr(_) => false,
    })
}

/// Whether an `expect` stands anywhere in these statements.
fn checks_something(stmts: &[ast::Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        ast::Stmt::Match { arms, .. } => arms.iter().any(|arm| checks_something(&arm.body)),
        ast::Stmt::Expr(expr) => {
            matches!(&expr.kind, ExprKind::Call { callee, .. } if is_expect(callee))
        }
        ast::Stmt::If {
            then_body,
            else_body,
            ..
        } => checks_something(then_body) || checks_something(else_body),
        ast::Stmt::While { body, .. }
        | ast::Stmt::For { body, .. }
        | ast::Stmt::Provide { body, .. } => checks_something(body),
        ast::Stmt::Let { .. }
        | ast::Stmt::Assign { .. }
        | ast::Stmt::Jump(_)
        | ast::Stmt::Return { .. } => false,
    })
}

/// Only the library's own modules reach a service itself. No package can have a module
/// with their names.
fn reaches(callee: &ast::Callee, module: &str) -> Option<Services> {
    let (alias, _) = callee.qualifier.as_ref()?;
    match (module, alias.as_str(), callee.name.as_str()) {
        ("std::input", "Input", "readLine" | "readAll") => Some(Services::INPUT),
        ("std::files", "Files", "read") => Some(Services::FILE_READ),
        ("std::files", "Files", "create" | "overwrite") => Some(Services::FILE_WRITE),
        ("std::process", "Programs", "run" | "output" | "errors") => Some(Services::PROGRAMS),
        _ => None,
    }
}

/// How to make a Float of a whole number.
fn as_float(expr: &Expr) -> String {
    match expr.kind {
        ExprKind::Int(n) => format!("Write `{n}.0`"),
        _ => "Turn the Int into a Float with `Float#fromInt`".into(),
    }
}

/// What to add to a message about these types.
fn float_hint(expected: &Ty, found: &Ty, expr: &Expr) -> String {
    match (expected, found) {
        (Ty::Float, Ty::Int) => format!(". {}", as_float(expr)),
        _ => String::new(),
    }
}

/// `&f()` in a call: a value that no variable holds.
fn lends_value(arg: &Arg) -> bool {
    arg.mode == Mode::Read && !matches!(arg.value.projection().0.kind, ExprKind::Var(..))
}

/// A function that changes something needs a place where the change can be seen.
fn seen(arg: &Arg) -> LResult<()> {
    if arg.mode == Mode::Mut && !matches!(arg.value.projection().0.kind, ExprKind::Var(..)) {
        let message = "nobody could see changes to this value after the call. Give it a name first";
        return Err(error(Code::InvalidBorrow, arg.value.span, message));
    }
    Ok(())
}

fn is_print(callee: &ast::Callee) -> bool {
    callee.qualifier.is_none() && matches!(callee.name.as_str(), "print" | "printError")
}

fn is_expect(callee: &ast::Callee) -> bool {
    !callee.is_type && callee.qualifier.is_none() && callee.name == "expect"
}

/// Why the result of this call cannot be used, if it is a statement of the language.
fn no_value(callee: &ast::Callee) -> Option<&'static str> {
    if is_print(callee) {
        return Some("`print` returns no value, so its result cannot be used");
    }
    is_expect(callee).then_some("`expect` returns no value, so its result cannot be used")
}

fn is_array_call(callee: &ast::Callee) -> bool {
    !callee.is_type && matches!(&callee.qualifier, Some((name, _)) if name == "Array")
}

fn text_params(function: &Text) -> Vec<(String, Ty)> {
    let params = match function {
        Text::Len => vec![("text", Ty::String)],
        Text::ByteAt => vec![("text", Ty::String), ("index", Ty::Int)],
        Text::Slice => vec![("text", Ty::String), ("start", Ty::Int), ("end", Ty::Int)],
        Text::Join => vec![
            ("parts", Ty::Array(Ty::String.into())),
            ("separator", Ty::String),
        ],
        Text::FromInt | Text::Encode | Text::FromCodePoint => vec![("value", Ty::Int)],
        Text::FromFloat => vec![("value", Ty::Float)],
        Text::Fixed => vec![("value", Ty::Float), ("digits", Ty::Int)],
    };
    params
        .into_iter()
        .map(|(name, ty)| (name.into(), ty))
        .collect()
}

fn text_op(function: Text, args: &[Argument]) -> TextOp {
    use Argument::{Borrow, Value};
    match (function, args) {
        (Text::Len, [Value(s)]) => TextOp::Len(*s),
        (Text::ByteAt, [Value(s), Value(i)]) => TextOp::ByteAt(*s, *i),
        (Text::Slice, [Value(s), Value(a), Value(b)]) => TextOp::Slice(*s, *a, *b),
        (Text::Join, [Borrow { place, .. }, Value(sep)]) => TextOp::Join(place.clone(), *sep),
        (Text::FromInt, [Value(n)]) => TextOp::FromInt(*n),
        (Text::Encode, [Value(n)]) => TextOp::Encode(*n),
        (Text::FromFloat, [Value(n)]) => TextOp::FromFloat(*n),
        (Text::Fixed, [Value(n), Value(digits)]) => TextOp::Fixed(*n, *digits),
        _ => unreachable!("checked string arguments"),
    }
}

fn array_params(function: &Array, array: &Ty, item: &Ty) -> Vec<(String, Ty)> {
    let mut params = vec![("array".into(), array.clone())];
    match function {
        Array::Swap => params.extend([("a".into(), Ty::Int), ("b".into(), Ty::Int)]),
        Array::Push => params.push(("value".into(), item.clone())),
        Array::Remove => params.push(("index".into(), Ty::Int)),
        _ => {}
    }
    params
}

fn map_params(function: &Map, types: &Rc<crate::ir::MapTypes>) -> Vec<(String, Ty)> {
    let mut params = vec![("map".into(), Ty::Map(types.clone()))];
    if *function != Map::Len {
        params.push(("key".into(), types.key.clone()));
    }
    if *function == Map::GetOr {
        params.push(("fallback".into(), types.value.clone()));
    }
    params
}

fn is_map_call(callee: &ast::Callee) -> bool {
    !callee.is_type && matches!(&callee.qualifier, Some((name, _)) if name == "Map")
}

/// The functions of `String` and `Float`.
fn is_string_call(callee: &ast::Callee) -> bool {
    !callee.is_type
        && matches!(&callee.qualifier, Some((name, _)) if matches!(name.as_str(), "String" | "Float"))
}

/// Only `std::text` reads a number itself.
fn reads_float(callee: &ast::Callee, module: &str) -> bool {
    module == "std::text"
        && callee.name == "read"
        && matches!(&callee.qualifier, Some((name, _)) if name == "Floats")
}

/// A subscript evaluates its key now. A store must wait until after the
/// right-hand side to find the entry, since that can replace the whole map.
#[derive(Clone)]
struct Selection {
    place: Place,
    ty: Ty,
    keys: Vec<usize>,
}

impl Selection {
    fn resolve(mut self, lower: &mut FnLower<'_>, out: &mut Vec<Stmt>) -> (Place, Ty) {
        for i in self.keys {
            let Step::Index(key, span) = self.place.path[i] else {
                unreachable!()
            };
            let dst = lower.temp(Ty::Int);
            let place = Place {
                root: self.place.root,
                path: self.place.path[..i].to_vec(),
            };
            out.push(Stmt::Assign {
                dst,
                value: Rvalue::Map {
                    place,
                    op: MapOp::Index(key),
                    span,
                },
            });
            self.place.path[i] = Step::Index(Operand::Local(dst), span);
        }
        (self.place, self.ty)
    }
}

/// What a name stands for.
#[derive(Clone)]
struct Named {
    place: Place,
    ty: Ty,
    /// Whether it may be changed.
    writes: bool,
    /// The loops and matches that lend it, by their position among the reservations.
    /// Empty for a variable or parameter.
    lent: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Loan {
    Argument,
    ArrayLoop,
    MapLoop,
    Match,
    Provide,
}

/// What a loop runs over.
enum Visits<'e> {
    /// The numbers from the first counter up to this one, or the elements at them.
    Indices(LocalId, Option<Named>),
    Entries(Entries<'e>),
}

/// The entries of a map that a loop visits.
struct Entries<'e> {
    place: Place,
    types: Rc<crate::ir::MapTypes>,
    lent: Vec<usize>,
    /// The name for each value, if the loop gives it one.
    value: Option<&'e (String, Span)>,
}

struct Reservation {
    place: Place,
    writes: bool,
    kind: Loan,
}

/// A loop around the current statement.
struct Around {
    /// How many scopes were open before it. `break` and `continue` leave the others.
    scopes: usize,
    /// What was moved when its first round began.
    entry: BTreeMap<LocalId, Span>,
    /// What was moved at any `break`, without variables of the loop itself.
    broken: BTreeMap<LocalId, Span>,
}

struct FnLower<'a> {
    /// Whether this is a test, where `expect` may be used.
    test: bool,
    scope: &'a Scope<'a>,
    origin: Span,
    name: &'a str,
    sig: &'a Signature,
    strings: &'a mut Vec<Rc<str>>,
    /// The functions of `built_ins.sg` that this module needs, and where first.
    built_ins: &'a mut Vec<BuiltIn>,
    /// Set while lowering one of them.
    built_in: Option<BuiltIn>,
    callees: Vec<Symbol>,
    uses: Vec<Use>,
    /// What `provide` blocks around the current statement give.
    provided: Services,
    locals: Vec<Local>,
    /// Visible variables, innermost block last.
    scopes: Vec<Vec<(String, Named)>>,
    /// Arrays of the loops around this point, and borrows in arguments already
    /// evaluated, including enclosing calls.
    reservations: Vec<Reservation>,
    /// Innermost last.
    loops: Vec<Around>,
    /// Whether the current statement can run, as far as `always_returns` sees it.
    reached: bool,
    /// Locals that take results nobody looks at, one for each type.
    discards: Vec<LocalId>,
    /// Temporary owners created in the current statement.
    temps: Vec<LocalId>,
    /// The array or map that the call being lowered borrows, if it has no name.
    ready: Option<(Place, Ty)>,
    /// What owns the value that the next borrow is a part of, if the source has no name for it.
    owner: Option<String>,
    /// A variable absent here is initialized on every path reaching this point.
    moved: BTreeMap<LocalId, Span>,
}

impl<'a> FnLower<'a> {
    fn new(
        scope: &'a Scope<'a>,
        decl: &'a FnDecl,
        sig: &'a Signature,
        strings: &'a mut Vec<Rc<str>>,
        built_ins: &'a mut Vec<BuiltIn>,
        test: bool,
    ) -> Self {
        Self {
            test,
            scope,
            origin: decl.span,
            name: &decl.name,
            sig,
            strings,
            built_ins,
            built_in: None,
            callees: Vec::new(),
            uses: Vec::new(),
            provided: Services::default(),
            locals: Vec::new(),
            scopes: vec![Vec::new()],
            reservations: Vec::new(),
            loops: Vec::new(),
            reached: true,
            discards: Vec::new(),
            temps: Vec::new(),
            ready: None,
            owner: None,
            moved: BTreeMap::new(),
        }
    }

    fn finish(mut self, decl: &FnDecl) -> LResult<(Function, Vec<Use>)> {
        let sig = self.sig;
        for (name, ty) in &sig.params {
            self.declare(name, ty.clone());
        }
        let mut body = self.block(&decl.body)?;
        self.release_owners(&mut body, None);
        if sig.ret.is_some() && !always_returns(&decl.body) {
            let nothing = matches!(&sig.ret, Some(Ty::Variant(types)) if types.value.is_none());
            let message = format!(
                "`{}` can reach the end of its body without returning a value{}",
                decl.name,
                if nothing {
                    ". Write `return Ok()` when it succeeded"
                } else {
                    ""
                }
            );
            return Err(error(Code::MissingReturn, decl.span, message));
        }
        let function = Function {
            exported: decl.export.is_some(),
            origin: decl.span,
            stands_for_readers: false,
            param_modes: sig.modes.clone(),
            locals: self.locals,
            callees: self.callees,
            ret: sig.ret.clone(),
            needs: Services::default(),
            body,
        };
        let frame = function.frame();
        // Tests run only in the interpreter, which limits the memory of all calls.
        if frame > MAX_FRAME && !self.test {
            let message = format!(
                "`{}` keeps {frame} bytes in variables, and a function at most {MAX_FRAME}",
                decl.name
            );
            return Err(error(Code::TooLarge, decl.span, message));
        }
        Ok((function, self.uses))
    }

    fn release_owners(&self, out: &mut Vec<Stmt>, returned: Option<Operand>) {
        self.release_scopes(0, out, returned);
    }

    /// Releases what the scopes from `first` on own.
    fn release_scopes(&self, first: usize, out: &mut Vec<Stmt>, returned: Option<Operand>) {
        for (_, named) in self.scopes[first..].iter().flatten().rev() {
            let id = named.place.root;
            if named.lent.is_empty()
                && named.ty.needs_drop()
                && returned != Some(Operand::Local(id))
                && !matches!(self.sig.modes.get(id), Some(Mode::Mut | Mode::Read))
            {
                out.push(Stmt::Drop(id));
            }
        }
    }

    fn finish_temps(&mut self, out: &mut Vec<Stmt>, keep: Option<Operand>) {
        for id in self.temps.drain(..).rev() {
            if keep != Some(Operand::Take(id)) && keep != Some(Operand::Local(id)) {
                out.push(Stmt::Drop(id));
            }
        }
    }

    fn block(&mut self, stmts: &[ast::Stmt]) -> LResult<Vec<Stmt>> {
        self.scopes.push(Vec::new());
        self.scoped(stmts)
    }

    fn scoped(&mut self, stmts: &[ast::Stmt]) -> LResult<Vec<Stmt>> {
        let mut out = Vec::new();
        let reached = self.reached;
        for stmt in stmts {
            let first = self.locals.len();
            self.stmt(stmt, &mut out)?;
            self.finish_temps(&mut out, None);
            // A temporary must be dropped or moved before the next statement
            // in this block. Keep loop counters and borrowed projections for
            // the entire statement, including its body. Nested statements
            // have already filled in their own boundaries.
            let end = self.locals.len();
            for local in &mut self.locals[first..] {
                if local.reusable_from == 0 {
                    local.reusable_from = end;
                }
            }
            self.reached &= !always_returns(std::slice::from_ref(stmt));
        }
        self.reached = reached;
        self.leave_scope(&mut out);
        Ok(out)
    }

    fn leave_scope(&mut self, out: &mut Vec<Stmt>) {
        for (_, named) in self.scopes.pop().unwrap().into_iter().rev() {
            let id = named.place.root;
            if !named.lent.is_empty() {
                continue;
            }
            self.moved.remove(&id);
            if named.ty.needs_drop() {
                out.push(Stmt::Drop(id));
            }
        }
    }

    /// `for x in &f()`. A variable that no source can name owns the result until the loop
    /// ends.
    fn visit_result(
        &mut self,
        name: &str,
        span: Span,
        (over, value): (&ast::Over, &Expr),
        body: &[ast::Stmt],
        out: &mut Vec<Stmt>,
    ) -> LResult<()> {
        self.scopes.push(Vec::new());
        let owner = format!("0each{}x{}", span.line, span.col);
        let (result, ty) = self.rvalue(value.projection().0, None, out)?;
        let dst = self.declare(&owner, ty);
        out.push(Stmt::Assign { dst, value: result });
        self.finish_temps(out, None);
        self.owner = Some(owner);
        self.count(name, span, over, body, out)?;
        self.leave_scope(out);
        Ok(())
    }

    fn assign(
        &mut self,
        target: &Expr,
        update: Option<(ast::BinOp, Span)>,
        value: &Expr,
        out: &mut Vec<Stmt>,
    ) -> LResult<()> {
        let ExprKind::Var(name, _) = &target.projection().0.kind else {
            unreachable!("the parser requires a variable")
        };
        let Some(named) = self.lookup(name).cloned() else {
            return Err(unknown_variable(name, target.span));
        };
        self.writable(name, &named, target.span)?;
        let whole = matches!(target.kind, ExprKind::Var(..));
        if !whole || !named.lent.is_empty() {
            let mut selected = self.projection(target, out)?;
            self.unlent(name, &selected.place, &named.lent, target.span)?;
            let insert = selected
                .keys
                .last()
                .is_some_and(|i| i + 1 == selected.place.path.len());
            let what = match &target.kind {
                ExprKind::Field(_, name) => format!("field `{name}`"),
                ExprKind::Var(name, _) => format!("`{name}`"),
                _ if insert => "map value".into(),
                _ => "array element".into(),
            };
            let value = if let Some((op, span)) = update {
                Self::updatable(&selected.ty, op, span)?;
                self.initialized(selected.place.root, target.span)?;
                let (place, ty) = selected.clone().resolve(self, out);
                let old = self.temp(ty.clone());
                out.push(Stmt::Assign {
                    dst: old,
                    value: Rvalue::Field(place),
                });
                let new = self.operand(value, out)?;
                let old = (owned(old, &ty), ty.clone());
                let symbol = format!("{}=", op.symbol());
                let (value, _) = self.combine(op, &symbol, [old, new], [target, value], span)?;
                let dst = self.temp(ty.clone());
                out.push(Stmt::Assign { dst, value });
                owned(dst, &ty)
            } else {
                self.typed_operand(value, selected.ty.clone(), &what, out)?
            };
            self.initialized(selected.place.root, target.span)?;
            if insert {
                selected.keys.pop();
                let Some(Step::Index(key, span)) = selected.place.path.pop() else {
                    unreachable!()
                };
                let (place, _) = selected.resolve(self, out);
                out.push(Stmt::Insert {
                    place,
                    key,
                    value,
                    span,
                });
            } else {
                let (place, _) = selected.resolve(self, out);
                out.push(Stmt::SetField { place, value });
            }
            return Ok(());
        }
        self.unlent(name, &named.place, &[], target.span)?;
        let (dst, ty) = (named.place.root, named.ty);
        let (mut rvalue, value_ty) = match update {
            Some((op, span)) => {
                Self::updatable(&ty, op, span)?;
                let old = self.value_before(target, value.may_write, None, out)?;
                let new = self.operand(value, out)?;
                let symbol = format!("{}=", op.symbol());
                self.combine(op, &symbol, [old, new], [target, value], span)?
            }
            None => self.rvalue(value, Some(&ty), out)?,
        };
        if ty != value_ty {
            let hint = float_hint(&ty, &value_ty, value);
            let message = format!("cannot assign {value_ty} to `{name}`, which is {ty}{hint}");
            return Err(error(Code::TypeMismatch, value.span, message));
        }
        self.moved.remove(&dst);
        if let Rvalue::Call { reassign, .. } = &mut rvalue {
            *reassign = true;
        }
        out.push(Stmt::Assign { dst, value: rvalue });
        Ok(())
    }

    /// Whether `+=` or one of its like can change a value of this type.
    fn updatable(ty: &Ty, op: ast::BinOp, span: Span) -> LResult<()> {
        if matches!(ty, Ty::Int | Ty::Float) || (*ty == Ty::String && op == ast::BinOp::Add) {
            return Ok(());
        }
        let symbol = op.symbol();
        let hint = match ty {
            Ty::Array(_) => ". Add an element with `Array#push`",
            _ => "",
        };
        let kinds = match op {
            ast::BinOp::Add => "an Int, a Float or a String",
            _ => "an Int or a Float",
        };
        let message = format!("`{symbol}=` changes {kinds}, found {ty}{hint}");
        Err(error(Code::TypeMismatch, span, message))
    }

    fn stmt(&mut self, stmt: &ast::Stmt, out: &mut Vec<Stmt>) -> LResult<()> {
        match stmt {
            ast::Stmt::Let {
                name,
                span,
                ty,
                value,
            } => {
                self.unused(name, *span)?;
                let declared_ty = ty
                    .as_ref()
                    .map(|ty| self.scope.types.resolve(ty))
                    .transpose()?;
                let (rvalue, value_ty) = self.rvalue(value, declared_ty.as_ref(), out)?;
                if let Some(declared) = declared_ty
                    && declared != value_ty
                {
                    let hint = float_hint(&declared, &value_ty, value);
                    let message = format!(
                        "`{name}` is declared as {declared}, but its value is {value_ty}{hint}"
                    );
                    return Err(error(Code::TypeMismatch, value.span, message));
                }
                let dst = self.declare(name, value_ty);
                out.push(Stmt::Assign { dst, value: rvalue });
            }
            ast::Stmt::Assign {
                target,
                update,
                value,
            } => self.assign(target, *update, value, out)?,
            ast::Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let cond = self.condition(cond, "if", out)?;
                self.branches(cond, then_body, else_body, out)?;
            }
            ast::Stmt::Match { input, arms } => self.match_cases(input, arms, out)?,
            ast::Stmt::Provide { services, body } => self.provide(services, body, out)?,
            ast::Stmt::While { cond, body } => {
                // The condition is lowered inside the loop so it reruns before
                // every iteration.
                self.enter_loop();
                let mut looped = Vec::new();
                let cond = self.condition(cond, "while", &mut looped)?;
                let exit = self.moved.clone();
                looped.push(Stmt::If {
                    cond,
                    then_body: Vec::new(),
                    else_body: vec![Stmt::Break],
                });
                looped.extend(self.block(body)?);
                // A loop may stop at the very first condition.
                self.leave_loop(exit, body)?;
                out.push(Stmt::Loop(looped));
            }
            ast::Stmt::For {
                name,
                span,
                over,
                body,
            } => match over {
                ast::Over::Each(Arg { value, mode, .. }, _)
                    if !matches!(value.projection().0.kind, ExprKind::Var(..)) =>
                {
                    if *mode == Mode::Mut {
                        let message = "nobody could see changes to this array after the loop. Loop over it with `&`, or give it a name first";
                        return Err(error(Code::InvalidBorrow, value.span, message));
                    }
                    self.visit_result(name, *span, (over, value), body, out)?;
                }
                _ => self.count(name, *span, over, body, out)?,
            },
            ast::Stmt::Jump(jump) => self.jump(*jump, out)?,
            ast::Stmt::Return { span, value } => self.give_back(*span, value.as_ref(), out)?,
            ast::Stmt::Expr(expr) => match &expr.kind {
                ExprKind::Call { callee, args }
                    if !self.scope.types.constructor(callee)
                        && !(callee.qualifier.is_none() && callee.name == "Map") =>
                {
                    self.call_stmt(callee, args, expr.span, out)?
                }
                ExprKind::Try(inner, instead) => {
                    if let Some((_, ty)) =
                        self.propagate(inner, instead.as_deref(), expr.span, None, out)?
                    {
                        Self::discardable(&ty, expr.span)?;
                    }
                }
                // The parser lets only calls and `try` through, so this constructs a value.
                _ => {
                    self.operand(expr, out)?;
                    return Err(error(Code::UnusedValue, expr.span, crate::diag::ALONE));
                }
            },
        }
        Ok(())
    }

    /// Leaves the function with this value.
    fn give_back(&mut self, span: Span, value: Option<&Expr>, out: &mut Vec<Stmt>) -> LResult<()> {
        let name = self.name;
        let value = match (value, &self.sig.ret) {
            (None, None) => None,
            (Some(value), Some(ret)) => {
                let first_temp = self.locals.len();
                let (operand, ty) = self.value_before(value, false, Some(ret), out)?;
                if ty != *ret {
                    let message = format!("`{name}` returns {}, but this value is {}", ret, ty);
                    return Err(error(Code::TypeMismatch, value.span, message));
                }
                if let Some(Stmt::Assign {
                    dst,
                    value: Rvalue::Variant { tag, .. },
                }) = out.last()
                    && *dst >= first_temp
                    && operand == owned(*dst, &ty)
                    && ty.split_return()
                {
                    self.locals[*dst].return_failed = Some(*tag == 1);
                }
                Some(operand)
            }
            (Some(value), None) => {
                let message = format!("`{name}` returns no value, but this `return` has one");
                return Err(error(Code::ReturnValue, value.span, message));
            }
            (None, Some(ret)) => {
                let message = format!("`{name}` returns {}, so `return` needs a value", ret);
                return Err(error(Code::ReturnValue, span, message));
            }
        };
        self.finish_temps(out, value);
        // A returned local hands its reference to the caller.
        self.release_owners(out, value);
        out.push(Stmt::Return(value));
        Ok(())
    }

    /// Both if and match join only the paths that can continue.
    fn branches(
        &mut self,
        cond: Operand,
        yes: &[ast::Stmt],
        no: &[ast::Stmt],
        out: &mut Vec<Stmt>,
    ) -> LResult<()> {
        let entry = self.moved.clone();
        let then_body = self.block(yes)?;
        let after_yes = std::mem::replace(&mut self.moved, entry);
        let else_body = self.block(no)?;
        if always_returns(no) {
            self.moved.clear();
        }
        if !always_returns(yes) {
            self.moved.extend(after_yes);
        }
        out.push(Stmt::If {
            cond,
            then_body,
            else_body,
        });
        Ok(())
    }

    /// `provide` in a test. Every value is evaluated before the block.
    fn provide(
        &mut self,
        services: &[((String, Span), Arg)],
        body: &[ast::Stmt],
        out: &mut Vec<Stmt>,
    ) -> LResult<()> {
        let mut given = Services::default();
        let at = Offset::between(self.origin, services[0].0.1);
        let (mut text, mut files, mut written, mut calls) = (None, None, None, None);
        // One variable can stand for a folder that is read and written.
        let named = |service: &str| {
            let (_, arg) = services.iter().find(|((name, _), _)| name == service)?;
            match &arg.value.kind {
                ExprKind::Var(name, _) => Some(name),
                _ => None,
            }
        };
        let shared = named("FileRead").is_some() && named("FileRead") == named("FileWrite");
        let lent = self.reservations.len();
        // Where the loan of the first of both stands.
        let mut first = None;
        for (at, (service, arg)) in services.iter().enumerate() {
            let found = service_named(service, false)?;
            if !self.test {
                let message =
                    "only a test can provide a service. A program gets it from whoever starts it";
                return Err(error(Code::ProvideOutsideTest, service.1, message));
            }
            if given.has(found) {
                let message = format!("`{}` is provided twice", service.0);
                return Err(error(Code::DuplicateName, service.1, message));
            }
            given = given.with(found);
            if found == Services::INPUT {
                Self::check_mode(arg, Mode::Value, "Input")?;
                // What comes later may change the variable that this reads.
                let later = at + 1 < services.len();
                let (input, ty) = self.value_before(&arg.value, later, None, out)?;
                if ty != Ty::String {
                    let message = format!("the input is a String, found {ty}");
                    return Err(error(Code::TypeMismatch, arg.value.span, message));
                }
                text = Some(input);
                continue;
            }
            let writes = found == Services::FILE_WRITE;
            let mode = if writes { Mode::Mut } else { Mode::Read };
            Self::check_mode(arg, mode, &service.0)?;
            let file = found != Services::PROGRAMS;
            if let Some(at) = first.take_if(|_| shared && file) {
                // Both are one loan, so the first doesn't stand in the way of the second.
                self.reservations.remove(at);
            }
            let (place, ty, _) = self.borrow_place(arg, lent, out)?;
            if found == Services::PROGRAMS {
                if !ty.lists_calls() {
                    let message = format!("programs are an Array<process::Call>, found {ty}");
                    return Err(error(Code::TypeMismatch, arg.value.span, message));
                }
                self.reservations.push(Reservation {
                    place: place.clone(),
                    writes: false,
                    kind: Loan::Provide,
                });
                calls = Some(place);
                continue;
            }
            if !ty.maps_text() {
                let message = format!("files are a Map<String, String>, found {ty}");
                return Err(error(Code::TypeMismatch, arg.value.span, message));
            }
            first = Some(self.reservations.len());
            self.reservations.push(Reservation {
                place: place.clone(),
                writes: writes || shared,
                kind: Loan::Provide,
            });
            if writes {
                written = Some(place);
            } else {
                files = Some(place);
            }
        }
        let before = self.provided;
        self.provided = before.with(given);
        let body = self.block(body)?;
        self.provided = before;
        self.reservations.truncate(lent);
        out.push(Stmt::Provide {
            text,
            files,
            written,
            calls,
            body,
            span: at,
        });
        Ok(())
    }

    /// Lowers what a library module calls to use a service.
    fn reach(
        &mut self,
        services: Services,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        self.uses.push(Use {
            callback: None,
            name: callee.name.clone(),
            local: None,
            services,
            provided: self.provided,
            span,
        });
        let at = Offset::between(self.origin, span);
        let result = |error| {
            let value = Some(Ty::String);
            Ty::Variant(Rc::new(Variants { value, error }))
        };
        if services == Services::INPUT {
            let all = callee.name == "readAll";
            return Ok((Rvalue::ReadInput { all, span: at }, result(None)));
        }
        if services == Services::PROGRAMS {
            if callee.name != "run" {
                self.arguments(callee, &[], &[], args, span, out)?;
                let errors = callee.name == "errors";
                return Ok((Rvalue::ProgramText { errors, span: at }, Ty::String));
            }
            let list = Ty::Array(Ty::String.into());
            let params = [("name".into(), Ty::String), ("args".into(), list)];
            let args =
                self.arguments(callee, &params, &[Mode::Value, Mode::Read], args, span, out)?;
            let [Argument::Value(name), Argument::Borrow { place, .. }] = &args[..] else {
                unreachable!("checked arguments")
            };
            let run = Rvalue::RunProgram {
                name: *name,
                args: place.clone(),
                span: at,
            };
            let status = Variants::result(Some(Ty::Int), Ty::Int);
            return Ok((run, Ty::Variant(status.into())));
        }
        let params = ["name", "text"].map(|name| (name.to_string(), Ty::String));
        let count = if services == Services::FILE_READ {
            1
        } else {
            2
        };
        let modes = [Mode::Value; 2];
        let args = self.arguments(callee, &params[..count], &modes[..count], args, span, out)?;
        if services == Services::FILE_READ {
            return Ok((Rvalue::ReadFile(args[0].value(), at), result(Some(Ty::Int))));
        }
        let write = Rvalue::WriteFile {
            name: args[0].value(),
            text: args[1].value(),
            overwrite: callee.name == "overwrite",
            span: at,
        };
        let nothing = Variants::result(None, Ty::Int);
        Ok((write, Ty::Variant(nothing.into())))
    }

    fn match_cases(&mut self, input: &Arg, arms: &[ast::Arm], out: &mut Vec<Stmt>) -> LResult<()> {
        let span = input.value.span;
        let (source, ty, mode, lent) = if input.mode == Mode::Read {
            let (place, ty, mut lent) = self.borrow_place(input, self.reservations.len(), out)?;
            self.finish_temps(out, None);
            lent.push(self.reservations.len());
            self.reservations.push(Reservation {
                place: place.clone(),
                writes: false,
                kind: Loan::Match,
            });
            (place, ty, MatchMode::Borrow, lent)
        } else if matches!(input.value.projection().0.kind, ExprKind::Var(..)) {
            // Read the tag in place. Only the binding has to survive a write in the arm.
            let (value, ty) = self.read_place(&input.value, out)?;
            let place = match value {
                Rvalue::Use(Operand::Local(id)) => whole(id),
                Rvalue::Field(place) => place,
                _ => unreachable!("a variable and its selectors name a place"),
            };
            self.finish_temps(out, None);
            (place, ty, MatchMode::Copy, Vec::new())
        } else {
            let (op, ty) = self.operand(&input.value, out)?;
            let (Operand::Local(id) | Operand::Take(id)) = op else {
                return Err(error(
                    Code::TypeMismatch,
                    span,
                    format!("cannot match {ty}"),
                ));
            };
            self.finish_temps(out, Some(op));
            (whole(id), ty, MatchMode::Take, Vec::new())
        };
        let tags = match_tags(&ty, arms, span)?;
        let entry = self.moved.clone();
        let mut after = BTreeMap::new();
        let mut lowered = Vec::new();
        for (arm, tag) in arms.iter().zip(tags) {
            self.moved.clone_from(&entry);
            self.scopes.push(Vec::new());
            let mut binding = None;
            if let Some((name, at)) = &arm.binding {
                // The scope still owns what `_` discards, under a name no program can write.
                let name = if name == "_" {
                    ""
                } else {
                    self.unused(name, *at)?;
                    name
                };
                let index = tag.unwrap();
                let payload = ty.case(index).1.unwrap().clone();
                if mode == MatchMode::Borrow {
                    let mut place = source.clone();
                    place.path.push(Step::Payload(index));
                    let named = Named {
                        place,
                        ty: payload,
                        writes: false,
                        lent: lent.clone(),
                    };
                    self.scopes.last_mut().unwrap().push((name.into(), named));
                } else {
                    binding = Some(self.declare(name, payload));
                }
            }
            let body = self.scoped(&arm.body)?;
            if !always_returns(&arm.body) {
                after.append(&mut self.moved);
            }
            lowered.push(crate::ir::MatchArm { tag, binding, body });
        }
        if mode == MatchMode::Borrow {
            self.reservations.pop();
        }
        self.moved = after;
        out.push(Stmt::Match {
            source,
            mode,
            arms: lowered,
        });
        Ok(())
    }

    fn variant_type(name: &str, span: Span, expected: Option<&Ty>) -> LResult<Rc<Variants>> {
        let optional = matches!(name, "Some" | "None");
        if let Some(Ty::Variant(types)) = expected
            && types.error.is_none() == optional
        {
            return Ok(types.clone());
        }
        if let Some(ty) = expected {
            let kind = if optional { "an Option" } else { "a Result" };
            return Err(error(
                Code::TypeMismatch,
                span,
                format!("expected {ty}, but `{name}` constructs {kind}"),
            ));
        }
        let example = match name {
            "None" => "let x: Option<Int> = None",
            "Some" => "let x: Option<Int> = Some(3)",
            "Err" => "let r: Result<Int, String> = Err(\"missing\")",
            _ => "let r: Result<Int, String> = Ok(3)",
        };
        Err(error(
            Code::TypeMismatch,
            span,
            format!("give `{name}` a type, as in `{example}`"),
        ))
    }

    fn variant_operand(
        &mut self,
        expr: &Expr,
        keyword: &str,
        expected: Option<&Ty>,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Operand, Rc<Variants>)> {
        let through = match (&expr.kind, expected) {
            (ExprKind::Call { callee, .. }, Some(ty)) => self
                .decode_error(callee)
                .map(|err| Ty::Variant(Variants::result(Some(ty.clone()), err).into())),
            _ => None,
        };
        let (operand, ty) = self.value_before(expr, false, through.as_ref(), out)?;
        let Ty::Variant(types) = ty else {
            return Err(error(
                Code::TypeMismatch,
                expr.span,
                format!("`{keyword}` expects a Result or Option, found {ty}"),
            ));
        };
        Ok((operand, types))
    }

    /// Gives the value of the success, or `None` for `Nothing`.
    fn propagate(
        &mut self,
        expr: &Expr,
        instead: Option<&ast::Instead>,
        span: Span,
        expected: Option<&Ty>,
        out: &mut Vec<Stmt>,
    ) -> LResult<Option<(Operand, Ty)>> {
        let (value, types) = self.variant_operand(expr, "try", expected, out)?;
        let tag = self.temp(Ty::Bool);
        let ok = types.value.clone().map(|ty| (self.temp(ty.clone()), ty));
        let err = types
            .error
            .as_ref()
            .map(|ty| (self.push_local("error", ty.clone()), ty));
        out.push(Stmt::Unpack {
            value,
            tag,
            payloads: [ok.as_ref().map(|(id, _)| *id), err.map(|(id, _)| id)],
        });

        let failure = self.try_failure(instead, &types, err, span)?;
        out.push(Stmt::If {
            cond: Operand::Local(tag),
            then_body: vec![],
            else_body: failure,
        });
        Ok(ok.map(|(id, ty)| (owned(id, &ty), ty)))
    }

    /// Only the failure path runs these statements. The success path keeps its temporaries.
    fn try_failure(
        &mut self,
        instead: Option<&ast::Instead>,
        types: &Variants,
        err: Option<(LocalId, &Ty)>,
        span: Span,
    ) -> LResult<Vec<Stmt>> {
        if let Some(ast::Instead::Jump(jump)) = instead {
            let mut out = Vec::new();
            if let Some((id, ty)) = err
                && ty.needs_drop()
            {
                out.push(Stmt::Drop(id));
            }
            self.jump(*jump, &mut out)?;
            return Ok(out);
        }
        if let Some(ast::Instead::Return { reason, value }) = instead {
            let err = err.map(|(id, _)| id);
            return self.give_instead(reason.as_ref(), value.as_ref(), err, span);
        }
        if self.test {
            if instead.is_some() {
                let message = "a test returns nothing. Leave `else` out, and the test fails here and shows the error";
                return Err(error(Code::TypeMismatch, span, message));
            }
            let error = err.map(|(id, _)| id);
            let span = Offset::between(self.origin, span);
            return Ok(vec![Stmt::Fail { error, span }]);
        }
        let Some(Ty::Variant(ret)) = &self.sig.ret else {
            return Err(error(
                Code::TypeMismatch,
                span,
                "`try` needs a function returning Result or Option. Handle both outcomes with `match` here",
            ));
        };
        if let Some(ast::Instead::Fail { reason, value }) = instead {
            let err = err.map(|(id, _)| id);
            return self.give_instead(reason.as_ref(), Some(value), err, span);
        }
        if types.error != ret.error {
            let message = match (&types.error, &ret.error) {
                (Some(got), Some(want)) => format!(
                    "`try` would return an error of type {got}, but `{}` expects {want}. Say what to return instead, as in `try f() else e => Err(...)`", self.name
                ),
                (None, Some(_)) => "`try` cannot return None from a Result function. Say what to return instead, as in `try f() else Err(...)`".into(),
                (Some(_), None) => "`try` cannot return Err from an Option function. Say what to return instead, as in `try f() else None`".into(),
                _ => unreachable!(),
            };
            return Err(error(Code::TypeMismatch, span, message));
        }
        let ty = Ty::Variant(ret.clone());
        let dst = self.push_local("failure", ty.clone());
        self.locals[dst].return_failed = ty.split_return().then_some(true);
        let mut failure = vec![Stmt::Assign {
            dst,
            value: Rvalue::Variant {
                ty: ty.clone(),
                tag: 1,
                value: err.map(|(id, ty)| owned(id, ty)),
            },
        }];
        if let Some((id, ty)) = err
            && ty.needs_drop()
        {
            failure.push(Stmt::Drop(id));
        }
        for &id in self.temps.iter().rev() {
            failure.push(Stmt::Drop(id));
        }
        self.release_owners(&mut failure, None);
        failure.push(Stmt::Return(Some(owned(dst, &ty))));
        Ok(failure)
    }

    /// Evaluate the replacement error only on failure. Moves here don't affect success.
    #[inline(never)]
    fn give_instead(
        &mut self,
        reason: Option<&(String, Span)>,
        value: Option<&Expr>,
        err: Option<LocalId>,
        span: Span,
    ) -> LResult<Vec<Stmt>> {
        let mut out = Vec::new();
        let moved = self.moved.clone();
        // They stay in view, so a `try` in here releases them as well if it fails.
        let waiting = self.temps.clone();
        self.scopes.push(Vec::new());
        if let Some((name, span)) = reason {
            let Some(id) = err else {
                let message = "`None` has no reason to name. Leave the name out";
                return Err(error(Code::TypeMismatch, *span, message));
            };
            self.unused(name, *span)?;
            self.bind(name, id);
        } else if let Some(id) = err
            && self.locals[id].ty.needs_drop()
        {
            out.push(Stmt::Drop(id));
        }
        self.give_back(span, value, &mut out)?;
        self.scopes.pop();
        self.temps = waiting;
        self.moved = moved;
        Ok(out)
    }

    fn discardable(ty: &Ty, span: Span) -> LResult<()> {
        if matches!(ty, Ty::Variant(types) if types.error.is_some()) {
            return Err(error(
                Code::UnhandledResult,
                span,
                format!(
                    "this {ty} can fail. Use `try` to pass the error on or `match` to handle it"
                ),
            ));
        }
        Ok(())
    }

    /// A loop over a range, an array or a map. Loops nest through here, so what only prepares
    /// one stands in other functions and is off the stack when the body is lowered.
    fn count(
        &mut self,
        name: &str,
        span: Span,
        over: &ast::Over,
        body: &[ast::Stmt],
        out: &mut Vec<Stmt>,
    ) -> LResult<()> {
        self.unused(name, span)?;
        let next = self.temp(Ty::Int);
        let visits = self.visits(over, next, span, out)?;
        self.finish_temps(out, None);

        let entry = self.moved.clone();
        self.enter_loop();
        let mut looped = match visits {
            Visits::Entries(entries) => self.next_entry(name, entries, next, span)?,
            Visits::Indices(end, elements) => self.next_index(name, end, elements, next, span),
        };
        looped.extend(self.scoped(body)?);
        if matches!(over, ast::Over::Each(..)) {
            self.reservations.pop();
        }
        // There may be nothing to run over.
        self.leave_loop(entry, body)?;
        out.push(Stmt::Loop(looped));
        Ok(())
    }

    /// Evaluates what a loop runs over, and puts where it starts in `next`.
    fn visits<'e>(
        &mut self,
        over: &'e ast::Over,
        next: LocalId,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<Visits<'e>> {
        let (collection, second) = match over {
            ast::Over::Range(from, to) => {
                let end = self.temp(Ty::Int);
                for (dst, bound) in [(next, from), (end, to)] {
                    let bound = self.typed_operand(bound, Ty::Int, "a range", out)?;
                    let value = Rvalue::Use(bound);
                    out.push(Stmt::Assign { dst, value });
                }
                return Ok(Visits::Indices(end, None));
            }
            ast::Over::Each(collection, second) => (collection, second),
        };
        let writes = collection.mode == Mode::Mut;
        let start = self.reservations.len();
        let (mut place, ty, mut lent) = self.borrow_place(collection, start, out)?;
        if collection.mode == Mode::Value
            && let ExprKind::Var(name, _) = &collection.value.kind
            && matches!(ty, Ty::Array(_) | Ty::Map(_))
            && !self.borrowed_name(name)
        {
            let message = format!("write `&{name}` to read this collection in a loop");
            return Err(error(Code::InvalidBorrow, collection.value.span, message));
        }
        lent.push(start);
        // Every use of the element names the same one, also in `rows[0]`.
        for step in &mut place.path {
            if let Step::Index(at @ Operand::Int(_), _) = step {
                let (dst, value) = (self.temp(Ty::Int), Rvalue::Use(*at));
                out.push(Stmt::Assign { dst, value });
                *at = Operand::Local(dst);
            }
        }
        if let Ty::Map(types) = ty {
            if writes {
                return Err(error(
                    Code::ReadOnly,
                    collection.value.span,
                    "loop over a map with `&` to read its entries",
                ));
            }
            out.push(Stmt::Assign {
                dst: next,
                value: Rvalue::Map {
                    place: place.clone(),
                    op: MapOp::First,
                    span: Offset::between(self.origin, span),
                },
            });
            return Ok(Visits::Entries(Entries {
                place,
                types,
                lent,
                value: second.as_ref(),
            }));
        }
        if let Some((_, span)) = second {
            let message = format!("two names need a map, found {ty}");
            return Err(error(Code::TypeMismatch, *span, message));
        }
        let Ty::Array(item) = ty else {
            let message = format!("a loop needs an array, a map or a range, found {ty}");
            return Err(error(Code::TypeMismatch, collection.value.span, message));
        };
        let end = self.temp(Ty::Int);
        out.push(Stmt::Assign {
            dst: next,
            value: Rvalue::Use(Operand::Int(0)),
        });
        out.push(Stmt::Assign {
            dst: end,
            value: Rvalue::Len(place.clone()),
        });
        let ty = (*item).clone();
        let elements = Named {
            place,
            ty,
            writes,
            lent,
        };
        Ok(Visits::Indices(end, Some(elements)))
    }

    /// Opens the scope of a loop over a map: stop at the end, else give the entry its names
    /// and go to the next one. Maps follow insertion order.
    fn next_entry(
        &mut self,
        name: &str,
        entries: Entries,
        next: LocalId,
        span: Span,
    ) -> LResult<Vec<Stmt>> {
        let Entries {
            place,
            types,
            lent,
            value,
        } = entries;
        let at = Offset::between(self.origin, span);
        self.reservations.push(Reservation {
            place: place.clone(),
            writes: false,
            kind: Loan::MapLoop,
        });
        let key = self.push_local(name, types.key.clone());
        self.scopes.push(vec![(
            name.to_owned(),
            Named {
                place: whole(key),
                ty: types.key.clone(),
                writes: false,
                lent: Vec::new(),
            },
        )]);
        let slot = Operand::Local(next);
        let mut looped = self.stop_unless(BinOp::Ne, next, Operand::Int(-1), at);
        let lookup = |op| Rvalue::Map {
            place: place.clone(),
            op,
            span: at,
        };
        looped.push(Stmt::Assign {
            dst: key,
            value: lookup(MapOp::Key(slot)),
        });
        if let Some((value, span)) = value {
            self.unused(value, *span)?;
            // Keep this slot for reads in the body. Advancing before the
            // body makes `continue` work without another lookup.
            let current = self.temp(Ty::Int);
            looped.push(Stmt::Assign {
                dst: current,
                value: Rvalue::Use(slot),
            });
            let mut entry = place.clone();
            entry.path.push(Step::Index(Operand::Local(current), at));
            let named = Named {
                place: entry,
                ty: types.value.clone(),
                writes: false,
                lent,
            };
            self.scopes.last_mut().unwrap().push((value.clone(), named));
        }
        looped.push(Stmt::Assign {
            dst: next,
            value: lookup(MapOp::Next(slot)),
        });
        Ok(looped)
    }

    /// Opens the scope of a loop over numbers below `end`, or over the elements there. The
    /// body sees its own counter, so it can't change how often the loop runs.
    fn next_index(
        &mut self,
        name: &str,
        end: LocalId,
        elements: Option<Named>,
        next: LocalId,
        span: Span,
    ) -> Vec<Stmt> {
        let at = Offset::between(self.origin, span);
        let mut looped = self.stop_unless(BinOp::Lt, next, Operand::Local(end), at);
        self.scopes.push(Vec::new());
        let own = if let Some(mut named) = elements {
            let own = self.temp(Ty::Int);
            self.reservations.push(Reservation {
                place: named.place.clone(),
                writes: named.writes,
                kind: Loan::ArrayLoop,
            });
            let step = Step::Index(Operand::Local(own), at);
            named.place.path.push(step);
            self.scopes.last_mut().unwrap().push((name.into(), named));
            own
        } else {
            self.declare(name, Ty::Int)
        };
        looped.push(Stmt::Assign {
            dst: own,
            value: Rvalue::Use(Operand::Local(next)),
        });
        // Never overflows, because `next` is still below `end`.
        looped.push(Stmt::Assign {
            dst: next,
            value: Rvalue::Binary {
                op: BinOp::Add,
                lhs: Operand::Local(next),
                rhs: Operand::Int(1),
                span: at,
            },
        });
        looped
    }

    fn stop_unless(&mut self, op: BinOp, next: LocalId, rhs: Operand, span: Offset) -> Vec<Stmt> {
        let cond = self.temp(Ty::Bool);
        let lhs = Operand::Local(next);
        vec![
            Stmt::Assign {
                dst: cond,
                value: Rvalue::Binary { op, lhs, rhs, span },
            },
            Stmt::If {
                cond: Operand::Local(cond),
                then_body: Vec::new(),
                else_body: vec![Stmt::Break],
            },
        ]
    }

    /// No variable hides another.
    fn unused(&self, name: &str, span: Span) -> LResult<()> {
        if self.lookup(name).is_some() {
            let message = format!("a variable named `{name}` is already visible here");
            return Err(error(Code::DuplicateName, span, message));
        }
        Ok(())
    }

    /// Jump from a statement or from partway through an expression. The success
    /// path of a `try` still needs the temporaries, so leave their list intact.
    fn jump(&mut self, jump: ast::Jump, out: &mut Vec<Stmt>) -> LResult<()> {
        let Some(around) = self.loops.last() else {
            let (word, span) = match jump {
                ast::Jump::Break(span) => ("break", span),
                ast::Jump::Continue(span) => ("continue", span),
            };
            let message = format!("`{word}` only works inside a loop");
            return Err(error(Code::UnexpectedToken, span, message));
        };
        let scopes = around.scopes;
        for &id in self.temps.iter().rev() {
            out.push(Stmt::Drop(id));
        }
        self.release_scopes(scopes, out, None);
        // After an earlier exit in the same block, nothing gets here.
        let moved = self.reached.then(|| self.moved_before(scopes));
        match jump {
            ast::Jump::Break(_) => {
                let broken = &mut self.loops.last_mut().unwrap().broken;
                broken.extend(moved.into_iter().flatten());
                out.push(Stmt::Break);
            }
            ast::Jump::Continue(_) => {
                if let Some(moved) = moved {
                    self.ready_again(&moved)?;
                }
                out.push(Stmt::Continue);
            }
        }
        Ok(())
    }

    fn enter_loop(&mut self) {
        self.loops.push(Around {
            scopes: self.scopes.len(),
            entry: self.moved.clone(),
            broken: BTreeMap::new(),
        });
    }

    /// `done` is what was moved when the loop ends by itself.
    fn leave_loop(&mut self, done: BTreeMap<LocalId, Span>, body: &[ast::Stmt]) -> LResult<()> {
        if !always_returns(body) {
            self.ready_again(&self.moved)?;
        }
        self.moved = done;
        self.moved.extend(self.loops.pop().unwrap().broken);
        Ok(())
    }

    /// What was moved, without the variables of the scopes from `first` on.
    fn moved_before(&self, first: usize) -> BTreeMap<LocalId, Span> {
        let mut moved = self.moved.clone();
        for (_, named) in self.scopes[first..].iter().flatten() {
            if named.lent.is_empty() {
                moved.remove(&named.place.root);
            }
        }
        moved
    }

    /// What had a value before the innermost loop needs one again for its next round.
    fn ready_again(&self, moved: &BTreeMap<LocalId, Span>) -> LResult<()> {
        let entry = &self.loops.last().unwrap().entry;
        if let Some((&id, &at)) = moved.iter().find(|(id, _)| !entry.contains_key(id)) {
            let name = &self.locals[id].name;
            let message = format!("assign a new value to `{name}` before the next iteration");
            return Err(error(Code::MovedValue, at, message));
        }
        Ok(())
    }

    fn condition(&mut self, cond: &Expr, keyword: &str, out: &mut Vec<Stmt>) -> LResult<Operand> {
        let (operand, ty) = self.operand(cond, out)?;
        self.finish_temps(out, None);
        if ty != Ty::Bool {
            let message = format!("`{keyword}` condition must be Bool, found {}", ty);
            return Err(error(Code::TypeMismatch, cond.span, message));
        }
        Ok(operand)
    }

    /// A call whose result is discarded, including `print`.
    fn call_stmt(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<()> {
        if self.scope.jobs && self.starts_job(callee) {
            return self.start_job(callee, args, span, out);
        }
        if self.decode_error(callee).is_some() {
            return Err(error(Code::TypeMismatch, span, crate::diag::JSON_TARGET));
        }
        if is_string_call(callee) || is_map_call(callee) {
            if is_map_call(callee) && matches!(Map::lookup(&callee.name), Some(Map::SortBy)) {
                return self.sort_map(callee, args, span, out);
            }
            let (value, ty) = if is_map_call(callee) {
                self.map_call(callee, args, span, out)?
            } else {
                self.string_call(callee, args, span, out)?
            };
            Self::discardable(&ty, span)?;
            out.push(Stmt::Assign {
                dst: self.discard(ty),
                value,
            });
            return Ok(());
        }
        if is_array_call(callee) {
            if let Some((value, ty)) = self.array_call(callee, args, span, out)? {
                Self::discardable(&ty, span)?;
                let dst = self.discard(ty);
                out.push(Stmt::Assign { dst, value });
            }
            return Ok(());
        }
        if is_print(callee) {
            self.effect(callee);
            let values = self.print_arguments(args, span, out)?;
            out.push(Stmt::Print {
                values,
                error: callee.name == "printError",
            });
            return Ok(());
        }
        if is_expect(callee) {
            return self.expect(args, span, out);
        }
        if callee.qualifier.is_none() && callee.name == "replace" {
            let (_, ty) = self.replace(callee, args, span, out)?;
            return Self::discardable(&ty, span);
        }
        let (target, sig) = self.function(callee)?;
        let args = self.arguments(callee, &sig.params, &sig.modes, args, span, out)?;
        if let Some(ty) = &sig.ret {
            Self::discardable(ty, span)?;
        }
        let span = Offset::between(self.origin, span);
        // A discarded owner still needs a drop, and a large return value
        // still counts toward the native frame size.
        let ignored = sig
            .ret
            .clone()
            .filter(|ty| !matches!(ty, Ty::Int | Ty::Bool));
        out.push(match ignored {
            Some(ty) => Stmt::Assign {
                dst: self.discard(ty),
                value: Rvalue::Call {
                    callee: target,
                    args,
                    span,
                    reassign: false,
                },
            },
            None => Stmt::Call {
                callee: target,
                args,
                span,
            },
        });
        Ok(())
    }

    /// Infer the signature from the slot without evaluating the arguments out of order.
    fn replace(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let slot = args.iter().enumerate().find(|(i, a)| match &a.name {
            Some((name, _)) => name == "slot",
            None => *i == 0,
        });
        let Some((_, slot)) = slot else {
            return Err(error(
                Code::MissingArgument,
                span,
                "missing argument `slot` in call to `replace`",
            ));
        };
        Self::check_mode(slot, Mode::Mut, "slot")?;
        let ty = self.borrowed_type(&slot.value)?;
        let params = [("slot".into(), ty.clone()), ("next".into(), ty.clone())];
        let mut args =
            self.arguments(callee, &params, &[Mode::Mut, Mode::Value], args, span, out)?;
        let next = args.pop().unwrap().value();
        let Some(Argument::Borrow { place, .. }) = args.pop() else {
            unreachable!()
        };
        let dst = self.temp(ty.clone());
        out.push(Stmt::Replace { dst, place, next });
        Ok((Rvalue::Use(owned(dst, &ty)), ty))
    }

    /// Nothing reads these, so calls with the same type of result share one.
    fn discard(&mut self, ty: Ty) -> LocalId {
        let known = self.discards.iter().find(|id| self.locals[**id].ty == ty);
        if let Some(id) = known {
            if ty.needs_drop() {
                self.temps.push(*id);
            }
            return *id;
        }
        let id = self.temp(ty);
        // The same discard slot can be written again by a later statement.
        self.locals[id].reusable_from = LocalId::MAX;
        self.discards.push(id);
        id
    }

    /// `expect(actual, expected)`. Both are evaluated once, and a struct is then
    /// compared field by field.
    fn expect(&mut self, args: &[Arg], span: Span, out: &mut Vec<Stmt>) -> LResult<()> {
        if !self.test {
            let message = "`expect` works only inside a `test`";
            return Err(error(Code::MisplacedExpect, span, message));
        }
        let mut values = [None, None];
        for (position, arg) in args.iter().enumerate() {
            let slot = match &arg.name {
                None => position,
                Some((name, _)) if name == "actual" => 0,
                Some((name, _)) if name == "expected" => 1,
                Some((name, at)) => {
                    let message = format!("`expect` has no parameter named `{name}`");
                    return Err(error(Code::UnknownArgument, *at, message));
                }
            };
            let Some(value) = values.get_mut(slot) else {
                let message = "`expect` takes the actual value and the expected one";
                return Err(error(Code::TooManyArguments, arg.value.span, message));
            };
            Self::check_mode(arg, Mode::Value, ["actual", "expected"][slot])?;
            if value.replace(&arg.value).is_some() {
                let message = "`expect` has two values for one parameter";
                return Err(error(Code::DuplicateArgument, arg.value.span, message));
            }
        }
        let [Some(actual), Some(expected)] = values else {
            let message = "`expect` needs the actual value and the expected one";
            return Err(error(Code::MissingArgument, span, message));
        };
        if !self.written_out(expected) {
            let message = "write the expected value out, as in `expect(half(7), 3)`";
            return Err(error(Code::ComputedExpectation, expected.span, message));
        }
        if self.written_out(actual) {
            let message = "both values are written out, so this checks no code";
            return Err(error(Code::UselessTest, span, message));
        }
        // Read a named owner in place. Even a move-only field can be checked.
        let (actual, ty, path) = match &actual.kind {
            ExprKind::Var(..) | ExprKind::Field(..) | ExprKind::Index(..) => {
                let (place, ty) = self.projection(actual, out)?.resolve(self, out);
                (Operand::Local(place.root), ty, place.path)
            }
            _ => {
                let (value, ty) = self.operand(actual, out)?;
                (value, ty, Vec::new())
            }
        };
        let (wanted, wanted_ty) = self.value_before(expected, false, Some(&ty), out)?;
        if ty != wanted_ty {
            let message = format!("the actual value is {ty}, but this is {wanted_ty}");
            return Err(error(Code::TypeMismatch, expected.span, message));
        }
        self.compare(
            &ty,
            [actual, wanted],
            &mut [path, Vec::new()],
            "",
            span,
            out,
        );
        Ok(())
    }

    fn compare(
        &mut self,
        ty: &Ty,
        values: [Operand; 2],
        paths: &mut [Vec<Step>; 2],
        field: &str,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let host = match ty {
            Ty::Map(_) => unreachable!("a map has no written-out expected value"),
            Ty::Int => 0,
            Ty::Bool => 1,
            Ty::String => 2,
            Ty::Float => 4,
            Ty::Named(def) if def.members.cases().is_empty() => {
                for (index, (name, ty)) in def.members.fields().iter().enumerate() {
                    let name = if field.is_empty() {
                        name.clone()
                    } else {
                        format!("{field}.{name}")
                    };
                    for path in &mut *paths {
                        path.push(Step::Field(index));
                    }
                    self.compare(ty, values, paths, &name, span, out);
                    for path in &mut *paths {
                        path.pop();
                    }
                }
                return;
            }
            Ty::Variant(_) | Ty::Array(_) | Ty::Named(_) => {
                let values = [0, 1].map(|i| {
                    let (Operand::Local(root) | Operand::Take(root)) = values[i] else {
                        unreachable!("aggregate values are locals")
                    };
                    Place {
                        root,
                        path: paths[i].clone(),
                    }
                });
                out.push(Stmt::CompareOwned {
                    values,
                    ty: ty.clone(),
                    field: field.into(),
                    span: Offset::between(self.origin, span),
                });
                return;
            }
        };
        let [actual, expected] = [0, 1].map(|i| {
            let operand = values[i];
            let path = &paths[i];
            if path.is_empty() {
                return operand;
            }
            let (Operand::Local(root) | Operand::Take(root)) = operand else {
                unreachable!("struct operands are locals")
            };
            let dst = self.temp(ty.clone());
            let value = Rvalue::Field(Place {
                root,
                path: path.clone(),
            });
            out.push(Stmt::Assign { dst, value });
            Operand::Local(dst)
        });
        self.strings.push(field.into());
        out.push(Stmt::Call {
            callee: Callee::Host(host),
            args: [actual, expected, Operand::Str(self.strings.len() - 1)]
                .map(Argument::Value)
                .into(),
            span: Offset::between(self.origin, span),
        });
    }

    /// Whether a value stands in the source as it is, with nothing to calculate.
    fn written_out(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::None
            | ExprKind::Str(_) => true,
            ExprKind::Case { value, .. } => value.as_ref().is_none_or(|v| self.written_out(v)),
            ExprKind::Array(items) => items.iter().all(|v| self.written_out(v)),
            ExprKind::Call { callee, args } => {
                self.scope.types.constructor(callee)
                    && args.iter().all(|arg| self.written_out(&arg.value))
            }
            _ => false,
        }
    }

    fn print_arguments(
        &mut self,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<Vec<Operand>> {
        if args.is_empty() {
            return Err(error(
                Code::MissingArgument,
                span,
                "`print` needs at least one argument",
            ));
        }
        let mut values = Vec::with_capacity(args.len());
        let last_write = args
            .iter()
            .rposition(|arg| arg.value.may_write)
            .unwrap_or(0);
        for (position, arg) in args.iter().enumerate() {
            if let Some((name, at)) = &arg.name {
                if args.len() > 1 {
                    return Err(error(
                        Code::NamedArgument,
                        *at,
                        "pass multiple values to `print` by position",
                    ));
                }
                if name != "value" {
                    let message = format!(
                        "`print` has no parameter named `{name}`; its parameter is `value`"
                    );
                    return Err(error(Code::UnknownArgument, *at, message));
                }
            }
            Self::check_mode(arg, Mode::Value, "value")?;
            let unsupported = |ty: &Ty| {
                let message = match ty {
                    Ty::Variant(_) => "take the value out with `match` or `try`, and print that",
                    _ if ty.case_count() > 0 => ENUM_WITH_VALUES,
                    _ => "print individual fields or array elements",
                };
                error(Code::UnsupportedFeature, arg.value.span, message)
            };
            // A whole owner cannot be printed even with an explicit move.
            if let ExprKind::Var(name, _) = &arg.value.kind {
                let ty = &self.variable(name, arg.value.span)?.ty;
                if ty.move_only() {
                    return Err(unsupported(ty));
                }
            }
            let (operand, ty) = self.value_before(&arg.value, position < last_write, None, out)?;
            if matches!(
                ty,
                Ty::Named(_) | Ty::Array(_) | Ty::Map(_) | Ty::Variant(_)
            ) {
                if ty.plain_enum() {
                    values.push(self.case_name(operand, &ty, out));
                    continue;
                }
                return Err(unsupported(&ty));
            }
            values.push(operand);
        }
        Ok(values)
    }

    fn function(&mut self, callee: &ast::Callee) -> LResult<(Callee, &'a Signature)> {
        let name = callee.name.as_str();
        let (module, name, sig) = if let Some((alias, at)) = &callee.qualifier {
            let (path, interface) = self.scope.types.import(alias, *at)?;
            let export = interface.export(name);
            let Some(export) = export else {
                if let Some(export) = interface.types.iter().find(|s| s.def.name == name) {
                    let message = if let Some((case, payload)) = export.def.members.cases().first()
                    {
                        let arg = if payload.is_some() { "(value)" } else { "" };
                        format!(
                            "`{name}` is an enum. Choose a case, such as `{alias}::{name}#{case}{arg}`"
                        )
                    } else if export.def.is_foreign() {
                        format!("`{name}` is a type that only the app can make")
                    } else {
                        format!("`{name}` is a struct. Construct it as `{alias}::{name}(...)`")
                    };
                    return Err(error(Code::WrongExportKind, callee.span, message));
                }
                let message = format!("module `{path}` does not export `{name}`");
                return Err(error(Code::NotExported, callee.span, message));
            };
            if !export.signature.needs.is_empty() {
                self.uses.push(Use {
                    callback: None,
                    name: format!("{alias}#{name}"),
                    local: None,
                    services: export.signature.needs,
                    provided: self.provided,
                    span: callee.span,
                });
            }
            if path.starts_with(crate::library::HOST) {
                self.effect(callee);
                let name = host_function(path, name);
                let known = |(host, _): &(&str, _)| *host == name;
                let id = self.scope.hosts.iter().position(known);
                let id = id.expect("a host registers every function of its module");
                return Ok((Callee::Host(id), &export.signature));
            }
            (path, Rc::from(name), &export.signature)
        } else if let Some(function) = &self.built_in {
            let sig = self.scope.functions[name].as_ref().ok_or(None)?;
            let name = if function.name == "decode" {
                // All JSON readers in this module share one scanner.
                format!("0{name}").into()
            } else {
                // One list function calls another for the same call and types.
                request(
                    self.built_ins,
                    BuiltIn {
                        name: name.into(),
                        ..function.clone()
                    },
                )
            };
            (self.scope.path, name, sig)
        } else if let Some((name, sig)) = self.scope.functions.get_key_value(name) {
            self.uses.push(Use {
                callback: None,
                name: name.to_string(),
                local: Some(name.clone()),
                services: Services::default(),
                provided: self.provided,
                span: callee.span,
            });
            (self.scope.path, name.clone(), sig.as_ref().ok_or(None)?)
        } else {
            self.effect(callee);
            return self
                .scope
                .hosts
                .iter()
                .enumerate()
                .find(|(_, (host, _))| *host == name)
                .map(|(id, (_, sig))| (Callee::Host(id), sig))
                .ok_or_else(|| {
                    error(
                        Code::UnknownFunction,
                        callee.span,
                        format!("unknown function `{name}`"),
                    )
                });
        };
        let index = self.callees.len();
        self.callees.push(Symbol {
            module: module.clone(),
            name,
        });
        Ok((Callee::Fn(index), sig))
    }

    /// The innermost loop or match supplied this name, even in a loop over a payload.
    fn lender(&self, named: &Named) -> Option<Loan> {
        named.lent.last().map(|&i| self.reservations[i].kind)
    }

    fn writable(&self, name: &str, named: &Named, span: Span) -> LResult<()> {
        if named.writes {
            return Ok(());
        }
        let message = match self.lender(named) {
            Some(Loan::MapLoop) => format!("`{name}` is a read-only map value"),
            Some(Loan::Match) => format!("`{name}` is a read-only match binding"),
            Some(Loan::ArrayLoop) => {
                format!("`{name}` is read-only. Loop with `&mut` to change elements")
            }
            None if named.place.root >= self.sig.modes.len() => {
                format!("`{name}` is a read-only map key")
            }
            None => format!("`{name}` is a read-only parameter"),
            _ => unreachable!("only loops and matches lend names"),
        };
        Err(error(Code::ReadOnly, span, message))
    }

    /// Refuses to change what a loop around this point runs over, unless one of
    /// `lent` hands it out.
    fn unlent(&self, name: &str, place: &Place, lent: &[usize], span: Span) -> LResult<()> {
        let conflict = self.reservations.iter().enumerate().find(|(at, by)| {
            by.kind != Loan::Argument && !lent.contains(at) && place.overlaps(&by.place)
        });
        if let Some((_, by)) = conflict {
            if by.kind == Loan::Match {
                return Err(error(
                    Code::BorrowConflict,
                    span,
                    format!("`{name}` cannot change while `match` borrows it"),
                ));
            }
            let during = if by.kind == Loan::Provide {
                "`provide` lends it"
            } else {
                "a loop runs over it"
            };
            let message = format!("`{name}` can't change while {during}");
            return Err(error(Code::BorrowConflict, span, message));
        }
        Ok(())
    }

    fn movable(&self, name: &str, named: &Named, span: Span) -> LResult<()> {
        let id = named.place.root;
        if let Some(loan) = self.lender(named) {
            let message = match loan {
                Loan::MapLoop => format!("cannot move the borrowed map value `{name}`"),
                Loan::Match => format!("cannot move the borrowed payload `{name}`"),
                Loan::ArrayLoop => {
                    format!("cannot move `{name}` out of the array its loop runs over")
                }
                _ => unreachable!("only loops and matches lend names"),
            };
            return Err(error(Code::InvalidMove, span, message));
        }
        if matches!(self.sig.modes.get(id), Some(Mode::Mut | Mode::Read)) {
            return Err(error(
                Code::InvalidMove,
                span,
                format!("cannot move the borrowed parameter `{name}`"),
            ));
        }
        self.unlent(name, &named.place, &[], span)?;
        if self.reservations.iter().any(|by| by.place.root == id) {
            return Err(error(
                Code::BorrowConflict,
                span,
                format!("`{name}` is reserved by an earlier argument"),
            ));
        }
        Ok(())
    }

    /// A loop, match or caller already lent this name to the current scope.
    fn borrowed_name(&self, name: &str) -> bool {
        self.lookup(name).is_some_and(|named| {
            let mode = self.sig.modes.get(named.place.root);
            !named.lent.is_empty() || matches!(mode, Some(Mode::Mut | Mode::Read))
        })
    }

    fn check_argument(&self, arg: &Arg, expected: Mode, param: &str) -> LResult<()> {
        if expected == Mode::Read
            && arg.mode == Mode::Value
            && let ExprKind::Var(name, _) = &arg.value.kind
        {
            if self.borrowed_name(name) {
                return Ok(());
            }
            let message = format!("pass `{param}` with `&`, as in `&{name}`");
            return Err(error(Code::ArgumentMode, arg.value.span, message));
        }
        Self::check_mode(arg, expected, param)
    }

    fn check_mode(arg: &Arg, expected: Mode, param: &str) -> LResult<()> {
        if arg.mode == expected {
            return Ok(());
        }
        let how = match expected {
            Mode::Value => "by value",
            Mode::Read => "with `&`",
            Mode::Mut => "with `&mut`",
        };
        Err(error(
            Code::ArgumentMode,
            arg.value.span,
            format!("pass `{param}` {how}"),
        ))
    }

    fn borrow_root(&self, base: &Expr) -> LResult<Named> {
        let ExprKind::Var(name, _) = &base.kind else {
            return Err(error(
                Code::InvalidBorrow,
                base.span,
                "borrow a variable, field, array element or map entry",
            ));
        };
        self.variable(name, base.span)
    }

    // Built-ins infer their signature before lowering arguments in source
    // order. In particular, do not evaluate an index for type inference.
    fn borrowed_type(&self, expr: &Expr) -> LResult<Ty> {
        let (base, selectors) = expr.projection();
        let mut ty = self.borrow_root(base)?.ty;
        for selector in selectors {
            ty = match &selector.kind {
                ExprKind::Field(_, name) => field(&ty, name, selector.span)?.1,
                ExprKind::Index(..) => indexed(ty, selector.span)?,
                _ => unreachable!(),
            };
        }
        Ok(ty)
    }

    /// The type of the array or map that a function of `Array` or `Map` works on. A value
    /// without a name is evaluated for that, and `borrow` then finds it in `self.ready`.
    fn collection(&mut self, args: &[Arg], arg: &Arg, out: &mut Vec<Stmt>) -> LResult<Ty> {
        if !lends_value(arg) {
            seen(arg)?;
            return self.borrowed_type(&arg.value);
        }
        if !std::ptr::eq(&args[0], arg) {
            let message = "write this argument first, or give its value a name";
            return Err(error(Code::InvalidBorrow, arg.value.span, message));
        }
        let (place, ty) = self.fresh(&arg.value, None, out)?;
        self.ready = Some((place, ty.clone()));
        Ok(ty)
    }

    /// Puts a value without a name where a call can borrow it until the statement ends.
    fn fresh(
        &mut self,
        value: &Expr,
        expected: Option<&Ty>,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Place, Ty)> {
        let (base, selectors) = value.projection();
        let expected = expected.filter(|_| selectors.is_empty());
        let (value, ty) = self.rvalue(base, expected, out)?;
        let dst = self.temp(ty.clone());
        out.push(Stmt::Assign { dst, value });
        let part = self.select(whole(dst), ty, selectors, out)?;
        let (place, ty) = part.resolve(self, out);
        if place
            .path
            .iter()
            .any(|step| matches!(step, Step::Index(..)))
        {
            out.push(Stmt::CheckBorrow(place.clone()));
        }
        Ok((place, ty))
    }

    fn borrow(
        &mut self,
        arg: &Arg,
        start: usize,
        expected: &Ty,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Argument, Ty)> {
        if lends_value(arg) {
            let (place, ty) = match self.ready.take() {
                Some(ready) => ready,
                None => self.fresh(&arg.value, Some(expected), out)?,
            };
            let mutable = false;
            return Ok((Argument::Borrow { place, mutable }, ty));
        }
        let mutable = arg.mode == Mode::Mut;
        seen(arg)?;
        let (place, ty, _) = self.borrow_place(arg, start, out)?;
        self.reservations.push(Reservation {
            place: place.clone(),
            writes: mutable,
            kind: Loan::Argument,
        });
        Ok((Argument::Borrow { place, mutable }, ty))
    }

    /// Checks a borrow against those of the same call, which begin at `start`, and
    /// all before. Also returns the loops and matches that lend the place.
    fn borrow_place(
        &mut self,
        arg: &Arg,
        start: usize,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Place, Ty, Vec<usize>)> {
        let (base, selectors) = arg.value.projection();
        let owner = self.owner.take();
        let (name, named) = match &owner {
            Some(owner) => (owner, self.lookup(owner).expect("declared").clone()),
            None => {
                let named = self.borrow_root(base)?;
                let ExprKind::Var(name, _) = &base.kind else {
                    unreachable!("checked by borrow_root")
                };
                (name, named)
            }
        };
        let (place, ty) = self
            .select(named.place.clone(), named.ty.clone(), selectors, out)?
            .resolve(self, out);
        if place
            .path
            .iter()
            .any(|step| matches!(step, Step::Index(..)))
        {
            out.push(Stmt::CheckBorrow(place.clone()));
        }
        let span = base.span;
        self.unwritten(name, &place, span)?;
        let mutable = arg.mode == Mode::Mut;
        // A nested call finishes before this call starts. It may read a
        // reservation but must leave the entire root unchanged.
        if mutable {
            self.writable(name, &named, span)?;
            self.unlent(name, &place, &named.lent, span)?;
            if self.reservations[..start]
                .iter()
                .any(|by| by.kind == Loan::Argument && by.place.root == place.root)
            {
                let message = format!("`{name}` is reserved by an earlier argument");
                return Err(error(Code::BorrowConflict, span, message));
            }
        }
        if self.reservations[start..]
            .iter()
            .any(|by| (mutable || by.writes) && place.overlaps(&by.place))
        {
            let message = format!("overlapping borrows of `{name}` require two readers");
            return Err(error(Code::BorrowConflict, span, message));
        }
        Ok((place, ty, named.lent))
    }

    /// Evaluates arguments in the order written and returns them in
    /// parameter order.
    fn arguments<'e>(
        &mut self,
        callee: &ast::Callee,
        params: &[(String, Ty)],
        modes: &[Mode],
        args: impl IntoIterator<Item = &'e Arg>,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<Vec<Argument>> {
        let function = &callee.name;
        let fields = self.scope.types.constructor(callee);
        let start = self.reservations.len();
        let mut slots = vec![None; params.len()];
        let args: Vec<&Arg> = args.into_iter().collect();
        let last_write = args
            .iter()
            .rposition(|arg| arg.value.may_write)
            .unwrap_or(0);
        for (position, &arg) in args.iter().enumerate() {
            let index = match &arg.name {
                None if fields => {
                    return Err(error(
                        Code::UnnamedField,
                        arg.value.span,
                        "give each field by name",
                    ));
                }
                None if position < params.len() => position,
                None => {
                    let message = format!(
                        "`{}` takes {} argument(s), but more were given",
                        function,
                        params.len()
                    );
                    return Err(error(Code::TooManyArguments, arg.value.span, message));
                }
                Some((name, name_span)) => {
                    let Some(index) = params.iter().position(|(p, _)| p == name) else {
                        if fields {
                            return Err(error(
                                Code::UnknownField,
                                *name_span,
                                format!("`{function}` has no field named `{name}`"),
                            ));
                        }
                        let message = format!("`{}` has no parameter named `{name}`", function);
                        return Err(error(Code::UnknownArgument, *name_span, message));
                    };
                    if slots[index].is_some() {
                        if fields {
                            return Err(error(
                                Code::DuplicateField,
                                *name_span,
                                format!("field `{name}` is given more than once"),
                            ));
                        }
                        let message = format!("argument `{name}` is given more than once");
                        return Err(error(Code::DuplicateArgument, *name_span, message));
                    }
                    index
                }
            };
            let (param, param_ty) = &params[index];
            let mode = if fields { Mode::Value } else { modes[index] };
            self.check_argument(arg, mode, param)?;
            let (operand, ty) = if mode == Mode::Value {
                let (value, ty) =
                    self.value_before(&arg.value, position < last_write, Some(param_ty), out)?;
                (Argument::Value(value), ty)
            } else {
                self.borrow(arg, start, param_ty, out)?
            };
            if ty != *param_ty {
                let message = format!(
                    "argument `{param}` of `{}` expects {}, found {}{}",
                    function,
                    param_ty,
                    ty,
                    float_hint(param_ty, &ty, &arg.value)
                );
                return Err(error(Code::TypeMismatch, arg.value.span, message));
            }
            slots[index] = Some(operand);
        }
        self.reservations.truncate(start);
        slots
            .into_iter()
            .zip(params)
            .map(|(slot, (param, _))| {
                slot.ok_or_else(|| {
                    if fields {
                        return error(
                            Code::MissingField,
                            span,
                            format!("missing field `{param}` in `{function}`"),
                        );
                    }
                    let message = format!("missing argument `{param}` in call to `{}`", function);
                    error(Code::MissingArgument, span, message)
                })
            })
            .collect()
    }

    /// Lowers an expression to an operand, storing any operation in a fresh
    /// temporary.
    fn operand(&mut self, expr: &Expr, out: &mut Vec<Stmt>) -> LResult<(Operand, Ty)> {
        self.value_before(expr, false, None, out)
    }

    fn value_before(
        &mut self,
        expr: &Expr,
        later_write: bool,
        expected: Option<&Ty>,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Operand, Ty)> {
        let (rvalue, ty) = self.rvalue(expr, expected, out)?;
        if let Rvalue::Use(operand) = rvalue
            && !matches!(expr.kind, ExprKind::Move(_))
            && !(later_write && matches!(expr.kind, ExprKind::Var(..)))
        {
            return Ok((operand, ty));
        }
        let dst = self.temp(ty.clone());
        out.push(Stmt::Assign { dst, value: rvalue });
        Ok((owned(dst, &ty), ty))
    }

    fn array(
        &mut self,
        items: &[Expr],
        expected: Option<&Ty>,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let mut values = items.iter();
        let (item, first) = if let Some(Ty::Array(item)) = expected {
            ((**item).clone(), None)
        } else if let Some(expr) = values.next() {
            let (value, item) = self.operand(expr, out)?;
            (item, Some(value))
        } else {
            return Err(error(
                Code::TypeMismatch,
                span,
                "give an empty array a type, as in `let xs: Array<Int> = []`",
            ));
        };
        let ty = crate::structs::container(Ty::Array(Rc::new(item.clone())), span)
            .map_err(|d| Some(Box::new(d)))?;
        let root = self.temp(ty.clone());
        let span = Offset::between(self.origin, span);
        out.push(Stmt::Assign {
            dst: root,
            value: Rvalue::EmptyArray(item.clone(), span),
        });
        let push = |value| Stmt::Push {
            place: Place {
                root,
                path: Vec::new(),
            },
            value,
            span,
        };
        if let Some(first) = first {
            out.push(push(first));
        }
        for expr in values {
            let value = self.typed_operand(expr, item.clone(), "array element", out)?;
            out.push(push(value));
        }
        Ok((Rvalue::Use(Operand::Take(root)), ty))
    }

    /// A string with values in it. Each part goes into a list as text before the next value
    /// is evaluated, and the parts are joined once.
    #[inline(never)]
    fn holes(
        &mut self,
        holes: &ast::Holes<Expr>,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let at = Offset::between(self.origin, span);
        let parts = self.temp(Ty::Array(Ty::String.into()));
        out.push(Stmt::Assign {
            dst: parts,
            value: Rvalue::EmptyArray(Ty::String, at),
        });
        let push = |value| Stmt::Push {
            place: whole(parts),
            value,
            span: at,
        };
        for (before, expr) in &holes.values {
            if !before.is_empty() {
                out.push(push(self.fixed(before)));
            }
            let (value, ty) = self.operand(expr, out)?;
            let at = Offset::between(self.origin, expr.span);
            let op = match ty {
                Ty::String => {
                    out.push(push(value));
                    continue;
                }
                Ty::Bool => {
                    let [yes, no] = ["true", "false"].map(|text| vec![push(self.fixed(text))]);
                    out.push(Stmt::If {
                        cond: value,
                        then_body: yes,
                        else_body: no,
                    });
                    continue;
                }
                Ty::Int => TextOp::FromInt(value),
                Ty::Float => TextOp::FromFloat(value),
                _ if ty.plain_enum() => {
                    let name = self.case_name(value, &ty, out);
                    out.push(push(name));
                    continue;
                }
                _ if ty.case_count() > 0 && !matches!(ty, Ty::Variant(_)) => {
                    return Err(error(Code::TypeMismatch, expr.span, ENUM_WITH_VALUES));
                }
                _ => {
                    let message = format!(
                        "a string shows String, Int, Float, Bool and enums without values, found {ty}"
                    );
                    return Err(error(Code::TypeMismatch, expr.span, message));
                }
            };
            let text = self.temp(Ty::String);
            out.push(Stmt::Assign {
                dst: text,
                value: Rvalue::Text(op, at),
            });
            out.push(push(Operand::Local(text)));
        }
        if !holes.last.is_empty() {
            out.push(push(self.fixed(&holes.last)));
        }
        let nothing = self.fixed("");
        Ok((
            Rvalue::Text(TextOp::Join(whole(parts), nothing), at),
            Ty::String,
        ))
    }

    /// The name of the case that a value of a plain enum has. The program contains each name,
    /// so this needs no allocator.
    fn case_name(&mut self, value: Operand, ty: &Ty, out: &mut Vec<Stmt>) -> Operand {
        let (Operand::Local(id) | Operand::Take(id)) = value else {
            unreachable!("an enum stands in a slot");
        };
        let name = self.temp(Ty::String);
        let mut arms = Vec::new();
        for tag in 0..ty.case_count() {
            let value = Rvalue::Use(self.fixed(ty.case(tag).0));
            arms.push(crate::ir::MatchArm {
                tag: Some(tag),
                binding: None,
                body: vec![Stmt::Assign { dst: name, value }],
            });
        }
        out.push(Stmt::Match {
            source: whole(id),
            mode: MatchMode::Copy,
            arms,
        });
        Operand::Local(name)
    }

    /// A text that the program contains.
    fn fixed(&mut self, text: &str) -> Operand {
        self.strings.push(text.into());
        Operand::Str(self.strings.len() - 1)
    }

    fn string_call(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        if matches!(&callee.qualifier, Some((name, _)) if name == "Float") {
            return self.float_call(callee, args, span, out);
        }
        let function = match Text::lookup(&callee.name) {
            Some(Text::FromCodePoint) => return self.code_point(callee, args, span, out),
            Some(function) => function,
            None if callee.name == "encode" && self.built_in.is_some() => Text::Encode,
            None => {
                let message = format!("no string function named `{}`", callee.name);
                return Err(error(Code::UnknownFunction, span, message));
            }
        };
        let mut modes = [Mode::Value; 3];
        if function == Text::Join {
            modes[0] = Mode::Read;
        }
        let params = text_params(&function);
        let args = self.arguments(callee, &params, &modes, args, span, out)?;
        let op = text_op(function, &args);
        let ty = op.result();
        Ok((Rvalue::Text(op, Offset::between(self.origin, span)), ty))
    }

    fn code_point(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let function = BuiltIn {
            name: callee.name.clone(),
            types: Vec::new(),
            key: String::new(),
            at: span,
        };
        let params = [("value".to_string(), Ty::Int)];
        let ret = Ty::Variant(Variants::option(Ty::String).into());
        let args: Vec<_> = args.iter().collect();
        let call = (&params[..], &[Mode::Value][..], Some(ret));
        let call = self.call_built_in(callee, function, call, &args, span, out)?;
        Ok(call.expect("it gives an option"))
    }

    fn float_call(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let name = callee.name.as_str();
        let op = match Float::lookup(name) {
            Some(Float::FromInt) => FloatOp::FromInt,
            Some(Float::Round) => FloatOp::Round,
            Some(Float::Floor) => FloatOp::Floor,
            Some(Float::Ceil) => FloatOp::Ceil,
            Some(Float::Sqrt) => FloatOp::Sqrt,
            None => {
                let message = format!("no float function named `{name}`");
                return Err(error(Code::UnknownFunction, span, message));
            }
        };
        let (takes, gives) = op.types();
        let params = [("value".into(), takes)];
        let args = self.arguments(callee, &params, &[Mode::Value], args, span, out)?;
        let span = Offset::between(self.origin, span);
        Ok((Rvalue::Float(op, args[0].value(), span), gives))
    }

    /// The types of the map that a function of `Map` gets.
    fn map_argument(
        &mut self,
        args: &[Arg],
        mode: Mode,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<Rc<crate::ir::MapTypes>> {
        let Some((_, arg)) = args.iter().enumerate().find(|(i, a)| match &a.name {
            Some((name, _)) => name == "map",
            None => *i == 0,
        }) else {
            return Err(error(Code::MissingArgument, span, "missing argument `map`"));
        };
        self.check_argument(arg, mode, "map")?;
        match self.collection(args, arg, out)? {
            Ty::Map(types) => Ok(types),
            ty => {
                let message = format!("expected a map, found {ty}");
                Err(error(Code::TypeMismatch, arg.value.span, message))
            }
        }
    }

    fn map_call(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let name = callee.name.as_str();
        let Some(function) = Map::lookup(name) else {
            let message = format!("no map function named `{name}`");
            return Err(error(Code::UnknownFunction, span, message));
        };
        let mode = match function {
            Map::Len | Map::Has | Map::Get | Map::GetOr | Map::Keys => Mode::Read,
            Map::Remove => Mode::Mut,
            Map::SortBy => {
                let message = "`Map#sortBy` returns no value";
                return Err(error(Code::NoValue, span, message));
            }
        };
        let types = self.map_argument(args, mode, span, out)?;
        if matches!(function, Map::Get | Map::GetOr) && types.value.move_only() {
            return Err(error(
                Code::InvalidMove,
                span,
                format!(
                    "{} cannot be copied. Borrow the entry or use `Map#remove`",
                    types.value
                ),
            ));
        }
        if function == Map::Keys {
            return self.map_keys(callee, &types, args, span, out);
        }
        let params = map_params(&function, &types);
        let modes = [mode, Mode::Value, Mode::Value];
        let args = self.arguments(callee, &params, &modes, args, span, out)?;
        self.map_value(function, &types, args, span)
    }

    fn map_keys(
        &mut self,
        callee: &ast::Callee,
        types: &Rc<crate::ir::MapTypes>,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let function = BuiltIn {
            name: callee.name.clone(),
            types: vec![("K", types.key.clone()), ("V", types.value.clone())],
            key: String::new(),
            at: span,
        };
        let params = [("map".to_string(), Ty::Map(types.clone()))];
        let ret = Ty::Array(types.key.clone().into());
        let args: Vec<_> = args.iter().collect();
        let call = (&params[..], &[Mode::Read][..], Some(ret));
        let call = self.call_built_in(callee, function, call, &args, span, out)?;
        Ok(call.expect("it gives an array"))
    }

    /// What a function of `Map` gives for these arguments.
    fn map_value(
        &self,
        function: Map,
        types: &crate::ir::MapTypes,
        args: Vec<Argument>,
        span: Span,
    ) -> LResult<(Rvalue, Ty)> {
        let mut args = args.into_iter();
        let Some(Argument::Borrow { place, .. }) = args.next() else {
            unreachable!()
        };
        if function == Map::Len {
            return Ok((Rvalue::Len(place), Ty::Int));
        }
        let key = args.next().unwrap().value();
        let option = || {
            let option = Ty::Variant(Rc::new(Variants::option(types.value.clone())));
            crate::structs::container(option, span).map_err(|d| Some(Box::new(d)))
        };
        let (op, ty) = match function {
            Map::Has => (MapOp::Has(key), Ty::Bool),
            Map::GetOr => {
                let fallback = args.next().unwrap().value();
                (MapOp::GetOr(key, fallback), types.value.clone())
            }
            Map::Get => (MapOp::Get(key), option()?),
            _ => (MapOp::Remove(key), option()?),
        };
        let span = Offset::between(self.origin, span);
        Ok((Rvalue::Map { place, op, span }, ty))
    }

    fn array_call(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<Option<(Rvalue, Ty)>> {
        let name = callee.name.as_str();
        use Array::*;
        let function = match Array::lookup(name) {
            Some(function) => function,
            None if name == "swap" && self.built_in.is_some() => Swap,
            None => {
                let message = format!("no array function named `{name}`");
                return Err(error(Code::UnknownFunction, span, message));
            }
        };
        let mode = match function {
            Len | Copy | Sum | Min | Max | Contains | Find => Mode::Read,
            Push | Append | Insert | Remove | Sort | SortBy | Reverse | Swap => Mode::Mut,
        };
        let Some((_, arg)) = args.iter().enumerate().find(|(i, a)| match &a.name {
            Some((name, _)) => name == "array",
            None => *i == 0,
        }) else {
            return Err(error(
                Code::MissingArgument,
                span,
                "missing argument `array`",
            ));
        };
        self.check_argument(arg, mode, "array")?;
        let ty = self.collection(args, arg, out)?;
        let Ty::Array(item) = &ty else {
            return Err(error(
                Code::TypeMismatch,
                arg.value.span,
                format!("expected an array, found {ty}"),
            ));
        };
        if function == Copy && item.move_only() {
            return Err(error(
                Code::InvalidMove,
                span,
                format!("cannot copy {ty} because each {item} has a single owner"),
            ));
        }
        if matches!(
            function,
            Append | Insert | Sum | Min | Max | Contains | Find | Sort | SortBy | Reverse
        ) {
            return self.list_call(callee, item, mode, args, span, out);
        }
        let params = array_params(&function, &ty, item);
        let modes = &[mode, Mode::Value, Mode::Value][..params.len()];
        let args = self.arguments(callee, &params, modes, args, span, out)?;
        Ok(self.array_value(function, item, args, span, out))
    }

    /// What a function of `Array` gives for these arguments, or the statement it is.
    fn array_value(
        &self,
        function: Array,
        item: &Ty,
        args: Vec<Argument>,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> Option<(Rvalue, Ty)> {
        let mut args = args.into_iter();
        let Some(Argument::Borrow { place, .. }) = args.next() else {
            unreachable!()
        };
        let mut value = || args.next().unwrap().value();
        let span = Offset::between(self.origin, span);
        let array = || Ty::Array(item.clone().into());
        Some(match function {
            Array::Len => (Rvalue::Len(place), Ty::Int),
            Array::Copy => (Rvalue::CopyArray { place, span }, array()),
            Array::Remove => {
                let index = value();
                (Rvalue::Remove { place, index, span }, item.clone())
            }
            Array::Swap => {
                let (a, b) = (value(), value());
                out.push(Stmt::Swap { place, a, b, span });
                return None;
            }
            _ => {
                let value = value();
                out.push(Stmt::Push { place, value, span });
                return None;
            }
        })
    }

    /// Calls a function of `built_ins.sg`, which this module gets for these types.
    fn list_call(
        &mut self,
        callee: &ast::Callee,
        item: &Ty,
        mode: Mode,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<Option<(Rvalue, Ty)>> {
        let name = callee.name.as_str();
        let ordered = |ty: &Ty| matches!(ty, Ty::Int | Ty::Float | Ty::String);
        let equal = |ty: &Ty| ordered(ty) || *ty == Ty::Bool || ty.plain_enum();
        let (fits, wanted) = match name {
            "sum" => (matches!(item, Ty::Int | Ty::Float), "Int or Float"),
            "min" | "max" | "sort" => (ordered(item), "Int, Float or String"),
            "contains" | "find" => (equal(item), "elements that `==` compares"),
            "append" => (!item.move_only(), "elements that can be copied"),
            "sortBy" => (
                matches!(item, Ty::Named(def) if !def.members.fields().is_empty()),
                "structs",
            ),
            _ => (true, ""),
        };
        if !fits {
            let hint = match item {
                Ty::Named(_) if name == "sort" => {
                    ". Name the field to sort by, as in `Array#sortBy(&mut rows, by: .age)`"
                }
                _ => "",
            };
            let message = format!("`Array#{name}` takes {wanted}, found {item}{hint}");
            return Err(error(Code::TypeMismatch, span, message));
        }
        let (args, key) = if name == "sortBy" {
            self.sort_key(item, args, span)?
        } else {
            (args.iter().collect(), String::new())
        };
        let mut params = vec![("array".to_string(), Ty::Array(item.clone().into()))];
        if name == "insert" {
            params.push(("index".into(), Ty::Int));
        }
        if matches!(name, "contains" | "find" | "insert") {
            params.push(("value".into(), item.clone()));
        }
        if name == "append" {
            params.push(("more".into(), Ty::Array(item.clone().into())));
        }
        let named = |arg: &&Arg| matches!(&arg.name, Some((name, _)) if name == "descending");
        let function = match name {
            "sort" if args.iter().any(named) => "sortDown",
            "sortBy" if args.iter().any(named) => "sortByDown",
            _ => name,
        };
        if function != name {
            params.push(("descending".into(), Ty::Bool));
        }
        let ret = match name {
            "sum" => Some(item.clone()),
            "min" | "max" => Some(Ty::Variant(Variants::option(item.clone()).into())),
            "contains" => Some(Ty::Bool),
            "find" => Some(Ty::Variant(Variants::option(Ty::Int).into())),
            _ => None,
        };
        let function = BuiltIn {
            name: function.into(),
            types: vec![("T", item.clone())],
            key,
            at: span,
        };
        let second = if name == "append" {
            Mode::Read
        } else {
            Mode::Value
        };
        let modes = &[mode, second, Mode::Value][..params.len()];
        self.call_built_in(callee, function, (&params, modes, ret), &args, span, out)
    }

    fn sort_map(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<()> {
        let types = self.map_argument(args, Mode::Mut, span, out)?;
        let (key, value) = (types.key.clone(), types.value.clone());
        // An entry leaves the map for a moment, as with `Map#remove`.
        let option = Ty::Variant(Rc::new(Variants::option(value.clone())));
        crate::structs::container(option, span).map_err(|d| Some(Box::new(d)))?;
        let by = args
            .iter()
            .position(|arg| match (&arg.name, &arg.value.kind) {
                (Some((name, _)), _) => name == "by",
                (None, kind) => matches!(kind, ExprKind::Selector(_)),
            });
        if let Some(by) = by {
            Self::check_mode(&args[by], Mode::Value, "by")?;
        }
        let field = by.and_then(|by| match &args[by].value.kind {
            ExprKind::Selector(fields) if fields.len() == 1 => Some(fields[0].0.as_str()),
            _ => None,
        });
        let by_key = match field {
            Some("key") => true,
            Some("value") if matches!(value, Ty::Int | Ty::Float | Ty::String) => false,
            Some("value") => {
                let message =
                    format!("a map is sorted by an Int, a Float or a String, found {value}");
                return Err(error(Code::TypeMismatch, span, message));
            }
            _ => {
                let at = by.map_or(span, |by| args[by].value.span);
                let message = "a map is sorted `by: .key` or `by: .value`";
                return Err(error(Code::MissingArgument, at, message));
            }
        };
        let others = args.iter().enumerate().filter(|(i, _)| Some(*i) != by);
        let mut args: Vec<_> = others.map(|(_, arg)| arg).collect();
        if let Some(arg) = args.iter().filter(|arg| arg.name.is_none()).nth(1) {
            let message = "name this argument, as in `descending: true`";
            return Err(error(Code::MissingArgument, arg.value.span, message));
        }
        let no = Arg {
            name: Some(("descending".into(), span)),
            mode: Mode::Value,
            value: Expr {
                kind: ExprKind::Bool(false),
                span,
                height: 0,
                may_write: false,
            },
        };
        let named = |arg: &&Arg| matches!(&arg.name, Some((name, _)) if name == "descending");
        if !args.iter().any(named) {
            args.push(&no);
        }
        let (name, item) = if by_key {
            ("sortKeys", key.clone())
        } else {
            // What is sorted then: each value with its key.
            let name = format!("0Entry{}{}", key.name(), value.name());
            let fields = vec![("key".into(), key.clone()), ("value".into(), value.clone())];
            let fields = crate::ir::Members::Fields(fields);
            let entry = Definition::new(self.scope.path.clone(), name, fields, false);
            ("sortValues", Ty::Named(entry.into()))
        };
        let function = BuiltIn {
            name: name.into(),
            types: vec![("K", key), ("V", value), ("T", item)],
            key: "value".into(),
            at: span,
        };
        let params = [
            ("map".to_string(), Ty::Map(types)),
            ("descending".into(), Ty::Bool),
        ];
        let modes = &[Mode::Mut, Mode::Value];
        self.call_built_in(callee, function, (&params, modes, None), &args, span, out)?;
        Ok(())
    }

    /// Takes the argument `by` out of the others and gives the field it names.
    fn sort_key<'e>(
        &self,
        item: &Ty,
        args: &'e [Arg],
        span: Span,
    ) -> LResult<(Vec<&'e Arg>, String)> {
        let by = args.iter().position(|arg| match &arg.name {
            Some((name, _)) => name == "by",
            None => matches!(arg.value.kind, ExprKind::Selector(_)),
        });
        let Some(by) = by else {
            let message = "name the field to sort by, as in `by: .age`";
            return Err(error(Code::MissingArgument, span, message));
        };
        let ExprKind::Selector(fields) = &args[by].value.kind else {
            let message = "`by` takes a field of each element, such as `.age`";
            return Err(error(Code::TypeMismatch, args[by].value.span, message));
        };
        Self::check_mode(&args[by], Mode::Value, "by")?;
        let mut ty = item.clone();
        for (name, at) in fields {
            ty = field(&ty, name, *at)?.1;
        }
        if !matches!(ty, Ty::Int | Ty::Float | Ty::String) {
            let message = format!("rows are sorted by an Int, a Float or a String, found {ty}");
            return Err(error(Code::TypeMismatch, args[by].value.span, message));
        }
        let names: Vec<_> = fields.iter().map(|(name, _)| name.as_str()).collect();
        let others = args.iter().enumerate().filter(|(i, _)| *i != by);
        Ok((others.map(|(_, arg)| arg).collect(), names.join(".")))
    }

    fn call_built_in(
        &mut self,
        callee: &ast::Callee,
        function: BuiltIn,
        (params, modes, ret): (&[(String, Ty)], &[Mode], Option<Ty>),
        args: &[&Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<Option<(Rvalue, Ty)>> {
        let args = self.arguments(callee, params, modes, args.iter().copied(), span, out)?;
        let name = request(self.built_ins, function);
        let index = self.callees.len();
        self.callees.push(Symbol {
            module: self.scope.path.clone(),
            name,
        });
        let (callee, span) = (Callee::Fn(index), Offset::between(self.origin, span));
        Ok(match ret {
            Some(ty) => Some((
                Rvalue::Call {
                    callee,
                    args,
                    span,
                    reassign: false,
                },
                ty,
            )),
            None => {
                out.push(Stmt::Call { callee, args, span });
                None
            }
        })
    }

    fn construct_case(
        &mut self,
        ty: &ast::Callee,
        case: &(String, Span),
        value: Option<&Expr>,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let ty = self.scope.types.named(ty)?;
        let (name, at) = case;
        let Some(tag) = (0..ty.case_count()).find(|&index| ty.case(index).0 == name) else {
            return Err(error(Code::TypeMismatch, *at, unknown_case(&ty, name)));
        };
        let value = match (ty.case(tag).1, value) {
            (None, None) => None,
            (Some(payload), Some(expr)) => {
                Some(self.typed_operand(expr, payload.clone(), name, out)?)
            }
            (Some(_), None) => {
                return Err(error(
                    Code::MissingArgument,
                    *at,
                    format!("`{name}` needs a value"),
                ));
            }
            (None, Some(_)) => {
                return Err(error(
                    Code::TooManyArguments,
                    *at,
                    format!("`{name}` takes no value"),
                ));
            }
        };
        Ok((
            Rvalue::Variant {
                ty: ty.clone(),
                tag,
                value,
            },
            ty,
        ))
    }

    // Keep place selection off the recursive path through nested calls.
    fn read_place(&mut self, expr: &Expr, out: &mut Vec<Stmt>) -> LResult<(Rvalue, Ty)> {
        let span = expr.span;
        Ok(match &expr.kind {
            ExprKind::Move(name) => {
                let named = self.variable(name, span)?;
                self.unwritten(name, &named.place, span)?;
                let (id, ty) = (named.place.root, &named.ty);
                if !ty.move_only() {
                    return Err(error(
                        Code::InvalidMove,
                        span,
                        format!("{ty} copies by value, so write `{name}` without `move`"),
                    ));
                }
                self.movable(name, &named, span)?;
                self.moved.insert(id, span);
                (Rvalue::Use(Operand::Take(id)), ty.clone())
            }
            ExprKind::Var(name, byte) => {
                let named = self.variable(name, span)?;
                self.unwritten(name, &named.place, span)?;
                let ty = &named.ty;
                if ty.move_only() {
                    self.movable(name, &named, span)?;
                    let message =
                        format!("{ty} cannot be copied. Write `move {name}` to transfer it");
                    return Err(Some(Box::new(Diagnostic::needs_move(span, *byte, message))));
                }
                if !named.lent.is_empty() {
                    return Ok((Rvalue::Field(named.place), named.ty));
                }
                (Rvalue::Use(Operand::Local(named.place.root)), named.ty)
            }
            ExprKind::Field(..) | ExprKind::Index(..) => {
                let selected = self.projection(expr, out)?;
                if selected.ty.move_only() && !selected.keys.is_empty() {
                    return Err(error(
                        Code::InvalidMove,
                        span,
                        "cannot move out of a map by key. Borrow the value or use `Map#remove`",
                    ));
                }
                let (place, ty) = selected.resolve(self, out);
                if ty.move_only() {
                    let message = if place
                        .path
                        .iter()
                        .any(|step| matches!(step, Step::Index(..)))
                    {
                        "cannot move out of an array by index. Take the element with `Array#remove`"
                    } else {
                        "cannot move a field. Borrow it or use `replace`"
                    };
                    return Err(error(Code::InvalidMove, span, message));
                }
                (Rvalue::Field(place), ty)
            }

            _ => unreachable!(),
        })
    }

    fn rvalue(
        &mut self,
        expr: &Expr,
        expected: Option<&Ty>,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let span = expr.span;
        Ok(match &expr.kind {
            ExprKind::Selector(_) => {
                let message = "`.field` only stands for a field of each element, as in `by: .age`";
                return Err(error(Code::TypeMismatch, expr.span, message));
            }
            ExprKind::Case { ty, case, value } => {
                return self.construct_case(ty, case, value.as_deref(), out);
            }
            ExprKind::Try(inner, instead) => {
                let value = self.propagate(inner, instead.as_deref(), span, expected, out)?;
                let Some((value, ty)) = value else {
                    let message = "this `try` gives no value. Write it as a statement of its own";
                    return Err(error(Code::NoValue, span, message));
                };
                return Ok((Rvalue::Use(value), ty));
            }
            ExprKind::Array(values) => return self.array(values, expected, span, out),
            ExprKind::Int(n) => (Rvalue::Use(Operand::Int(*n)), Ty::Int),
            ExprKind::Float(bits) => (Rvalue::Use(Operand::Float(*bits)), Ty::Float),
            ExprKind::Bool(b) => (Rvalue::Use(Operand::Bool(*b)), Ty::Bool),
            ExprKind::None => {
                let types = Self::variant_type("None", span, expected)?;
                (
                    Rvalue::Variant {
                        ty: Ty::Variant(types.clone()),
                        tag: 1,
                        value: None,
                    },
                    Ty::Variant(types),
                )
            }
            ExprKind::Str(text) => (Rvalue::Use(self.fixed(text)), Ty::String),
            ExprKind::Holes(holes) => return self.holes(holes, span, out),
            ExprKind::Move(_) | ExprKind::Var(..) | ExprKind::Field(..) | ExprKind::Index(..) => {
                return self.read_place(expr, out);
            }
            ExprKind::Neg(inner) => {
                let (operand, ty) = self.value_before(inner, false, None, out)?;
                if !matches!(ty, Ty::Int | Ty::Float) {
                    let message = format!("unary `-` expects Int or Float, found {ty}");
                    return Err(error(Code::TypeMismatch, inner.span, message));
                }
                let span = Offset::between(self.origin, span);
                (Rvalue::Neg { operand, span }, ty)
            }
            ExprKind::Not(inner) => {
                let operand = self.typed_operand(inner, Ty::Bool, "`not`", out)?;
                (Rvalue::Not(operand), Ty::Bool)
            }
            ExprKind::Binary(op @ (ast::BinOp::And | ast::BinOp::Or), lhs, rhs) => {
                (self.short_circuit(*op, lhs, rhs, out)?, Ty::Bool)
            }
            ExprKind::Binary(ast::BinOp::Fallback, option, other) => {
                return self.fallback(option, other, expected, out);
            }
            ExprKind::Binary(op, lhs, rhs) => self.binary(*op, lhs, rhs, span, out)?,
            ExprKind::Call { callee, args } => return self.call(callee, args, span, expected, out),
        })
    }

    /// Each kind of call has a function of its own. Nested calls come through here, and a
    /// debug build keeps room on the stack for every branch of a function.
    fn call(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        expected: Option<&Ty>,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let name = &callee.name;
        if self.scope.jobs && self.starts_job(callee) {
            return Err(error(
                Code::NoValue,
                span,
                "`jobs#start` returns nothing. Write it on a line of its own",
            ));
        }
        if let Some(err) = self.decode_error(callee) {
            return self.decode(callee, args, expected, err, span, out);
        }
        if callee.qualifier.is_none() && name == "Map" {
            return self.empty_map(args, span, expected);
        }
        if is_map_call(callee) {
            return self.map_call(callee, args, span, out);
        }
        if reads_float(callee, self.scope.path) {
            return self.read_float(callee, args, span, out);
        }
        if let Some(services) = reaches(callee, self.scope.path) {
            return self.reach(services, callee, args, span, out);
        }
        if is_string_call(callee) {
            return self.string_call(callee, args, span, out);
        }
        if is_array_call(callee) {
            return self.array_call(callee, args, span, out)?.ok_or_else(|| {
                let message = format!("`Array#{}` returns no value", callee.name);
                error(Code::NoValue, span, message)
            });
        }
        if let Some(message) = no_value(callee) {
            return Err(error(Code::NoValue, span, message));
        }
        if callee.qualifier.is_none() && name == "replace" {
            return self.replace(callee, args, span, out);
        }
        if callee.qualifier.is_none() && matches!(name.as_str(), "Ok" | "Err" | "Some") {
            return self.construct_variant(name, args, span, expected, out);
        }
        if self.scope.types.constructor(callee) {
            return self.construct(callee, args, span, out);
        }
        self.call_function(callee, args, span, out)
    }

    fn call_function(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let (target, sig) = self.function(callee)?;
        let args = self.arguments(callee, &sig.params, &sig.modes, args, span, out)?;
        let Some(ty) = sig.ret.clone() else {
            let message = format!(
                "`{}` returns no value, so its result cannot be used",
                callee.name
            );
            return Err(error(Code::NoValue, span, message));
        };
        let span = Offset::between(self.origin, span);
        Ok((
            Rvalue::Call {
                callee: target,
                args,
                span,
                reassign: false,
            },
            ty,
        ))
    }

    fn empty_map(&self, args: &[Arg], span: Span, expected: Option<&Ty>) -> LResult<(Rvalue, Ty)> {
        if !args.is_empty() {
            return Err(error(
                Code::TooManyArguments,
                span,
                "`Map()` takes no arguments",
            ));
        }
        let Some(ty @ Ty::Map(types)) = expected else {
            return Err(error(
                Code::TypeMismatch,
                span,
                "give an empty map a type, as in `let m: Map<String, Int> = Map()`",
            ));
        };
        Ok((
            Rvalue::EmptyMap(types.clone(), Offset::between(self.origin, span)),
            ty.clone(),
        ))
    }

    fn read_float(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let params = [("text".into(), Ty::String)];
        let args = self.arguments(callee, &params, &[Mode::Value], args, span, out)?;
        let ty = Ty::Variant(Variants::result(Some(Ty::Float), Ty::Int).into());
        let span = Offset::between(self.origin, span);
        Ok((Rvalue::ReadFloat(args[0].value(), span), ty))
    }

    fn construct_variant(
        &mut self,
        name: &str,
        args: &[Arg],
        span: Span,
        expected: Option<&Ty>,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let types = Self::variant_type(name, span, expected)?;
        let ty = Ty::Variant(types.clone());
        if name == "Ok" && types.value.is_none() {
            if let Some(arg) = args.first() {
                let message = format!("write `Ok()`, because {ty} has no value");
                return Err(error(Code::TooManyArguments, arg.value.span, message));
            }
            let tag = 0;
            let made = ty.clone();
            return Ok((
                Rvalue::Variant {
                    ty: made,
                    tag,
                    value: None,
                },
                ty,
            ));
        }
        let [arg] = args else {
            return Err(error(
                if args.is_empty() {
                    Code::MissingArgument
                } else {
                    Code::TooManyArguments
                },
                span,
                format!("`{name}` takes one value"),
            ));
        };
        if let Some((_, at)) = arg.name {
            return Err(error(
                Code::NamedArgument,
                at,
                format!("pass the value to `{name}` by position"),
            ));
        }
        Self::check_mode(arg, Mode::Value, "value")?;
        let ok = name != "Err";
        let value =
            self.typed_operand(&arg.value, types.payload(ok).unwrap().clone(), name, out)?;
        Ok((
            Rvalue::Variant {
                ty: ty.clone(),
                tag: usize::from(!ok),
                value: Some(value),
            },
            ty,
        ))
    }

    fn construct(
        &mut self,
        callee: &ast::Callee,
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let ty = self.scope.types.named(callee)?;
        let Ty::Named(def) = &ty else {
            unreachable!("a constructor names a struct")
        };
        if !def.members.cases().is_empty() {
            return Err(error(
                Code::TypeMismatch,
                span,
                format!("choose a case of `{ty}` with `#`"),
            ));
        }
        if def.is_foreign() {
            let message = format!("only the app that runs the script can make `{ty}`");
            return Err(error(Code::WrongExportKind, span, message));
        }
        let fields = self
            .arguments(callee, def.members.fields(), &[], args, span, out)?
            .into_iter()
            .map(|arg| arg.value())
            .collect();
        Ok((
            Rvalue::Struct {
                def: def.clone(),
                fields,
            },
            ty,
        ))
    }

    /// `a and b` stores `a` in a fresh temporary and overwrites it with `b`
    /// only when `a` is true; `or` only when `a` is false. The temporary is
    /// never a source variable, so `b` still reads the old value of any
    /// variable the result is assigned to.
    fn short_circuit(
        &mut self,
        op: ast::BinOp,
        lhs: &Expr,
        rhs: &Expr,
        out: &mut Vec<Stmt>,
    ) -> LResult<Rvalue> {
        let what = format!("`{}`", op.symbol());
        let lhs = self.typed_operand(lhs, Ty::Bool, &what, out)?;
        let result = self.temp(Ty::Bool);
        out.push(Stmt::Assign {
            dst: result,
            value: Rvalue::Use(lhs),
        });
        let mut rhs_body = Vec::new();
        let rhs = self.typed_operand(rhs, Ty::Bool, &what, &mut rhs_body)?;
        rhs_body.push(Stmt::Assign {
            dst: result,
            value: Rvalue::Use(rhs),
        });
        let (then_body, else_body) = if op == ast::BinOp::And {
            (rhs_body, Vec::new())
        } else {
            (Vec::new(), rhs_body)
        };
        out.push(Stmt::If {
            cond: Operand::Local(result),
            then_body,
            else_body,
        });
        Ok(Rvalue::Use(Operand::Local(result)))
    }

    /// `option ?? other` unpacks the option into a fresh temporary, and only without a value
    /// evaluates `other` into it.
    fn fallback(
        &mut self,
        option: &Expr,
        other: &Expr,
        expected: Option<&Ty>,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let wanted = expected.map(|ty| Ty::Variant(Variants::option(ty.clone()).into()));
        let (value, found) = self.value_before(option, false, wanted.as_ref(), out)?;
        let types = match &found {
            Ty::Variant(types) if types.error.is_none() => types,
            Ty::Variant(_) => {
                let message = format!(
                    "`??` would drop the error of this {found}. Use `match`, or leave with `try f() else return ...`"
                );
                return Err(error(Code::TypeMismatch, option.span, message));
            }
            _ => {
                let message = format!("`??` expects an Option on its left, found {found}");
                return Err(error(Code::TypeMismatch, option.span, message));
            }
        };
        let ty = types
            .payload(true)
            .expect("an option holds a value")
            .clone();
        let tag = self.temp(Ty::Bool);
        let dst = self.temp(ty.clone());
        out.push(Stmt::Unpack {
            value,
            tag,
            payloads: [Some(dst), None],
        });
        let mut missing = Vec::new();
        let value = self.typed_operand(other, ty.clone(), "`??`", &mut missing)?;
        missing.push(Stmt::Assign {
            dst,
            value: Rvalue::Use(value),
        });
        out.push(Stmt::If {
            cond: Operand::Local(tag),
            then_body: Vec::new(),
            else_body: missing,
        });
        Ok((Rvalue::Use(owned(dst, &ty)), ty))
    }

    fn binary(
        &mut self,
        op: ast::BinOp,
        lhs: &Expr,
        rhs: &Expr,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let first = self.value_before(lhs, rhs.may_write, None, out)?;
        let second = self.operand(rhs, out)?;
        self.combine(op, op.symbol(), [first, second], [lhs, rhs], span)
    }

    /// Applies an operator to two values. `sides` is where they come from, for messages.
    fn combine(
        &self,
        op: ast::BinOp,
        symbol: &str,
        [(lhs, lhs_ty), (rhs, rhs_ty)]: [(Operand, Ty); 2],
        sides: [&Expr; 2],
        span: Span,
    ) -> LResult<(Rvalue, Ty)> {
        // Arithmetic gives what it takes.
        let number = match lhs_ty {
            Ty::Float => Ty::Float,
            _ => Ty::Int,
        };
        let (op, ty) = match op {
            ast::BinOp::Add => (BinOp::Add, number),
            ast::BinOp::Sub => (BinOp::Sub, number),
            ast::BinOp::Mul => (BinOp::Mul, number),
            ast::BinOp::Div => (BinOp::Div, number),
            ast::BinOp::Rem => (BinOp::Rem, number),
            ast::BinOp::Lt => (BinOp::Lt, Ty::Bool),
            ast::BinOp::Le => (BinOp::Le, Ty::Bool),
            ast::BinOp::Gt => (BinOp::Gt, Ty::Bool),
            ast::BinOp::Ge => (BinOp::Ge, Ty::Bool),
            ast::BinOp::Eq => (BinOp::Eq, Ty::Bool),
            ast::BinOp::Ne => (BinOp::Ne, Ty::Bool),
            ast::BinOp::And | ast::BinOp::Or | ast::BinOp::Fallback => {
                unreachable!("these may skip their right side")
            }
        };
        let equality = matches!(op, BinOp::Eq | BinOp::Ne);
        let text = lhs_ty == Ty::String && rhs_ty == Ty::String;
        let op_on_text = match op {
            BinOp::Eq | BinOp::Ne => Some(TextOp::Equal(lhs, rhs, op == BinOp::Eq)),
            BinOp::Add => Some(TextOp::Concat(lhs, rhs)),
            BinOp::Lt | BinOp::Ge => Some(TextOp::Less(lhs, rhs, op == BinOp::Lt)),
            BinOp::Gt | BinOp::Le => Some(TextOp::Less(rhs, lhs, op == BinOp::Gt)),
            _ => None,
        };
        if let Some(op) = op_on_text.filter(|_| text) {
            let ty = op.result();
            return Ok((Rvalue::Text(op, Offset::between(self.origin, span)), ty));
        }
        let numbers = matches!(lhs_ty, Ty::Int | Ty::Float);
        let comparable = numbers || lhs_ty == Ty::Bool || lhs_ty.plain_enum();
        let valid = lhs_ty == rhs_ty && if equality { comparable } else { numbers };
        if !valid {
            let message = if op == BinOp::Add
                && matches!(
                    (&lhs_ty, &rhs_ty),
                    (Ty::String, Ty::Int) | (Ty::Int, Ty::String)
                ) {
                "use `String#fromInt` to turn the Int into a String before adding".into()
            } else if op == BinOp::Add
                && matches!(
                    (&lhs_ty, &rhs_ty),
                    (Ty::String, Ty::Float) | (Ty::Float, Ty::String)
                )
            {
                "use `String#fromFloat` to turn the Float into a String before adding".into()
            } else if matches!(
                (&lhs_ty, &rhs_ty),
                (Ty::Int, Ty::Float) | (Ty::Float, Ty::Int)
            ) {
                let side = usize::from(lhs_ty == Ty::Float);
                format!(
                    "`{symbol}` never mixes Int and Float. {}",
                    as_float(sides[side])
                )
            } else if equality && lhs_ty.case_count() > 0 {
                format!(
                    "compare cases of {lhs_ty} with `match`. Only a copyable enum without payloads supports `{symbol}`"
                )
            } else if equality {
                format!(
                    "`{symbol}` compares two Int, two Float, two Bool or two String values, found {} and {}",
                    lhs_ty, rhs_ty
                )
            } else {
                format!(
                    "`{symbol}` expects two Int or two Float operands, found {} and {}",
                    lhs_ty, rhs_ty
                )
            };
            return Err(error(Code::TypeMismatch, span, message));
        }
        let span = Offset::between(self.origin, span);
        Ok((Rvalue::Binary { op, lhs, rhs, span }, ty))
    }

    fn typed_operand(
        &mut self,
        expr: &Expr,
        expected: Ty,
        what: &str,
        out: &mut Vec<Stmt>,
    ) -> LResult<Operand> {
        let (operand, ty) = self.value_before(expr, false, Some(&expected), out)?;
        if ty != expected {
            let hint = float_hint(&expected, &ty, expr);
            let message = format!("{what} expects {expected}, found {ty}{hint}");
            return Err(error(Code::TypeMismatch, expr.span, message));
        }
        Ok(operand)
    }

    fn initialized(&self, id: LocalId, span: Span) -> LResult<()> {
        if let Some(at) = self.moved.get(&id) {
            let name = &self.locals[id].name;
            let message = format!(
                "`{name}` may have been moved on line {}. Assign a new value before using it",
                at.line
            );
            return Err(error(Code::MovedValue, span, message));
        }
        Ok(())
    }

    fn variable(&self, name: &str, span: Span) -> LResult<Named> {
        let named = self
            .lookup(name)
            .ok_or_else(|| unknown_variable(name, span))?;
        self.initialized(named.place.root, span)?;
        Ok(named.clone())
    }

    /// A `provide` that writes has its map for itself, so nothing else can even read it.
    fn unwritten(&self, name: &str, place: &Place, span: Span) -> LResult<()> {
        let taken =
            |by: &Reservation| by.kind == Loan::Provide && by.writes && by.place.overlaps(place);
        if !self.reservations.iter().any(taken) {
            return Ok(());
        }
        let message = format!("`provide` writes to `{name}`, so look at it after the block");
        Err(error(Code::BorrowConflict, span, message))
    }

    /// Reading a field does not consume any of the values containing it.
    fn projection(&mut self, expr: &Expr, out: &mut Vec<Stmt>) -> LResult<Selection> {
        let (base, selectors) = expr.projection();
        let (place, ty) = if let ExprKind::Var(name, _) = &base.kind {
            let named = self.variable(name, base.span)?;
            (named.place, named.ty)
        } else {
            let (operand, ty) = self.operand(base, out)?;
            let (Operand::Local(root) | Operand::Take(root)) = operand else {
                let first = selectors[0];
                if let ExprKind::Field(_, name) = &first.kind {
                    return Err(error(
                        Code::UnknownField,
                        first.span,
                        format!("{ty} has no field `{name}`"),
                    ));
                }
                return Err(error(
                    Code::TypeMismatch,
                    first.span,
                    format!("cannot index {ty}"),
                ));
            };
            (whole(root), ty)
        };
        let selected = self.select(place, ty, selectors, out)?;
        if let ExprKind::Var(name, _) = &base.kind {
            self.unwritten(name, &selected.place, base.span)?;
        }
        Ok(selected)
    }

    fn select(
        &mut self,
        Place { root, mut path }: Place,
        mut ty: Ty,
        selectors: Vec<&Expr>,
        out: &mut Vec<Stmt>,
    ) -> LResult<Selection> {
        let mut keys = Vec::new();
        for selector in selectors {
            match &selector.kind {
                ExprKind::Field(_, name) => {
                    let (index, next) = field(&ty, name, selector.span)?;
                    path.push(Step::Field(index));
                    ty = next;
                }
                ExprKind::Index(_, index) => {
                    let expected = if let Ty::Map(types) = &ty {
                        keys.push(path.len());
                        types.key.clone()
                    } else {
                        Ty::Int
                    };
                    ty = indexed(ty, selector.span)?;
                    let (operand, got) = self.value_before(index, true, None, out)?;
                    if got != expected {
                        return Err(error(
                            Code::TypeMismatch,
                            index.span,
                            format!("an index must be {expected}, found {got}"),
                        ));
                    }
                    self.initialized(root, selector.span)?;
                    path.push(Step::Index(
                        operand,
                        Offset::between(self.origin, selector.span),
                    ));
                }
                _ => unreachable!(),
            }
        }
        Ok(Selection {
            place: Place { root, path },
            ty,
            keys,
        })
    }

    fn lookup(&self, name: &str) -> Option<&Named> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.iter().rev())
            .find(|(n, _)| n == name)
            .map(|(_, named)| named)
    }

    fn declare(&mut self, name: &str, ty: Ty) -> LocalId {
        let id = self.push_local(name, ty);
        self.bind(name, id);
        id
    }

    fn bind(&mut self, name: &str, id: LocalId) {
        let ty = self.locals[id].ty.clone();
        let named = Named {
            place: whole(id),
            ty,
            writes: self.sig.modes.get(id) != Some(&Mode::Read),
            lent: Vec::new(),
        };
        self.scopes
            .last_mut()
            .expect("a function always has a scope")
            .push((name.to_string(), named));
    }

    fn temp(&mut self, ty: Ty) -> LocalId {
        if ty.needs_drop() {
            self.temps.push(self.locals.len());
        }
        let id = self.push_local("tmp", ty);
        self.locals[id].reusable_from = 0;
        id
    }

    fn push_local(&mut self, name: &str, ty: Ty) -> LocalId {
        self.locals.push(Local {
            name: name.to_string(),
            ty,
            return_failed: None,
            reusable_from: LocalId::MAX,
        });
        self.locals.len() - 1
    }
}

fn unknown_case(ty: &Ty, name: &str) -> String {
    if ty.case_count() == 0 {
        return format!("{ty} is not an enum");
    }
    let names = (0..ty.case_count())
        .map(|i| ty.case(i).0)
        .collect::<Vec<_>>();
    format!(
        "{ty} has no case `{name}`. Choose from {}",
        names.join(", ")
    )
}

/// Associate each arm with a declaration index before checking its body.
fn match_tags(ty: &Ty, arms: &[ast::Arm], span: Span) -> LResult<Vec<Option<usize>>> {
    if ty.case_count() == 0 {
        return Err(error(
            Code::TypeMismatch,
            span,
            format!("cannot match {ty}"),
        ));
    }
    let mut remaining = (0..ty.case_count())
        .map(|i| (ty.case(i).0, i))
        .gather::<BTreeMap<_, _>>();
    let mut tags = Vec::new();
    for (i, arm) in arms.iter().enumerate() {
        let name = arm.name.as_str();
        if name == "else" {
            if matches!(ty, Ty::Variant(_))
                || arm.binding.is_some()
                || i == 0
                || i + 1 != arms.len()
                || remaining.is_empty()
            {
                return Err(error(
                    Code::UnexpectedToken,
                    arm.span,
                    "use `else` last, after a named enum case and with at least one case left",
                ));
            }
            tags.push(None);
            return Ok(tags);
        }
        let Some(tag) = remaining.remove(name) else {
            if (0..ty.case_count()).any(|i| ty.case(i).0 == name) {
                return Err(error(
                    Code::UnexpectedToken,
                    arm.span,
                    format!("duplicate `{name}` arm"),
                ));
            }
            let mixed = matches!(ty, Ty::Variant(_))
                && arms.iter().any(|a| matches!(a.name.as_str(), "Ok" | "Err"))
                && arms
                    .iter()
                    .any(|a| matches!(a.name.as_str(), "Some" | "None"));
            return Err(error(
                if mixed {
                    Code::UnexpectedToken
                } else {
                    Code::TypeMismatch
                },
                arm.span,
                unknown_case(ty, name),
            ));
        };
        if ty.case(tag).1.is_some() != arm.binding.is_some() {
            let how = if arm.binding.is_some() {
                format!("`{name}` has no payload. Write `{name} => …`")
            } else {
                format!(
                    "name the payload, as in `{name}(value)`, or write `{name}(_)` to ignore it"
                )
            };
            return Err(error(Code::UnexpectedToken, arm.span, how));
        }
        tags.push(Some(tag));
    }
    if !remaining.is_empty() {
        // Keep the existing diagnostic code for results and options. A suggested
        // arm belongs in the message since only the author can fill in its body.
        let code = if matches!(ty, Ty::Named(_)) {
            Code::MissingCase
        } else {
            Code::UnexpectedToken
        };
        let missing = (0..ty.case_count())
            .map(|i| ty.case(i))
            .filter(|(name, _)| remaining.contains_key(name))
            .map(|(name, payload)| {
                let arg = if payload.is_some() { "(value)" } else { "" };
                format!("{name}{arg} => …")
            })
            .collect::<Vec<_>>()
            .join(", ");
        return Err(error(
            code,
            span,
            format!("missing cases of {ty}: {missing}"),
        ));
    }
    Ok(tags)
}

fn owned(id: LocalId, ty: &Ty) -> Operand {
    if ty.move_only() {
        Operand::Take(id)
    } else {
        Operand::Local(id)
    }
}

fn error(code: Code, span: Span, message: impl Into<String>) -> Option<Box<Diagnostic>> {
    Some(Box::new(Diagnostic::new(code, span, message)))
}

/// A local without a way inside.
fn whole(root: LocalId) -> Place {
    Place {
        root,
        path: Vec::new(),
    }
}

fn unknown_variable(name: &str, span: Span) -> Option<Box<Diagnostic>> {
    error(
        Code::UnknownVariable,
        span,
        format!("unknown variable `{name}`"),
    )
}
