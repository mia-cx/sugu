//! Independent checks on the IR every backend consumes.
//!
//! A rejection is a compiler bug. The checks cover types, indices, `break`
//! placement, and returns on every path. They catch some lowering mistakes;
//! they do not show that lowering preserved the source program's meaning.

use crate::ir::{BinOp, Callee, Function, Module, Operand, Program, Rvalue, Stmt, Symbol, Ty};
use crate::lower::Interfaces;

fn resolve<'a>(program: &'a Program, symbol: &Symbol) -> Result<&'a Function, String> {
    program
        .modules
        .get(&symbol.module)
        .and_then(|module| module.functions.get(&symbol.name))
        .ok_or_else(|| format!("unknown function `{}#{}`", symbol.module, symbol.name))
}

pub fn validate(program: &Program) -> Result<(), String> {
    partial(program, &Interfaces::new())
}

/// A cached module contributes its public signatures in place of its IR.
pub fn partial(program: &Program, interfaces: &Interfaces) -> Result<(), String> {
    if let Some(main) = &program.main {
        let main = resolve(program, main)?;
        if main.param_count != 0 || main.ret.is_some() {
            return Err("`main` must take no parameters and return no value".into());
        }
    }
    for (path, module) in &program.modules {
        for (name, function) in &module.functions {
            let check = Checker {
                program,
                interfaces,
                path,
                module,
                function,
            };
            check
                .function()
                .map_err(|error| format!("in `{path}#{name}`: {error}"))?;
        }
    }
    Ok(())
}

struct Checker<'a> {
    program: &'a Program,
    interfaces: &'a Interfaces,
    path: &'a str,
    module: &'a Module,
    function: &'a Function,
}

