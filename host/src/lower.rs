//! Type checking and lowering from the syntax tree to IR, in one pass.
//!
//! Evaluate in source order. Save a variable's value before a later call
//! can change it, even when named arguments put it last in the final call.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::ast::{self, Arg, Expr, ExprKind, FnDecl, TypeName};
use crate::diag::{Code, Diagnostic, Span};
use crate::interface::{Interface, Signature};
use crate::ir::{
    Argument, BinOp, Callee, Function, HostSig, Local, LocalId, MAX_FRAME, MAX_STRUCT, Mode,
    Module, Offset, Operand, Place, Rvalue, Stmt, Struct, Symbol, Ty,
};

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
}

/// Functions every program has. No other function or type may take their names.
pub const PRELUDE: [&str; 2] = ["print", "expect"];

/// What `expect` calls in the end, by the type it compares. The arguments are the
/// actual value, the expected one, and the name of the field they come from.
pub fn expectations() -> Vec<HostSig> {
    let compare = |ty: Ty| HostSig {
        name: format!("expect {ty}"),
        params: vec![ty.clone(), ty, Ty::String],
        ret: None,
    };
    [Ty::Int, Ty::Bool, Ty::String].map(compare).into()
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
    let mut types = match Types::new(path.clone(), file, false, hosts) {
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
            Some(main) if !main.params.is_empty() || main.ret.is_some() => {
                let message = "`main` must take no parameters and return no value";
                errors.push(Diagnostic::new(Code::InvalidMain, main.span, message));
            }
            Some(_) => {}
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
                    modes: vec![Mode::Value; host.params.len()],
                    params: (1..)
                        .zip(&host.params)
                        .map(|(position, ty)| (format!("#{position}"), ty.clone()))
                        .collect(),
                    ret: host.ret.clone(),
                },
            )
        })
        .collect();
    let scope = Scope {
        path,
        types,
        functions: sigs,
        hosts,
    };
    let mut strings = Vec::new();
    let mut functions = BTreeMap::new();
    let mut complete = true;
    for decl in decls {
        let (name, sig) = scope.functions.get_key_value(decl.name.as_str()).unwrap();
        let Some(sig) = sig else {
            complete = false;
            continue;
        };
        match lower_function(&scope, decl, sig, &mut strings, false) {
            Ok(function) => {
                functions.insert(name.clone(), function);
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
    };
    for test in file.tests.iter().filter(|_| tests) {
        match lower_function(&scope, test, &nothing, &mut strings, true) {
            Ok(function) => {
                functions.insert(test_name(&test.name).into(), function);
            }
            Err(error) => {
                complete = false;
                errors.extend(error.map(|error| *error));
            }
        }
    }
    if !complete || !errors.is_empty() {
        return Err(errors);
    }
    Ok(Module { functions, strings })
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
    Ok(Signature { params, modes, ret })
}

pub(crate) struct Types<'a> {
    pub local: BTreeMap<String, Rc<Struct>>,
    /// While publishing, distinguish a private type from a misspelling.
    private: Option<BTreeSet<&'a str>>,
    imports: BTreeMap<&'a str, (&'a Rc<str>, &'a Option<Interface>)>,
}

fn scalar(name: &str) -> Option<Ty> {
    match name {
        "Int" => Some(Ty::Int),
        "Bool" => Some(Ty::Bool),
        "String" => Some(Ty::String),
        _ => None,
    }
}

