//! Sugu's standard library. It ships inside the compiler as Sugu source, and a
//! program contains only the modules it imports.

use crate::gather::Gather;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::interface::Interface;
use crate::lower::Interfaces;
use crate::{ast, lexer, parser};

// Only the library test runner links the original sources.
macro_rules! modules {
    ($($name:literal),*) => {
        const MODULES: &[(&str, &str)] = &[$(
            (concat!("std::", $name), include_str!(concat!(env!("OUT_DIR"), "/", $name, ".sg.inc"))),
        )*];
        pub const WITH_TESTS: &[(&str, &str)] = &[$(
            (concat!("std::", $name), include_str!(concat!("../std/", $name, ".sg"))),
        )*];
    };
}

modules!("files", "process", "input", "json", "math", "path", "text");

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

/// Parses the modules for interface publication or the library's own tests.
pub fn files(modules: &[(&str, &str)]) -> BTreeMap<Rc<str>, ast::File> {
    let parsed = |(name, source): &(&str, &str)| (Rc::from(*name), parse(source));
    modules.iter().map(parsed).gather()
}

/// Every module whose name is `name` or starts with it, such as `std`.
pub fn interfaces(name: &str) -> Vec<(&'static str, Interface)> {
    let mut published = publish(&files(MODULES));
    let inside = format!("{name}::");
    let modules = MODULES.iter().map(|(name, _)| *name);
    modules
        .filter(|module| *module == name || module.starts_with(&inside))
        .map(|module| {
            let interface = published.get_mut(module).and_then(Option::take);
            (module, interface.expect("published above"))
        })
        .gather()
}

fn parse(source: &str) -> ast::File {
    parser::parse(lexer::lex(source)).unwrap_or_else(|_| panic!("the library is tested"))
}