impl Checker<'_> {
    fn function(&self) -> Result<(), String> {
        if self.function.param_count > self.function.locals.len() {
            return Err("more parameters than locals".into());
        }
        self.block(&self.function.body, 0)?;
        if self.function.ret.is_some() && !returns(&self.function.body) {
            return Err("a path reaches the end without returning a value".into());
        }
        Ok(())
    }

    fn block(&self, stmts: &[Stmt], loop_depth: u32) -> Result<(), String> {
        for stmt in stmts {
            self.stmt(stmt, loop_depth)?;
        }
        Ok(())
    }

    fn stmt(&self, stmt: &Stmt, loop_depth: u32) -> Result<(), String> {
        match stmt {
            Stmt::Assign { dst, value } => {
                let dst_ty = self.local(*dst)?;
                let value_ty = self.rvalue(value)?;
                expect(dst_ty, value_ty, "assignment")
            }
            Stmt::SetField { base, index, value } => expect(
                self.field(*base, *index)?,
                self.operand(*value)?,
                "field assignment",
            ),
            Stmt::Call { callee, args, .. } => self.call(callee, args).map(|_| ()),
            Stmt::Print(values) => {
                for value in values {
                    if matches!(self.operand(*value)?, Ty::Struct(_)) {
                        return Err("printing an entire struct".into());
                    }
                }
                Ok(())
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                expect(Ty::Bool, self.operand(*cond)?, "`if` condition")?;
                self.block(then_body, loop_depth)?;
                self.block(else_body, loop_depth)
            }
            Stmt::Loop(body) => self.block(body, loop_depth + 1),
            Stmt::Break if loop_depth == 0 => Err("`break` outside a loop".into()),
            Stmt::Break => Ok(()),
            Stmt::Return(value) => match (value, self.function.ret.clone()) {
                (None, None) => Ok(()),
                (Some(value), Some(ret)) => expect(ret, self.operand(*value)?, "return value"),
                (Some(_), None) => {
                    Err("value returned from a function without a return type".into())
                }
                (None, Some(_)) => Err("missing return value".into()),
            },
        }
    }

    fn field(&self, base: usize, index: usize) -> Result<Ty, String> {
        let Ty::Struct(def) = self.local(base)? else {
            return Err("field access on a scalar".into());
        };
        def.fields
            .get(index)
            .map(|(_, ty)| ty.clone())
            .ok_or_else(|| format!("unknown field {index} of {}", def.name))
    }

    fn rvalue(&self, rvalue: &Rvalue) -> Result<Ty, String> {
        match rvalue {
            Rvalue::Use(operand) => self.operand(*operand),
            Rvalue::Field { base, index } => self.field(*base, *index),
            Rvalue::Struct { def, fields } => {
                if fields.len() != def.fields.len() {
                    return Err(format!("wrong field count for {}", def.name));
                }
                for (field, (_, ty)) in fields.iter().zip(&def.fields) {
                    expect(ty.clone(), self.operand(*field)?, "struct field")?;
                }
                Ok(Ty::Struct(def.clone()))
            }
            Rvalue::Binary { op, lhs, rhs, .. } => {
                let lhs = self.operand(*lhs)?;
                let rhs = self.operand(*rhs)?;
                match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                        expect(Ty::Int, lhs, "arithmetic operand")?;
                        expect(Ty::Int, rhs, "arithmetic operand")?;
                        Ok(Ty::Int)
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        expect(Ty::Int, lhs, "ordering operand")?;
                        expect(Ty::Int, rhs, "ordering operand")?;
                        Ok(Ty::Bool)
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if !matches!(lhs, Ty::Int | Ty::Bool) {
                            return Err(format!("equality on {lhs}"));
                        }
                        expect(lhs, rhs, "equality operand")?;
                        Ok(Ty::Bool)
                    }
                }
            }
            Rvalue::Neg { operand, .. } => {
                expect(Ty::Int, self.operand(*operand)?, "negation operand")?;
                Ok(Ty::Int)
            }
            Rvalue::Not(operand) => {
                expect(Ty::Bool, self.operand(*operand)?, "`not` operand")?;
                Ok(Ty::Bool)
            }
            Rvalue::Call { callee, args, .. } => self
                .call(callee, args)?
                .ok_or_else(|| "using the result of a call that returns no value".into()),
        }
    }

    fn call(&self, callee: &Callee, args: &[Operand]) -> Result<Option<Ty>, String> {
        let (name, params, ret): (&str, Vec<Ty>, _) = match callee {
            Callee::Fn(index) => {
                let symbol = self
                    .function
                    .callees
                    .get(*index)
                    .ok_or("unknown call target")?;
                if self.program.modules.contains_key(&symbol.module) {
                    let function = resolve(self.program, symbol)?;
                    if *symbol.module != *self.path && !function.exported {
                        return Err(format!("`{}#{}` is private", symbol.module, symbol.name));
                    }
                    let params = function.locals.iter().take(function.param_count);
                    let params = params.map(|local| local.ty.clone()).collect();
                    (&symbol.name, params, function.ret.clone())
                } else {
                    let export = self
                        .interfaces
                        .get(&symbol.module)
                        .and_then(Option::as_ref)
                        .and_then(|i| i.export(&symbol.name))
                        .ok_or_else(|| {
                            format!("unknown export `{}#{}`", symbol.module, symbol.name)
                        })?;
                    let params = export
                        .signature
                        .params
                        .iter()
                        .map(|(_, ty)| ty.clone())
                        .collect();
                    (&symbol.name, params, export.signature.ret.clone())
                }
            }
            Callee::Host(id) => {
                let host = self
                    .program
                    .hosts
                    .get(*id)
                    .ok_or("call to an unknown host function index")?;
                (&host.name, host.params.clone(), host.ret.clone())
            }
        };
        if args.len() != params.len() {
            return Err(format!("wrong argument count for `{name}`"));
        }
        for (arg, param) in args.iter().zip(params) {
            expect(param, self.operand(*arg)?, "argument")?;
        }
        Ok(ret)
    }

    fn operand(&self, operand: Operand) -> Result<Ty, String> {
        match operand {
            Operand::Local(id) => self.local(id),
            Operand::Int(_) => Ok(Ty::Int),
            Operand::Bool(_) => Ok(Ty::Bool),
            Operand::Str(id) if id < self.module.strings.len() => Ok(Ty::String),
            Operand::Str(id) => Err(format!("string {id} is out of range")),
        }
    }

    fn local(&self, id: usize) -> Result<Ty, String> {
        self.function
            .locals
            .get(id)
            .map(|local| local.ty.clone())
            .ok_or_else(|| format!("local {id} is out of range"))
    }
}

fn expect(expected: Ty, found: Ty, what: &str) -> Result<(), String> {
    if expected == found {
        Ok(())
    } else {
        Err(format!(
            "{what} expects {}, found {}",
            expected.name(),
            found.name()
        ))
    }
}

/// Every path through `stmts` ends in a `Return`. Loops never count.
fn returns(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Return(_) => true,
        Stmt::If {
            then_body,
            else_body,
            ..
        } => returns(then_body) && returns(else_body),
        Stmt::Assign { .. }
        | Stmt::SetField { .. }
        | Stmt::Call { .. }
        | Stmt::Print(_)
        | Stmt::Loop(_)
        | Stmt::Break => false,
    })
}
