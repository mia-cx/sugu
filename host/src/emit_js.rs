//! JavaScript emitter for validated IR. It writes one ES module that runs in Node and browsers.
//!
//! Each IR statement becomes one JavaScript statement, so the order of evaluation is the
//! interpreter's. Numbers and booleans are JavaScript's own, but decimal numbers are spelled
//! as `float.rs` does. A string never changes, so copies
//! share one object: its text in `s`, and in `b` its UTF-8 bytes once something needs them.
//! Lengths and positions count those bytes. A struct is an object
//! with a field `f0`, `f1` and so on. An enum, option or result is one with the number of its
//! case in `t` and the payload in `v`, which is `undefined` without one. Both are copied
//! wherever the IR uses their value. An array is JavaScript's own. A map is one, too,
//! from a number or the text of a string to an entry, which holds the key in `k` and the value
//! in `v`. The IR's slots are these entries. Arrays and maps have one owner, so they move and
//! are never copied by accident.
//!
//! A borrowed object is the owner's own. So is a borrowed number, boolean or string that
//! only gets read, because nothing can change it meanwhile. One that can change, and an array
//! that can, is passed as the object or array that holds it and its key there. A local that is lent this way lives in
//! an object of its own, in the field `v`.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::rc::Rc;

use crate::interface::Interface;
use crate::ir::{
    Argument, BinOp, Callee, FloatOp, Function, LocalId, MAX_CALL_DEPTH, MapOp, MatchMode, Mode,
    Offset, Operand, PANIC_BOUNDARY, PANIC_CALL_DEPTH, PANIC_DIGITS, PANIC_DIVIDE_BY_ZERO,
    PANIC_FLOAT, PANIC_INDEX, PANIC_KEY, PANIC_MEMORY, PANIC_OVERFLOW, PANIC_ROOT, PANIC_SLICE,
    PANIC_STACK, PANIC_STATUS, Place, Program, Rvalue, Step, Stmt, Symbol, TextOp, Ty,
};
use crate::{Code, Diagnostic};

/// `site` is the call that ran last, for a stack that ends before the limit on calls does.
/// Only the engine's own message tells such an end from a mistake in this file.
const RUNTIME: &str = r#"class Panic extends Error {}
let depth = 1, site;
const panic = (message, at) => { throw new Panic(`panic: ${message}\n  at ${at}`); };
const call = (at) => { site = at; if (++depth > MAX_CALLS) panic(CALL_DEPTH, at); };
const int = (n, at) => { const small = n | 0; if (small !== n) panic(OVERFLOW, at); return small; };
const div = (a, b, at) => b === 0 ? panic(DIVISION, at) : int(Math.trunc(a / b), at);
const rem = (a, b, at) => b === 0 ? panic(DIVISION, at) : (a % b) | 0;
// Adding zero takes the sign from a negative one.
const float = (x, at) => Number.isFinite(x) ? x + 0 : panic(FLOAT, at);
const divide = (a, b, at) => b === 0 ? panic(DIVISION, at) : float(a / b, at);
const modulo = (a, b, at) => b === 0 ? panic(DIVISION, at) : a % b + 0;
const round = (x) => Math.sign(x) * Math.round(Math.abs(x));
const root = (x, at) => x < 0 ? panic(ROOT, at) : Math.sqrt(x);
// The fewest digits that read back when the number is rounded to them, and a half to even.
const spell = (value) => {
    if (value === 0) return "0.0";
    const x = Math.abs(value), all = x.toExponential(100);
    let digits, exponent;
    for (let n = x.toExponential().replace(/e.*|\./g, "").length - 1; ; n++) {
        [digits, exponent] = x.toExponential(n).split("e");
        // Halfway, JavaScript takes the larger one.
        const half = new RegExp(`^.{${n + 2 - (n === 0)}}${n === 0 ? "\\." : ""}50*e`).test(all);
        if (half && digits.at(-1) % 2 === 1) digits = digits.slice(0, -1) + (digits.at(-1) - 1);
        if (n >= 16 || Number(`${digits}e${exponent}`) === x) break;
    }
    const sign = value < 0 ? "-" : "", e = Number(exponent);
    digits = digits.replace(".", "");
    if (e < 0 && e >= -4) return `${sign}0.${"0".repeat(-e - 1)}${digits}`;
    if (e >= 0 && e <= 15) {
        digits = digits.padEnd(e + 1, "0");
        return `${sign}${digits.slice(0, e + 1)}.${digits.slice(e + 1) || "0"}`;
    }
    return `${sign}${digits[0]}${digits.length > 1 ? "." : ""}${digits.slice(1)}e${e}`;
};
// The exact value of the number, rounded to this many digits after the point.
const fixed = (x, count, at) => {
    if (count < 0 || count > 100) panic(DIGITS, at);
    const bits = new DataView(new ArrayBuffer(8));
    bits.setFloat64(0, Math.abs(x));
    const all = bits.getBigUint64(0), e = Number(all >> 52n), part = all & (1n << 52n) - 1n;
    const scaled = (e ? part | 1n << 52n : part) * 10n ** BigInt(count);
    const shift = BigInt(1075 - (e || 1));
    let whole = shift > 0n ? scaled >> shift : scaled << -shift;
    if (shift > 0n) {
        const rest = scaled - (whole << shift), half = 1n << shift - 1n;
        if (rest > half || rest === half && whole % 2n === 1n) whole++;
    }
    const digits = String(whole).padStart(count + 1, "0"), point = digits.length - count;
    const after = count ? "." + digits.slice(point) : "";
    return text((x < 0 && whole ? "-" : "") + digits.slice(0, point) + after);
};
// A number as JSON writes it. 1 means that it isn't one, and 2 that it is too large.
const read = (x) => {
    const valid = /^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?$/.test(x.s);
    const n = Number(x.s) + 0;
    if (valid && Number.isFinite(n)) return { t: 0, v: n };
    return { t: 1, v: valid ? 2 : 1 };
};
const text = (s) => ({ s, b: undefined });
const encoder = new TextEncoder(), decoder = new TextDecoder("utf-8", { ignoreBOM: true });
const bytes = (x) => x.b ??= encoder.encode(x.s);
const byte = (x, i, at) => bytes(x)[index(bytes(x), i, at)];
const slice = (x, start, end, at) => {
    const b = bytes(x);
    if (start < 0 || start > end || end > b.length) panic(SLICE, at);
    if ((b[start] & 0xc0) === 0x80 || (b[end] & 0xc0) === 0x80) panic(BOUNDARY, at);
    // A slice of the string itself would keep all of it in memory.
    return text(decoder.decode(b.subarray(start, end)));
};
// UTF-16 has another order than UTF-8 for characters beyond U+FFFF.
const less = (x, y) => {
    const a = bytes(x), b = bytes(y), length = Math.min(a.length, b.length);
    for (let i = 0; i < length; i++) if (a[i] !== b[i]) return a[i] < b[i];
    return a.length < b.length;
};
// Whether calls filled the engine's own stack. Firefox has an error of its own for this.
const full = (error) => error instanceof RangeError && /call stack/.test(error.message)
    || error?.name === "InternalError" && /recursion/.test(error.message);