impl<'a> Types<'a> {
    /// Gather local declarations before looking up types in other modules.
    pub fn new(
        path: Rc<str>,
        file: &'a ast::File,
        public_only: bool,
        hosts: &[HostSig],
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut local = BTreeMap::new();
        let mut errors = Vec::new();
        let private = public_only.then(|| {
            file.structs
                .iter()
                .filter(|d| d.export.is_none())
                .map(|d| d.name.as_str())
                .collect::<BTreeSet<_>>()
        });
        for decl in &file.structs {
            if public_only && decl.export.is_none() {
                continue;
            }
            let name = &decl.name;
            if scalar(name).is_some()
                || PRELUDE.contains(&name.as_str())
                || local.contains_key(name)
                || private
                    .as_ref()
                    .is_some_and(|names| names.contains(name.as_str()))
                || file.functions.iter().any(|f| f.name == *name)
                || hosts.iter().any(|h| h.name == *name)
            {
                errors.push(Diagnostic::new(
                    Code::DuplicateName,
                    decl.span,
                    format!("the name `{name}` is already taken"),
                ));
                continue;
            }
            if decl.fields.is_empty() {
                errors.push(Diagnostic::new(
                    Code::EmptyStruct,
                    decl.span,
                    "a struct needs at least one field",
                ));
                continue;
            }
            let mut fields = Vec::new();
            for field in &decl.fields {
                if fields.iter().any(|(n, _)| *n == field.name) {
                    errors.push(Diagnostic::new(
                        Code::DuplicateName,
                        field.span,
                        format!("field `{}` is declared twice", field.name),
                    ));
                } else if let Some(ty) =
                    scalar(&field.ty.name).filter(|_| field.ty.qualifier.is_none())
                {
                    fields.push((field.name.clone(), ty));
                } else {
                    errors.push(Diagnostic::new(
                        Code::UnsupportedFeature,
                        field.ty.span,
                        "struct fields must be Int, Bool or String in this alpha",
                    ));
                }
            }
            let def = Struct::new(path.clone(), name.clone(), fields);
            let size = def.layout().size();
            if size > MAX_STRUCT {
                let message =
                    format!("`{name}` takes {size} bytes, and a struct at most {MAX_STRUCT}");
                errors.push(Diagnostic::new(Code::TooLarge, decl.span, message));
            }
            local.insert(name.clone(), Rc::new(def));
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Self {
            local,
            private,
            imports: BTreeMap::new(),
        })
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
        let name = &ty.name;
        if let Some((alias, at)) = &ty.qualifier {
            let (path, interface) = self.import(alias, *at)?;
            let Some(export) = interface.structs.iter().find(|s| s.def.name == *name) else {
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
                    format!("module `{path}` does not export a struct named `{name}`"),
                ));
            };
            return Ok(Ty::Struct(export.def.clone()));
        }
        if let Some(ty) = scalar(name) {
            return Ok(ty);
        }
        if let Some(def) = self.local.get(name) {
            return Ok(Ty::Struct(def.clone()));
        }
        if self
            .private
            .as_ref()
            .is_some_and(|names| names.contains(name.as_str()))
        {
            return Err(error(
                Code::PrivateType,
                ty.span,
                format!("export the struct `{name}` before using it in a public signature"),
            ));
        }
        Err(error(
            Code::UnknownType,
            ty.span,
            format!("unknown type `{name}`"),
        ))
    }

    fn constructor(&self, callee: &ast::Callee) -> bool {
        callee.is_type || (callee.qualifier.is_none() && self.local.contains_key(&callee.name))
    }
}

fn field(ty: &Ty, name: &str, span: Span) -> LResult<(usize, Ty)> {
    if let Ty::Struct(def) = ty
        && let Some((index, (_, ty))) = def.fields.iter().enumerate().find(|(_, (n, _))| n == name)
    {
        return Ok((index, ty.clone()));
    }
    Err(error(
        Code::UnknownField,
        span,
        format!("{ty} has no field `{name}`"),
    ))
}

fn project(root: LocalId, mut ty: Ty, fields: &[(&str, Span)]) -> LResult<(Place, Ty)> {
    let mut path = Vec::with_capacity(fields.len());
    for &(name, span) in fields {
        let (index, next) = field(&ty, name, span)?;
        path.push(index);
        ty = next;
    }
    Ok((Place { root, path }, ty))
}

fn lower_function(
    scope: &Scope,
    decl: &FnDecl,
    sig: &Signature,
    strings: &mut Vec<Rc<str>>,
    test: bool,
) -> LResult<Function> {
    if test && !checks_something(&decl.body) {
        let message = "this test has no `expect`, so it cannot fail";
        return Err(error(Code::UselessTest, decl.span, message));
    }
    let mut lower = FnLower {
        test,
        scope,
        origin: decl.span,
        name: &decl.name,
        sig,
        strings,
        callees: Vec::new(),
        locals: Vec::new(),
        scopes: vec![Vec::new()],
        reservations: Vec::new(),
        discards: Vec::new(),
    };
    for (name, ty) in &sig.params {
        lower.declare(name, ty.clone());
    }
    let body = lower.block(&decl.body)?;
    if sig.ret.is_some() && !always_returns(&decl.body) {
        let message = format!(
            "`{}` can reach the end of its body without returning a value",
            decl.name
        );
        return Err(error(Code::MissingReturn, decl.span, message));
    }
    let function = Function {
        exported: decl.export.is_some(),
        origin: decl.span,
        param_modes: sig.modes.clone(),
        locals: lower.locals,
        callees: lower.callees,
        ret: sig.ret.clone(),
        body,
    };
    let frame = function.frame();
    if frame > MAX_FRAME {
        let message = format!(
            "`{}` keeps {frame} bytes in variables, and a function at most {MAX_FRAME}",
            decl.name
        );
        return Err(error(Code::TooLarge, decl.span, message));
    }
    Ok(function)
}

