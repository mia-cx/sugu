//! C11 emitter for validated IR.
//!
//! Each IR statement becomes one C statement, so C never decides evaluation
//! order. Arithmetic goes through checked helpers built on GCC and Clang
//! overflow builtins. Program text only ever appears inside escaped string
//! literals and is never used as a format string.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt::Write;

use crate::ir::{
    Argument, BinOp, Callee, Function, MAX_CALL_DEPTH, MAX_FRAME, Mode, Module, Offset, Operand,
    PANIC_CALL_DEPTH, PANIC_DIVIDE_BY_ZERO, PANIC_OVERFLOW, PANIC_STACK, Program, Rvalue,
    SMALL_CALL, SMALL_FRAME, Stmt, Ty,
};
use crate::lower::Interfaces;

/// Every unit includes these and nothing else. GCC would silently use a
/// precompiled copy of the first header, which may be out of date, unless a
/// declaration comes before it.
pub const HEADERS: &str = "\
struct sugu_no_precompiled_headers;
#include <inttypes.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <unistd.h>
";

/// Generates a complete C translation unit per module, in path order. A unit
/// depends on other modules only through the signatures of the functions it
/// calls, so units compile separately. `source_path` gives the file a module
/// came from, for panic locations.
pub fn emit(program: &Program, source_path: impl Fn(&str) -> String) -> Vec<String> {
    let modules = program.modules.iter();
    let interfaces = Interfaces::new();
    modules
        .map(|(path, module)| unit(program, &interfaces, path, module, &source_path(path)))
        .collect()
}

pub(crate) fn unit(
    program: &Program,
    interfaces: &Interfaces,
    path: &str,
    module: &Module,
    source_path: &str,
) -> String {
    let mut c = String::new();
    if !path.is_empty() {
        let _ = writeln!(c, "/* Module {path} */");
    }
    c.push_str(&runtime(source_path));
    let imported: BTreeSet<_> = module
        .functions
        .values()
        .flat_map(|function| &function.callees)
        .filter(|callee| *callee.module != *path)
        .map(|callee| (&callee.module, &callee.name))
        .collect();
    // Every argument of struct type is in a local. A discarded return
    // value still needs its definition for the imported prototype.
    let locals = module
        .functions
        .values()
        .flat_map(|f| f.locals.iter().map(|l| &l.ty).chain(&f.ret));
    let mut prototypes = String::new();
    let mut returns = Vec::new();
    for (module, name) in imported {
        let prefix = module_prefix(module);
        let declaration = if let Some(unit) = program.modules.get(module) {
            let function = &unit.functions[name];
            returns.extend(&function.ret);
            signature(&prefix, name, function)
        } else {
            // Validation checked this call against its cached interface.
            let export = interfaces[module].as_ref().unwrap().export(name).unwrap();
            let sig = &export.signature;
            returns.extend(&sig.ret);
            prototype(
                &prefix,
                name,
                sig.ret.as_ref(),
                sig.params.iter().map(|(_, ty)| ty).zip(&sig.modes),
            )
        };
        let _ = writeln!(prototypes, "{declaration};");
    }
    let mut declared = BTreeSet::new();
    for ty in locals.chain(returns) {
        declare(&mut c, ty, &mut declared);
    }
    c.push_str(&prototypes);
    let prefix = module_prefix(path);
    for (name, function) in &module.functions {
        let signature = signature(&prefix, name, function);
        let _ = writeln!(c, "{}{signature};", linkage(function));
    }
    if !module.strings.is_empty() {
        c.push_str("\nstatic const sugu_str sugu_strings[] = {\n");
        for text in &module.strings {
            let _ = writeln!(
                c,
                "    {{ {}, {} }},",
                string_literal(text.as_bytes()),
                text.len()
            );
        }
        c.push_str("};\n");
    }
    for (name, function) in &module.functions {
        c.push('\n');
        emit_function(&mut c, &prefix, name, function);
    }
    if let Some(main) = &program.main
        && *main.module == *path
    {
        let start = start();
        let _ = write!(
            c,
            "\n{start}\nint main(void) {{\n    sugu_fn_{prefix}{}(sugu_start());\n    return 0;\n}}\n",
            main.name
        );
    }
    c
}

