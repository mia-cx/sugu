//! What a module publishes: its exported declarations without their bodies.
//!
//! Callers are checked from this alone. The text form is Sugu source, so one
//! file serves the checker, agents and people.
//! `docs/research/module-interface.md` gives the reasons.

use crate::gather::Gather;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use crate::ast::{File, Import};
use crate::cache::{Digest, sha256};
use crate::diag::{Code, Diagnostic, Span};
use crate::ir::{Definition, HostSig, Mode, Services, Ty};
use crate::{lexer, lower, parser};

/// Everything a call is checked against. Parameter names and their order are
/// part of it, because calls may use either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub params: Vec<(String, Ty)>,
    pub modes: Vec<Mode>,
    pub ret: Option<Ty>,
    /// What the declaration names. The checker works out the rest.
    pub needs: Services,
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

/// SHA-256 of an export's full name, signature and referenced layouts,
/// without its documentation.
pub type Fingerprint = Digest;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeExport {
    pub def: Rc<Definition>,
    pub docs: Option<String>,
    /// One entry per field or case in declaration order, separate from the shared layout.
    pub member_docs: Vec<Option<String>>,
    pub fingerprint: Fingerprint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    /// The module's full path, such as `net::http`. Empty for a program that
    /// is a single file.
    pub path: String,
    /// Defining module to the spelling used by public declarations.
    pub imports: BTreeMap<String, String>,
    /// In source order.
    pub exports: Vec<Export>,
    pub types: Vec<TypeExport>,
}

/// Imports a reader needs even when no function bodies are present.
pub(crate) fn public_imports(file: &File) -> impl Iterator<Item = &Import> {
    let mut names = std::collections::BTreeSet::new();
    let types = file
        .functions
        .iter()
        .filter(|f| f.export.is_some())
        .flat_map(|f| f.params.iter().map(|p| &p.ty).chain(&f.ret))
        .chain(
            file.types
                .iter()
                .filter(|s| s.export.is_some())
                .flat_map(|s| s.members.iter().filter_map(|f| f.ty.as_ref())),
        );
    for ty in types {
        ty.visit(&mut |name| {
            if let Some((alias, _)) = &name.qualifier {
                names.insert(alias);
            }
        });
    }
    file.imports
        .iter()
        .filter(move |import| names.contains(&import.name))
}

impl Interface {
    /// Reads the text that `Display` writes. The text does not name its
    /// module: agents copy what they see into new source files, where such a
    /// line is an error.
    pub fn parse(path: &str, text: &str) -> Result<Self, Vec<Diagnostic>> {
        Self::parse_with(path, text, &[])
    }

    /// Reads an interface with the public declarations of the modules it names.
    pub fn parse_with(
        path: &str,
        text: &str,
        dependencies: &[&Self],
    ) -> Result<Self, Vec<Diagnostic>> {
        let file = parser::parse_interface(lexer::lex(text)).map_err(|error| vec![*error])?;
        let imports = dependencies
            .iter()
            .map(|i| (Rc::from(i.path.as_str()), Some((*i).clone())))
            .gather();
        Self::publish(path, &file, &imports)
    }

    pub fn export(&self, name: &str) -> Option<&Export> {
        self.exports.iter().find(|export| export.name == name)
    }

    pub(crate) fn declarations(
        path: &str,
        file: &File,
        local: &crate::structs::Definitions,
    ) -> Self {
        let mut types = Vec::new();
        for decl in &file.types {
            if decl.export.is_none() {
                continue;
            }
            let def = local[&decl.name].clone();
            let fingerprint = def.fingerprint;
            types.push(TypeExport {
                fingerprint,
                docs: decl.docs.clone(),
                member_docs: decl.members.iter().map(|m| m.docs.clone()).collect(),
                def,
            });
        }
        Self {
            path: path.into(),
            types,
            exports: Vec::new(),
            imports: BTreeMap::new(),
        }
    }

    pub(crate) fn publish(
        path: &str,
        file: &File,
        declarations: &lower::Interfaces,
    ) -> Result<Self, Vec<Diagnostic>> {
        for import in public_imports(file) {
            let target = import.path.join("::");
            if !declarations.contains_key(target.as_str()) {
                return Err(vec![Diagnostic::new(
                    Code::UnknownModule,
                    import.span,
                    format!("no module named `{target}`"),
                )]);
            }
        }
        let types = lower::Types::new(path.into(), file, true, &[], declarations)?;
        Self::signatures(path, file, declarations, types.local)
    }

