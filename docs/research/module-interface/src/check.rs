//! Checks one module. Other modules are visible only through [`Env`], which holds
//! published interfaces, so nothing here can read another module's code.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ast::{self, Expr, Kind, Stmt};
use crate::interface::{FnSig, FnTy, Interface, Mode, Names, Needs, ParamSig, StructSig, Ty};
use crate::lexer;

/// Set by the agent token eval to try calls without `&` and `&mut`: the parameter decides.
pub static IMPLICIT_BORROWS: AtomicBool = AtomicBool::new(false);

/// Published interfaces by module path.
pub trait Env {
    fn interface(&self, path: &str) -> Option<&Interface>;
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diag {
    pub line: u32,
    pub code: &'static str,
    pub message: String,
}

pub struct Checked {
    pub diags: Vec<Diag>,
    /// Every published item this result relied on, with its hash. 0 means "absent".
    pub deps: BTreeMap<(String, String), u64>,
    /// What each function's body actually uses, through private helpers.
    pub uses: HashMap<String, Needs>,
}

pub fn check(path: &str, ast: &ast::Module, env: &dyn Env) -> Checked {
    let names = Names::new(path, ast);
    let local = names.interface(true);
    let mut c = Checker {
        env,
        names,
        local,
        diags: vec![],
        deps: BTreeMap::new(),
        vars: vec![],
        reserved: vec![],
        depth: 0,
        uses: Use::default(),
        all_uses: HashMap::new(),
        deferred: vec![],
        ret: Ty::Unit,
    };
    c.imports();
    c.structs();
    for f in &ast.fns {
        c.function(f);
    }
    c.permissions();
    let uses = c
        .all_uses
        .keys()
        .map(|n| (n.clone(), c.closure(&c.all_uses[n].needs)))
        .collect();
    c.examples();
    c.diags.sort();
    Checked {
        diags: c.diags,
        deps: c.deps,
        uses,
    }
}

struct Checker<'e, 'm, 'a> {
    env: &'e dyn Env,
    names: Names<'m, 'a>,
    local: Interface,
    diags: Vec<Diag>,
    deps: BTreeMap<(String, String), u64>,
    vars: Vec<Var<'a>>,
    reserved: Vec<Reserved>,
    depth: u32,
    uses: Use,
    all_uses: HashMap<String, Use>,
    /// Function values given where a smaller set of permissions is allowed.
    deferred: Vec<(u32, Needs, Needs)>,
    ret: Ty,
}

struct Var<'a> {
    name: &'a str,
    ty: Ty,
    mode: Mode,
    /// The line that moved it away.
    moved: Option<u32>,
}

/// A place an earlier argument of a pending call has borrowed.
struct Reserved {
    path: Vec<String>,
    mutable: bool,
    depth: u32,
}

/// What a body uses directly, and which call brought each service in.
#[derive(Clone, Default)]
struct Use {
    needs: Needs,
    via: BTreeMap<String, String>,
}

/// Storage named by an expression. An empty path is a temporary.
struct Place {
    path: Vec<String>,
    ty: Ty,
    mode: Mode,
}

type Bindings = BTreeMap<String, Needs>;

impl<'a> Checker<'_, '_, 'a> {
    fn error(&mut self, code: &'static str, line: u32, message: impl Into<String>) {
        self.diags.push(Diag {
            line,
            code,
            message: message.into(),
        });
    }

    // ---- Names and other modules ----

    fn imports(&mut self) {
        for i in &self.names.ast.imports {
            let found = self.env.interface(&i.path).is_some();
            self.deps
                .insert((i.path.clone(), String::new()), found as u64);
            if !found {
                self.error("N002", i.line, format!("no module `{}`", i.path));
            }
        }
    }

    fn struct_sig(&mut self, module: &str, name: &str) -> Option<Arc<StructSig>> {
        if module == &*self.names.module {
            return self.local.structs.get(name).cloned();
        }
        let sig = self
            .env
            .interface(module)
            .and_then(|i| i.structs.get(name))
            .cloned();
        let hash = sig.as_ref().map_or(0, |s| s.hash);
        self.deps.insert((module.into(), format!("::{name}")), hash);
        sig
    }

