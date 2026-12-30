//! Resolve fields and enum cases before function signatures. Module imports may cycle,
//! but a by-value field must always have a finite layout.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::ast::{Callee, File, TypeDecl, TypeName};
use crate::ir::{Definition, HostSig, MapTypes, Members, Ty, Variants};
use crate::library;
use crate::lower::{Interfaces, PRELUDE, scalar};
use crate::{Code, Diagnostic};

const MAX_DEPTH: usize = 32;

pub fn container(ty: Ty, span: crate::Span) -> Result<Ty, Diagnostic> {
    if ty.depth() > MAX_DEPTH {
        return Err(too_deep(span));
    }
    let size = ty.layout().size();
    if size > crate::ir::MAX_STRUCT {
        return Err(Diagnostic::new(
            Code::TooLarge,
            span,
            format!(
                "{} takes {size} bytes here, and at most {} are allowed",
                ty.name(),
                crate::ir::MAX_STRUCT
            ),
        ));
    }
    Ok(ty)
}

fn is_nothing(name: &Callee) -> bool {
    name.qualifier.is_none() && name.name == "Nothing"
}

/// Fields and signatures resolve names in different scopes but share container rules.
pub fn resolve_type(
    ty: &TypeName,
    depth: usize,
    named: &mut impl FnMut(&Callee, usize) -> Result<Ty, Option<Box<Diagnostic>>>,
) -> Result<Ty, Option<Box<Diagnostic>>> {
    // Count containers and named fields together before following another edge.
    if depth > MAX_DEPTH {
        return Err(Some(Box::new(too_deep(ty.span()))));
    }
    let resolved = match ty {
        TypeName::Named(name) if is_nothing(name) => {
            return Err(Some(Box::new(Diagnostic::new(
                Code::UnknownType,
                name.span,
                "`Nothing` stands only for the success of a Result, as in `Result<Nothing, String>`",
            ))));
        }
        TypeName::Named(name) => return named(name, depth),
        TypeName::Array(item) => Ty::Array(Rc::new(resolve_type(item, depth + 1, named)?)),
        TypeName::Map(pair, _) => {
            let key = resolve_type(&pair[0], depth + 1, named)?;
            if !matches!(key, Ty::Int | Ty::String) {
                return Err(Some(Box::new(Diagnostic::new(
                    Code::TypeMismatch,
                    pair[0].span(),
                    format!("a map key must be Int or String, found {key}"),
                ))));
            }
            Ty::Map(Rc::new(MapTypes {
                key,
                value: resolve_type(&pair[1], depth + 1, named)?,
            }))
        }
        TypeName::Result(pair, _) => {
            let value = match &pair[0] {
                TypeName::Named(name) if is_nothing(name) => None,
                value => Some(resolve_type(value, depth + 1, named)?),
            };
            let error = resolve_type(&pair[1], depth + 1, named)?;
            Ty::Variant(Rc::new(Variants::result(value, error)))
        }
        TypeName::Option(inner, _) => {
            let value = resolve_type(inner, depth + 1, named)?;
            Ty::Variant(Rc::new(Variants::option(value)))
        }
    };
    container(resolved, ty.span()).map_err(|d| Some(Box::new(d)))
}

pub type Definitions = BTreeMap<String, Rc<Definition>>;
type Name = (Rc<str>, String);
type ResultMap = BTreeMap<Rc<str>, Result<Definitions, Vec<Diagnostic>>>;