/// A structural check: a block returns when it contains a `return`, or an
/// `if` whose branches both return. Loops never count.
fn always_returns(stmts: &[ast::Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        ast::Stmt::Return { .. } => true,
        ast::Stmt::If {
            then_body,
            else_body,
            ..
        } => always_returns(then_body) && always_returns(else_body),
        ast::Stmt::Let { .. }
        | ast::Stmt::Assign { .. }
        | ast::Stmt::While { .. }
        | ast::Stmt::Expr(_) => false,
    })
}

/// Whether an `expect` stands anywhere in these statements.
fn checks_something(stmts: &[ast::Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        ast::Stmt::Expr(expr) => {
            matches!(&expr.kind, ExprKind::Call { callee, .. } if is_expect(callee))
        }
        ast::Stmt::If {
            then_body,
            else_body,
            ..
        } => checks_something(then_body) || checks_something(else_body),
        ast::Stmt::While { body, .. } => checks_something(body),
        ast::Stmt::Let { .. } | ast::Stmt::Assign { .. } | ast::Stmt::Return { .. } => false,
    })
}

fn is_expect(callee: &ast::Callee) -> bool {
    !callee.is_type && callee.qualifier.is_none() && callee.name == "expect"
}

struct FnLower<'a> {
    /// Whether this is a test, where `expect` may be used.
    test: bool,
    scope: &'a Scope<'a>,
    origin: Span,
    name: &'a str,
    sig: &'a Signature,
    strings: &'a mut Vec<Rc<str>>,
    callees: Vec<Symbol>,
    locals: Vec<Local>,
    /// Visible variables, innermost block last.
    scopes: Vec<Vec<(String, LocalId)>>,
    /// Borrows in arguments already evaluated, including enclosing calls.
    reservations: Vec<(Place, bool)>,
    /// Locals that take results nobody looks at, one for each type.
    discards: Vec<LocalId>,
}

impl<'a> FnLower<'a> {
    fn block(&mut self, stmts: &[ast::Stmt]) -> LResult<Vec<Stmt>> {
        self.scopes.push(Vec::new());
        let mut out = Vec::new();
        for stmt in stmts {
            self.stmt(stmt, &mut out)?;
        }
        self.scopes.pop();
        Ok(out)
    }

