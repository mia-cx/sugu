//! A successful check depends on the source, the presence of its imports,
//! and the particular declarations it used. Cycles need no special handling:
//! compare those declarations only after every interface is available.

use std::collections::BTreeSet;
use std::path::Path;

use crate::cache::{Cache, Digest, sha256};
use crate::diag::Span;
use crate::interface::Interface;
use crate::ir::{Module, Services};
use crate::lower::{self, Interfaces};
use crate::{ast, native, repeat::Summary};

pub struct Checks {
    cache: Cache,
    compiler: Digest,
}

/// What a module was compiled for. Each keeps other results.
#[derive(Clone, Copy)]
pub enum Kind {
    Build,
    /// With its tests.
    Check,
    Run,
}

/// What starting a program needs to know about `main`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// What the program starts with, which calls `main` if that may fail.
    pub function: &'static str,
    pub origin: Span,
    pub takes_arguments: bool,
    pub needs: Services,
}

/// What a program can start with, as the cache numbers them.
const ENTRIES: [&str; 2] = ["main", lower::START];

impl Entry {
    pub fn new(module: &Module) -> Self {
        let function = lower::entry(&module.functions);
        let main = &module.functions[function];
        Self {
            function,
            origin: main.origin,
            takes_arguments: !main.param_modes.is_empty(),
            needs: main.needs,
        }
    }
}

pub struct Record {
    pub imports: Vec<String>,
    pub summaries: Vec<Summary>,
    pub interface: String,
    pub exports: Vec<Digest>,
    pub c_digest: Option<Digest>,
    pub computes_text: bool,
    /// Only for the module of a program that has `main`.
    pub entry: Option<Entry>,
    pub used: Vec<Digest>,
}

impl Checks {
    pub fn open() -> Option<Self> {
        Self::new(Cache::open("check-2", 64 << 20)?)
    }

    pub fn new(cache: Cache) -> Option<Self> {
        Some(Self {
            cache,
            compiler: compiler("check-v9")?,
        })
    }

    pub fn key(&self, path: &Path, name: &str, source: &Digest, kind: Kind) -> Digest {
        // The spelling of the source path appears in native panic messages.
        sha256(&[
            &self.compiler,
            &[kind as u8],
            path.as_os_str().as_encoded_bytes(),
            b"\0",
            name.as_bytes(),
            b"\0",
            source,
        ])
    }

    pub fn load(&self, key: &Digest) -> Option<Record> {
        let bytes = self.cache.load(key)?;
        let end = bytes.iter().position(|&b| b == 0)?;
        let text = std::str::from_utf8(&bytes[..end]).ok()?;
        let (imports, interface) = text.split_once('\n')?;
        let imports = imports
            .split_ascii_whitespace()
            .map(str::to_owned)
            .collect();
        let (c_digest, computes_text, data) = match &bytes[end + 1..] {
            [0, data @ ..] => (None, false, data),
            [mode @ (1 | 2), data @ ..] => {
                let (digest, rest) = data.split_first_chunk::<32>()?;
                (Some(*digest), *mode == 2, rest)
            }
            _ => return None,
        };
        let (entry, data) = match data {
            [0, data @ ..] => (None, data),
            [1, data @ ..] => {
                let (line, data) = data.split_first_chunk()?;
                let (col, data) = data.split_first_chunk()?;
                let ([function, arguments, needs], data) = data.split_first_chunk()?;
                let origin = Span {
                    line: u32::from_le_bytes(*line),
                    col: u32::from_le_bytes(*col),
                };
                let entry = Entry {
                    function: ENTRIES.get(usize::from(*function))?,
                    origin,
                    takes_arguments: *arguments == 1,
                    needs: Services::from_bits(*needs),
                };
                (Some(entry), data)
            }
            _ => return None,
        };
        let (length, data) = data.split_first_chunk::<4>()?;
        let (summaries, data) = data.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        let summaries = Summary::load(summaries)?;
        let (count, data) = data.split_first_chunk::<4>()?;
        let (hashes, rest) = data.as_chunks::<32>();
        let (exports, used) = hashes.split_at_checked(u32::from_le_bytes(*count) as usize)?;
        rest.is_empty().then(|| Record {
            imports,
            summaries,
            c_digest,
            computes_text,
            entry,
            interface: interface.to_owned(),
            exports: exports.to_vec(),
            used: used.to_vec(),
        })
    }