// The engine refuses a string or a map that is too large for it.
const grow = (make, at) => {
    try {
        return make();
    } catch (error) {
        if (full(error)) throw error;
        panic(MEMORY, at);
    }
};
const build = (make, at) => text(grow(make, at));
const join = (xs, x, at) => build(() => xs.map((x) => x.s).join(x.s), at);
const character = (n) => text(n >= 0 && n < 0x110000 && (n < 0xd800 || n > 0xdfff) ? String.fromCodePoint(n) : "\ufffd");
const entry = (m, key, at) => m.get(key) ?? panic(KEY, at);
const found = (e, copy) => e === undefined ? { t: 1, v: undefined } : { t: 0, v: copy(e.v) };
const take = (m, key) => {
    const e = m.get(key);
    m.delete(key);
    return found(e, same);
};
const same = (x) => x;
const insert = (m, key, k, v, at) => {
    const e = m.get(key);
    if (e !== undefined) e.v = v;
    else if (m.size === 2147483647) panic(MEMORY, at);
    else grow(() => m.set(key, { k, v }), at);
};
const index = (xs, i, at) => i >= 0 && i < xs.length ? i : panic(INDEX, at);
const push = (xs, x, at) => { if (xs.length === 2147483647) panic(MEMORY, at); xs.push(x); };
const remove = (xs, i, at) => xs.splice(index(xs, i, at), 1)[0];
const swap = (xs, a, b, at) => {
    index(xs, a, at);
    const held = xs[index(xs, b, at)];
    xs[b] = xs[a];
    xs[a] = held;
};
"#;

const START: &str = r#"const exit = (status) => { if (globalThis.process) process.exitCode = status; };
const args = (globalThis.process?.argv ?? []).slice(2).map(text);
if (args.length > 0 && main.length === 0) {
    console.error("this program takes no arguments");
    exit(2);
} else try {
    const status = main(args) ?? 0;
    if (status < 0 || status > 255) panic(STATUS, MAIN);
    exit(status);
} catch (error) {
    if (!full(error) && !(error instanceof Panic)) throw error;
    console.error(full(error) ? `panic: ${STACK}\n  at ${site}` : error.message);
    exit(101);
}
"#;

/// Only values with a plain JavaScript representation can leave or enter the instance.
pub(crate) fn boundary(interface: &Interface) -> std::result::Result<(), Diagnostic> {
    for export in &interface.exports {
        let sig = &export.signature;
        let error = |message| Diagnostic::new(Code::UnsupportedFeature, export.span, message);
        if interface.path.starts_with(crate::library::HOST) && !sig.needs.is_empty() {
            return Err(error(format!(
                "host function `{}` cannot declare `needs`",
                export.name
            )));
        }
        let args = sig
            .params
            .iter()
            .map(|(_, ty)| ty)
            .zip(sig.modes.iter().copied());
        for (ty, mode) in args.chain(sig.ret.iter().map(|ty| (ty, Mode::Value))) {
            let whole = matches!(ty, Ty::Array(item) if **item == Ty::Int);
            let plain = whole || matches!(ty, Ty::Int | Ty::Float | Ty::Bool | Ty::String);
            if mode != Mode::Value || !plain {
                return Err(error(format!(
                    "`{}` uses `{}{ty}`, which can't pass between Sugu and JavaScript",
                    export.name,
                    mode.prefix()
                )));
            }
        }
    }
    Ok(())
}