    fn stmt(&mut self, stmt: &ast::Stmt, out: &mut Vec<Stmt>) -> LResult<()> {
        match stmt {
            ast::Stmt::Let {
                name,
                span,
                ty,
                value,
            } => {
                if self.lookup(name).is_some() {
                    let message = format!("a variable named `{name}` is already visible here");
                    return Err(error(Code::DuplicateName, *span, message));
                }
                let declared_ty = ty
                    .as_ref()
                    .map(|ty| self.scope.types.resolve(ty))
                    .transpose()?;
                let (rvalue, value_ty) = self.rvalue(value, out)?;
                if let Some(declared) = declared_ty
                    && declared != value_ty
                {
                    let message = format!(
                        "`{name}` is declared as {}, but its value is {}",
                        declared, value_ty
                    );
                    return Err(error(Code::TypeMismatch, value.span, message));
                }
                let dst = self.declare(name, value_ty);
                out.push(Stmt::Assign { dst, value: rvalue });
            }
            ast::Stmt::Assign { target, value } => {
                let (base, fields) = target.projection();
                let ExprKind::Var(name) = &base.kind else {
                    unreachable!("the parser requires a variable")
                };
                let Some(dst) = self.lookup(name) else {
                    return Err(unknown_variable(name, base.span));
                };
                self.writable(dst, base.span)?;
                if let Some((name, _)) = fields.last() {
                    let (place, ty) = project(dst, self.locals[dst].ty.clone(), &fields)?;
                    let value = self.typed_operand(value, ty, &format!("field `{name}`"), out)?;
                    out.push(Stmt::SetField { place, value });
                    return Ok(());
                }
                let (rvalue, value_ty) = self.rvalue(value, out)?;
                let ty = &self.locals[dst].ty;
                if *ty != value_ty {
                    let message =
                        format!("cannot assign {} to `{name}`, which is {}", value_ty, ty);
                    return Err(error(Code::TypeMismatch, value.span, message));
                }
                out.push(Stmt::Assign { dst, value: rvalue });
            }
            ast::Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let cond = self.condition(cond, "if", out)?;
                let then_body = self.block(then_body)?;
                let else_body = self.block(else_body)?;
                out.push(Stmt::If {
                    cond,
                    then_body,
                    else_body,
                });
            }
            ast::Stmt::While { cond, body } => {
                // The condition is lowered inside the loop so it reruns before
                // every iteration.
                let mut looped = Vec::new();
                let cond = self.condition(cond, "while", &mut looped)?;
                looped.push(Stmt::If {
                    cond,
                    then_body: Vec::new(),
                    else_body: vec![Stmt::Break],
                });
                looped.extend(self.block(body)?);
                out.push(Stmt::Loop(looped));
            }
            ast::Stmt::Return { span, value } => {
                let name = self.name;
                let value = match (value, &self.sig.ret) {
                    (None, None) => None,
                    (Some(value), Some(ret)) => {
                        let (operand, ty) = self.operand(value, out)?;
                        if ty != *ret {
                            let message =
                                format!("`{name}` returns {}, but this value is {}", ret, ty);
                            return Err(error(Code::TypeMismatch, value.span, message));
                        }
                        Some(operand)
                    }
                    (Some(value), None) => {
                        let message =
                            format!("`{name}` returns no value, but this `return` has one");
                        return Err(error(Code::ReturnValue, value.span, message));
                    }
                    (None, Some(ret)) => {
                        let message =
                            format!("`{name}` returns {}, so `return` needs a value", ret);
                        return Err(error(Code::ReturnValue, *span, message));
                    }
                };
                out.push(Stmt::Return(value));
            }
            ast::Stmt::Expr(expr) => match &expr.kind {
                ExprKind::Call { callee, args } if !self.scope.types.constructor(callee) => {
                    self.call_stmt(callee, args, expr.span, out)?
                }
                ExprKind::Field(..)
                | ExprKind::Call { .. }
                | ExprKind::Int(_)
                | ExprKind::Bool(_)
                | ExprKind::Str(_)
                | ExprKind::Var(_)
                | ExprKind::Neg(_)
                | ExprKind::Not(_)
                | ExprKind::Binary(..) => {
                    self.operand(expr, out)?;
                }
            },
        }
        Ok(())
    }

    fn condition(&mut self, cond: &Expr, keyword: &str, out: &mut Vec<Stmt>) -> LResult<Operand> {
        let (operand, ty) = self.operand(cond, out)?;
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
        if callee.qualifier.is_none() && callee.name == "print" {
            let values = self.print_arguments(args, span, out)?;
            out.push(Stmt::Print(values));
            return Ok(());
        }
        if is_expect(callee) {
            return self.expect(args, span, out);
        }
        let (target, sig) = self.function(callee)?;
        let args = self.arguments(callee, &sig.params, &sig.modes, args, span, out)?;
        let span = Offset::between(self.origin, span);
        // A native call needs room for a struct it returns, also when nobody
        // looks at it. As a variable it counts towards the size of the function.
        let ignored = sig.ret.clone().filter(|ty| matches!(ty, Ty::Struct(_)));
        out.push(match ignored {
            Some(ty) => Stmt::Assign {
                dst: self.discard(ty),
                value: Rvalue::Call {
                    callee: target,
                    args,
                    span,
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

    /// Nothing reads these, so calls with the same type of result share one.
    fn discard(&mut self, ty: Ty) -> LocalId {
        let known = self.discards.iter().find(|id| self.locals[**id].ty == ty);
        if let Some(id) = known {
            return *id;
        }
        let id = self.temp(ty);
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
        let (actual, ty) = self.operand(actual, out)?;
        let (wanted, wanted_ty) = self.operand(expected, out)?;
        if ty != wanted_ty {
            let message = format!("the actual value is {ty}, but this is {wanted_ty}");
            return Err(error(Code::TypeMismatch, expected.span, message));
        }
        let Ty::Struct(def) = &ty else {
            self.compare(&ty, actual, wanted, "", span, out);
            return Ok(());
        };
        for (index, (field, ty)) in def.fields.iter().enumerate() {
            let mut read = |of: Operand| {
                let Operand::Local(base) = of else {
                    unreachable!("struct operands are locals")
                };
                let dst = self.temp(ty.clone());
                let value = Rvalue::Field(Place {
                    root: base,
                    path: vec![index],
                });
                out.push(Stmt::Assign { dst, value });
                Operand::Local(dst)
            };
            let (actual, wanted) = (read(actual), read(wanted));
            self.compare(ty, actual, wanted, field, span, out);
        }
        Ok(())
    }

    fn compare(
        &mut self,
        ty: &Ty,
        actual: Operand,
        expected: Operand,
        field: &str,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let host = match ty {
            Ty::Int => 0,
            Ty::Bool => 1,
            Ty::String => 2,
            Ty::Struct(_) => unreachable!("fields are scalars"),
        };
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
            ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Str(_) => true,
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
            let (operand, ty) = self.value_before(&arg.value, position < last_write, out)?;
            if matches!(ty, Ty::Struct(_)) {
                return Err(error(
                    Code::UnsupportedFeature,
                    arg.value.span,
                    "print the individual fields of a struct",
                ));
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
                if interface.structs.iter().any(|s| s.def.name == name) {
                    return Err(error(
                        Code::WrongExportKind,
                        callee.span,
                        format!("`{name}` is a struct. Construct it as `{alias}::{name}(...)`"),
                    ));
                }
                let message = format!("module `{path}` does not export `{name}`");
                return Err(error(Code::NotExported, callee.span, message));
            };
            (path, Rc::from(name), &export.signature)
        } else if let Some((name, sig)) = self.scope.functions.get_key_value(name) {
            (self.scope.path, name.clone(), sig.as_ref().ok_or(None)?)
        } else {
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

    fn writable(&self, id: LocalId, span: Span) -> LResult<()> {
        if self.sig.modes.get(id) == Some(&Mode::Read) {
            let name = &self.locals[id].name;
            return Err(error(
                Code::ReadOnly,
                span,
                format!("`{name}` is a read-only parameter"),
            ));
        }
        Ok(())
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

    fn borrow(&mut self, arg: &Arg, start: usize) -> LResult<(Argument, Ty)> {
        let (base, fields) = arg.value.projection();
        let span = base.span;
        let ExprKind::Var(name) = &base.kind else {
            return Err(error(
                Code::InvalidBorrow,
                span,
                "borrow a variable or one of its fields",
            ));
        };
        let root = self
            .lookup(name)
            .ok_or_else(|| unknown_variable(name, span))?;
        let (place, ty) = project(root, self.locals[root].ty.clone(), &fields)?;
        let mutable = arg.mode == Mode::Mut;
        // A nested call finishes before this call starts. It may read a
        // reservation but must leave the entire root unchanged.
        if mutable {
            self.writable(root, span)?;
            if self.reservations[..start]
                .iter()
                .any(|(p, _)| p.root == root)
            {
                let message = format!("`{name}` is reserved by an earlier argument");
                return Err(error(Code::BorrowConflict, span, message));
            }
        }
        if self.reservations[start..]
            .iter()
            .any(|(p, writes)| (mutable || *writes) && place.overlaps(p))
        {
            let message = format!("overlapping borrows of `{name}` require two readers");
            return Err(error(Code::BorrowConflict, span, message));
        }
        self.reservations.push((place.clone(), mutable));
        Ok((Argument::Borrow { place, mutable }, ty))
    }

    /// Evaluates arguments in the order written and returns them in
    /// parameter order.
    fn arguments(
        &mut self,
        callee: &ast::Callee,
        params: &[(String, Ty)],
        modes: &[Mode],
        args: &[Arg],
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<Vec<Argument>> {
        let function = &callee.name;
        let fields = self.scope.types.constructor(callee);
        let start = self.reservations.len();
        let mut slots = vec![None; params.len()];
        let last_write = args
            .iter()
            .rposition(|arg| arg.value.may_write)
            .unwrap_or(0);
        for (position, arg) in args.iter().enumerate() {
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
            Self::check_mode(arg, if fields { Mode::Value } else { modes[index] }, param)?;
            let (operand, ty) = if arg.mode == Mode::Value {
                let (value, ty) = self.value_before(&arg.value, position < last_write, out)?;
                (Argument::Value(value), ty)
            } else {
                self.borrow(arg, start)?
            };
            if ty != *param_ty {
                let message = format!(
                    "argument `{param}` of `{}` expects {}, found {}",
                    function, param_ty, ty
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
        self.value_before(expr, false, out)
    }

    fn value_before(
        &mut self,
        expr: &Expr,
        later_write: bool,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Operand, Ty)> {
        let (rvalue, ty) = self.rvalue(expr, out)?;
        if let Rvalue::Use(operand) = rvalue
            && !(later_write && matches!(expr.kind, ExprKind::Var(_)))
        {
            return Ok((operand, ty));
        }
        let dst = self.temp(ty.clone());
        out.push(Stmt::Assign { dst, value: rvalue });
        Ok((Operand::Local(dst), ty))
    }

    fn rvalue(&mut self, expr: &Expr, out: &mut Vec<Stmt>) -> LResult<(Rvalue, Ty)> {
        let span = expr.span;
        Ok(match &expr.kind {
            ExprKind::Int(n) => (Rvalue::Use(Operand::Int(*n)), Ty::Int),
            ExprKind::Bool(b) => (Rvalue::Use(Operand::Bool(*b)), Ty::Bool),
            ExprKind::Str(text) => {
                self.strings.push(text.as_str().into());
                (
                    Rvalue::Use(Operand::Str(self.strings.len() - 1)),
                    Ty::String,
                )
            }
            ExprKind::Var(name) => {
                let id = self
                    .lookup(name)
                    .ok_or_else(|| unknown_variable(name, span))?;
                (Rvalue::Use(Operand::Local(id)), self.locals[id].ty.clone())
            }
            ExprKind::Field(..) => {
                let (base, fields) = expr.projection();
                let (operand, ty) = self.operand(base, out)?;
                let Operand::Local(root) = operand else {
                    let (name, at) = fields[0];
                    return Err(error(
                        Code::UnknownField,
                        at,
                        format!("{ty} has no field `{name}`"),
                    ));
                };
                let (place, ty) = project(root, ty, &fields)?;
                (Rvalue::Field(place), ty)
            }
            ExprKind::Neg(inner) => {
                let operand = self.typed_operand(inner, Ty::Int, "unary `-`", out)?;
                let span = Offset::between(self.origin, span);
                (Rvalue::Neg { operand, span }, Ty::Int)
            }
            ExprKind::Not(inner) => {
                let operand = self.typed_operand(inner, Ty::Bool, "`not`", out)?;
                (Rvalue::Not(operand), Ty::Bool)
            }
            ExprKind::Binary(op @ (ast::BinOp::And | ast::BinOp::Or), lhs, rhs) => {
                (self.short_circuit(*op, lhs, rhs, out)?, Ty::Bool)
            }
            ExprKind::Binary(op, lhs, rhs) => self.binary(*op, lhs, rhs, span, out)?,
            ExprKind::Call { callee, args } => {
                let name = &callee.name;
                if callee.qualifier.is_none() && name == "print" {
                    return Err(error(
                        Code::NoValue,
                        span,
                        "`print` returns no value, so its result cannot be used",
                    ));
                }
                if is_expect(callee) {
                    let message = "`expect` returns no value, so its result cannot be used";
                    return Err(error(Code::NoValue, span, message));
                }
                if self.scope.types.constructor(callee) {
                    let ty = self.scope.types.resolve(callee)?;
                    let Ty::Struct(def) = &ty else {
                        unreachable!("a constructor names a struct")
                    };
                    let fields = self
                        .arguments(callee, &def.fields, &[], args, span, out)?
                        .into_iter()
                        .map(|arg| arg.value())
                        .collect();
                    return Ok((
                        Rvalue::Struct {
                            def: def.clone(),
                            fields,
                        },
                        ty,
                    ));
                }
                let (target, sig) = self.function(callee)?;
                let args = self.arguments(callee, &sig.params, &sig.modes, args, span, out)?;
                let Some(ty) = sig.ret.clone() else {
                    let message =
                        format!("`{name}` returns no value, so its result cannot be used");
                    return Err(error(Code::NoValue, span, message));
                };
                let span = Offset::between(self.origin, span);
                (
                    Rvalue::Call {
                        callee: target,
                        args,
                        span,
                    },
                    ty,
                )
            }
        })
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

    fn binary(
        &mut self,
        op: ast::BinOp,
        lhs: &Expr,
        rhs: &Expr,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> LResult<(Rvalue, Ty)> {
        let (lhs, lhs_ty) = self.value_before(lhs, rhs.may_write, out)?;
        let (rhs, rhs_ty) = self.operand(rhs, out)?;
        let symbol = op.symbol();
        let (op, ty) = match op {
            ast::BinOp::Add => (BinOp::Add, Ty::Int),
            ast::BinOp::Sub => (BinOp::Sub, Ty::Int),
            ast::BinOp::Mul => (BinOp::Mul, Ty::Int),
            ast::BinOp::Div => (BinOp::Div, Ty::Int),
            ast::BinOp::Rem => (BinOp::Rem, Ty::Int),
            ast::BinOp::Lt => (BinOp::Lt, Ty::Bool),
            ast::BinOp::Le => (BinOp::Le, Ty::Bool),
            ast::BinOp::Gt => (BinOp::Gt, Ty::Bool),
            ast::BinOp::Ge => (BinOp::Ge, Ty::Bool),
            ast::BinOp::Eq => (BinOp::Eq, Ty::Bool),
            ast::BinOp::Ne => (BinOp::Ne, Ty::Bool),
            ast::BinOp::And | ast::BinOp::Or => unreachable!("lowered by short_circuit"),
        };
        let equality = matches!(op, BinOp::Eq | BinOp::Ne);
        let valid = if equality {
            lhs_ty == rhs_ty && matches!(lhs_ty, Ty::Int | Ty::Bool)
        } else {
            lhs_ty == Ty::Int && rhs_ty == Ty::Int
        };
        if !valid {
            let strings = equality && lhs_ty == Ty::String && rhs_ty == Ty::String;
            let code = if strings {
                Code::UnsupportedFeature
            } else {
                Code::TypeMismatch
            };
            let message = if strings {
                format!("`{symbol}` on String is not supported in this alpha")
            } else if equality {
                format!(
                    "`{symbol}` compares two Int or two Bool values, found {} and {}",
                    lhs_ty, rhs_ty
                )
            } else {
                format!(
                    "`{symbol}` expects Int operands, found {} and {}",
                    lhs_ty, rhs_ty
                )
            };
            return Err(error(code, span, message));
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
        let (operand, ty) = self.operand(expr, out)?;
        if ty != expected {
            let message = format!("{what} expects {}, found {}", expected, ty);
            return Err(error(Code::TypeMismatch, expr.span, message));
        }
        Ok(operand)
    }

    fn lookup(&self, name: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.iter().rev())
            .find(|(n, _)| n == name)
            .map(|(_, id)| *id)
    }

    fn declare(&mut self, name: &str, ty: Ty) -> LocalId {
        let id = self.push_local(name, ty);
        self.scopes
            .last_mut()
            .expect("a function always has a scope")
            .push((name.to_string(), id));
        id
    }

    fn temp(&mut self, ty: Ty) -> LocalId {
        self.push_local("tmp", ty)
    }

    fn push_local(&mut self, name: &str, ty: Ty) -> LocalId {
        self.locals.push(Local {
            name: name.to_string(),
            ty,
        });
        self.locals.len() - 1
    }
}

fn error(code: Code, span: Span, message: impl Into<String>) -> Option<Box<Diagnostic>> {
    Some(Box::new(Diagnostic::new(code, span, message)))
}

fn unknown_variable(name: &str, span: Span) -> Option<Box<Diagnostic>> {
    error(
        Code::UnknownVariable,
        span,
        format!("unknown variable `{name}`"),
    )
}