/// C needs a complete definition of every field before its containing type.
fn declare<'a>(c: &mut String, ty: &'a Ty, declared: &mut BTreeSet<(&'a str, &'a str)>) {
    let Ty::Struct(def) = ty else { return };
    if !declared.insert((&def.module, &def.name)) {
        return;
    }
    for (_, field) in &def.fields {
        declare(c, field, declared);
    }
    let name = c_type(ty);
    let _ = writeln!(c, "typedef struct {name} {{");
    for (index, (field, ty)) in def.fields.iter().enumerate() {
        let _ = writeln!(c, "    {} f{index}; /* {field} */", c_type(ty));
    }
    let _ = writeln!(c, "}} {name};");
}

/// What a program does before `main`. It prepares standard output, which writes each
/// line at once on a terminal. Then it divides the stack. First it sets aside what the
/// last large call still needs: its own variables, those of one more call, and the
/// panic. Of the rest, small calls get room for as many of them as may be active,
/// but at most half, and fewer may be active when that isn't enough. Large calls
/// get what is left.
fn start() -> String {
    const LAST: usize = 2 * MAX_FRAME + (32 << 10);
    format!(
        r#"uintptr_t sugu_stack_end;

/* Without it, the C library starts its heap to get one. */
static char sugu_output[4096];

/* Returns the number of calls to count from. */
static uint32_t sugu_start(void) {{
    setvbuf(stdout, sugu_output, isatty(STDOUT_FILENO) ? _IOLBF : _IOFBF, sizeof sugu_output);
    uintptr_t here = (uintptr_t)__builtin_frame_address(0);
    uintptr_t size = (uintptr_t)8 << 20;
    struct rlimit limit;
    if (getrlimit(RLIMIT_STACK, &limit) == 0) {{
        size = (uintptr_t)64 << 20;
        if (limit.rlim_cur < size) size = (uintptr_t)limit.rlim_cur;
    }}
    /* Arguments and environment may have taken a quarter. */
    size = size / 4 * 3;
    uintptr_t last = size > {LAST}u ? {LAST}u : 0;
    uintptr_t calls = (size - last) / 2 / {SMALL_CALL};
    if (calls > {MAX_CALL_DEPTH}u) calls = {MAX_CALL_DEPTH}u;
    sugu_stack_end = last ? here - (size - last - calls * {SMALL_CALL}) : UINTPTR_MAX;
    return {MAX_CALL_DEPTH}u - (uint32_t)calls + 1;
}}
"#
    )
}

