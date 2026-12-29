//! Checks a project on disk, rechecking only what a change can affect.
//!
//! `<dir>/src/app/x.sg` is module `app::x`. `<dir>/out/app.x.sgi` is its interface,
//! and `<dir>/out/state` remembers hashes and what each result relied on.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use crate::ast::{self, Module};
use crate::check::{Checked, Diag, Env, check};
use crate::interface::{Interface, Names, hash_of, render};
use crate::lexer;

#[derive(Clone, Copy, PartialEq)]
pub enum Policy {
    /// Recheck a module when an item it relied on changed.
    Item,
    /// Recheck a module when anything changed in an interface it relied on.
    Module,
}

/// Loads interfaces from their files, each at most once.
pub struct Files {
    dir: PathBuf,
    loaded: HashMap<String, OnceLock<Option<Interface>>>,
}

impl Files {
    pub fn new(dir: &Path, modules: impl Iterator<Item = String>) -> Self {
        Files {
            dir: dir.into(),
            loaded: modules.map(|m| (m, OnceLock::new())).collect(),
        }
    }
}

impl Env for Files {
    fn interface(&self, path: &str) -> Option<&Interface> {
        let load = || {
            let text = std::fs::read_to_string(interface_file(&self.dir, path)).ok()?;
            Some(read_interface(&text))
        };
        self.loaded.get(path)?.get_or_init(load).as_ref()
    }
}

pub fn read_interface(text: &str) -> Interface {
    let ast = ast::parse(text, &lexer::lex(text), true).expect("the checker wrote this file");
    Names::new(ast.path.as_ref().unwrap(), &ast).interface(false)
}

pub fn interface_file(dir: &Path, module: &str) -> PathBuf {
    dir.join(format!("{}.sgi", module.replace("::", ".")))
}

#[derive(Default)]
struct Entry {
    source: u64,
    code: u64,
    items: Vec<(String, u64)>,
    deps: Vec<(String, String, u64)>,
    diags: Vec<Diag>,
}

pub struct Report {
    pub modules: usize,
    pub lines: usize,
    pub rechecked: usize,
    pub diags: Vec<(String, Diag)>,
    /// Milliseconds: read and hash, parse and publish, choose, check, save.
    pub phases: [f64; 5],
}

pub fn run(dir: &Path, threads: usize, policy: Policy, fresh: bool) -> Report {
    let mut clock = Instant::now();
    let mut lap = || {
        let ms = clock.elapsed().as_secs_f64() * 1e3;
        clock = Instant::now();
        ms
    };
    let out = dir.join("out");
    if fresh {
        let _ = std::fs::remove_dir_all(&out);
    }
    std::fs::create_dir_all(&out).unwrap();
    let mut old = load_state(&out.join("state"));
    let mut files = vec![];
    find(&dir.join("src"), "", &mut files);
    files.sort();
    let sources = parallel(threads, files.len(), |i| {
        let text = std::fs::read_to_string(&files[i].1).unwrap();
        (hash_of(&text), text)
    });
    let read = lap();

    // A module's interface needs only its own source, so this runs in any order.
    enum Step<'a> {
        Same,
        Comments,
        Changed(u64, Result<Module<'a>, Diag>, Vec<(String, u64)>),
    }
    let steps = parallel(threads, files.len(), |i| {
        let (name, (hash, text)) = (&files[i].0, &sources[i]);
        let before = old.get(name);
        if before.is_some_and(|e| e.source == *hash) {
            return Step::Same;
        }
        let tokens = lexer::lex(text);
        let code = lexer::code_hash(&tokens);
        // Moved lines only matter to a module with something to report.
        if before.is_some_and(|e| e.code == code && e.diags.is_empty()) {
            return Step::Comments;
        }
        match ast::parse(text, &tokens, false) {
            Ok(ast) => {
                std::fs::write(interface_file(&out, name), render(name, &ast, true)).unwrap();
                let items = Names::new(name, &ast).interface(false).items();
                Step::Changed(code, Ok(ast), items)
            }
            // Dependents keep working against the last good interface.
            Err((line, message)) => {
                let items = before.map_or(vec![], |e| e.items.clone());
                Step::Changed(
                    code,
                    Err(Diag {
                        line,
                        code: "S001",
                        message,
                    }),
                    items,
                )
            }
        }
    });
    let publish = lap();

    let known: BTreeSet<&str> = files.iter().map(|f| f.0.as_str()).collect();
    let mut current: HashMap<&str, HashMap<&str, u64>> = HashMap::new();
    let mut changed_modules = BTreeSet::new();
    for (i, step) in steps.iter().enumerate() {
        let name = files[i].0.as_str();
        let before = old.get(name).map(|e| &e.items);
        let items = match step {
            Step::Changed(_, _, items) => {
                if before != Some(items) {
                    changed_modules.insert(name.to_string());
                }
                items
            }
            _ => before.unwrap(),
        };
        current.insert(name, items.iter().map(|(n, h)| (n.as_str(), *h)).collect());
    }
    let stale = |e: &Entry| {
        e.deps.iter().any(|(module, item, hash)| {
            let now = match item.as_str() {
                "" => known.contains(module.as_str()) as u64,
                _ => current
                    .get(module.as_str())
                    .and_then(|m| m.get(item.as_str()))
                    .map_or(0, |h| *h),
            };
            now != *hash || (policy == Policy::Module && changed_modules.contains(module))
        })
    };
    let recheck: Vec<usize> = (0..files.len())
        .filter(|&i| matches!(steps[i], Step::Changed(..)) || stale(&old[&files[i].0]))
        .collect();
    drop(current);
    let choose = lap();

    let env = Files::new(&out, files.iter().map(|f| f.0.clone()));
    let results = parallel(threads, recheck.len(), |n| {
        let i = recheck[n];
        let reparsed;
        let ast = match &steps[i] {
            Step::Changed(_, Ok(ast), _) => ast,
            Step::Changed(_, Err(d), _) => {
                return Checked {
                    diags: vec![d.clone()],
                    deps: BTreeMap::new(),
                    uses: HashMap::new(),
                };
            }
            _ => {
                let text = &sources[i].1;
                reparsed = ast::parse(text, &lexer::lex(text), false).unwrap();
                &reparsed
            }
        };
        check(&files[i].0, ast, &env)
    });
    let checked = lap();

    let rechecked = recheck.len();
    let mut dirty = rechecked > 0;
    for (i, step) in steps.into_iter().enumerate() {
        match step {
            Step::Same => {}
            Step::Comments => {
                old.get_mut(&files[i].0).unwrap().source = sources[i].0;
                dirty = true;
            }
            Step::Changed(code, _, items) => {
                let e = old.entry(files[i].0.clone()).or_default();
                (e.source, e.code, e.items) = (sources[i].0, code, items);
            }
        }
    }
    for (n, r) in results.into_iter().enumerate() {
        let e = old.get_mut(&files[recheck[n]].0).unwrap();
        e.deps = r.deps.into_iter().map(|((m, i), h)| (m, i, h)).collect();
        e.diags = r.diags;
    }
    old.retain(|name, _| known.contains(name.as_str()));
    if dirty {
        save_state(&out.join("state"), &old);
    }
    let diags = old
        .iter()
        .flat_map(|(m, e)| e.diags.iter().map(|d| (m.clone(), d.clone())))
        .collect();
    let lines = sources.iter().map(|s| s.1.lines().count()).sum();
    Report {
        modules: files.len(),
        lines,
        rechecked,
        diags,
        phases: [read, publish, choose, checked, lap()],
    }
}