    pub fn store(
        &self,
        key: &Digest,
        name: &str,
        source: (&[ast::Import], &[Summary]),
        module: &Module,
        interfaces: &Interfaces,
        c_digest: Option<Digest>,
    ) {
        let (imports, summaries) = source;
        let mut bytes = Vec::new();
        for import in imports {
            bytes.extend_from_slice(import.path.join("::").as_bytes());
            bytes.push(b' ');
        }
        bytes.push(b'\n');
        let interface = interfaces[name].as_ref().unwrap();
        bytes.extend_from_slice(format!("{interface:#}").as_bytes());
        bytes.push(0);
        if let Some(digest) = c_digest {
            bytes.push(if module.computes_text() { 2 } else { 1 });
            bytes.extend_from_slice(&digest);
        } else {
            bytes.push(0);
        }
        match name == "main" && module.functions.contains_key("main") {
            true => {
                let entry = Entry::new(module);
                bytes.push(1);
                bytes.extend_from_slice(&entry.origin.line.to_le_bytes());
                bytes.extend_from_slice(&entry.origin.col.to_le_bytes());
                let function = ENTRIES.iter().position(|name| *name == entry.function);
                let function = function.expect("one of the two") as u8;
                let arguments = u8::from(entry.takes_arguments);
                bytes.extend([function, arguments, entry.needs.bits()]);
            }
            false => bytes.push(0),
        }
        let start = bytes.len();
        bytes.extend([0; 4]);
        for summary in summaries {
            summary.store(&mut bytes);
        }
        let length = (bytes.len() - start - 4) as u32;
        bytes[start..start + 4].copy_from_slice(&length.to_le_bytes());
        // Check for changed declarations without parsing every interface.
        let count = interface.exports.len() + interface.types.len();
        bytes.extend_from_slice(&(count as u32).to_le_bytes());
        bytes.extend(published(interface).flatten());
        bytes.extend(used(name, module, interfaces).into_iter().flatten());
        self.cache.store(key, &bytes);
    }

    pub fn trim(&self) {
        self.cache.trim();
    }
}

/// The declarations of other modules that this one relies on, in a fixed order.
pub fn used(name: &str, module: &Module, interfaces: &Interfaces) -> BTreeSet<Digest> {
    // Every imported call survives in the IR. Every constructed or named
    // type appears in a parameter, return type, local or temporary.
    let mut used = BTreeSet::new();
    // A field type must exist even when no function constructs its owner.
    for def in module.types.values() {
        for ty in def.members.contents() {
            ty.visit_named(&mut |def| {
                if def.module.as_ref() != name {
                    used.insert(def.fingerprint);
                }
            });
        }
    }
    for function in module.functions.values() {
        for callee in &function.callees {
            if callee.module.as_ref() != name {
                let imported = interfaces[&callee.module].as_ref().unwrap();
                used.insert(imported.export(&callee.name).unwrap().fingerprint);
            }
        }
        let locals = function.locals.iter().map(|local| &local.ty);
        for ty in locals.chain(&function.ret) {
            ty.visit_named(&mut |def| {
                if def.module.as_ref() != name {
                    used.insert(def.fingerprint);
                }
            });
        }
    }
    used
}

/// Stands for everything that decides what one module compiles to, except its place on
/// disk. Two of them are the same only if the results are.
pub fn identity(compiler: &Digest, name: &str, source: &Digest, used: &[Digest]) -> Digest {
    sha256(&[
        compiler,
        name.as_bytes(),
        b"\0",
        source,
        used.as_flattened(),
    ])
}

/// Stands for this very build of the compiler. Without it, nothing can be reused.
pub fn compiler(purpose: &str) -> Option<Digest> {
    let facts = native::file_facts(&std::env::current_exe().ok()?)?;
    let version = env!("CARGO_PKG_VERSION");
    Some(sha256(&[
        purpose.as_bytes(),
        b"\0",
        version.as_bytes(),
        b"\0",
        facts.as_bytes(),
    ]))
}

pub fn published(interface: &Interface) -> impl Iterator<Item = Digest> {
    interface
        .exports
        .iter()
        .map(|f| f.fingerprint)
        .chain(interface.types.iter().map(|s| s.fingerprint))
}

impl Record {
    pub fn current(&self, interfaces: &Interfaces, available: &BTreeSet<Digest>) -> bool {
        self.imports
            .iter()
            .all(|name| interfaces.contains_key(name.as_str()))
            && self.used.iter().all(|item| available.contains(item))
    }
}