/// A library keeps its host bindings and call stack inside each instance. Errors from
/// the page pass through even when they look like the engine running out of stack.
const LIBRARY: &str = r#"export function create(host = {}) {
let running = false;
class HostError { constructor(error) { this.error = error; } }
const INTEGERS = /^\[object (Int|Uint)(8|8Clamped|16|32)Array\]$/;
// The page keeps its array, and a hole in it is no number.
const row = (x, name) => {
    const typed = ArrayBuffer.isView(x) && INTEGERS.test(Object.prototype.toString.call(x));
    if (!typed && !Array.isArray(x)) throw new TypeError(`${name} expected Array<Int>`);
    const copy = [];
    for (let i = 0; i < x.length; i++) {
        const n = x[i];
        if (!Number.isInteger(n) || (n | 0) !== n) throw new TypeError(`${name} expected an Int at index ${i}`);
        copy.push(n | 0);
    }
    return copy;
};
const input = (x, type, name) => {
    switch (type) {
        case "Array<Int>": return row(x, name);
        case "Int": if (Number.isInteger(x) && (x | 0) === x) return x | 0; break;
        case "Float": if (Number.isFinite(x)) return x + 0; break;
        case "Bool": if (typeof x === "boolean") return x; break;
        case "String": if (typeof x === "string" && !/[\ud800-\udfff]/u.test(x)) return text(x); break;
    }
    throw new TypeError(`${name} expected ${type}`);
};
// An array has one owner. Whoever gets it from Sugu is the next one.
const output = (x) => typeof x === "object" && !Array.isArray(x) ? x.s : x;
const bind = (module, name, result) => {
    const path = `host::${module}#${name}`;
    const owner = Object.hasOwn(host, module) ? host[module] : undefined;
    const fn = owner?.[name];
    // Accept methods without mistaking an inherited constructor or Object method for a callback.
    if (typeof fn !== "function" || (!Object.hasOwn(owner, name) &&
        (name === "constructor" || fn === Object.prototype[name]))) {
        throw new TypeError(`missing function ${path}`);
    }
    return (...args) => {
        let value;
        try {
            value = Reflect.apply(fn, owner, args.map(output));
        } catch (error) {
            throw new HostError(error);
        }
        if (result) return input(value, result, path);
    };
};
const expose = (name, fn, types) => (...args) => {
    if (running) throw new Error("this Sugu instance is already running");
    if (args.length !== types.length) {
        throw new TypeError(`${name} takes ${types.length} argument${types.length === 1 ? "" : "s"}`);
    }
    running = true;
    depth = 1;
    site = name;
    try {
        return output(fn(...args.map((x, i) => input(x, types[i], name))));
    } catch (error) {
        if (error instanceof HostError) throw error.error;
        if (full(error)) panic(STACK, site);
        throw error;
    } finally {
        running = false;
    }
};
"#;

/// What this output can't do yet, and the function that needs it.
pub struct Unsupported {
    pub module: Rc<str>,
    pub function: Rc<str>,
    pub origin: crate::ir::Span,
    pub what: &'static str,
}

type Result<T> = std::result::Result<T, &'static str>;

/// Generates an ES module for a program or a package checked by [crate::package::js_library].
/// A program runs on import. A library exports a factory for the functions of main.sg.
/// `source_path` gives the file a module came from, for the places of panics.
pub fn emit(
    program: &Program,
    source_path: impl Fn(&str) -> String,
) -> std::result::Result<String, Unsupported> {
    let main = program.main.as_ref();
    let mut names = Names {
        hosts: vec![false; program.hosts.len()],
        ..Names::default()
    };
    let mut functions = String::new();
    let mut exports = String::new();
    if let Some(main) = main {
        names.of(main);
    } else {
        for (name, f) in &program.modules["main"].functions {
            if !f.exported {
                continue;
            }
            let js = names.of(&Symbol {
                module: "main".into(),
                name: name.clone(),
            });
            let mut types = String::new();
            for arg in &f.locals[..f.param_modes.len()] {
                let _ = write!(types, "\"{}\",", arg.ty);
            }
            let _ = writeln!(
                exports,
                "    [\"{name}\"]: expose(\"{name}\", {js}, [{types}]),"
            );
        }
    }
    let mut done = 0;
    // Emitting a function names the ones it calls, which then follow.
    while let Some(symbol) = names.order.get(done).cloned() {
        done += 1;
        let module = &program.modules[&symbol.module];
        let function = &module.functions[&symbol.name];
        let mut body = Body {
            js: &mut functions,
            names: &mut names,
            strings: &module.strings,
            path: source_path(&symbol.module),
            lent: vec![false; function.locals.len()],
            f: function,
        };
        let written = body.function(&symbol);
        written.map_err(|what| Unsupported {
            module: symbol.module.clone(),
            // The one that starts the program can be the compiler's own, around the user's.
            function: match Some(&symbol) == main {
                true => "main".into(),
                false => symbol.name.clone(),
            },
            origin: function.origin,
            what,
        })?;
    }
    let mut js = format!("// Generated by sugu {}.\n", env!("CARGO_PKG_VERSION"));
    for (name, message) in [
        ("CALL_DEPTH", PANIC_CALL_DEPTH),
        ("OVERFLOW", PANIC_OVERFLOW),
        ("DIVISION", PANIC_DIVIDE_BY_ZERO),
        ("INDEX", PANIC_INDEX),
        ("FLOAT", PANIC_FLOAT),
        ("ROOT", PANIC_ROOT),
        ("DIGITS", PANIC_DIGITS),
        ("KEY", PANIC_KEY),
        ("MEMORY", PANIC_MEMORY),
        ("SLICE", PANIC_SLICE),
        ("BOUNDARY", PANIC_BOUNDARY),
        ("STACK", PANIC_STACK),
        ("STATUS", PANIC_STATUS),
    ] {
        let _ = writeln!(js, "const {name} = {};", literal(message));
    }
    let _ = writeln!(js, "const MAX_CALLS = {MAX_CALL_DEPTH};");
    if main.is_none() {
        js.push_str(LIBRARY);
        for (id, sig) in program.hosts.iter().enumerate() {
            if !names.hosts[id] {
                continue;
            }
            let (module, name) = sig
                .name
                .strip_prefix(crate::library::HOST)
                .unwrap()
                .split_once('#')
                .unwrap();
            let result = sig
                .ret
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default();
            let _ = writeln!(
                js,
                "const host{id} = bind(\"{module}\", \"{name}\", \"{result}\");"
            );
        }
    }
    js.push_str(RUNTIME);
    js.push_str(&names.texts);
    js.push_str(&names.copies);
    js.push_str(&functions);
    let Some(main) = main else {
        js.push_str("return {\n");
        js.push_str(&exports);
        js.push_str("};\n}\n");
        return Ok(js);
    };
    let origin = program.modules[&main.module].functions[&main.name].origin;
    let at = format!(
        "{}:{}:{}",
        source_path(&main.module),
        origin.line,
        origin.col
    );
    let _ = writeln!(
        js,
        "\nconst main = {}, MAIN = {};",
        names.of(main),
        literal(&at)
    );
    js.push_str(START);
    Ok(js)
}