fn runtime(source_path: &str) -> String {
    let path = string_literal(source_path.as_bytes());
    let overflow = string_literal(PANIC_OVERFLOW.as_bytes());
    let divide_by_zero = string_literal(PANIC_DIVIDE_BY_ZERO.as_bytes());
    let call_depth = string_literal(PANIC_CALL_DEPTH.as_bytes());
    let stack = string_literal(PANIC_STACK.as_bytes());
    format!(
        r#"/* Generated by sugu {version}. */
{HEADERS}
typedef struct {{ const char *ptr; size_t len; }} sugu_str;

static const char sugu_source_path[] = {path};

static _Noreturn void sugu_panic(const char *message, int line, int col) {{
    fflush(stdout);
    fprintf(stderr, "panic: %s\n  at %s:%d:%d\n", message, sugu_source_path, line, col);
    exit(101);
}}

static inline int32_t sugu_add(int32_t a, int32_t b, int line, int col) {{
    int32_t r;
    if (__builtin_add_overflow(a, b, &r)) sugu_panic({overflow}, line, col);
    return r;
}}

static inline int32_t sugu_sub(int32_t a, int32_t b, int line, int col) {{
    int32_t r;
    if (__builtin_sub_overflow(a, b, &r)) sugu_panic({overflow}, line, col);
    return r;
}}

static inline int32_t sugu_mul(int32_t a, int32_t b, int line, int col) {{
    int32_t r;
    if (__builtin_mul_overflow(a, b, &r)) sugu_panic({overflow}, line, col);
    return r;
}}

static inline int32_t sugu_div(int32_t a, int32_t b, int line, int col) {{
    if (b == 0) sugu_panic({divide_by_zero}, line, col);
    if (a == INT32_MIN && b == -1) sugu_panic({overflow}, line, col);
    return a / b;
}}

/* INT32_MIN % -1 is undefined in C but mathematically 0. */
static inline int32_t sugu_rem(int32_t a, int32_t b, int line, int col) {{
    if (b == 0) sugu_panic({divide_by_zero}, line, col);
    if (b == -1) return 0;
    return a % b;
}}

static inline int32_t sugu_neg(int32_t a, int line, int col) {{
    if (a == INT32_MIN) sugu_panic({overflow}, line, col);
    return -a;
}}

/* The number of active calls travels as an argument, which costs a register
   instead of a write to memory on every call. */
static inline uint32_t sugu_enter(uint32_t depth, int line, int col) {{
    if (depth >= {MAX_CALL_DEPTH}u) sugu_panic({call_depth}, line, col);
    return depth + 1;
}}

/* Counting calls bounds the stack only while each call is small. Functions with
   large variables compare the real stack with the end they may reach. */
extern uintptr_t sugu_stack_end;

static inline uint32_t sugu_enter_large(uint32_t depth, int line, int col) {{
    uint32_t next = sugu_enter(depth, line, col);
    if ((uintptr_t)__builtin_frame_address(0) < sugu_stack_end) sugu_panic({stack}, line, col);
    return next;
}}

static inline void sugu_print_int(int32_t value) {{
    printf("%" PRId32, value);
}}

static inline void sugu_print_bool(bool value) {{
    fputs(value ? "true" : "false", stdout);
}}

static inline void sugu_print_str(sugu_str value) {{
    fwrite(value.ptr, 1, value.len, stdout);
}}
"#,
        version = env!("CARGO_PKG_VERSION"),
    )
}

/// Lengths distinguish paths like `a::b` and `a_b` even when names contain
/// underscores. An unqualified function name can never start with a digit.
fn module_prefix(path: &str) -> String {
    let mut prefix = String::new();
    for part in path.split_terminator("::") {
        let _ = write!(prefix, "{}_{part}_", part.len());
    }
    prefix
}

fn signature(prefix: &str, name: &str, function: &Function) -> String {
    let params = function
        .locals
        .iter()
        .map(|l| &l.ty)
        .zip(&function.param_modes);
    prototype(prefix, name, function.ret.as_ref(), params)
}

fn prototype<'a>(
    prefix: &str,
    name: &str,
    ret: Option<&Ty>,
    types: impl Iterator<Item = (&'a Ty, &'a Mode)>,
) -> String {
    let ret = ret.map_or(Cow::Borrowed("void"), c_type);
    let mut params = String::new();
    for (id, (ty, mode)) in types.enumerate() {
        let (qualifier, pointer) = match mode {
            Mode::Value => ("", ""),
            Mode::Read => ("const ", "*"),
            Mode::Mut => ("", "*"),
        };
        let _ = write!(params, "{qualifier}{} {pointer}l{id}, ", c_type(ty));
    }
    format!("{ret} sugu_fn_{prefix}{name}({params}uint32_t depth)")
}

/// What stands before a function. A large one stays a function of its own.
/// Folded into a small one, it would take its place in calls that aren't checked.
fn linkage(function: &Function) -> &'static str {
    match (function.exported, function.frame() > SMALL_FRAME) {
        (true, false) => "",
        (false, false) => "static ",
        (true, true) => "__attribute__((noinline)) ",
        (false, true) => "__attribute__((noinline)) static ",
    }
}

