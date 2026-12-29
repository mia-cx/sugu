//! What a module publishes: its exported declarations without their bodies.
//!
//! Callers are checked from this alone. The text form is Sugu source, so one
//! file serves the checker, agents and people.
//! `docs/research/module-interface.md` gives the reasons.

use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::rc::Rc;

use crate::ast::File;
use crate::diag::{Diagnostic, Span};
use crate::ir::{Struct, Ty};
use crate::{lexer, lower, parser};

/// Everything a call is checked against. Parameter names and their order are
/// part of it, because calls may use either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub params: Vec<(String, Ty)>,
    pub ret: Option<Ty>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    pub name: String,
    pub signature: Signature,
    pub docs: Option<String>,
    /// The name's position in the text this was read from.
    pub span: Span,
    /// Changes exactly when a caller might have to be checked again.
    pub fingerprint: Fingerprint,
}

/// A 128-bit hash of an export's full name, signature and referenced layouts,
/// without its documentation. It finds accidental differences and proves nothing about
/// text written to deceive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fingerprint(pub u128);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructExport {
    pub def: Rc<Struct>,
    pub docs: Option<String>,
    pub fingerprint: Fingerprint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    /// The module's full path, such as `net::http`. Empty for a program that
    /// is a single file.
    pub path: String,
    /// In source order.
    pub exports: Vec<Export>,
    pub structs: Vec<StructExport>,
}

impl Interface {
    /// Publishes a parsed module. Reports errors in exported declarations
    /// only; checking the module finds the rest.
    pub(crate) fn publish(path: &str, file: &File) -> Result<Self, Vec<Diagnostic>> {
        Self::collect(path, file)
    }

    /// Reads the text that `Display` writes. The text does not name its
    /// module: agents copy what they see into new source files, where such a
    /// line is an error.
    pub fn parse(path: &str, text: &str) -> Result<Self, Vec<Diagnostic>> {
        let file = parser::parse_interface(lexer::lex(text)).map_err(|error| vec![*error])?;
        Self::collect(path, &file)
    }

    pub fn export(&self, name: &str) -> Option<&Export> {
        self.exports.iter().find(|export| export.name == name)
    }

    fn collect(path: &str, file: &File) -> Result<Self, Vec<Diagnostic>> {
        let mut exports = Vec::new();
        let mut errors = Vec::new();
        let types = lower::Types::new(path.into(), file, true, &[])?;
        let mut structs = Vec::new();
        let mut layouts = BTreeMap::new();
        for decl in &file.structs {
            if decl.export.is_none() {
                continue;
            }
            let def = types.local[&decl.name].clone();
            let fingerprint = Fingerprint::of(&format!("{path}::{def}"));
            layouts.insert(&decl.name, fingerprint);
            structs.push(StructExport {
                fingerprint,
                docs: decl.docs.clone(),
                def,
            });
        }
        let functions = &file.functions;
        for (index, function) in functions.iter().enumerate() {
            if function.export.is_none() {
                continue;
            }
            match lower::signature(function, &functions[..index], &[], &types) {
                Ok(signature) => {
                    // A caller can read `make().r` without ever naming the struct.
                    let mut key = format!("{path}#{}{signature}", function.name);
                    let params = signature.params.iter().map(|(_, ty)| ty);
                    for ty in params.chain(&signature.ret) {
                        if let Ty::Struct(def) = ty {
                            write!(key, ":{:032x}", layouts[&def.name].0).unwrap();
                        }
                    }
                    exports.push(Export {
                        fingerprint: Fingerprint::of(&key),
                        name: function.name.clone(),
                        signature,
                        docs: function.docs.clone(),
                        span: function.span,
                    });
                }
                Err(error) => errors.extend(error.map(|error| *error)),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Interface {
            path: path.into(),
            structs,
            exports,
        })
    }
}

impl Fingerprint {
    /// FNV-1a. Rust's own hasher may change between releases, which would
    /// silently invalidate stored fingerprints.
    fn of(text: &str) -> Self {
        const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
        const PRIME: u128 = 0x0000000001000000000000000000013b;
        Fingerprint(text.bytes().fold(OFFSET, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(PRIME)
        }))
    }
}

/// `(x: Int, y: Int) -> Int`, as written after a function's name.
impl fmt::Display for Signature {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("(")?;
        for (index, (name, ty)) in self.params.iter().enumerate() {
            let separator = if index == 0 { "" } else { ", " };
            write!(f, "{separator}{name}: {}", ty.name())?;
        }
        f.write_str(")")?;
        match &self.ret {
            Some(ty) => write!(f, " -> {}", ty.name()),
            None => Ok(()),
        }
    }
}

impl fmt::Display for Struct {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "struct {} {{", self.name)?;
        for (name, ty) in &self.fields {
            writeln!(f, "    {name}: {ty}")?;
        }
        write!(f, "}}")
    }
}

fn docs(f: &mut fmt::Formatter, docs: &Option<String>) -> fmt::Result {
    for line in docs.iter().flat_map(|docs| docs.split('\n')) {
        writeln!(f, "{}", format!("/// {line}").trim_end())?;
    }
    Ok(())
}

impl fmt::Display for Interface {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut gap = "";
        for export in &self.structs {
            f.write_str(gap)?;
            docs(f, &export.docs)?;
            writeln!(f, "{}", export.def)?;
            gap = "\n";
        }
        for export in &self.exports {
            f.write_str(gap)?;
            docs(f, &export.docs)?;
            writeln!(f, "fn {}{}", export.name, export.signature)?;
            gap = "\n";
        }
        Ok(())
    }
}
