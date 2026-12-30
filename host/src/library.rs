//! Sugu's standard library. It ships inside the compiler as Sugu source, and a
//! program contains only the modules it imports.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::interface::Interface;
use crate::lower::Interfaces;
use crate::{ast, lexer, parser};

const MODULES: [(&str, &str); 7] = [
    ("std::files", include_str!("../std/files.sg")),
    ("std::process", include_str!("../std/process.sg")),
    ("std::input", include_str!("../std/input.sg")),
    ("std::json", include_str!("../std/json.sg")),
    ("std::math", include_str!("../std/math.sg")),
    ("std::path", include_str!("../std/path.sg")),
    ("std::text", include_str!("../std/text.sg")),
];

/// Modules with such a name come from the app that runs a script.
pub const HOST: &str = "host::";

/// Whether a module name belongs to the library or to the app that runs a script, also when
/// no such module exists. No package can have a module like that.
pub fn owns(module: &str) -> bool {
    module == "std" || module.starts_with("std::") || module.starts_with(HOST)
}

pub fn source(module: &str) -> Option<&'static str> {
    let found = MODULES.iter().find(|(name, _)| *name == module);
    found.map(|(_, source)| *source)
}

/// The library modules that `file` imports, and those that they import.
pub fn imported(file: &ast::File) -> BTreeMap<Rc<str>, ast::File> {
    let mut found = BTreeMap::new();
    let names = |file: &ast::File| -> Vec<String> {
        file.imports.iter().map(|i| i.path.join("::")).collect()
    };
    let mut open = names(file);
    while let Some(name) = open.pop() {
        // The checker reports a module that doesn't exist where it is imported.
        if let Some(source) = source(&name)
            && !found.contains_key(name.as_str())
        {
            let file = parse(source);
            open.extend(names(&file));
            found.insert(name.into(), file);
        }
    }
    found
}

/// What these library modules publish.
pub fn publish(files: &BTreeMap<Rc<str>, ast::File>) -> Interfaces {
    let mut interfaces = Interfaces::new();
    // A module comes after those it imports, so each needs only earlier ones.
    while interfaces.len() < files.len() {
        for (name, file) in files {
            let ready =
                |import: &ast::Import| interfaces.contains_key(import.path.join("::").as_str());
            if !interfaces.contains_key(name) && file.imports.iter().all(ready) {
                let interface = Interface::publish(name, file, &interfaces);
                let interface = interface.unwrap_or_else(|_| panic!("`{name}` is tested"));
                interfaces.insert(name.clone(), Some(interface));
            }
        }
    }
    interfaces
}

pub fn files() -> BTreeMap<Rc<str>, ast::File> {
    let parsed = |(name, source): &(&str, &str)| (Rc::from(*name), parse(source));
    MODULES.iter().map(parsed).collect()
}

/// Every module whose name is `name` or starts with it, such as `std`.
pub fn interfaces(name: &str) -> Vec<(&'static str, Interface)> {
    let mut published = publish(&files());
    let inside = format!("{name}::");
    let modules = MODULES.iter().map(|(name, _)| *name);
    modules
        .filter(|module| *module == name || module.starts_with(&inside))
        .map(|module| {
            (
                module,
                published.remove(module).flatten().expect("published above"),
            )
        })
        .collect()
}

fn parse(source: &str) -> ast::File {
    parser::parse(lexer::lex(source)).unwrap_or_else(|_| panic!("the library is tested"))
}
