//! Typed IR to QBE's intermediate language, as text.

use std::fmt::Write;

use sugu::diag::Span;
use sugu::ir::{BinOp, Callee, Function, MAX_CALL_DEPTH, Operand, Program, Rvalue, Stmt, Ty};

use crate::runtime::{CALL_DEPTH, DIVIDE_BY_ZERO, OVERFLOW};

pub fn emit(program: &Program) -> String {
    let mut out = String::from("export data $rt_depth = { w 1 }\n");
    for (id, text) in program.strings.iter().enumerate() {
        let bytes: String = text.bytes().map(|b| format!(" {b}")).collect();
        let _ = writeln!(
            out,
            "data $bytes{id} = {{ b{bytes} 0 }}\ndata $str{id} = {{ l $bytes{id}, l {} }}",
            text.len()
        );
    }
    for function in &program.functions {
        let params: Vec<String> = (0..function.param_count)
            .map(|id| format!("{} %l{id}", ty(function.locals[id].ty)))
            .collect();
        let _ = writeln!(
            out,
            "function {} $sugu_{}({}) {{\n@start",
            function.ret.map_or("", ty),
            function.name,
            params.join(", ")
        );
        let mut lower = Lower {
            out: &mut out,
            program,
            function,
            next: 0,
            exits: Vec::new(),
        };
        if !lower.block(&function.body) {
            lower.out.push_str(if function.ret.is_some() {
                "\thlt\n"
            } else {
                "\tret\n"
            });
        }
        out.push_str("}\n");
    }
    let main = &program.functions[program.main.unwrap()].name;
    let _ = writeln!(
        out,
        "export function w $main() {{\n@start\n\tcall $sugu_{main}()\n\tret 0\n}}"
    );
    out
}

fn ty(ty: Ty) -> &'static str {
    if ty == Ty::String { "l" } else { "w" }
}

fn operand(operand: Operand) -> String {
    match operand {
        Operand::Local(id) => format!("%l{id}"),
        Operand::Int(n) => n.to_string(),
        Operand::Bool(b) => i32::from(b).to_string(),
        Operand::Str(id) => format!("$str{id}"),
    }
}

struct Lower<'a> {
    out: &'a mut String,
    program: &'a Program,
    function: &'a Function,
    /// Number of the next temporary or label.
    next: usize,
    exits: Vec<usize>,
}