fn emit_function(c: &mut String, prefix: &str, name: &str, function: &Function) {
    let signature = signature(prefix, name, function);
    let _ = writeln!(c, "{}{signature} {{", linkage(function));
    for (id, local) in function.locals.iter().enumerate() {
        if id >= function.param_modes.len() {
            let zero = match local.ty {
                Ty::Int => "0",
                Ty::Bool => "false",
                Ty::String => "{ NULL, 0 }",
                Ty::Struct(_) => "{0}",
            };
            let _ = writeln!(
                c,
                "    {} l{id} = {zero}; /* {} */",
                c_type(&local.ty),
                local.name
            );
        }
        // Keeps -Wunused warnings quiet for variables the program never reads.
        let _ = writeln!(c, "    (void)l{id};");
    }
    c.push_str("    (void)depth;\n");
    let mut emitter = Emitter {
        c,
        function,
        large: function.frame() > SMALL_FRAME,
    };
    emitter.block(&function.body, 1);
    emitter.c.push_str("}\n");
}

struct Emitter<'a> {
    c: &'a mut String,
    function: &'a Function,
    /// Whether its calls compare the real stack.
    large: bool,
}

impl Emitter<'_> {
    fn block(&mut self, stmts: &[Stmt], depth: usize) {
        for stmt in stmts {
            self.stmt(stmt, depth);
        }
    }

    fn line(&mut self, depth: usize, text: &str) {
        for _ in 0..depth {
            self.c.push_str("    ");
        }
        self.c.push_str(text);
        self.c.push('\n');
    }

    fn stmt(&mut self, stmt: &Stmt, depth: usize) {
        match stmt {
            Stmt::Assign {
                dst,
                value: Rvalue::Call { callee, args, span },
            } => {
                let call = self.call(callee, args, *span);
                self.line(depth, &format!("{} = {call};", self.local(*dst)));
            }
            Stmt::Assign { dst, value } => {
                let value = self.rvalue(value);
                self.line(depth, &format!("{} = {value};", self.local(*dst)));
            }
            Stmt::Replace { dst, place, next } => {
                let slot = self.place(place);
                self.line(depth, &format!("{} = {slot};", self.local(*dst)));
                self.line(depth, &format!("{slot} = {};", self.operand(*next)));
            }
            Stmt::SetField { place, value } => {
                self.line(
                    depth,
                    &format!("{} = {};", self.place(place), self.operand(*value)),
                );
            }
            Stmt::Call { callee, args, span } => {
                let call = self.call(callee, args, *span);
                self.line(depth, &format!("{call};"));
            }
            Stmt::Print(values) => {
                for (i, operand) in values.iter().enumerate() {
                    if i > 0 {
                        self.line(depth, "fputc(' ', stdout);");
                    }
                    let helper = match self.function.operand_ty(*operand) {
                        Ty::Int => "sugu_print_int",
                        Ty::Bool => "sugu_print_bool",
                        Ty::String => "sugu_print_str",
                        Ty::Struct(_) => unreachable!("only scalars reach print"),
                    };
                    let operand = self.operand(*operand);
                    self.line(depth, &format!("{helper}({operand});"));
                }
                self.line(depth, "fputc('\\n', stdout);");
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                self.line(depth, &format!("if ({}) {{", self.operand(*cond)));
                self.block(then_body, depth + 1);
                if !else_body.is_empty() {
                    self.line(depth, "} else {");
                    self.block(else_body, depth + 1);
                }
                self.line(depth, "}");
            }
            Stmt::Loop(body) => {
                self.line(depth, "for (;;) {");
                self.block(body, depth + 1);
                self.line(depth, "}");
            }
            Stmt::Break => self.line(depth, "break;"),
            Stmt::Return(None) => self.line(depth, "return;"),
            Stmt::Return(Some(value)) => {
                let value = self.operand(*value);
                self.line(depth, &format!("return {value};"));
            }
        }
    }

    fn rvalue(&self, rvalue: &Rvalue) -> String {
        match rvalue {
            Rvalue::Use(operand) => self.operand(*operand),
            Rvalue::Field(place) => self.place(place),
            Rvalue::Struct { def, fields } => {
                let values = fields
                    .iter()
                    .map(|op| self.operand(*op))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("({}){{ {values} }}", c_type(&Ty::Struct(def.clone())))
            }
            Rvalue::Binary { op, lhs, rhs, span } => {
                let span = span.at(self.function.origin);
                let (lhs, rhs) = (self.operand(*lhs), self.operand(*rhs));
                let checked =
                    |helper: &str| format!("{helper}({lhs}, {rhs}, {}, {})", span.line, span.col);
                let compare = |symbol: &str| format!("({lhs} {symbol} {rhs})");
                match op {
                    BinOp::Add => checked("sugu_add"),
                    BinOp::Sub => checked("sugu_sub"),
                    BinOp::Mul => checked("sugu_mul"),
                    BinOp::Div => checked("sugu_div"),
                    BinOp::Rem => checked("sugu_rem"),
                    BinOp::Lt => compare("<"),
                    BinOp::Le => compare("<="),
                    BinOp::Gt => compare(">"),
                    BinOp::Ge => compare(">="),
                    BinOp::Eq => compare("=="),
                    BinOp::Ne => compare("!="),
                }
            }
            Rvalue::Neg { operand, span } => {
                let span = span.at(self.function.origin);
                format!(
                    "sugu_neg({}, {}, {})",
                    self.operand(*operand),
                    span.line,
                    span.col
                )
            }
            Rvalue::Not(operand) => format!("!{}", self.operand(*operand)),
            Rvalue::Call { callee, args, span } => self.call(callee, args, *span),
        }
    }

    /// Arguments are operands without side effects, so checking the depth among
    /// them is the same as checking it before the call.
    fn call(&self, callee: &Callee, args: &[Argument], span: Offset) -> String {
        let Callee::Fn(index) = callee else {
            unreachable!("the CLI registers no host functions")
        };
        let func = &self.function.callees[*index];
        let mut arguments = String::new();
        for arg in args {
            match arg {
                Argument::Value(value) => arguments.push_str(&self.operand(*value)),
                Argument::Borrow { place, .. } => {
                    arguments.push('&');
                    arguments.push_str(&self.place(place));
                }
            }
            arguments.push_str(", ");
        }
        let span = span.at(self.function.origin);
        let enter = if self.large {
            "sugu_enter_large"
        } else {
            "sugu_enter"
        };
        format!(
            "sugu_fn_{}{}({arguments}{enter}(depth, {}, {}))",
            module_prefix(&func.module),
            func.name,
            span.line,
            span.col
        )
    }

    fn place(&self, place: &crate::ir::Place) -> String {
        let mut text = self.local(place.root);
        for index in &place.path {
            let _ = write!(text, ".f{index}");
        }
        text
    }

    fn local(&self, id: usize) -> String {
        match self.function.param_modes.get(id) {
            Some(Mode::Read | Mode::Mut) => format!("(*l{id})"),
            _ => format!("l{id}"),
        }
    }

    fn operand(&self, operand: Operand) -> String {
        match operand {
            Operand::Local(id) | Operand::Take(id) => self.local(id),
            Operand::Int(i32::MIN) => "INT32_MIN".into(),
            Operand::Int(n) if n < 0 => format!("({n})"),
            Operand::Int(n) => n.to_string(),
            Operand::Bool(b) => b.to_string(),
            Operand::Str(id) => format!("sugu_strings[{id}]"),
        }
    }
}

fn c_type(ty: &Ty) -> Cow<'static, str> {
    match ty {
        Ty::Int => "int32_t".into(),
        Ty::Bool => "bool".into(),
        Ty::String => "sugu_str".into(),
        Ty::Struct(def) => format!("sugu_type_{}{}", module_prefix(&def.module), def.name).into(),
    }
}

/// A C string literal holding exactly `bytes`. Printable ASCII passes through
/// except `"`, `\`, and `?` (trigraphs); every other byte becomes a
/// three-digit octal escape, which cannot run into the next character.
fn string_literal(bytes: &[u8]) -> String {
    let mut literal = String::from("\"");
    for &byte in bytes {
        match byte {
            0x20..=0x7e if !matches!(byte, b'"' | b'\\' | b'?') => literal.push(char::from(byte)),
            _ => {
                let _ = write!(literal, "\\{byte:03o}");
            }
        }
    }
    literal.push('"');
    literal
}
