//! PROTOTYPE, throwaway. Answers "what must a compiled module publish about itself?"
//! (https://github.com/mia-cx/sugu/issues/26). Findings: ../module-interface.md
//!
//! verify                                   run cases.txt and the random edits
//! show FILE MODULE [--no-docs]             print a module's interface
//! gen DIR MODULES                          write the synthetic project
//! edit DIR MODULE KIND                     apply or undo a named edit
//! check DIR [--fresh] [--by-module] [-j N] check a project

mod ast;
mod check;
mod generate;
mod interface;
mod lexer;
mod project;
mod verify;

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let has = |flag: &str| args.contains(&flag);
    match args[..] {
        ["verify"] => {
            let (cases, edits) = (verify::run(), verify::fuzz(1000));
            std::process::exit(!(cases && edits) as i32);
        }
        ["show", file, module, ..] => {
            let text = std::fs::read_to_string(file).unwrap();
            let ast = match ast::parse(&text, &lexer::lex(&text), false) {
                Ok(ast) => ast,
                Err((line, message)) => {
                    eprintln!("{file}:{line}: {message}");
                    std::process::exit(1);
                }
            };
            print!("{}", interface::render(module, &ast, !has("--no-docs")));
        }
        ["gen", dir, modules] => generate::project(Path::new(dir), modules.parse().unwrap()),
        ["edit", dir, module, kind] => assert!(generate::edit(Path::new(dir), module, kind)),
        ["check", dir, ..] => {
            let threads = args
                .iter()
                .position(|a| *a == "-j")
                .map_or(1, |i| args[i + 1].parse().unwrap());
            let policy = if has("--by-module") {
                project::Policy::Module
            } else {
                project::Policy::Item
            };
            let r = project::run(Path::new(dir), threads, policy, has("--fresh"));
            for (module, d) in r.diags.iter().take(if has("--quiet") { 0 } else { 5 }) {
                eprintln!("{module}:{}: {}: {}", d.line, d.code, d.message);
            }
            let peak = std::fs::read_to_string("/proc/self/status").unwrap();
            let peak = peak
                .lines()
                .find_map(|l| l.strip_prefix("VmHWM:"))
                .unwrap()
                .trim();
            println!(
                "modules={} lines={} rechecked={} errors={} ms={:.1} phases={:.1?} peak={}",
                r.modules,
                r.lines,
                r.rechecked,
                r.diags.len(),
                r.phases.iter().sum::<f64>(),
                r.phases,
                peak.replace(' ', "")
            );
        }
        _ => eprintln!("see the top of src/main.rs"),
    }
}