/// Resolve a group of public declarations together, or a single file against
/// the public types its dependencies have already resolved.
pub fn resolve<'a>(
    files: impl IntoIterator<Item = (&'a Rc<str>, &'a File)>,
    imports: &Interfaces,
    public: bool,
    hosts: &[HostSig],
) -> ResultMap {
    let mut group = Group {
        imports,
        declarations: BTreeMap::new(),
        active: BTreeSet::new(),
        resolved: BTreeMap::new(),
        results: BTreeMap::new(),
    };
    for (path, file) in files {
        group.results.insert(path.clone(), Ok(Definitions::new()));
        for decl in &file.types {
            if public && decl.export.is_none() {
                continue;
            }
            let name = &decl.name;
            let key = (path.clone(), name.clone());
            if matches!(
                name.as_str(),
                "Array" | "Map" | "Result" | "Option" | "Nothing"
            ) || scalar(name).is_some()
                || PRELUDE.contains(&name.as_str())
                || group.declarations.contains_key(&key)
                || (public
                    && file
                        .types
                        .iter()
                        .any(|d| d.export.is_none() && d.name == *name))
                || file.functions.iter().any(|f| f.name == *name)
                || hosts.iter().any(|h| h.name == *name)
            {
                group.fail(
                    path,
                    Some(Diagnostic::new(
                        Code::DuplicateName,
                        decl.span,
                        format!("the name `{name}` is already taken"),
                    )),
                );
                continue;
            }
            group.declarations.insert(key, (file, decl));
        }
    }
    for key in group.declarations.keys().cloned().collect::<Vec<_>>() {
        if let Some(def) = group.get(&key, 1)
            && let Some(Ok(local)) = group.results.get_mut(&key.0)
        {
            local.insert(key.1, def);
        }
    }
    group.results
}

struct Group<'a> {
    imports: &'a Interfaces,
    declarations: BTreeMap<Name, (&'a File, &'a TypeDecl)>,
    active: BTreeSet<Name>,
    resolved: BTreeMap<Name, Option<Rc<Definition>>>,
    results: ResultMap,
}