    pub(crate) fn signatures(
        path: &str,
        file: &File,
        declarations: &lower::Interfaces,
        local: crate::structs::Definitions,
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut result = Self::declarations(path, file, &local);
        let mut types = lower::Types::from_local(file, true, local);
        for import in public_imports(file) {
            let target = import.path.join("::");
            let (module, interface) = declarations
                .get_key_value(target.as_str())
                .expect("public imports collected");
            types.bind(&import.name, module, interface);
            result
                .imports
                .entry(target)
                .or_insert_with(|| import.name.clone());
        }
        let mut errors = Vec::new();
        let mut complete = true;
        let functions = &file.functions;
        for (index, function) in functions.iter().enumerate() {
            if function.export.is_none() {
                continue;
            }
            match lower::signature(function, &functions[..index], &[], &types) {
                Ok(signature) => {
                    // A caller can read `make().r` without ever naming the struct.
                    let mut key = format!("{path}#{}{signature}", function.name).into_bytes();
                    let params = signature.params.iter().map(|(_, ty)| ty);
                    for ty in params.chain(&signature.ret) {
                        ty.visit_named(&mut |def| key.extend_from_slice(&def.fingerprint));
                    }
                    result.exports.push(Export {
                        fingerprint: sha256(&[&key]),
                        name: function.name.clone(),
                        signature,
                        docs: function.docs.clone(),
                        span: function.span,
                    });
                }
                Err(error) => {
                    complete = false;
                    errors.extend(error.map(|error| *error));
                }
            }
        }
        if !complete {
            return Err(errors);
        }
        Ok(result)
    }
}

/// Fingerprints use canonical names. Printed interfaces use the file's aliases.
impl fmt::Display for Signature {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.write(f, |ty| ty.to_string())
    }
}

impl Signature {
    /// What the IR needs for a call into the host, after named arguments are in order.
    pub(crate) fn host(&self, name: String) -> HostSig {
        HostSig {
            name,
            params: self
                .params
                .iter()
                .map(|(_, ty)| ty.clone())
                .zip(self.modes.iter().copied())
                .collect(),
            ret: self.ret.clone(),
        }
    }

    fn write(&self, f: &mut fmt::Formatter, name_of: impl Fn(&Ty) -> String) -> fmt::Result {
        f.write_str("(")?;
        for (index, (name, ty)) in self.params.iter().enumerate() {
            let separator = if index == 0 { "" } else { ", " };
            write!(
                f,
                "{separator}{name}: {}{}",
                self.modes[index].prefix(),
                name_of(ty)
            )?;
        }
        f.write_str(")")?;
        if let Some(ty) = &self.ret {
            write!(f, " -> {}", name_of(ty))?;
        }
        if !self.needs.is_empty() {
            write!(f, " needs {{{}}}", self.needs)?;
        }
        Ok(())
    }
}

impl TypeExport {
    fn write(&self, f: &mut fmt::Formatter, name_of: impl Fn(&Ty) -> String) -> fmt::Result {
        docs(f, &self.docs, "")?;
        let def = &self.def;
        if def.move_only {
            f.write_str("move ")?;
        }
        let kind = if def.members.cases().is_empty() {
            "struct"
        } else {
            "enum"
        };
        if def.is_foreign() {
            return writeln!(f, "{kind} {}", def.name);
        }
        writeln!(f, "{kind} {} {{", def.name)?;
        for (i, (name, ty)) in def.members.fields().iter().enumerate() {
            docs(f, &self.member_docs[i], "    ")?;
            writeln!(f, "    {name}: {}", name_of(ty))?;
        }
        for (i, (name, payload)) in def.members.cases().iter().enumerate() {
            docs(f, &self.member_docs[i], "    ")?;
            write!(f, "    {name}")?;
            if let Some(ty) = payload {
                write!(f, "({})", name_of(ty))?;
            }
            writeln!(f)?;
        }
        writeln!(f, "}}")
    }
}

fn docs(f: &mut fmt::Formatter, docs: &Option<String>, indent: &str) -> fmt::Result {
    if f.alternate() {
        return Ok(());
    }
    for line in docs.iter().flat_map(|docs| docs.split('\n')) {
        writeln!(f, "{indent}{}", format!("/// {line}").trim_end())?;
    }
    Ok(())
}

/// Alternate formatting omits documentation for `--no-docs` and the checker.
impl fmt::Display for Interface {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fn spell(ty: &Ty, interface: &Interface) -> String {
            match ty {
                Ty::Array(inner) => format!("Array<{}>", spell(inner, interface)),
                Ty::Map(types) => format!("Map<{}, {}>", types.key, spell(&types.value, interface)),
                Ty::Variant(types) => types.spelled(|ty| spell(ty, interface)),
                Ty::Named(def) if def.module.as_ref() != interface.path => {
                    format!("{}::{}", interface.imports[def.module.as_ref()], def.name)
                }
                _ => ty.name().into(),
            }
        }
        let name_of = |ty: &Ty| spell(ty, self);
        let mut gap = "";
        for (path, alias) in &self.imports {
            write!(f, "import {path}")?;
            if path.rsplit("::").next() != Some(alias) {
                write!(f, " as {alias}")?;
            }
            writeln!(f)?;
            gap = "\n";
        }
        for export in &self.types {
            f.write_str(gap)?;
            export.write(f, name_of)?;
            gap = "\n";
        }
        for export in &self.exports {
            f.write_str(gap)?;
            docs(f, &export.docs, "")?;
            write!(f, "fn {}", export.name)?;
            export.signature.write(f, name_of)?;
            writeln!(f)?;
            gap = "\n";
        }
        Ok(())
    }
}