    fn fn_sig(&mut self, module: &str, name: &str) -> Option<Arc<FnSig>> {
        if module == &*self.names.module {
            return self.local.fns.get(name).cloned();
        }
        let sig = self
            .env
            .interface(module)
            .and_then(|i| i.fns.get(name))
            .cloned();
        let hash = sig.as_ref().map_or(0, |s| s.hash);
        self.deps.insert((module.into(), format!("#{name}")), hash);
        sig
    }

    fn module_of(&self, alias: Option<&str>) -> Option<Arc<str>> {
        match alias {
            None => Some(self.names.module.clone()),
            Some(a) => self.names.aliases.get(a).cloned(),
        }
    }

    // ---- Declarations ----

    fn structs(&mut self) {
        let ast = self.names.ast;
        for s in &ast.structs {
            let moves = self.contains_move_only(s.name, &mut vec![]);
            if moves && !s.move_only {
                if s.exported {
                    let hint = format!(
                        "`{}` holds a move-only field; declare it `move struct`",
                        s.name
                    );
                    self.error("O005", s.line, hint);
                }
                let mut sig = (*self.local.structs[s.name]).clone();
                sig.move_only = true;
                self.local.structs.insert(s.name.into(), Arc::new(sig));
            }
        }
        for s in &ast.structs {
            let sig = self.local.structs[s.name].clone();
            for f in &sig.fields {
                self.known_type(&f.ty, s.line, s.exported && !s.opaque);
            }
            self.defaults(&s.fields, &sig.fields, s.exported && !s.opaque, s.line);
            let needs = std::mem::take(&mut self.uses).needs;
            if needs != Needs::default() {
                self.error("P001", s.line, "a field default cannot use a permission");
            }
        }
    }

    fn contains_move_only(&mut self, name: &str, seen: &mut Vec<String>) -> bool {
        let Some(sig) = self.local.structs.get(name).cloned() else {
            return false;
        };
        if sig.move_only || seen.iter().any(|s| s == name) {
            return sig.move_only;
        }
        seen.push(name.into());
        sig.fields.iter().any(|f| {
            let mut ty = &f.ty;
            while let Ty::Array(inner) = ty {
                ty = inner;
            }
            match ty {
                Ty::Named(m, n) if **m == *self.names.module => self.contains_move_only(n, seen),
                other => !self.is_copy(other),
            }
        })
    }

    fn is_copy(&mut self, ty: &Ty) -> bool {
        match ty {
            Ty::Array(inner) => self.is_copy(inner),
            Ty::Named(m, n) => self.struct_sig(m, n).is_none_or(|s| !s.move_only),
            _ => true,
        }
    }

    /// Reports a type that does not exist, or a private one in a public declaration.
    fn known_type(&mut self, ty: &Ty, line: u32, public: bool) {
        match ty {
            Ty::Array(inner) => self.known_type(inner, line, public),
            Ty::Fn(f) => {
                for (_, p) in &f.params {
                    self.known_type(p, line, public);
                }
                self.known_type(&f.ret, line, public);
            }
            Ty::Named(m, n) => {
                if self.struct_sig(m, n).is_none() {
                    self.error("N001", line, format!("`{m}` has no exported type `{n}`"));
                } else if public && **m == *self.names.module && !self.exports(n) {
                    self.error(
                        "I001",
                        line,
                        format!("a public declaration names private type `{n}`"),
                    );
                }
            }
            _ => {}
        }
    }

    fn exports(&self, name: &str) -> bool {
        let ast = self.names.ast;
        ast.structs.iter().any(|s| s.name == name && s.exported)
            || ast.fns.iter().any(|f| f.name == name && f.exported)
    }