/// Runs `work` for `0..count` on a few threads and keeps the results in order.
fn parallel<T: Send + Sync>(
    threads: usize,
    count: usize,
    work: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    let threads = threads.min(count.div_ceil(8)).max(1);
    if threads == 1 {
        return (0..count).map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let mut parts: Vec<Vec<(usize, T)>> = std::thread::scope(|s| {
        let run = || {
            let mut mine = vec![];
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= count {
                    return mine;
                }
                mine.push((i, work(i)));
            }
        };
        let handles: Vec<_> = (0..threads).map(|_| s.spawn(run)).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut all: Vec<(usize, T)> = parts.drain(..).flatten().collect();
    all.sort_by_key(|p| p.0);
    all.into_iter().map(|p| p.1).collect()
}

fn find(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            find(&path, &format!("{prefix}{stem}::"), out);
        } else if path.extension().is_some_and(|e| e == "sg") {
            out.push((format!("{prefix}{stem}"), path));
        }
    }
}

fn save_state(path: &Path, state: &BTreeMap<String, Entry>) {
    let mut out = String::new();
    for (name, e) in state {
        let _ = writeln!(out, "m {name} {:x} {:x}", e.source, e.code);
        for (item, hash) in &e.items {
            let _ = writeln!(out, "i {item} {hash:x}");
        }
        for (module, item, hash) in &e.deps {
            let _ = writeln!(out, "d {module} {hash:x} {item}");
        }
        for d in &e.diags {
            let _ = writeln!(out, "e {} {} {}", d.line, d.code, d.message);
        }
    }
    let temp = path.with_extension("new");
    std::fs::write(&temp, out).unwrap();
    std::fs::rename(temp, path).unwrap();
}

fn load_state(path: &Path) -> BTreeMap<String, Entry> {
    let mut state = BTreeMap::new();
    let mut current: Option<(String, Entry)> = None;
    let hex = |s: &str| u64::from_str_radix(s, 16).unwrap();
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let (kind, rest) = line.split_once(' ').unwrap();
        let mut parts = rest.splitn(3, ' ');
        let mut next = || parts.next().unwrap_or_default();
        if kind == "m" {
            state.extend(current.take());
            let name = next().to_string();
            current = Some((
                name,
                Entry {
                    source: hex(next()),
                    code: hex(next()),
                    ..Entry::default()
                },
            ));
            continue;
        }
        let e = &mut current.as_mut().unwrap().1;
        match kind {
            "i" => e.items.push((next().into(), hex(next()))),
            "d" => {
                let (module, hash) = (next().to_string(), hex(next()));
                e.deps.push((module, next().into(), hash));
            }
            _ => {
                let line = next().parse().unwrap();
                let code = next();
                let code = CODES.iter().find(|c| **c == code).unwrap();
                e.diags.push(Diag {
                    line,
                    code,
                    message: next().into(),
                });
            }
        }
    }
    state.extend(current);
    state
}

const CODES: [&str; 14] = [
    "S001", "N001", "N002", "T001", "A001", "O001", "O002", "O003", "O004", "O005", "P001", "I001",
    "I002", "V001",
];