/// By module and name. The generator's sizes have the same type, so its code exists once.
type Numbers = BTreeMap<Rc<str>, BTreeMap<Rc<str>, usize>>;

/// JavaScript names, unique through their number.
#[derive(Default)]
struct Names {
    functions: Numbers,
    /// Just the host functions reached from exports.
    hosts: Vec<bool>,
    order: Vec<Symbol>,
    /// The text of each literal, in one place so that a loop encodes it once.
    literals: Numbers,
    texts: String,
    /// A function for each type that gets copied.
    copied: Vec<String>,
    copies: String,
}

impl Names {
    fn of(&mut self, symbol: &Symbol) -> String {
        let next = self.order.len();
        let module = self.functions.entry(symbol.module.clone()).or_default();
        let id = *module.entry(symbol.name.clone()).or_insert(next);
        if id == next {
            self.order.push(symbol.clone());
        }
        format!("${}_{id}", word(&symbol.name))
    }

    fn literal(&mut self, text: &Rc<str>) -> String {
        let known = self.literals.entry("".into()).or_default();
        let next = known.len();
        let id = *known.entry(text.clone()).or_insert(next);
        if id == next {
            let _ = writeln!(self.texts, "const s_{id} = text({});", literal(text));
        }
        format!("s_{id}")
    }

    /// The function that copies a value of this type, which is an object.
    fn copy(&mut self, ty: &Ty) -> String {
        let name = format!("copy_{}", crate::emit_c::c_type(ty));
        if self.copied.contains(&name) {
            return name;
        }
        self.copied.push(name.clone());
        let mut js = String::new();
        if ty.case_count() == 0 {
            let Ty::Named(def) = ty else { unreachable!() };
            for (i, (_, ty)) in def.members.fields().iter().enumerate() {
                let _ = write!(js, "f{i}: {}, ", self.part(&format!("s.f{i}"), ty));
            }
        } else {
            js.push_str("t: s.t, v: ");
            for tag in 0..ty.case_count() {
                if let Some(payload) = ty.case(tag).1.filter(|ty| object(ty)) {
                    let _ = write!(js, "s.t === {tag} ? {} : ", self.part("s.v", payload));
                }
            }
            js.push_str("s.v ");
        }
        let _ = writeln!(self.copies, "const {name} = (s) => ({{ {js}}});");
        name
    }

    fn part(&mut self, js: &str, ty: &Ty) -> String {
        match object(ty) {
            true => format!("{}({js})", self.copy(ty)),
            false => js.into(),
        }
    }
}

/// Whether a value of this type is an object, which has to be copied and can be borrowed.
fn object(ty: &Ty) -> bool {
    matches!(ty, Ty::Named(_) | Ty::Variant(_))
}

/// A name from the source as part of a JavaScript name. The compiler's own names can hold
/// anything and start with a digit. So functions start with `$` and locals with `_`, which
/// also keeps them apart from each other and from the runtime.
fn word(name: &str) -> String {
    let safe = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    name.chars().map(safe).collect()
}

/// An `Int`, checked in place. Engines stop inlining a function's calls after some number
/// of them, so a call for each sum is slow in a loop. `| 0` also turns -0 into 0.
fn whole(js: &str, at: &str) -> String {
    format!("((t = {js}) | 0) === t ? t | 0 : panic(OVERFLOW, {at})")
}

fn literal(text: &str) -> String {
    let mut js = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                js.push('\\');
                js.push(c);
            }
            _ if c.is_control() => {
                let _ = write!(js, "\\u{{{:x}}}", c as u32);
            }
            _ => js.push(c),
        }
    }
    js.push('"');
    js
}

/// Where a place is in the object or array that holds it.
enum Key {
    Whole,
    Field(String),
    /// An index that still has to be checked, and where it stands in the source.
    Index(String, String),
}

impl Key {
    fn read(&self, owner: &str) -> String {
        match self {
            Self::Whole => owner.into(),
            Self::Field(name) => format!("{owner}.{name}"),
            // An array has no holes, and nothing outside of its indexes.
            Self::Index(i, at) => format!("({owner}[{i}] ?? panic(INDEX, {at}))"),
        }
    }
}

struct Body<'a> {
    js: &'a mut String,
    names: &'a mut Names,
    strings: &'a [Rc<str>],
    path: String,
    /// Locals that live in an object, because a call can change them.
    lent: Vec<bool>,
    f: &'a Function,
}

