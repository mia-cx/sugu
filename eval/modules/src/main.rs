//! Checks and runs multi-module Sugu for the agent token eval. The parser and checker
//! are the module-interface prototype's; this adds an interpreter so that hidden checks
//! can judge behaviour, and two switches for syntax variations.
//!
//! check DIR [flags]             print diagnostics; exit 1 when there are any
//! show DIR MODULE [--no-docs]   print a module's interface
//! run DIR MODULE [flags]        check, then call the module's `run` function
//!
//! `DIR/src/app/x.sg` is module `app::x`. Flags: `--implicit-borrows` for calls without
//! `&`, and `--labels=all` or `--labels=none` for calls with only named or positional
//! arguments.

#![allow(dead_code)] // The prototype's modules hold parts this tool does not use.

#[path = "../../../docs/research/module-interface/src/ast.rs"]
mod ast;
#[path = "../../../docs/research/module-interface/src/check.rs"]
mod check;
#[path = "../../../docs/research/module-interface/src/interface.rs"]
mod interface;
mod labels;
#[path = "../../../docs/research/module-interface/src/lexer.rs"]
mod lexer;
mod run;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::exit;

use check::{Diag, Env, check};
use interface::{Interface, Names};

const STD: [(&str, &str); 3] = [
    ("std::files", include_str!("../std/files.sg")),
    ("std::text", include_str!("../std/text.sg")),
    ("host::files", include_str!("../std/host_files.sg")),
];

type Modules = BTreeMap<String, ast::Module<'static>>;

struct Interfaces(BTreeMap<String, Interface>);

impl Env for Interfaces {
    fn interface(&self, path: &str) -> Option<&Interface> {
        self.0.get(path)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let labels = args.iter().find_map(|a| a.strip_prefix("--labels="));
    if has("--implicit-borrows") {
        check::IMPLICIT_BORROWS.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let (dir, module) = match words[..] {
        ["check", dir] => (dir, None),
        ["show" | "run", dir, module] => (dir, Some(module)),
        _ => {
            eprintln!("see the top of src/main.rs");
            exit(2);
        }
    };
    let (modules, mut diags) = load(Path::new(dir));
    if words[0] == "show" {
        let ast = modules.get(module.unwrap()).expect("no such module");
        print!(
            "{}",
            interface::render(module.unwrap(), ast, !has("--no-docs"))
        );
        return;
    }
    let env = Interfaces(
        modules
            .iter()
            .map(|(path, ast)| (path.clone(), Names::new(path, ast).interface(false)))
            .collect(),
    );
    for (path, ast) in &modules {
        diags.extend(
            check(path, ast, &env)
                .diags
                .into_iter()
                .map(|d| (path.clone(), d)),
        );
        if let Some(rule) = labels
            && !path.starts_with("std::")
        {
            diags.extend(
                labels::check(path, ast, &env, rule == "all")
                    .into_iter()
                    .map(|d| (path.clone(), d)),
            );
        }
    }
    for (path, d) in &diags {
        eprintln!(
            "src/{}.sg:{}: {}: {}",
            path.replace("::", "/"),
            d.line,
            d.code,
            d.message
        );
    }
    if !diags.is_empty() {
        exit(1);
    }
    if words[0] == "run"
        && let Err(message) = run::run(&modules, module.unwrap())
    {
        eprintln!("panic: {message}");
        exit(101);
    }
}

/// Reads and parses every module. The sources live as long as the process.
fn load(dir: &Path) -> (Modules, Vec<(String, Diag)>) {
    let mut sources: BTreeMap<String, String> = STD
        .iter()
        .map(|(p, s)| (p.to_string(), s.to_string()))
        .collect();
    find(&dir.join("src"), "", &mut sources);
    let (mut modules, mut diags) = (Modules::new(), vec![]);
    for (path, text) in sources {
        let text: &'static str = text.leak();
        match ast::parse(text, &lexer::lex(text), false) {
            Ok(ast) => {
                modules.insert(path, ast);
            }
            Err((line, message)) => diags.push((
                path,
                Diag {
                    line,
                    code: "S001",
                    message,
                },
            )),
        }
    }
    (modules, diags)
}

fn find(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
    for entry in std::fs::read_dir(dir)
        .expect("the project has a src folder")
        .flatten()
    {
        let path = entry.path();
        let name = format!("{prefix}{}", path.file_stem().unwrap().to_string_lossy());
        if path.is_dir() {
            find(&path, &format!("{name}::"), out);
        } else if path.extension().is_some_and(|e| e == "sg") {
            out.insert(name, std::fs::read_to_string(path).unwrap());
        }
    }
}
