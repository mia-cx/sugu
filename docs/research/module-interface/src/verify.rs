//! Runs `cases.txt` three ways: against the expected verdicts, with interface files
//! against whole-program checking, and with one published fact removed at a time.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use crate::ast::{self, Module};
use crate::check::{Env, check};
use crate::interface::{Interface, Mode, Names, Needs, Ty, render};
use crate::lexer;
use crate::project::{Files, interface_file};

struct Case {
    name: String,
    expected: Vec<String>,
    modules: Vec<(String, String)>,
}

type Loaded = HashMap<String, Interface>;

impl Env for Loaded {
    fn interface(&self, path: &str) -> Option<&Interface> {
        self.get(path)
    }
}

pub fn run() -> bool {
    let cases = parse(include_str!("../cases.txt"));
    let dir = std::env::temp_dir().join(format!("sugu-interface-cases-{}", std::process::id()));
    let mut good = true;
    let mut rejected = 0;
    let mut published = vec![];
    for case in &cases {
        let tokens: Vec<_> = case.modules.iter().map(|m| lexer::lex(&m.1)).collect();
        let asts: Vec<(String, Module)> = case
            .modules
            .iter()
            .zip(&tokens)
            .map(|((name, text), t)| (name.clone(), ast::parse(text, t, false).expect(name)))
            .collect();

        std::fs::create_dir_all(&dir).unwrap();
        for (name, ast) in &asts {
            std::fs::write(interface_file(&dir, name), render(name, ast, true)).unwrap();
        }
        let files = Files::new(&dir, asts.iter().map(|a| a.0.clone()));
        let from_files = verdict(&asts, &files);
        let whole = whole_program(&asts);
        let from_source = verdict(&asts, &whole);

        rejected += !case.expected.is_empty() as usize;
        if codes(&from_files) != case.expected {
            good = false;
            println!(
                "FAIL {}\n  expected {:?}\n  found    {from_files:#?}",
                case.name, case.expected
            );
        }
        if from_files != from_source {
            good = false;
            println!(
                "DIFFERS {}\n  files {from_files:?}\n  whole {from_source:?}",
                case.name
            );
        }
        if case.expected.is_empty() {
            for hidden in undeclared(&asts, &whole) {
                good = false;
                println!("UNSOUND {}: {hidden}", case.name);
            }
        }
        published.push(from_files);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    println!(
        "{} programs, {} accepted, {rejected} rejected: {}",
        cases.len(),
        cases.len() - rejected,
        if good {
            "files, whole program and expectations agree"
        } else {
            "FAILED"
        }
    );

    println!(
        "\n| Fact removed | Wrongly accepted | Wrongly rejected | Other error |\n| --- | ---: | ---: | ---: |"
    );
    for (fact, remove) in ABLATIONS {
        let (mut accepted, mut refused, mut other) = (0, 0, 0);
        for (case, full) in cases.iter().zip(&published) {
            let tokens: Vec<_> = case.modules.iter().map(|m| lexer::lex(&m.1)).collect();
            let asts: Vec<(String, Module)> = case
                .modules
                .iter()
                .zip(&tokens)
                .map(|((name, text), t)| (name.clone(), ast::parse(text, t, false).unwrap()))
                .collect();
            let mut env = Loaded::new();
            for (name, ast) in &asts {
                let mut i = Names::new(name, ast).interface(false);
                remove(&mut i);
                env.insert(name.clone(), i);
            }
            let result = verdict(&asts, &env);
            match (full.is_empty(), result.is_empty()) {
                (false, true) => accepted += 1,
                (true, false) => refused += 1,
                _ if codes(&result) != codes(full) => other += 1,
                _ => {}
            }
        }
        println!("| {fact} | {accepted} | {refused} | {other} |");
    }
    good
}

/// Facts taken straight from every module's source, hidden fields included.
fn whole_program(asts: &[(String, Module)]) -> Loaded {
    let load = |(name, ast): &(String, Module)| {
        let names = Names::new(name, ast);
        let mut public = names.interface(false);
        let private = names.interface(true);
        for (s, sig) in public.structs.iter_mut() {
            Arc::make_mut(sig).fields = private.structs[s].fields.clone();
        }
        (name.clone(), public)
    };
    asts.iter().map(load).collect()
}

/// Recomputes from bodies alone what each export uses and whether each struct must move,
/// and lists anything its interface does not admit to.
fn undeclared(asts: &[(String, Module)], declared: &Loaded) -> Vec<String> {
    let mut actual: Loaded = asts
        .iter()
        .map(|(n, _)| (n.clone(), declared[n].clone()))
        .collect();
    for sig in actual.values_mut().flat_map(|i| i.fns.values_mut()) {
        Arc::make_mut(sig).needs = Needs::default();
    }
    for sig in actual.values_mut().flat_map(|i| i.structs.values_mut()) {
        // Only an explicit `move` on a struct without move-only parts is taken on trust.
        let trusted = !sig
            .fields
            .iter()
            .any(|f| matches!(f.ty, Ty::Named(..) | Ty::Array(_)));
        let sig = Arc::make_mut(sig);
        sig.move_only &= trusted;
    }
    loop {
        let mut changed = false;
        for (name, ast) in asts {
            let uses = check(name, ast, &actual).uses;
            for (f, sig) in actual.get_mut(name).unwrap().fns.iter_mut() {
                if sig.needs != uses[f] {
                    Arc::make_mut(sig).needs = uses[f].clone();
                    changed = true;
                }
            }
        }
        for (name, _) in asts {
            for s in declared[name].structs.keys() {
                let moves = actual[name].structs[s]
                    .fields
                    .iter()
                    .any(|f| holds_owner(&f.ty, &actual));
                if moves && !actual[name].structs[s].move_only {
                    let i = actual.get_mut(name).unwrap();
                    Arc::make_mut(i.structs.get_mut(s).unwrap()).move_only = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut out = vec![];
    for (name, i) in &actual {
        for (f, sig) in &i.fns {
            for s in sig
                .needs
                .services
                .difference(&declared[name].fns[f].needs.services)
            {
                out.push(format!("{name}#{f} uses {s}"));
            }
        }
        for (s, sig) in &i.structs {
            if sig.move_only && !declared[name].structs[s].move_only {
                out.push(format!("{name}::{s} is move-only"));
            }
        }
    }
    out
}

fn holds_owner(ty: &Ty, all: &Loaded) -> bool {
    match ty {
        Ty::Array(t) => holds_owner(t, all),
        Ty::Named(m, n) => all[&**m].structs.get(&**n).is_some_and(|s| s.move_only),
        _ => false,
    }
}

fn verdict(asts: &[(String, Module)], env: &dyn Env) -> Vec<(String, String)> {
    let mut out = vec![];
    for (name, ast) in asts {
        for d in check(name, ast, env).diags {
            out.push((format!("{} {name}:{}", d.code, d.line), d.message));
        }
    }
    out
}

fn codes(verdict: &[(String, String)]) -> Vec<String> {
    let mut codes: Vec<_> = verdict.iter().map(|v| v.0.clone()).collect();
    codes.sort();
    codes
}

fn parse(text: &str) -> Vec<Case> {
    let mut cases = vec![];
    for block in text.split("\n=== ").skip(1) {
        let (head, body) = block.split_once('\n').unwrap();
        let (name, expected) = head.split_once(" | ").unwrap();
        let mut expected: Vec<String> = match expected {
            "ok" => vec![],
            list => list.split(", ").map(String::from).collect(),
        };
        expected.sort();
        let modules = format!("\n{body}")
            .split("\n--- ")
            .skip(1)
            .map(|m| {
                m.split_once('\n')
                    .map(|(n, t)| (n.into(), format!("{t}\n")))
                    .unwrap()
            })
            .collect();
        cases.push(Case {
            name: name.into(),
            expected,
            modules,
        });
    }
    cases
}

type Remove = fn(&mut Interface);

const ABLATIONS: [(&str, Remove); 11] = [
    ("parameter names", |i| each_param(i, |p| p.name.clear())),
    ("parameter order", |i| {
        for f in i.fns.values_mut() {
            Arc::make_mut(f).params.sort_by(|a, b| a.name.cmp(&b.name));
        }
    }),
    ("`&` and `&mut`", |i| each_param(i, |p| p.mode = Mode::Own)),
    ("parameter types", |i| each_param(i, |p| p.ty = Ty::Unknown)),
    ("which parameters have defaults", |i| {
        each_param(i, |p| p.has_default = false)
    }),
    ("result type", |i| {
        for f in i.fns.values_mut() {
            Arc::make_mut(f).ret = Ty::Unknown;
        }
    }),
    ("`needs` on functions", |i| {
        for f in i.fns.values_mut() {
            Arc::make_mut(f).needs = Needs::default();
        }
    }),
    ("`needs` on callback types", |i| {
        each_param(i, |p| {
            if let Ty::Fn(f) = &mut p.ty {
                Arc::make_mut(f).needs = Needs::default();
            }
        })
    }),
    ("`move` on types", |i| {
        for s in i.structs.values_mut() {
            Arc::make_mut(s).move_only = false;
        }
    }),
    ("`opaque` on types", |i| {
        for s in i.structs.values_mut() {
            Arc::make_mut(s).opaque = false;
        }
    }),
    ("public fields", |i| {
        for s in i.structs.values_mut() {
            Arc::make_mut(s).fields.clear();
        }
    }),
];

fn each_param(i: &mut Interface, change: impl Fn(&mut crate::interface::ParamSig)) {
    for f in i.fns.values_mut() {
        Arc::make_mut(f).params.iter_mut().for_each(&change);
    }
}

/// Applies random edits to a small project and compares each incremental result with a
/// check from nothing.
pub fn fuzz(rounds: usize) -> bool {
    use crate::generate::{EDITS, edit, project};
    use crate::project::{Policy, run};
    let root = std::env::temp_dir().join(format!("sugu-interface-fuzz-{}", std::process::id()));
    let (kept, scratch) = (root.join("kept"), root.join("scratch"));
    let modules = 60;
    project(&kept, modules);
    project(&scratch, modules);
    run(&kept, 1, Policy::Item, true);
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 20) as usize % n
    };
    let mut wrong = 0;
    let mut with_errors = 0;
    let mut kinds = BTreeMap::new();
    let mut applied: Vec<(&str, String)> = vec![];
    for _ in 0..rounds {
        // Undoing as often as editing keeps the project moving between clean and broken.
        let (kind, module) = if applied.len() > random(4) {
            applied.swap_remove(random(applied.len()))
        } else {
            let edit = (
                EDITS[random(EDITS.len())].0,
                format!("m{:03}", random(modules)),
            );
            applied.push(edit.clone());
            edit
        };
        if edit(&kept, &module, kind) {
            *kinds.entry(kind).or_insert(0) += 1;
        }
        edit(&scratch, &module, kind);
        let incremental = run(&kept, 1, Policy::Item, false);
        let full = run(&scratch, 1, Policy::Item, true);
        with_errors += !full.diags.is_empty() as usize;
        if incremental.diags != full.diags {
            wrong += 1;
        }
    }
    remove(&root);
    println!(
        "{rounds} random edits {kinds:?}: {with_errors} left errors, {wrong} disagreed with a full check"
    );
    wrong == 0
}

fn remove(dir: &Path) {
    std::fs::remove_dir_all(dir).unwrap();
}