impl Body<'_> {
    fn function(&mut self, symbol: &Symbol) -> Result<()> {
        self.find_lent(&self.f.body);
        let count = self.f.param_modes.len();
        let params: Vec<_> = (0..count)
            .map(|id| match self.reference(id) {
                true => format!("{0}, {0}k", self.name(id)),
                false => self.name(id),
            })
            .collect();
        let name = self.names.of(symbol);
        let _ = writeln!(self.js, "\nfunction {name}({}) {{", params.join(", "));
        for id in 0..count {
            if self.lent[id] {
                self.line(1, &format!("{0} = {{ v: {0} }};", self.name(id)));
            }
        }
        let locals = (count..self.f.locals.len()).map(|id| match self.lent[id] {
            true => format!("{} = {{ v: 0 }}", self.name(id)),
            false => self.name(id),
        });
        // `whole` keeps its unchecked number in `t`.
        let locals: Vec<_> = std::iter::once("t".into()).chain(locals).collect();
        self.line(1, &format!("let {};", locals.join(", ")));
        self.block(&self.f.body, 1)?;
        self.js.push_str("}\n");
        Ok(())
    }

    fn line(&mut self, depth: usize, text: &str) {
        let _ = writeln!(self.js, "{:1$}{text}", "", depth * 4);
    }

    fn name(&self, id: LocalId) -> String {
        format!("_{}_{id}", word(&self.f.locals[id].name))
    }

    /// Whether this parameter comes as an object and the name of a field.
    fn reference(&self, id: LocalId) -> bool {
        self.f.param_modes.get(id) == Some(&Mode::Mut) && !object(&self.f.locals[id].ty)
    }

    fn find_lent(&mut self, body: &[Stmt]) {
        for stmt in body {
            let args = match stmt {
                Stmt::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    self.find_lent(then_body);
                    self.find_lent(else_body);
                    continue;
                }
                Stmt::Loop(body) => {
                    self.find_lent(body);
                    continue;
                }
                Stmt::Match { arms, .. } => {
                    for arm in arms {
                        self.find_lent(&arm.body);
                    }
                    continue;
                }
                Stmt::Call { args, .. }
                | Stmt::Assign {
                    value: Rvalue::Call { args, .. },
                    ..
                } => args,
                _ => continue,
            };
            for arg in args {
                if let Argument::Borrow {
                    place,
                    mutable: true,
                } = arg
                    && place.path.is_empty()
                    && !object(&self.f.locals[place.root].ty)
                    && !self.reference(place.root)
                {
                    self.lent[place.root] = true;
                }
            }
        }
    }

    fn at(&self, span: Offset) -> String {
        let span = span.at(self.f.origin);
        literal(&format!("{}:{}:{}", self.path, span.line, span.col))
    }

    fn local(&self, id: LocalId) -> String {
        let name = self.name(id);
        if self.reference(id) {
            format!("{name}[{name}k]")
        } else if self.lent[id] {
            format!("{name}.v")
        } else {
            name
        }
    }

    fn place(&mut self, place: &Place) -> Result<(String, Ty)> {
        let (owner, key, ty) = self.part_of(place)?;
        Ok((key.read(&owner), ty))
    }

    /// The object or array that holds this place, how to find it there, and its type.
    fn part_of(&mut self, place: &Place) -> Result<(String, Key, Ty)> {
        let mut owner = self.local(place.root);
        let mut key = Key::Whole;
        let mut ty = self.f.locals[place.root].ty.clone();
        for step in &place.path {
            owner = key.read(&owner);
            (key, ty) = match (*step, &ty) {
                (Step::Field(i), Ty::Named(def)) => (
                    Key::Field(format!("f{i}")),
                    def.members.fields()[i].1.clone(),
                ),
                (Step::Index(i, span), Ty::Array(item)) => (
                    Key::Index(self.operand(i)?, self.at(span)),
                    (**item).clone(),
                ),
                (Step::Index(entry, _), Ty::Map(types)) => {
                    owner = self.operand(entry)?;
                    (Key::Field("v".into()), types.value.clone())
                }
                (Step::Payload(tag), _) => {
                    let payload = ty.case(tag).1.expect("validated payload");
                    (Key::Field("v".into()), payload.clone())
                }
                _ => unreachable!("validated projection"),
            };
        }
        Ok((owner, key, ty))
    }

    /// Reads without a copy.
    fn operand(&mut self, op: Operand) -> Result<String> {
        Ok(match op {
            // What is moved out keeps its object, and nothing else has it.
            Operand::Local(id) | Operand::Take(id) => self.local(id),
            Operand::Int(n) => n.to_string(),
            Operand::Bool(b) => b.to_string(),
            Operand::Str(id) => self.names.literal(&self.strings[id]),
            // A JavaScript caller can distinguish -0 from Sugu's only zero.
            Operand::Float(bits) => format!("{:?}", f64::from_bits(bits) + 0.0),
        })
    }

    /// A value of its own, which later changes to the source don't reach.
    fn owned(&mut self, op: Operand) -> Result<String> {
        let js = self.operand(op)?;
        Ok(match op {
            Operand::Local(id) => self.copy(js, &self.f.locals[id].ty.clone()),
            _ => js,
        })
    }

    fn copy(&mut self, js: String, ty: &Ty) -> String {
        match ty {
            _ if object(ty) => format!("{}({js})", self.names.copy(ty)),
            _ => js,
        }
    }

    fn rvalue(&mut self, value: &Rvalue) -> Result<String> {
        Ok(match value {
            Rvalue::Use(op) => self.owned(*op)?,
            Rvalue::Field(place) => {
                let (js, ty) = self.place(place)?;
                self.copy(js, &ty)
            }
            Rvalue::Struct { fields, .. } => {
                let mut js = String::from("{ ");
                for (i, op) in fields.iter().enumerate() {
                    let _ = write!(js, "f{i}: {}, ", self.owned(*op)?);
                }
                js + "}"
            }
            Rvalue::Not(op) => format!("!{}", self.operand(*op)?),
            Rvalue::Neg { operand, .. } if self.f.operand_ty(*operand) == Ty::Float => {
                format!("0 - {}", self.operand(*operand)?)
            }
            Rvalue::Neg { operand, span } => {
                // Parentheses keep a negative constant from becoming `--`.
                whole(&format!("-({})", self.operand(*operand)?), &self.at(*span))
            }
            Rvalue::Binary { op, lhs, rhs, span } => {
                let (mut a, mut b) = (self.operand(*lhs)?, self.operand(*rhs)?);
                if object(&self.f.operand_ty(*lhs)) {
                    // Only enums without payloads can be compared.
                    a.push_str(".t");
                    b.push_str(".t");
                }
                let at = self.at(*span);
                let compare = |sign| format!("{a} {sign} {b}");
                let float = self.f.operand_ty(*lhs) == Ty::Float;
                match op {
                    BinOp::Add if float => format!("float({a} + {b}, {at})"),
                    BinOp::Sub if float => format!("float({a} - {b}, {at})"),
                    BinOp::Mul if float => format!("float({a} * {b}, {at})"),
                    BinOp::Div if float => format!("divide({a}, {b}, {at})"),
                    BinOp::Rem if float => format!("modulo({a}, {b}, {at})"),
                    BinOp::Add => whole(&format!("{a} + {b}"), &at),
                    BinOp::Sub => whole(&format!("{a} - {b}"), &at),
                    BinOp::Mul => whole(&format!("{a} * {b}"), &at),
                    BinOp::Div => format!("div({a}, {b}, {at})"),
                    BinOp::Rem => format!("rem({a}, {b}, {at})"),
                    BinOp::Lt => compare("<"),
                    BinOp::Le => compare("<="),
                    BinOp::Gt => compare(">"),
                    BinOp::Ge => compare(">="),
                    BinOp::Eq => compare("==="),
                    BinOp::Ne => compare("!=="),
                }
            }
            Rvalue::Text(op, span) => {
                let at = self.at(*span);
                self.text(op, &at)?
            }
            Rvalue::Float(op, x, span) => {
                let (x, at) = (self.operand(*x)?, self.at(*span));
                match op {
                    FloatOp::FromInt => x,
                    FloatOp::Round => format!("int(round({x}), {at})"),
                    FloatOp::Floor => format!("int(Math.floor({x}), {at})"),
                    FloatOp::Ceil => format!("int(Math.ceil({x}), {at})"),
                    FloatOp::Sqrt => format!("root({x}, {at})"),
                }
            }
            Rvalue::ReadFloat(x, _) => format!("read({})", self.operand(*x)?),
            Rvalue::ReadInput { .. }
            | Rvalue::ReadFile(..)
            | Rvalue::WriteFile { .. }
            | Rvalue::RunProgram { .. }
            | Rvalue::ProgramText { .. } => return Err("input, files and programs"),
            Rvalue::Variant { tag, value, .. } => {
                let value = match value {
                    Some(op) => self.owned(*op)?,
                    None => "undefined".into(),
                };
                format!("{{ t: {tag}, v: {value} }}")
            }
            Rvalue::EmptyArray(..) => "[]".into(),
            Rvalue::Len(place) => match self.place(place)? {
                (js, Ty::Map(_)) => format!("{js}.size"),
                (js, _) => format!("{js}.length"),
            },
            Rvalue::CopyArray { place, .. } => match self.place(place)? {
                (js, Ty::Array(item)) if object(&item) => {
                    format!("{js}.map({})", self.names.copy(&item))
                }
                (js, _) => format!("{js}.slice()"),
            },
            Rvalue::Remove { place, index, span } => {
                let (js, _) = self.place(place)?;
                let index = self.operand(*index)?;
                format!("remove({js}, {index}, {})", self.at(*span))
            }
            Rvalue::EmptyMap(..) => "new Map()".into(),
            Rvalue::Map { place, op, span } => self.map(place, *op, *span)?,
            Rvalue::Call { .. } => unreachable!("a call is a statement"),
        })
    }

    fn text(&mut self, op: &TextOp, at: &str) -> Result<String> {
        Ok(match *op {
            TextOp::Len(x) => format!("bytes({}).length", self.operand(x)?),
            TextOp::ByteAt(x, i) => {
                format!("byte({}, {}, {at})", self.operand(x)?, self.operand(i)?)
            }
            TextOp::Slice(x, start, end) => {
                let (x, start) = (self.operand(x)?, self.operand(start)?);
                format!("slice({x}, {start}, {}, {at})", self.operand(end)?)
            }
            TextOp::Join(ref place, x) => {
                format!("join({}, {}, {at})", self.place(place)?.0, self.operand(x)?)
            }
            TextOp::FromInt(n) => format!("text(String({}))", self.operand(n)?),
            TextOp::Encode(n) => format!("character({})", self.operand(n)?),
            TextOp::Concat(a, b) => {
                let (a, b) = (self.operand(a)?, self.operand(b)?);
                format!("build(() => {a}.s + {b}.s, {at})")
            }
            TextOp::Equal(a, b, equal) => {
                let sign = if equal { "===" } else { "!==" };
                format!("{}.s {sign} {}.s", self.operand(a)?, self.operand(b)?)
            }
            TextOp::Less(a, b, less) => {
                let not = if less { "" } else { "!" };
                format!("{not}less({}, {})", self.operand(a)?, self.operand(b)?)
            }
            TextOp::FromFloat(x) => format!("text(spell({}))", self.operand(x)?),
            TextOp::Fixed(x, count) => {
                format!(
                    "fixed({}, {}, {at})",
                    self.operand(x)?,
                    self.operand(count)?
                )
            }
        })
    }

    /// What a JavaScript map finds this key by.
    fn key(&mut self, op: Operand) -> Result<String> {
        let js = self.operand(op)?;
        Ok(match self.f.operand_ty(op) {
            Ty::String => format!("{js}.s"),
            _ => js,
        })
    }

    fn map(&mut self, place: &Place, op: MapOp, span: Offset) -> Result<String> {
        let (map, ty) = self.place(place)?;
        let Ty::Map(types) = ty else {
            unreachable!("validated map")
        };
        let mut copy = String::from("same");
        if object(&types.value) && !types.value.move_only() {
            copy = self.names.copy(&types.value);
        }
        Ok(match op {
            MapOp::Has(key) => format!("{map}.has({})", self.key(key)?),
            MapOp::Get(key) => format!("found({map}.get({}), {copy})", self.key(key)?),
            MapOp::GetOr(key, fallback) => {
                let (key, fallback) = (self.key(key)?, self.owned(fallback)?);
                match object(&types.value) {
                    true => format!("{map}.has({key}) ? {copy}({map}.get({key}).v) : {fallback}"),
                    false => format!("({map}.get({key}) ?? {{ v: {fallback} }}).v"),
                }
            }
            MapOp::Remove(key) => format!("take({map}, {})", self.key(key)?),
            MapOp::Index(key) => format!("entry({map}, {}, {})", self.key(key)?, self.at(span)),
            MapOp::Key(entry) => format!("{}.k", self.operand(entry)?),
            MapOp::First | MapOp::Next(_) => unreachable!("a loop stores it"),
        })
    }

    fn call(&mut self, callee: &Callee, args: &[Argument]) -> Result<String> {
        let mut js = Vec::new();
        for arg in args {
            js.push(match arg {
                Argument::Value(op) => self.owned(*op)?,
                Argument::Borrow { place, mutable } => {
                    let (owner, key, ty) = self.part_of(place)?;
                    let name = self.name(place.root);
                    match key {
                        _ if !mutable || object(&ty) => key.read(&owner),
                        Key::Whole if self.reference(place.root) => format!("{name}, {name}k"),
                        Key::Whole => format!("{name}, \"v\""),
                        Key::Field(field) => format!("{owner}, \"{field}\""),
                        Key::Index(i, at) => format!("{owner}, index({owner}, {i}, {at})"),
                    }
                }
            });
        }
        let name = match *callee {
            Callee::Fn(id) => self.names.of(&self.f.callees[id]),
            Callee::Host(id) => {
                self.names.hosts[id] = true;
                format!("host{id}")
            }
        };
        Ok(format!("{name}({})", js.join(", ")))
    }

    fn store(&mut self, depth: usize, dst: LocalId, value: &str) {
        // The caller's object has to stay the same one.
        let line = if self.f.param_modes.get(dst) == Some(&Mode::Mut) && !self.reference(dst) {
            format!("Object.assign({}, {value});", self.name(dst))
        } else {
            format!("{} = {value};", self.local(dst))
        };
        self.line(depth, &line);
    }

    fn set(&mut self, depth: usize, place: &Place, value: &str) -> Result<()> {
        let (owner, key, _) = self.part_of(place)?;
        match key {
            Key::Whole => self.store(depth, place.root, value),
            Key::Field(field) => self.line(depth, &format!("{owner}.{field} = {value};")),
            Key::Index(i, at) => {
                self.line(
                    depth,
                    &format!("{owner}[index({owner}, {i}, {at})] = {value};"),
                );
            }
        }
        Ok(())
    }

    fn block(&mut self, body: &[Stmt], depth: usize) -> Result<()> {
        for stmt in body {
            match stmt {
                Stmt::Assign {
                    dst,
                    value:
                        Rvalue::Call {
                            callee, args, span, ..
                        },
                } => {
                    let js = self.call(callee, args)?;
                    let at = self.at(*span);
                    self.line(depth, &format!("call({at});"));
                    self.store(depth, *dst, &js);
                    self.line(depth, "depth--;");
                }
                // Both store into the same local, which only the loop has. `var` declares the
                // iterator for the whole function.
                Stmt::Assign {
                    dst,
                    value:
                        Rvalue::Map {
                            place,
                            op: op @ (MapOp::First | MapOp::Next(_)),
                            ..
                        },
                } => {
                    let entries = format!("{}i", self.name(*dst));
                    if *op == MapOp::First {
                        let (map, _) = self.place(place)?;
                        self.line(depth, &format!("var {entries} = {map}.values();"));
                    }
                    self.store(depth, *dst, &format!("{entries}.next().value ?? -1"));
                }
                Stmt::Assign { dst, value } => {
                    let js = self.rvalue(value)?;
                    self.store(depth, *dst, &js);
                }
                Stmt::Call { callee, args, span } => {
                    let js = self.call(callee, args)?;
                    let at = self.at(*span);
                    self.line(depth, &format!("call({at});"));
                    self.line(depth, &format!("{js};"));
                    self.line(depth, "depth--;");
                }
                Stmt::SetField { place, value } => {
                    let js = self.owned(*value)?;
                    self.set(depth, place, &js)?;
                }
                Stmt::Replace { dst, place, next } => {
                    let (old, ty) = self.place(place)?;
                    let old = self.copy(old, &ty);
                    self.store(depth, *dst, &old);
                    let next = self.owned(*next)?;
                    self.set(depth, place, &next)?;
                }
                Stmt::Print { values, error } => {
                    let values = values.iter().map(|op| match op {
                        Operand::Str(id) => Ok(literal(&self.strings[*id])),
                        _ if self.f.operand_ty(*op) == Ty::String => {
                            Ok(format!("{}.s", self.operand(*op)?))
                        }
                        _ if self.f.operand_ty(*op) == Ty::Float => {
                            Ok(format!("spell({})", self.operand(*op)?))
                        }
                        _ => Ok(format!("String({})", self.operand(*op)?)),
                    });
                    let values = values.collect::<Result<Vec<_>>>()?;
                    let stream = if *error { "error" } else { "log" };
                    let text = match &values[..] {
                        [] => "\"\"".into(),
                        _ => values.join(" + \" \" + "),
                    };
                    self.line(depth, &format!("console.{stream}({text});"));
                }
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    let cond = self.operand(*cond)?;
                    self.line(depth, &format!("if ({cond}) {{"));
                    self.block(then_body, depth + 1)?;
                    if !else_body.is_empty() {
                        self.line(depth, "} else {");
                        self.block(else_body, depth + 1)?;
                    }
                    self.line(depth, "}");
                }
                Stmt::Loop(body) => {
                    self.line(depth, "for (;;) {");
                    self.block(body, depth + 1)?;
                    self.line(depth, "}");
                }
                Stmt::Break => self.line(depth, "break;"),
                Stmt::Continue => self.line(depth, "continue;"),
                Stmt::Return(None) => self.line(depth, "return;"),
                Stmt::Return(Some(op)) => {
                    // An owned local ends here, so only a borrow needs a copy.
                    let borrowed = matches!(op, Operand::Local(id)
                        if self.f.param_modes.get(*id).is_some_and(|m| *m != Mode::Value));
                    let js = if borrowed {
                        self.owned(*op)?
                    } else {
                        self.operand(*op)?
                    };
                    self.line(depth, &format!("return {js};"));
                }
                // Let the collector have an array or a map now, and text when the function ends.
                Stmt::Drop(id) => {
                    if self.f.locals[*id].ty.owns_collection() {
                        self.store(depth, *id, "undefined");
                    }
                }
                Stmt::CheckBorrow(place) => {
                    let (js, _) = self.place(place)?;
                    if place
                        .path
                        .iter()
                        .any(|step| matches!(step, Step::Index(..)))
                    {
                        self.line(depth, &format!("{js};"));
                    }
                }
                Stmt::Push { place, value, span } => {
                    let (js, _) = self.place(place)?;
                    let value = self.owned(*value)?;
                    let at = self.at(*span);
                    self.line(depth, &format!("push({js}, {value}, {at});"));
                }
                Stmt::Swap { place, a, b, span } => {
                    let (js, _) = self.place(place)?;
                    let (a, b, at) = (self.operand(*a)?, self.operand(*b)?, self.at(*span));
                    self.line(depth, &format!("swap({js}, {a}, {b}, {at});"));
                }
                Stmt::Match { source, mode, arms } => {
                    let (js, ty) = self.place(source)?;
                    // Once, because an index is checked and an arm can change the array.
                    let source = format!("m{depth}");
                    self.line(depth, "{");
                    self.line(depth, &format!("const {source} = {js};"));
                    for (i, arm) in arms.iter().enumerate() {
                        let start = if i == 0 { "" } else { "} else " };
                        // A switch would take a `break` that is meant for a loop.
                        let test = match arm.tag {
                            Some(tag) if i + 1 < arms.len() => {
                                format!("if ({source}.t === {tag}) ")
                            }
                            _ => String::new(),
                        };
                        self.line(depth, &format!("{start}{test}{{"));
                        if let Some(id) = arm.binding {
                            let mut payload = format!("{source}.v");
                            if *mode == MatchMode::Copy {
                                let tag = arm.tag.expect("a payload has a case");
                                payload = self.copy(payload, ty.case(tag).1.expect("a payload"));
                            }
                            self.store(depth + 1, id, &payload);
                        }
                        self.block(&arm.body, depth + 1)?;
                    }
                    self.line(depth, "}");
                    self.line(depth, "}");
                }
                Stmt::Unpack {
                    value,
                    tag,
                    payloads,
                } => {
                    let source = self.operand(*value)?;
                    self.store(depth, *tag, &format!("{source}.t === 0"));
                    let ty = self.f.operand_ty(*value);
                    for (i, dst) in payloads.iter().enumerate() {
                        let Some(dst) = *dst else { continue };
                        let mut payload = format!("{source}.v");
                        if matches!(value, Operand::Local(_)) {
                            payload = self.copy(payload, ty.case(i).1.expect("a payload"));
                        }
                        let tag = self.local(*tag);
                        self.line(
                            depth,
                            &format!("if ({}{tag}) {{", if i == 0 { "" } else { "!" }),
                        );
                        self.store(depth + 1, dst, &payload);
                        self.line(depth, "}");
                    }
                }
                Stmt::Insert {
                    place,
                    key,
                    value,
                    span,
                } => {
                    let (map, _) = self.place(place)?;
                    let (primitive, key) = (self.key(*key)?, self.operand(*key)?);
                    let value = self.owned(*value)?;
                    let at = self.at(*span);
                    let line = format!("insert({map}, {primitive}, {key}, {value}, {at});");
                    self.line(depth, &line);
                }
                Stmt::CompareOwned { .. } | Stmt::Fail { .. } | Stmt::Provide { .. } => {
                    unreachable!("tests are interpreted")
                }
            }
        }
        Ok(())
    }
}