    fn defaults(
        &mut self,
        params: &'_ [ast::Param<'a>],
        sigs: &[ParamSig],
        public: bool,
        line: u32,
    ) {
        for (p, sig) in params.iter().zip(sigs) {
            let Some(d) = &p.default else { continue };
            if public && let Some(name) = self.private_name(&d.value) {
                let hint =
                    format!("a public default uses private `{name}`; callers could not write it");
                self.error("I002", line, hint);
            }
            let ty = self.value(&d.value, Some(&sig.ty));
            self.assign(&sig.ty, &ty, d.value.line, &mut Bindings::new());
        }
    }

    fn private_name(&self, e: &Expr<'a>) -> Option<&'a str> {
        match &e.kind {
            Kind::Name {
                module: None, name, ..
            } => (!self.exports(name)).then_some(name),
            Kind::Call { callee, args } => self
                .private_name(callee)
                .or_else(|| args.iter().find_map(|a| self.private_name(&a.1))),
            Kind::Array(items) => items.iter().find_map(|i| self.private_name(i)),
            Kind::Neg(x) | Kind::Not(x) | Kind::Field(x, _) => self.private_name(x),
            Kind::Binary(_, a, b) | Kind::Index(a, b) => {
                self.private_name(a).or_else(|| self.private_name(b))
            }
            _ => None,
        }
    }

    fn function(&mut self, f: &ast::Func<'a>) {
        let sig = self.local.fns[f.name].clone();
        self.uses = Use::default();
        self.vars.clear();
        for p in &sig.params {
            self.known_type(&p.ty, f.line, f.exported);
        }
        self.known_type(&sig.ret, f.line, f.exported);
        self.defaults(&f.params, &sig.params, f.exported, f.line);
        for (p, s) in f.params.iter().zip(&sig.params) {
            self.vars.push(Var {
                name: p.name,
                ty: s.ty.clone(),
                mode: s.mode,
                moved: None,
            });
        }
        self.ret = sig.ret.clone();
        self.block(&f.body);
        self.all_uses
            .insert(f.name.into(), std::mem::take(&mut self.uses));
    }

    // ---- Permissions ----

    /// Replaces private functions by what they use, until nothing is added.
    fn closure(&self, start: &Needs) -> Needs {
        let mut out = start.clone();
        let mut queue: Vec<String> = out.fns.iter().cloned().collect();
        while let Some(name) = queue.pop() {
            let Some(u) = self.all_uses.get(&name) else {
                continue;
            };
            out.services.extend(u.needs.services.iter().cloned());
            queue.extend(
                u.needs
                    .fns
                    .iter()
                    .filter(|f| out.fns.insert((*f).clone()))
                    .cloned(),
            );
        }
        out.fns.clear();
        out
    }

    fn permissions(&mut self) {
        for f in &self.names.ast.fns {
            let sig = self.local.fns[f.name].clone();
            if sig.inferred {
                continue;
            }
            let used = self.closure(&self.all_uses[f.name].needs);
            for s in used.services.difference(&sig.needs.services) {
                let path = self.witness(f.name, s);
                self.error(
                    "P001",
                    f.line,
                    format!("`{}` needs {{{s}}}: {path}. Add it to `needs`", f.name),
                );
            }
            for v in used.vars.difference(&sig.needs.vars) {
                self.error(
                    "P001",
                    f.line,
                    format!("`{}` runs a callback; add `needs {v}`", f.name),
                );
            }
        }
        for (line, actual, allowed) in std::mem::take(&mut self.deferred) {
            for s in self.closure(&actual).services.difference(&allowed.services) {
                self.error("P001", line, format!("this callback also needs {{{s}}}"));
            }
        }
    }

    /// The shortest call path from a function to a service.
    fn witness(&self, from: &str, service: &str) -> String {
        let mut paths = std::collections::VecDeque::from([vec![from.to_string()]]);
        let mut seen = vec![from.to_string()];
        while let Some(path) = paths.pop_front() {
            let u = &self.all_uses[path.last().unwrap()];
            if let Some(via) = u.via.get(service) {
                return format!("{} -> {via}", path.join(" -> "));
            }
            for next in &u.needs.fns {
                if !seen.contains(next) {
                    seen.push(next.clone());
                    paths.push_back([&path[..], std::slice::from_ref(next)].concat());
                }
            }
        }
        from.into()
    }

    fn spend(&mut self, needs: &Needs, via: &str) {
        for s in &needs.services {
            self.uses.via.entry(s.clone()).or_insert_with(|| via.into());
            self.uses.needs.services.insert(s.clone());
        }
        self.uses.needs.vars.extend(needs.vars.iter().cloned());
        self.uses.needs.fns.extend(needs.fns.iter().cloned());
    }

    // ---- Statements ----

    /// Returns whether control never reaches the end.
    fn block(&mut self, body: &[Stmt<'a>]) -> bool {
        let depth = self.vars.len();
        let mut returned = false;
        for s in body {
            returned |= self.stmt(s);
        }
        self.vars.truncate(depth);
        returned
    }

    fn stmt(&mut self, s: &Stmt<'a>) -> bool {
        match s {
            Stmt::Let { name, ty, value } => {
                let declared = ty.as_ref().map(|t| self.names.ty(t));
                if let Some(t) = &declared {
                    self.known_type(t, value.line, false);
                }
                let actual = self.value(value, declared.as_ref());
                if let Some(t) = &declared {
                    self.assign(t, &actual, value.line, &mut Bindings::new());
                }
                let ty = declared.unwrap_or(actual);
                self.vars.push(Var {
                    name,
                    ty,
                    mode: Mode::Own,
                    moved: None,
                });
            }
            Stmt::Assign { place, value } => {
                let whole = match place.kind {
                    Kind::Name {
                        module: None, name, ..
                    } => self.var(name),
                    _ => None,
                };
                let target = match whole {
                    // Assigning a whole variable is allowed after it moved away.
                    Some(i) => {
                        let v = &self.vars[i];
                        Place {
                            path: vec![],
                            ty: v.ty.clone(),
                            mode: v.mode,
                        }
                    }
                    None => match self.place(place) {
                        Some(p) => p,
                        None => return false,
                    },
                };
                let actual = self.value(value, Some(&target.ty));
                self.assign(&target.ty, &actual, value.line, &mut Bindings::new());
                if target.mode == Mode::Ref {
                    self.error(
                        "O004",
                        place.line,
                        "this parameter is `&`, so it can only be read",
                    );
                }
                if let Some(i) = whole {
                    self.vars[i].moved = None;
                }
            }
            Stmt::If { cond, then, other } => {
                self.expect(cond, &Ty::Bool);
                let before = self.moves();
                let then_returns = self.block(then);
                let after_then = self.moves();
                self.restore(&before);
                let other_returns = self.block(other);
                if other_returns {
                    self.restore(&after_then);
                } else if !then_returns {
                    for (v, m) in self.vars.iter_mut().zip(after_then) {
                        v.moved = v.moved.or(m);
                    }
                }
                return then_returns && other_returns;
            }
            Stmt::While { cond, body } => {
                self.expect(cond, &Ty::Bool);
                let before = self.moves();
                if !self.block(body) {
                    for (i, was) in before.iter().enumerate() {
                        if let (None, Some(line)) = (was, self.vars[i].moved) {
                            let name = self.vars[i].name;
                            self.error(
                                "O002",
                                line,
                                format!("the next pass would use `{name}` after it moved"),
                            );
                            self.vars[i].moved = None;
                        }
                    }
                } else {
                    self.restore(&before);
                }
            }
            Stmt::Return { value, line } => {
                let ret = self.ret.clone();
                let actual = value
                    .as_ref()
                    .map_or(Ty::Unit, |v| self.value(v, Some(&ret)));
                self.assign(&ret, &actual, *line, &mut Bindings::new());
                return true;
            }
            Stmt::Expr(e) => {
                self.value(e, None);
            }
        }
        false
    }

    fn moves(&self) -> Vec<Option<u32>> {
        self.vars.iter().map(|v| v.moved).collect()
    }

    fn restore(&mut self, moves: &[Option<u32>]) {
        for (v, m) in self.vars.iter_mut().zip(moves) {
            v.moved = *m;
        }
    }

    // ---- Expressions ----

    fn expect(&mut self, e: &Expr<'a>, ty: &Ty) {
        let actual = self.value(e, Some(ty));
        self.assign(ty, &actual, e.line, &mut Bindings::new());
    }

    /// Checks that `actual` can be given where `expected` is wanted. A callback's extra
    /// permissions bind the expected type's variable, or must already be allowed.
    fn assign(&mut self, expected: &Ty, actual: &Ty, line: u32, bind: &mut Bindings) {
        if let (Ty::Fn(e), Ty::Fn(a)) = (expected, actual)
            && e.params == a.params
            && e.ret == a.ret
        {
            if let Some(var) = e.needs.vars.first() {
                let mut extra = a.needs.clone();
                extra.services.retain(|s| !e.needs.services.contains(s));
                let bound = bind.entry(var.clone()).or_default();
                bound.services.extend(extra.services);
                bound.vars.extend(extra.vars);
                bound.fns.extend(extra.fns);
            } else if a.needs != e.needs {
                self.deferred.push((line, a.needs.clone(), e.needs.clone()));
            }
            return;
        }
        if !same(expected, actual) {
            self.error(
                "T001",
                line,
                format!("expected {expected:?}, found {actual:?}"),
            );
        }
    }

    fn var(&self, name: &str) -> Option<usize> {
        self.vars.iter().rposition(|v| v.name == name)
    }

    /// Evaluates an expression as an owned value: a copy, a fresh result or an explicit move.
    fn value(&mut self, e: &Expr<'a>, expected: Option<&Ty>) -> Ty {
        match &e.kind {
            Kind::Int(_) => Ty::Int,
            Kind::Bool(_) => Ty::Bool,
            Kind::Str(_) => Ty::Str,
            Kind::Name { module, name, .. } if module.is_some() || self.var(name).is_none() => {
                self.function_value(*module, name, e.line)
            }
            Kind::Name { .. } | Kind::Field(..) | Kind::Index(..) => {
                let Some(p) = self.place(e) else {
                    return Ty::Unknown;
                };
                if !self.is_copy(&p.ty) {
                    self.error(
                        "O001",
                        e.line,
                        "this type cannot be copied; use `move` or borrow it",
                    );
                }
                p.ty
            }
            Kind::Array(items) => {
                let mut element = match expected {
                    Some(Ty::Array(t)) => (**t).clone(),
                    _ => Ty::Unknown,
                };
                for item in items {
                    let ty = self.value(item, Some(&element));
                    self.assign(&element, &ty, item.line, &mut Bindings::new());
                    if element == Ty::Unknown {
                        element = ty;
                    }
                }
                Ty::Array(Arc::new(element))
            }
            Kind::Call { callee, args } => self.call(callee, args, e.line),
            Kind::Borrow { .. } => {
                self.error(
                    "O004",
                    e.line,
                    "a borrow can only be passed to a `&` parameter",
                );
                Ty::Unknown
            }
            Kind::Move(inner) => self.move_out(inner),
            Kind::Neg(x) => {
                self.expect(x, &Ty::Int);
                Ty::Int
            }
            Kind::Not(x) => {
                self.expect(x, &Ty::Bool);
                Ty::Bool
            }
            Kind::Binary(op, a, b) => {
                let (operand, result) = match *op {
                    "and" | "or" => (Ty::Bool, Ty::Bool),
                    "==" | "!=" => {
                        let left = self.value(a, None);
                        self.expect(b, &left);
                        return Ty::Bool;
                    }
                    "<" | "<=" | ">" | ">=" => (Ty::Int, Ty::Bool),
                    _ => (Ty::Int, Ty::Int),
                };
                self.expect(a, &operand);
                self.expect(b, &operand);
                result
            }
        }
    }

    fn function_value(&mut self, module: Option<&str>, name: &str, line: u32) -> Ty {
        let sig = self.module_of(module).and_then(|m| self.fn_sig(&m, name));
        let Some(sig) = sig else {
            self.error("N001", line, format!("no function or variable `{name}`"));
            return Ty::Unknown;
        };
        let mut needs = sig.needs.clone();
        if sig.inferred {
            needs.fns.insert(name.into());
        }
        let params = sig.params.iter().map(|p| (p.mode, p.ty.clone())).collect();
        Ty::Fn(Arc::new(FnTy {
            params,
            ret: sig.ret.clone(),
            needs,
        }))
    }

    fn move_out(&mut self, e: &Expr<'a>) -> Ty {
        let Kind::Name {
            module: None, name, ..
        } = e.kind
        else {
            self.error(
                "O004",
                e.line,
                "only a whole variable can move; use `replace` for a part",
            );
            return Ty::Unknown;
        };
        let Some(place) = self.place(e) else {
            return Ty::Unknown;
        };
        if place.mode != Mode::Own {
            self.error(
                "O004",
                e.line,
                format!("`{name}` is borrowed, so it cannot move"),
            );
        }
        self.reserve(&place.path, true, e.line);
        if let Some(i) = self.var(name) {
            self.vars[i].moved = Some(e.line);
        }
        place.ty
    }

    /// Resolves storage and reports use after move, hidden fields and unknown names.
    fn place(&mut self, e: &Expr<'a>) -> Option<Place> {
        match &e.kind {
            Kind::Name {
                module: None, name, ..
            } => {
                let Some(i) = self.var(name) else {
                    self.error("N001", e.line, format!("no variable `{name}`"));
                    return None;
                };
                if let Some(line) = self.vars[i].moved.take() {
                    self.error(
                        "O002",
                        e.line,
                        format!("`{name}` moved away on line {line}"),
                    );
                }
                let v = &self.vars[i];
                Some(Place {
                    path: vec![name.to_string()],
                    ty: v.ty.clone(),
                    mode: v.mode,
                })
            }
            Kind::Field(base, field) => {
                let mut p = self.place(base)?;
                let Ty::Named(m, n) = &p.ty else {
                    if p.ty != Ty::Unknown {
                        self.error("N001", e.line, format!("{:?} has no field `{field}`", p.ty));
                    }
                    return None;
                };
                let sig = self.struct_sig(m, n)?;
                if sig.opaque && **m != *self.names.module {
                    self.error(
                        "V001",
                        e.line,
                        format!("the fields of `{n}` are private to `{m}`"),
                    );
                    return None;
                }
                let Some(f) = sig.fields.iter().find(|f| f.name == *field) else {
                    self.error("N001", e.line, format!("`{n}` has no field `{field}`"));
                    return None;
                };
                p.path.push(field.to_string());
                p.ty = f.ty.clone();
                Some(p)
            }
            Kind::Index(base, index) => {
                let mut p = self.place(base)?;
                self.expect(index, &Ty::Int);
                let Ty::Array(element) = &p.ty else {
                    self.error("T001", e.line, format!("cannot index {:?}", p.ty));
                    return None;
                };
                // All elements of one array count as overlapping.
                p.path.push("[]".into());
                p.ty = (**element).clone();
                Some(p)
            }
            _ => {
                let ty = self.value(e, None);
                Some(Place {
                    path: vec![],
                    ty,
                    mode: Mode::Own,
                })
            }
        }
    }

    /// Reports a conflict with an earlier argument's borrow. `exclusive` is a mutable
    /// borrow or a move. A finished inner call may still read what an outer one reserved.
    fn reserve(&mut self, path: &[String], exclusive: bool, line: u32) {
        let clash = self.reserved.iter().any(|r| {
            let overlap = r.path.iter().zip(path).all(|(a, b)| a == b);
            overlap && (exclusive || (r.mutable && r.depth == self.depth))
        });
        if clash && !path.is_empty() {
            let place = path.join(".").replace(".[]", "[..]");
            self.error(
                "O003",
                line,
                format!("`{place}` is already borrowed by this call"),
            );
        }
    }

    // ---- Calls ----

    fn call(&mut self, callee: &Expr<'a>, args: &[(Option<&'a str>, Expr<'a>)], line: u32) -> Ty {
        let Kind::Name {
            module,
            name,
            is_type,
        } = callee.kind
        else {
            return Ty::Unknown;
        };
        if module.is_none() && name == "print" {
            for (_, a) in args {
                self.value(a, None);
            }
            self.spend(&log(), "print");
            return Ty::Unit;
        }
        if module == Some("Array") && !is_type {
            return self.array_call(name, args, line);
        }
        if module.is_none()
            && let Some(i) = self.var(name)
        {
            let Ty::Fn(f) = self.vars[i].ty.clone() else {
                self.error("T001", line, format!("`{name}` is not a function"));
                return Ty::Unknown;
            };
            let param = |(mode, ty): &(Mode, Ty)| ParamSig {
                name: String::new(),
                mode: *mode,
                ty: ty.clone(),
                has_default: false,
            };
            let params: Vec<_> = f.params.iter().map(param).collect();
            self.arguments(name, &params, args, line);
            self.spend(&f.needs, name);
            return f.ret.clone();
        }
        let Some(path) = self.module_of(module) else {
            self.error(
                "N002",
                line,
                format!("no import named `{}`", module.unwrap_or_default()),
            );
            return Ty::Unknown;
        };
        if is_type || (module.is_none() && self.local.structs.contains_key(name)) {
            let Some(sig) = self.struct_sig(&path, name) else {
                self.error(
                    "N001",
                    line,
                    format!("`{path}` has no exported type `{name}`"),
                );
                return Ty::Unknown;
            };
            if sig.opaque && module.is_some() {
                self.error("V001", line, format!("only `{path}` can build a `{name}`"));
            } else {
                self.arguments(name, &sig.fields, args, line);
            }
            return Ty::Named(path, name.into());
        }
        let Some(sig) = self.fn_sig(&path, name) else {
            self.error(
                "N001",
                line,
                format!("`{path}` has no exported function `{name}`"),
            );
            return Ty::Unknown;
        };
        let bind = self.arguments(name, &sig.params, args, line);
        let shown = module.map_or(name.to_string(), |m| format!("{m}#{name}"));
        let mut needs = sig.needs.clone();
        needs.vars.clear();
        if sig.inferred {
            needs.fns.insert(name.into());
        }
        self.spend(&needs, &shown);
        for bound in bind.values() {
            self.spend(bound, &shown);
        }
        sig.ret.clone()
    }

    /// Matches arguments to parameters: positional first, then named, each exactly once.
    fn arguments(
        &mut self,
        callee: &str,
        params: &[ParamSig],
        args: &[(Option<&'a str>, Expr<'a>)],
        line: u32,
    ) -> Bindings {
        let mut bind = Bindings::new();
        let mut given = vec![false; params.len()];
        let mark = self.reserved.len();
        self.depth += 1;
        for (i, (label, arg)) in args.iter().enumerate() {
            let slot = match label {
                Some(label) => params.iter().position(|p| p.name == *label),
                None => (i < params.len()).then_some(i),
            };
            match slot {
                Some(slot) if !given[slot] => {
                    given[slot] = true;
                    self.argument(&params[slot], arg, &mut bind);
                }
                _ => {
                    let what = label.map_or("extra argument".into(), |l| format!("argument `{l}`"));
                    self.error(
                        "A001",
                        line,
                        format!("`{callee}` does not take this {what}"),
                    );
                }
            }
        }
        self.depth -= 1;
        self.reserved.truncate(mark);
        // A wrong name already explains why another parameter looks missing.
        if !self
            .diags
            .last()
            .is_some_and(|d| d.code == "A001" && d.line == line)
        {
            for (p, _) in params
                .iter()
                .zip(&given)
                .filter(|(p, given)| !**given && !p.has_default)
            {
                self.error("A001", line, format!("`{callee}` also needs `{}`", p.name));
            }
        }
        bind
    }

    fn argument(&mut self, param: &ParamSig, arg: &Expr<'a>, bind: &mut Bindings) {
        let implicit = IMPLICIT_BORROWS.load(Ordering::Relaxed);
        if implicit && matches!(arg.kind, Kind::Borrow { .. }) {
            self.error("O006", arg.line, "calls carry no `&` or `&mut`");
            return;
        }
        let given = match &arg.kind {
            Kind::Move(_) => Mode::Own,
            _ if implicit => param.mode,
            Kind::Borrow { mutable: true, .. } => Mode::Mut,
            Kind::Borrow { mutable: false, .. } => Mode::Ref,
            _ => Mode::Own,
        };
        if given != param.mode {
            let wanted = match param.mode {
                Mode::Own => "a value",
                Mode::Ref => "`&`",
                Mode::Mut => "`&mut`",
            };
            self.error("O004", arg.line, format!("`{}` takes {wanted}", param.name));
            return;
        }
        let borrowed = match &arg.kind {
            Kind::Borrow { mutable, place } => Some((*mutable, &**place)),
            _ if param.mode != Mode::Own => Some((param.mode == Mode::Mut, arg)),
            _ => None,
        };
        let actual = match borrowed {
            Some((mutable, place)) => {
                let Some(p) = self.place(place) else { return };
                if mutable && p.mode == Mode::Ref {
                    self.error(
                        "O004",
                        arg.line,
                        "a read borrow cannot be passed on as `&mut`",
                    );
                }
                self.reserve(&p.path, mutable, arg.line);
                self.reserved.push(Reserved {
                    path: p.path,
                    mutable,
                    depth: self.depth,
                });
                p.ty
            }
            _ => self.value(arg, Some(&param.ty)),
        };
        self.assign(&param.ty, &actual, arg.line, bind);
    }

    /// The built-in container's operations. Its element type comes from the first argument.
    fn array_call(&mut self, name: &str, args: &[(Option<&'a str>, Expr<'a>)], line: u32) -> Ty {
        let implicit = IMPLICIT_BORROWS.load(Ordering::Relaxed);
        let first = args.first().map(|a| match &a.1.kind {
            Kind::Borrow { place, .. } => (true, &**place),
            _ => (implicit, &a.1),
        });
        let element = match first {
            Some((true, place)) => {
                // Only the type is wanted here; `arguments` evaluates the place for real.
                let (errors, moves) = (self.diags.len(), self.moves());
                let ty = self.place(place).map(|p| p.ty);
                self.diags.truncate(errors);
                self.restore(&moves);
                match ty {
                    Some(Ty::Array(t)) => (*t).clone(),
                    _ => Ty::Unknown,
                }
            }
            _ => Ty::Unknown,
        };
        let param = |name: &str, mode, ty| ParamSig {
            name: name.into(),
            mode,
            ty,
            has_default: false,
        };
        let array = Ty::Array(Arc::new(element.clone()));
        let (params, ret) = match name {
            "push" => (
                vec![
                    param("array", Mode::Mut, array),
                    param("item", Mode::Own, element),
                ],
                Ty::Unit,
            ),
            "pop" => (vec![param("array", Mode::Mut, array)], element),
            "length" => (vec![param("array", Mode::Ref, array)], Ty::Int),
            _ => {
                self.error("N001", line, format!("`Array` has no function `{name}`"));
                return Ty::Unknown;
            }
        };
        self.arguments(name, &params, args, line);
        ret
    }

    // ---- Documentation ----

    /// Checks each fenced example as a caller that sees this module's interface and what
    /// the module itself imports.
    fn examples(&mut self) {
        let ast = self.names.ast;
        let docs = ast.fns.iter().map(|f| (&f.docs, f.doc_line));
        for (docs, line) in docs.chain(ast.structs.iter().map(|s| (&s.docs, s.doc_line))) {
            // Every second piece between ``` fences is code.
            for code in docs.join("\n").split("```").skip(1).step_by(2) {
                let tokens = lexer::lex(code);
                let body = match ast::parse_statements(code, &tokens) {
                    Ok(body) => body,
                    Err((_, message)) => {
                        self.error("S001", line, message);
                        continue;
                    }
                };
                let path = self.names.module.to_string();
                let alias = path.rsplit("::").next().unwrap();
                let import = |path: &str, alias| ast::Import {
                    path: path.into(),
                    alias,
                    line,
                };
                let mut imports = vec![import(&path, alias)];
                imports.extend(ast.imports.iter().map(|i| import(&i.path, i.alias)));
                let example = ast::Module {
                    path: None,
                    imports,
                    structs: vec![],
                    fns: vec![ast::Func {
                        docs: vec![],
                        name: "example",
                        line,
                        doc_line: line,
                        exported: false,
                        params: vec![],
                        ret: None,
                        needs: None,
                        body,
                    }],
                };
                let result = check(&format!("{path}::example"), &example, self.env);
                self.diags
                    .extend(result.diags.into_iter().map(|d| Diag { line, ..d }));
            }
        }
    }
}

fn log() -> Needs {
    Needs {
        services: ["Log".to_string()].into(),
        ..Needs::default()
    }
}

fn same(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        (Ty::Unknown, _) | (_, Ty::Unknown) => true,
        (Ty::Array(a), Ty::Array(b)) => same(a, b),
        _ => a == b,
    }
}
