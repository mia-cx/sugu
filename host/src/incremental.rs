//! A successful check depends on the source, the presence of its imports,
//! and the particular declarations it used. Cycles need no special handling:
//! compare those declarations only after every interface is available.

use std::collections::BTreeSet;
use std::path::Path;

use crate::cache::{Cache, Digest, sha256};
use crate::interface::Interface;
use crate::ir::{Module, Ty};
use crate::lower::Interfaces;
use crate::{ast, native};

pub struct Checks {
    cache: Cache,
    compiler: Digest,
}

pub struct Record {
    pub imports: Vec<String>,
    pub interface: String,
    pub exports: Vec<Digest>,
    pub c_digest: Option<Digest>,
    pub computes_text: bool,
    used: Vec<Digest>,
}

impl Checks {
    pub fn open() -> Option<Self> {
        Self::new(Cache::open("check", 64 << 20)?)
    }

    pub fn new(cache: Cache) -> Option<Self> {
        let facts = native::file_facts(&std::env::current_exe().ok()?)?;
        Some(Self {
            cache,
            compiler: sha256(&[
                b"check-v5\0",
                env!("CARGO_PKG_VERSION").as_bytes(),
                b"\0",
                facts.as_bytes(),
            ]),
        })
    }

    /// `tests` keeps a check, which covers tests, apart from a build, which
    /// leaves them out.
    pub fn key(&self, path: &Path, name: &str, source: &str, tests: bool) -> Digest {
        // The spelling of the source path appears in native panic messages.
        sha256(&[
            &self.compiler,
            &[u8::from(tests)],
            path.as_os_str().as_encoded_bytes(),
            b"\0",
            name.as_bytes(),
            b"\0",
            source.as_bytes(),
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
        let (count, data) = data.split_first_chunk::<4>()?;
        let (hashes, rest) = data.as_chunks::<32>();
        let (exports, used) = hashes.split_at_checked(u32::from_le_bytes(*count) as usize)?;
        rest.is_empty().then(|| Record {
            imports,
            c_digest,
            computes_text,
            interface: interface.to_owned(),
            exports: exports.to_vec(),
            used: used.to_vec(),
        })
    }

    pub fn store(
        &self,
        key: &Digest,
        name: &str,
        imports: &[ast::Import],
        module: &Module,
        interfaces: &Interfaces,
        c_digest: Option<Digest>,
    ) {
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
        // Check for changed declarations without parsing every interface.
        let count = interface.exports.len() + interface.structs.len();
        bytes.extend_from_slice(&(count as u32).to_le_bytes());
        bytes.extend(published(interface).flatten());
        // Every imported call survives in the IR. Every constructed or named
        // struct appears in a parameter, return type, local or temporary.
        let mut used = BTreeSet::new();
        // A field type must exist even when no function constructs its owner.
        for def in module.structs.values() {
            for (_, ty) in &def.fields {
                if let Ty::Struct(child) = ty.base()
                    && child.module.as_ref() != name
                {
                    used.insert(child.fingerprint);
                }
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
                if let Ty::Struct(def) = ty.base()
                    && def.module.as_ref() != name
                {
                    // This type can arrive through another module's return
                    // value, even when its owner isn't a direct import.
                    used.insert(def.fingerprint);
                }
            }
        }
        bytes.extend(used.into_iter().flatten());
        self.cache.store(key, &bytes);
    }

    pub fn trim(&self) {
        self.cache.trim();
    }
}

pub fn published(interface: &Interface) -> impl Iterator<Item = Digest> {
    interface
        .exports
        .iter()
        .map(|f| f.fingerprint)
        .chain(interface.structs.iter().map(|s| s.fingerprint))
}

impl Record {
    pub fn current(&self, interfaces: &Interfaces, available: &BTreeSet<Digest>) -> bool {
        self.imports
            .iter()
            .all(|name| interfaces.contains_key(name.as_str()))
            && self.used.iter().all(|item| available.contains(item))
    }
}
