//! What a module publishes: the canonical facts, their text form, and their hashes.
//!
//! An interface depends on its own source file alone. Every fact a caller needs is
//! written in an exported declaration, so nothing here looks at another module.

use std::collections::{BTreeSet, HashMap};
use std::fmt::{Debug, Formatter, Write};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use crate::ast::{self, Module};

#[derive(Clone, PartialEq, Hash)]
pub enum Ty {
    Int,
    Bool,
    Str,
    /// No result.
    Unit,
    /// Already reported; matches anything.
    Unknown,
    Array(Arc<Ty>),
    /// Module path and name.
    Named(Arc<str>, Arc<str>),
    Fn(Arc<FnTy>),
}

/// As Sugu spells it, for messages.
impl Debug for Ty {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        match self {
            Ty::Int => f.write_str("Int"),
            Ty::Bool => f.write_str("Bool"),
            Ty::Str => f.write_str("String"),
            Ty::Unit => f.write_str("no value"),
            Ty::Unknown => f.write_str("an unknown type"),
            Ty::Array(item) => write!(f, "Array<{item:?}>"),
            Ty::Named(module, name) => write!(f, "{module}::{name}"),
            Ty::Fn(fun) => {
                f.write_str("fn(")?;
                for (i, (mode, ty)) in fun.params.iter().enumerate() {
                    let mark = match mode {
                        Mode::Own => "",
                        Mode::Ref => "&",
                        Mode::Mut => "&mut ",
                    };
                    write!(f, "{}{mark}{ty:?}", if i > 0 { ", " } else { "" })?;
                }
                f.write_str(")")?;
                if fun.ret != Ty::Unit {
                    write!(f, " -> {:?}", fun.ret)?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub enum Mode {
    Own,
    Ref,
    Mut,
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct FnTy {
    pub params: Vec<(Mode, Ty)>,
    pub ret: Ty,
    pub needs: Needs,
}

#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct Needs {
    pub services: BTreeSet<String>,
    /// Permission variables, such as `E`.
    pub vars: BTreeSet<String>,
    /// Private functions of the module being checked, whose needs are inferred.
    pub fns: BTreeSet<String>,
}

#[derive(Clone, Hash)]
pub struct ParamSig {
    pub name: String,
    pub mode: Mode,
    pub ty: Ty,
    pub has_default: bool,
}

#[derive(Clone)]
pub struct FnSig {
    pub params: Vec<ParamSig>,
    pub ret: Ty,
    pub needs: Needs,
    /// A private function without `needs`: its set comes from its body.
    pub inferred: bool,
    pub hash: u64,
}

#[derive(Clone)]
pub struct StructSig {
    pub move_only: bool,
    pub opaque: bool,
    pub fields: Vec<ParamSig>,
    pub hash: u64,
}

#[derive(Clone, Default)]
pub struct Interface {
    pub structs: HashMap<String, Arc<StructSig>>,
    pub fns: HashMap<String, Arc<FnSig>>,
}

impl Interface {
    /// Each item's name and hash. `#name` is a function and `::Name` a type.
    pub fn items(&self) -> Vec<(String, u64)> {
        let fns = self.fns.iter().map(|(n, f)| (format!("#{n}"), f.hash));
        let structs = self.structs.iter().map(|(n, s)| (format!("::{n}"), s.hash));
        let mut items: Vec<_> = fns.chain(structs).collect();
        items.sort();
        items
    }
}

/// Resolves the names a module's declarations use, from its own imports.
pub struct Names<'m, 'a> {
    pub module: Arc<str>,
    pub aliases: HashMap<&'a str, Arc<str>>,
    pub ast: &'m Module<'a>,
}

impl<'m, 'a> Names<'m, 'a> {
    pub fn new(path: &str, ast: &'m Module<'a>) -> Self {
        let aliases = ast
            .imports
            .iter()
            .map(|i| (i.alias, i.path.as_str().into()))
            .collect();
        Names {
            module: path.into(),
            aliases,
            ast,
        }
    }

    pub fn ty(&self, ty: &ast::Ty) -> Ty {
        match ty {
            ast::Ty::Named {
                module: None,
                name: "Int",
                ..
            } => Ty::Int,
            ast::Ty::Named {
                module: None,
                name: "Bool",
                ..
            } => Ty::Bool,
            ast::Ty::Named {
                module: None,
                name: "String",
                ..
            } => Ty::Str,
            ast::Ty::Named {
                module: None,
                name: "Array",
                args,
            } if args.len() == 1 => Ty::Array(Arc::new(self.ty(&args[0]))),
            ast::Ty::Named {
                module: None, name, ..
            } => Ty::Named(self.module.clone(), (*name).into()),
            ast::Ty::Named {
                module: Some(alias),
                name,
                ..
            } => {
                let path = self
                    .aliases
                    .get(alias)
                    .cloned()
                    .unwrap_or_else(|| (*alias).into());
                Ty::Named(path, (*name).into())
            }
            // The parser accepts a borrow anywhere; only parameters may have one.
            ast::Ty::Ref(_) | ast::Ty::Mut(_) => Ty::Unknown,
            ast::Ty::Fn { params, ret, needs } => Ty::Fn(Arc::new(FnTy {
                params: params.iter().map(|p| self.param(p)).collect(),
                ret: ret.as_ref().map_or(Ty::Unit, |r| self.ty(r)),
                needs: self.needs(needs),
            })),
        }
    }

    pub fn param(&self, ty: &ast::Ty) -> (Mode, Ty) {
        match ty {
            ast::Ty::Ref(inner) => (Mode::Ref, self.ty(inner)),
            ast::Ty::Mut(inner) => (Mode::Mut, self.ty(inner)),
            _ => (Mode::Own, self.ty(ty)),
        }
    }

    fn needs(&self, needs: &ast::Needs) -> Needs {
        Needs {
            services: needs.services.iter().map(|s| s.to_string()).collect(),
            vars: needs.var.iter().map(|v| v.to_string()).collect(),
            fns: BTreeSet::new(),
        }
    }

    fn params(&self, params: &[ast::Param]) -> Vec<ParamSig> {
        let sig = |p: &ast::Param| {
            let (mode, ty) = self.param(&p.ty);
            ParamSig {
                name: p.name.into(),
                mode,
                ty,
                has_default: p.default.is_some(),
            }
        };
        params.iter().map(sig).collect()
    }

    /// The published facts, or with `private` every declaration as the module sees itself.
    pub fn interface(&self, private: bool) -> Interface {
        let mut out = Interface::default();
        for s in self.ast.structs.iter().filter(|s| s.exported || private) {
            let fields = if s.opaque && !private {
                vec![]
            } else {
                self.params(&s.fields)
            };
            let hash = hash_of(&(s.move_only, s.opaque, &fields));
            let sig = StructSig {
                move_only: s.move_only,
                opaque: s.opaque,
                fields,
                hash,
            };
            out.structs.insert(s.name.into(), Arc::new(sig));
        }
        for f in self.ast.fns.iter().filter(|f| f.exported || private) {
            let params = self.params(&f.params);
            let ret = f.ret.as_ref().map_or(Ty::Unit, |r| self.ty(r));
            let mut needs = f.needs.as_ref().map(|n| self.needs(n)).unwrap_or_default();
            // `needs {Log, E}`: `E` is a variable when a callback introduces it.
            for p in &params {
                if let Ty::Fn(f) = &p.ty {
                    needs
                        .vars
                        .extend(needs.services.extract_if(.., |s| f.needs.vars.contains(s)));
                }
            }
            let hash = hash_of(&(&params, &ret, &needs));
            let inferred = !f.exported && f.needs.is_none();
            out.fns.insert(
                f.name.into(),
                Arc::new(FnSig {
                    params,
                    ret,
                    needs,
                    inferred,
                    hash,
                }),
            );
        }
        out
    }
}

pub fn hash_of(value: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// Writes the interface an agent reads, which is also the file the checker loads.
pub fn render(path: &str, ast: &Module, docs: bool) -> String {
    let mut body = String::new();
    let doc = |out: &mut String, lines: &[&str], indent: &str| {
        for line in lines.iter().filter(|_| docs) {
            let _ = writeln!(out, "{indent}{}", format!("/// {line}").trim_end());
        }
    };
    for s in ast.structs.iter().filter(|s| s.exported) {
        doc(&mut body, &s.docs, "");
        let opaque = if s.opaque { "opaque " } else { "" };
        let moves = if s.move_only { "move " } else { "" };
        let _ = write!(body, "{opaque}{moves}struct {}", s.name);
        if !s.opaque {
            body.push_str(" {\n");
            for f in &s.fields {
                doc(&mut body, &f.docs, "    ");
                let _ = writeln!(body, "    {}", param(f));
            }
            body.push('}');
        }
        body.push_str("\n\n");
    }
    for f in ast.fns.iter().filter(|f| f.exported) {
        doc(&mut body, &f.docs, "");
        let params: Vec<_> = f.params.iter().map(param).collect();
        let _ = write!(body, "fn {}({})", f.name, params.join(", "));
        if let Some(ret) = &f.ret {
            let _ = write!(body, " -> {}", ty(ret));
        }
        body.push_str(&needs(f.needs.as_ref()));
        body.push_str("\n\n");
    }
    let mut out = format!("module {path}\n\n");
    // An import earns its line only when a published declaration uses it.
    for i in &ast.imports {
        if body.contains(&format!("{}::", i.alias)) || body.contains(&format!("{}#", i.alias)) {
            let _ = write!(out, "import {}", i.path);
            if i.path.rsplit("::").next() != Some(i.alias) {
                let _ = write!(out, " as {}", i.alias);
            }
            out.push('\n');
        }
    }
    if !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(body.trim_end());
    out.push('\n');
    out
}

fn param(p: &ast::Param) -> String {
    let default = p
        .default
        .as_ref()
        .map_or(String::new(), |d| format!(" = {}", d.text));
    format!("{}: {}{default}", p.name, ty(&p.ty))
}

fn needs(needs: Option<&ast::Needs>) -> String {
    match needs {
        Some(ast::Needs { var: Some(v), .. }) => format!(" needs {v}"),
        Some(n) if !n.services.is_empty() => format!(" needs {{{}}}", n.services.join(", ")),
        _ => String::new(),
    }
}

fn ty(t: &ast::Ty) -> String {
    let list = |ts: &[ast::Ty]| ts.iter().map(ty).collect::<Vec<_>>().join(", ");
    match t {
        ast::Ty::Named { module, name, args } => {
            let module = module.map_or(String::new(), |m| format!("{m}::"));
            let args = if args.is_empty() {
                String::new()
            } else {
                format!("<{}>", list(args))
            };
            format!("{module}{name}{args}")
        }
        ast::Ty::Ref(t) => format!("&{}", ty(t)),
        ast::Ty::Mut(t) => format!("&mut {}", ty(t)),
        ast::Ty::Fn {
            params,
            ret,
            needs: n,
        } => {
            let ret = ret
                .as_ref()
                .map_or(String::new(), |r| format!(" -> {}", ty(r)));
            format!("fn({}){ret}{}", list(params), needs(Some(n)))
        }
    }
}