impl Group<'_> {
    fn fail(&mut self, path: &Rc<str>, error: Option<Diagnostic>) {
        let result = self.results.get_mut(path).expect("known module");
        if result.is_ok() {
            *result = Err(Vec::new());
        }
        if let Err(errors) = result {
            errors.extend(error);
        }
    }

    fn get(&mut self, key: &Name, depth: usize) -> Option<Rc<Definition>> {
        if let Some(done) = self.resolved.get(key) {
            return done.clone();
        }
        self.active.insert(key.clone());
        let (file, decl) = self.declarations[key];
        let result = match self.build(&key.0, file, decl, depth) {
            Ok(def) => Some(Rc::new(def)),
            Err(error) => {
                self.fail(&key.0, error);
                None
            }
        };
        self.active.remove(key);
        self.resolved.insert(key.clone(), result.clone());
        result
    }

    fn build(
        &mut self,
        path: &Rc<str>,
        file: &File,
        decl: &TypeDecl,
        depth: usize,
    ) -> Result<Definition, Option<Diagnostic>> {
        let (kind, member) = if decl.is_enum {
            ("enum", "case")
        } else {
            ("struct", "field")
        };
        if !decl.has_body && !path.starts_with(library::HOST) {
            return Err(Some(Diagnostic::new(
                Code::EmptyStruct,
                decl.span,
                "only the interface of a host module can leave out the fields",
            )));
        }
        if decl.members.is_empty() && decl.has_body {
            return Err(Some(Diagnostic::new(
                if decl.is_enum {
                    Code::UnexpectedToken
                } else {
                    Code::EmptyStruct
                },
                decl.span,
                if decl.is_enum {
                    "an enum needs at least one case"
                } else {
                    "a struct needs at least one field"
                },
            )));
        }
        let mut fields = Vec::new();
        let mut cases = Vec::new();
        let mut names = BTreeSet::new();
        for field in &decl.members {
            if !names.insert(&field.name) {
                return Err(Some(Diagnostic::new(
                    Code::DuplicateName,
                    field.span,
                    format!("{member} `{}` is declared twice", field.name),
                )));
            }
            let Some(name) = &field.ty else {
                cases.push((field.name.clone(), None));
                continue;
            };
            let ty = resolve_type(name, depth, &mut |name, depth| {
                self.field(path, file, name, depth)
                    .map_err(|e| e.map(Box::new))
            })
            .map_err(|e| e.map(|d| *d))?;
            if ty.move_only() && !decl.move_only {
                return Err(Some(Diagnostic::needs_move(
                    decl.span,
                    decl.keyword_byte,
                    format!(
                        "{member} `{}` owns a {ty}, so declare `move {kind} {}`",
                        field.name, decl.name
                    ),
                )));
            }
            if decl.is_enum {
                cases.push((field.name.clone(), Some(ty)));
            } else {
                fields.push((field.name.clone(), ty));
            }
        }
        let members = if decl.is_enum {
            Members::Cases(cases)
        } else {
            Members::Fields(fields)
        };
        let def = Definition::new(path.clone(), decl.name.clone(), members, decl.move_only);
        if def.depth > MAX_DEPTH {
            return Err(Some(too_deep(decl.span)));
        }
        let size = def.layout().size();
        if size > crate::ir::MAX_STRUCT {
            let message = format!(
                "`{}` takes {size} bytes, and the limit is {}",
                def.name,
                crate::ir::MAX_STRUCT
            );
            return Err(Some(Diagnostic::new(Code::TooLarge, decl.span, message)));
        }
        Ok(def)
    }

    fn field(
        &mut self,
        path: &Rc<str>,
        file: &File,
        ty: &Callee,
        depth: usize,
    ) -> Result<Ty, Option<Diagnostic>> {
        let name = &ty.name;
        let module = if let Some((alias, at)) = &ty.qualifier {
            let Some(import) = file.imports.iter().find(|i| i.name == *alias) else {
                return Err(Some(Diagnostic::new(
                    Code::UnimportedModule,
                    *at,
                    format!("no import names a module `{alias}`"),
                )));
            };
            Rc::from(import.path.join("::"))
        } else {
            if let Some(ty) = scalar(name) {
                return Ok(ty);
            }
            path.clone()
        };
        let key = (module.clone(), name.clone());
        if ty.qualifier.is_some()
            && self
                .declarations
                .get(&key)
                .is_some_and(|(_, decl)| decl.export.is_none())
        {
            return Err(Some(Diagnostic::new(
                Code::NotExported,
                ty.span,
                format!("module `{module}` does not export a type named `{name}`"),
            )));
        }
        if self.active.contains(&key) {
            return Err(Some(Diagnostic::new(
                Code::RecursiveStruct,
                ty.span,
                format!(
                    "`{name}` would contain itself. Store nodes in an array and refer to children by index"
                ),
            )));
        }
        if self.declarations.contains_key(&key) {
            if depth == MAX_DEPTH {
                return Err(Some(too_deep(ty.span)));
            }
            return self.get(&key, depth + 1).map(Ty::Named).ok_or(None);
        }
        if ty.qualifier.is_none() {
            if let Some(decl) = file
                .types
                .iter()
                .find(|d| d.name == *name && d.export.is_none())
            {
                let kind = if decl.is_enum { "enum" } else { "struct" };
                return Err(Some(Diagnostic::new(
                    Code::PrivateType,
                    ty.span,
                    format!("export the {kind} `{name}` before using it in a public declaration"),
                )));
            }
            return Err(Some(Diagnostic::new(
                Code::UnknownType,
                ty.span,
                format!("unknown type `{name}`"),
            )));
        }
        if !self.results.contains_key(&module) {
            let interface = self
                .imports
                .get(&module)
                .and_then(Option::as_ref)
                .ok_or(None)?;
            if let Some(item) = interface.types.iter().find(|s| s.def.name == *name) {
                return Ok(Ty::Named(item.def.clone()));
            }
        }
        Err(Some(Diagnostic::new(
            Code::NotExported,
            ty.span,
            format!("module `{module}` does not export a type named `{name}`"),
        )))
    }
}

fn too_deep(span: crate::Span) -> Diagnostic {
    Diagnostic::new(
        Code::StructDepth,
        span,
        format!(
            "structs, enums, results, options, arrays and maps can nest at most {MAX_DEPTH} levels deep"
        ),
    )
}
