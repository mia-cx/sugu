//! Compare whole checked functions. These fingerprints are only for advice.
//! They never decide which code to run or whether a module needs checking.
use crate::{Span, ast, ir, package::source_path};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::rc::Rc;

// Positions don't affect the calculation. A named type already has a stable key.
impl Hash for ir::Offset {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

impl Hash for ir::Definition {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.fingerprint.hash(state);
    }
}

impl Hash for ir::Operand {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Local(i) | Self::Take(i) => i.hash(state),
            Self::Int(n) => n.hash(state),
            Self::Float(bits) => bits.hash(state),
            Self::Bool(b) => b.hash(state),
            // Pool indices vary. The validator sees each actual string.
            Self::Str(_) => {}
        }
    }
}

#[derive(Default)]
pub(crate) struct Index(Vec<File>);

struct File {
    module: Rc<str>,
    imports: Vec<String>,
    functions: Vec<Summary>,
}

pub(crate) struct Summary {
    name: String,
    at: Span,
    body: Cell<u64>,
    // Zero for a private function. Only public labels are part of the interface.
    labels: u64,
}

impl Index {
    pub fn record(
        &mut self,
        path: &Rc<str>,
        file: &ast::File,
        functions: &BTreeMap<Rc<str>, ir::Function>,
        helpers: &[(Rc<str>, impl Hash)],
    ) {
        let mut summaries = Vec::new();
        for decl in file.functions.iter().filter(|d| d.tokens >= 20) {
            let f = &functions[decl.name.as_str()];
            let mut body = DefaultHasher::new();
            f.param_modes.hash(&mut body);
            f.ret.hash(&mut body);
            f.needs.hash(&mut body);
            for local in &f.locals {
                local.ty.hash(&mut body);
            }
            for callee in &f.callees {
                if let Some((_, helper)) = helpers.iter().find(|(name, _)| *name == callee.name) {
                    helper.hash(&mut body);
                } else {
                    callee.hash(&mut body);
                }
            }
            f.body.hash(&mut body);
            let labels = if f.exported {
                let mut labels = DefaultHasher::new();
                for param in &decl.params {
                    param.name.hash(&mut labels);
                }
                labels.finish().max(1)
            } else {
                0
            };
            summaries.push(Summary {
                name: decl.name.clone(),
                at: decl.span,
                body: Cell::new(body.finish()),
                labels,
            });
        }
        let imports = file.imports.iter().map(|i| i.path.join("::")).collect();
        self.cached(path.clone(), imports, summaries);
    }

    pub fn cached(&mut self, path: Rc<str>, imports: Vec<String>, functions: Vec<Summary>) {
        self.0.push(File {
            module: path,
            imports,
            functions,
        });
    }

    pub fn function(&self, path: &str, name: &str, at: Span) -> Option<&Summary> {
        let functions = self.summaries(path);
        let i = functions
            .binary_search_by_key(&(at.line, at.col), |f| (f.at.line, f.at.col))
            .ok()?;
        let f = &functions[i];
        (f.name == name).then_some(f)
    }

    pub fn summaries(&self, path: &str) -> &[Summary] {
        self.0
            .iter()
            .find(|file| file.module.as_ref() == path)
            .map_or(&[], |file| file.functions.as_slice())
    }

    fn reaches(&self, from: usize, target: usize) -> bool {
        let mut open = vec![from];
        let mut seen = vec![false; self.0.len()];
        while let Some(i) = open.pop() {
            if i == target {
                return true;
            }
            if !seen[i] {
                seen[i] = true;
                for import in &self.0[i].imports {
                    if let Some(j) = self
                        .0
                        .iter()
                        .position(|file| file.module.as_ref() == import)
                    {
                        open.push(j);
                    }
                }
            }
        }
        false
    }

    pub fn warnings(&self, root: &Path) -> Vec<String> {
        let mut warnings = Vec::new();
        let paths: Vec<_> = self
            .0
            .iter()
            .map(|file| source_path(root, &file.module))
            .collect();
        let mut all = Vec::new();
        for (i, file) in self.0.iter().enumerate() {
            for f in &file.functions {
                all.push((i, f));
            }
        }
        let mut order: Vec<_> = (0..all.len()).collect();
        let key = |i: usize| {
            let (module, f) = all[i];
            (f.body.get(), paths[module].as_os_str(), f.at.line)
        };
        crate::gather::positions(&mut order, &|a, b| key(a).cmp(&key(b)));
        let mut matches = Vec::new();
        for group in order.chunk_by(|&a, &b| all[a].1.body == all[b].1.body) {
            for (i, &at) in group.iter().enumerate().skip(1) {
                let f = all[at].1;
                // Two public functions must agree on parameter labels.
                if let Some(&first) = group[..i].iter().find(|&&j| {
                    let labels = all[j].1.labels;
                    f.labels == 0 || labels == 0 || labels == f.labels
                }) {
                    matches.push((at, first));
                }
            }
        }
        let place = |i: usize| (paths[all[i].0].as_os_str(), all[i].1.at.line);
        crate::gather::sort_by(&mut matches, &|a, b| place(a.0).cmp(&place(b.0)));
        for (at, first) in matches {
            let (module, f) = all[at];
            let (other, earlier) = all[first];
            let path = &paths[module];
            let file = &self.0[module];
            let advice = if other == module {
                " Call that one instead."
            } else if self.reaches(other, module) {
                ""
            } else {
                let imported = file
                    .imports
                    .iter()
                    .any(|i| i == self.0[other].module.as_ref());
                match (earlier.labels == 0, imported) {
                    (true, false) => " Export that one and import it here.",
                    (true, true) => " Export that one and call it here.",
                    (false, false) => " Import that one here.",
                    (false, true) => " Call that one instead.",
                }
            };
            warnings.push(format!(
                "{}:{}:{}: warning: `{}` does the same as `{}` at {}:{}.{}",
                path.display(),
                f.at.line,
                f.at.col,
                f.name,
                earlier.name,
                paths[other].display(),
                earlier.at.line,
                advice
            ));
        }
        warnings
    }
}

impl Summary {
    // The validator visits strings in operand order. Pool order can differ
    // because named arguments can be written in any order.
    pub fn literal(&self, text: &str) {
        let mut next = DefaultHasher::new();
        (self.body.get(), text).hash(&mut next);
        self.body.set(next.finish());
    }

    pub fn store(&self, bytes: &mut Vec<u8>) {
        bytes.extend(self.body.get().to_le_bytes());
        bytes.extend(self.labels.to_le_bytes());
        bytes.extend(self.at.line.to_le_bytes());
        bytes.extend(self.at.col.to_le_bytes());
        bytes.extend(self.name.as_bytes());
        bytes.push(0);
    }

    pub fn load(mut bytes: &[u8]) -> Option<Vec<Self>> {
        let mut functions = Vec::new();
        while !bytes.is_empty() {
            let body = u64::from_le_bytes(bytes.split_off(..8)?.try_into().ok()?);
            let labels = u64::from_le_bytes(bytes.split_off(..8)?.try_into().ok()?);
            let line = u32::from_le_bytes(bytes.split_off(..4)?.try_into().ok()?);
            let col = u32::from_le_bytes(bytes.split_off(..4)?.try_into().ok()?);
            let end = bytes.iter().position(|&b| b == 0)?;
            let name = std::str::from_utf8(&bytes[..end]).ok()?.to_owned();
            bytes = &bytes[end + 1..];
            functions.push(Self {
                body: Cell::new(body),
                labels,
                name,
                at: Span { line, col },
            });
        }
        Some(functions)
    }
}