impl Lower<'_> {
    fn fresh(&mut self) -> usize {
        self.next += 1;
        self.next
    }

    fn block(&mut self, stmts: &[Stmt]) -> bool {
        stmts.iter().any(|stmt| self.stmt(stmt))
    }

    /// Continues only when the `w` value `ok` is nonzero.
    fn check(&mut self, ok: &str, code: i32, span: Span) {
        let n = self.fresh();
        let _ = writeln!(
            self.out,
            "\tjnz {ok}, @ok{n}, @bad{n}\n@bad{n}\n\tcall $rt_panic(w {code}, w {}, w {})\n\thlt\n@ok{n}",
            span.line, span.col
        );
    }

    fn call(&mut self, result: &str, callee: Callee, args: &[Operand], span: Span) {
        let Callee::Fn(callee) = callee else {
            panic!("no host functions here")
        };
        let n = self.fresh();
        let _ = writeln!(
            self.out,
            "\t%d{n} =w loadw $rt_depth\n\t%c{n} =w cultw %d{n}, {MAX_CALL_DEPTH}"
        );
        self.check(&format!("%c{n}"), CALL_DEPTH, span);
        let args: Vec<String> = args
            .iter()
            .map(|arg| format!("{} {}", ty(self.function.operand_ty(*arg)), operand(*arg)))
            .collect();
        let _ = writeln!(
            self.out,
            "\t%e{n} =w add %d{n}, 1\n\tstorew %e{n}, $rt_depth\n\t{result}call $sugu_{}({})\n\tstorew %d{n}, $rt_depth",
            self.program.functions[callee].name,
            args.join(", ")
        );
    }

    fn stmt(&mut self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::Assign { dst, value } => self.assign(
                &format!("%l{dst} ={} ", ty(self.function.locals[*dst].ty)),
                value,
            ),
            Stmt::Call { callee, args, span } => self.call("", *callee, args, *span),
            Stmt::Print(value) => {
                let kind = self.function.operand_ty(*value);
                let name = match kind {
                    Ty::Int => "int",
                    Ty::Bool => "bool",
                    Ty::String => "str",
                };
                let _ = writeln!(
                    self.out,
                    "\tcall $rt_print_{name}({} {})",
                    ty(kind),
                    operand(*value)
                );
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let n = self.fresh();
                let _ = writeln!(
                    self.out,
                    "\tjnz {}, @then{n}, @else{n}\n@then{n}",
                    operand(*cond)
                );
                let then_ends = self.block(then_body);
                if !then_ends {
                    let _ = writeln!(self.out, "\tjmp @after{n}");
                }
                let _ = writeln!(self.out, "@else{n}");
                let else_ends = self.block(else_body);
                if then_ends && else_ends {
                    return true;
                }
                if !else_ends {
                    let _ = writeln!(self.out, "\tjmp @after{n}");
                }
                let _ = writeln!(self.out, "@after{n}");
            }
            Stmt::Loop(body) => {
                let n = self.fresh();
                let _ = writeln!(self.out, "@head{n}");
                self.exits.push(n);
                if !self.block(body) {
                    let _ = writeln!(self.out, "\tjmp @head{n}");
                }
                self.exits.pop();
                let _ = writeln!(self.out, "@exit{n}");
            }
            Stmt::Break => {
                let _ = writeln!(self.out, "\tjmp @exit{}", self.exits.last().unwrap());
                return true;
            }
            Stmt::Return(value) => {
                let _ = writeln!(self.out, "\tret {}", value.map(operand).unwrap_or_default());
                return true;
            }
        }
        false
    }

    /// `result` is the assigned variable, as in `%l3 =w `.
    fn assign(&mut self, result: &str, value: &Rvalue) {
        let (op, lhs, rhs, span) = match value {
            Rvalue::Use(a) => {
                return {
                    let _ = writeln!(self.out, "\t{result}copy {}", operand(*a));
                };
            }
            Rvalue::Not(a) => {
                return {
                    let _ = writeln!(self.out, "\t{result}xor {}, 1", operand(*a));
                };
            }
            Rvalue::Call { callee, args, span } => return self.call(result, *callee, args, *span),
            Rvalue::Neg { operand, span } => (BinOp::Sub, Operand::Int(0), *operand, *span),
            Rvalue::Binary { op, lhs, rhs, span } => (*op, *lhs, *rhs, *span),
        };
        let (a, b) = (operand(lhs), operand(rhs));
        let name = match op {
            BinOp::Lt => "csltw",
            BinOp::Le => "cslew",
            BinOp::Gt => "csgtw",
            BinOp::Ge => "csgew",
            BinOp::Eq => "ceqw",
            BinOp::Ne => "cnew",
            BinOp::Add => "add",
            BinOp::Sub => "sub",
            BinOp::Mul => "mul",
            BinOp::Div => "div",
            BinOp::Rem => "rem",
        };
        let n = self.fresh();
        match op {
            // Compute in 64 bits and check that the low half says the same.
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let _ = writeln!(
                    self.out,
                    "\t%a{n} =l extsw {a}\n\t%b{n} =l extsw {b}\n\t%r{n} =l {name} %a{n}, %b{n}\n\t%s{n} =l extsw %r{n}\n\t%o{n} =w ceql %r{n}, %s{n}"
                );
                self.check(&format!("%o{n}"), OVERFLOW, span);
                let _ = writeln!(self.out, "\t{result}copy %r{n}");
            }
            // In 64 bits INT_MIN / -1 is an ordinary value that fails the check below.
            BinOp::Div | BinOp::Rem if !matches!(rhs, Operand::Int(n) if n != 0 && n != -1) => {
                let _ = writeln!(self.out, "\t%z{n} =w cnew {b}, 0");
                self.check(&format!("%z{n}"), DIVIDE_BY_ZERO, span);
                let _ = writeln!(
                    self.out,
                    "\t%a{n} =l extsw {a}\n\t%b{n} =l extsw {b}\n\t%r{n} =l {name} %a{n}, %b{n}\n\t%s{n} =l extsw %r{n}\n\t%o{n} =w ceql %r{n}, %s{n}"
                );
                self.check(&format!("%o{n}"), OVERFLOW, span);
                let _ = writeln!(self.out, "\t{result}copy %r{n}");
            }
            _ => {
                let _ = writeln!(self.out, "\t{result}{name} {a}, {b}");
            }
        }
    }
}
