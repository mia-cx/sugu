//! Independent checks on the IR every backend consumes.
//!
//! A rejection is a compiler bug. The checks cover types, indices, borrows, `break`
//! placement, and returns on every path. They catch some lowering mistakes;
//! they do not show that lowering preserved the source program's meaning.

use crate::ir::{
    Argument, BinOp, Callee, Function, MapOp, MatchMode, Mode, Module, Operand, Place, Program,
    Rvalue, Step, Stmt, Symbol, TextOp, Ty, Variants,
};
use crate::lower::Interfaces;
use crate::repeat;

fn resolve<'a>(program: &'a Program, symbol: &Symbol) -> Result<&'a Function, String> {
    program
        .modules
        .get(&symbol.module)
        .and_then(|module| module.functions.get(&symbol.name))
        .ok_or_else(|| format!("unknown function `{}#{}`", symbol.module, symbol.name))
}

/// A cached module contributes its public signatures in place of its IR.
pub fn partial(
    program: &Program,
    interfaces: &Interfaces,
    repeats: Option<&repeat::Index>,
) -> Result<(), String> {
    if let Some(main) = &program.main {
        let main = resolve(program, main)?;
        let arguments = Ty::Array(Ty::String.into());
        let params = main.locals.iter().zip(&main.param_modes);
        if main.param_modes.len() > 1
            || !params
                .into_iter()
                .all(|(p, mode)| p.ty == arguments && *mode == Mode::Value)
            || !matches!(main.ret, None | Some(Ty::Int))
        {
            return Err("`main` has a wrong signature".into());
        }
    }
    for (path, module) in &program.modules {
        for (name, function) in &module.functions {
            let check = Checker {
                summary: repeats.and_then(|index| index.function(path, name, function.origin)),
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
    summary: Option<&'a repeat::Summary>,
    program: &'a Program,
    interfaces: &'a Interfaces,
    path: &'a str,
    module: &'a Module,
    function: &'a Function,
}

impl Checker<'_> {
    fn function(&self) -> Result<(), String> {
        if self.function.param_modes.len() > self.function.locals.len() {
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

    fn writable(&self, id: usize) -> Result<(), String> {
        if self.function.param_modes.get(id) == Some(&Mode::Read) {
            return Err(format!("write through read-only parameter {id}"));
        }
        Ok(())
    }

    fn stmt(&self, stmt: &Stmt, loop_depth: u32) -> Result<(), String> {
        match stmt {
            Stmt::Match { source, mode, arms } => {
                let ty = self.place(source)?;
                let count = ty.case_count();
                if count == 0
                    || (*mode == MatchMode::Copy && ty.move_only())
                    || (*mode == MatchMode::Take
                        && (!source.path.is_empty()
                            || source.root < self.function.param_modes.len()))
                {
                    return Err("invalid match source".into());
                }
                let mut seen = std::collections::BTreeSet::new();
                for (i, arm) in arms.iter().enumerate() {
                    let payload = if let Some(tag) = arm.tag {
                        if tag >= count || !seen.insert(tag) {
                            return Err("invalid or duplicate case".into());
                        }
                        ty.case(tag).1
                    } else {
                        if i == 0
                            || i + 1 != arms.len()
                            || seen.len() == count
                            || matches!(ty, Ty::Variant(_))
                        {
                            return Err("invalid fallback arm".into());
                        }
                        None
                    };
                    match (arm.binding, payload) {
                        (Some(dst), Some(payload))
                            if *mode != MatchMode::Borrow
                                && dst != source.root
                                && dst >= self.function.param_modes.len() =>
                        {
                            expect(payload.clone(), self.local(dst)?, "match binding")?
                        }
                        (None, _) if *mode == MatchMode::Borrow || payload.is_none() => {}
                        _ => return Err("invalid match binding".into()),
                    }
                    self.block(&arm.body, loop_depth)?;
                }
                if seen.len() != count && !arms.last().is_some_and(|arm| arm.tag.is_none()) {
                    return Err("incomplete match".into());
                }
                Ok(())
            }
            Stmt::Unpack {
                value,
                tag,
                payloads,
            } => {
                let Ty::Variant(types) = self.operand(*value)? else {
                    return Err("unpacking a value without variants".into());
                };
                if payloads[0].is_some() != types.value.is_some()
                    || payloads[1].is_some() != types.error.is_some()
                    || (payloads[0].is_some() && payloads[0] == payloads[1])
                    || payloads.contains(&Some(*tag))
                    || std::iter::once(tag)
                        .chain(payloads.iter().flatten())
                        .any(|id| *id < self.function.param_modes.len())
                {
                    return Err(
                        "unpacking requires a fresh slot for the tag and each payload".into(),
                    );
                }
                expect(Ty::Bool, self.local(*tag)?, "variant tag")?;
                for (&id, ty) in payloads.iter().flatten().zip(types.payloads()) {
                    expect(ty.clone(), self.local(id)?, "variant payload")?;
                }
                Ok(())
            }
            Stmt::CheckBorrow(place) => self.place(place).map(|_| ()),
            Stmt::Insert {
                place, key, value, ..
            } => {
                self.writable(place.root)?;
                let Ty::Map(types) = self.place(place)? else {
                    return Err("insertion requires a map".into());
                };
                expect(types.key.clone(), self.operand(*key)?, "map key")?;
                expect(types.value.clone(), self.operand(*value)?, "map value")
            }
            Stmt::CompareOwned { values, ty, .. } => {
                if (!matches!(ty, Ty::Array(_)) && ty.case_count() == 0)
                    || self.program.hosts.len() <= crate::lower::EXPECT_LENGTH
                {
                    return Err("invalid aggregate expectation".into());
                }
                for place in values {
                    expect(ty.clone(), self.place(place)?, "aggregate expectation")?;
                }
                Ok(())
            }
            Stmt::Fail { error, .. } => error.map_or(Ok(()), |id| self.local(id).map(|_| ())),
            Stmt::Swap { place, a, b, .. } => {
                self.writable(place.root)?;
                self.item(place)?;
                expect(Ty::Int, self.operand(*a)?, "swapped index")?;
                expect(Ty::Int, self.operand(*b)?, "swapped index")
            }
            Stmt::Push { place, value, .. } => {
                self.writable(place.root)?;
                expect(self.item(place)?, self.operand(*value)?, "pushed element")
            }
            Stmt::Drop(id) => {
                if !self.local(*id)?.needs_drop()
                    || matches!(
                        self.function.param_modes.get(*id),
                        Some(Mode::Mut | Mode::Read)
                    )
                {
                    return Err("invalid drop".into());
                }
                Ok(())
            }
            Stmt::Assign { dst, value } => {
                self.writable(*dst)?;
                let dst_ty = self.local(*dst)?;
                let value_ty = self.rvalue(value)?;
                expect(dst_ty, value_ty, "assignment")
            }
            Stmt::Replace { dst, place, next } => {
                self.writable(place.root)?;
                self.writable(*dst)?;
                if *dst == place.root {
                    return Err("replace result aliases its slot".into());
                }
                let ty = self.place(place)?;
                expect(ty.clone(), self.operand(*next)?, "replacement")?;
                expect(ty, self.local(*dst)?, "old value")
            }
            Stmt::SetField { place, value } => {
                self.writable(place.root)?;
                expect(
                    self.place(place)?,
                    self.operand(*value)?,
                    "field assignment",
                )
            }
            Stmt::Call { callee, args, .. } => self.call(callee, args).map(|_| ()),
            Stmt::Provide {
                text,
                files,
                written,
                calls,
                body,
                ..
            } => {
                if let Some(text) = text {
                    expect(Ty::String, self.operand(*text)?, "provided input")?;
                }
                for files in files.iter().chain(written) {
                    if !self.place(files)?.maps_text() {
                        return Err("provided files must be a map of text".into());
                    }
                }
                if let Some(calls) = calls
                    && !self.place(calls)?.lists_calls()
                {
                    return Err("provided programs must be a list of calls".into());
                }
                if let Some(written) = written {
                    self.writable(written.root)?;
                }
                self.block(body, loop_depth)
            }
            Stmt::Print { values, .. } => {
                for value in values {
                    if matches!(
                        self.operand(*value)?,
                        Ty::Named(_) | Ty::Array(_) | Ty::Map(_) | Ty::Variant(_)
                    ) {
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
            Stmt::Break | Stmt::Continue if loop_depth == 0 => {
                Err("`break` or `continue` outside a loop".into())
            }
            Stmt::Break | Stmt::Continue => Ok(()),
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

    fn place(&self, place: &Place) -> Result<Ty, String> {
        let mut ty = self.local(place.root)?;
        for &step in &place.path {
            ty = match (step, ty) {
                (Step::Index(index, _), Ty::Map(types)) => {
                    expect(Ty::Int, self.operand(index)?, "map slot")?;
                    types.value.clone()
                }
                (Step::Index(index, _), Ty::Array(item)) => {
                    expect(Ty::Int, self.operand(index)?, "array index")?;
                    (*item).clone()
                }
                (Step::Payload(tag), ty) if tag < ty.case_count() => {
                    ty.case(tag).1.cloned().ok_or("case has no payload")?
                }
                (Step::Field(index), Ty::Named(def)) => def
                    .members
                    .fields()
                    .get(index)
                    .map(|(_, ty)| ty.clone())
                    .ok_or_else(|| format!("unknown field {index} of {}", def.name))?,
                _ => return Err("invalid field or index".into()),
            };
        }
        Ok(ty)
    }

    fn item(&self, place: &Place) -> Result<Ty, String> {
        match self.place(place)? {
            Ty::Array(item) => Ok((*item).clone()),
            _ => Err("expected array".into()),
        }
    }

    fn rvalue(&self, rvalue: &Rvalue) -> Result<Ty, String> {
        match rvalue {
            Rvalue::Text(op, _) => {
                let string = |v| expect(Ty::String, self.operand(v)?, "text");
                let int = |v| expect(Ty::Int, self.operand(v)?, "integer");
                match *op {
                    TextOp::Len(s) => string(s)?,
                    TextOp::ByteAt(s, i) => {
                        string(s)?;
                        int(i)?;
                    }
                    TextOp::Slice(s, a, b) => {
                        string(s)?;
                        int(a)?;
                        int(b)?;
                    }
                    TextOp::FromInt(n) | TextOp::Encode(n) => int(n)?,
                    TextOp::FromFloat(n) => expect(Ty::Float, self.operand(n)?, "number")?,
                    TextOp::Fixed(n, digits) => {
                        expect(Ty::Float, self.operand(n)?, "number")?;
                        int(digits)?;
                    }
                    TextOp::Join(ref place, sep) => {
                        expect(Ty::String, self.item(place)?, "joined element")?;
                        string(sep)?;
                    }
                    TextOp::Concat(a, b) | TextOp::Equal(a, b, _) | TextOp::Less(a, b, _) => {
                        string(a)?;
                        string(b)?;
                    }
                }
                Ok(op.result())
            }
            Rvalue::Float(op, value, _) => {
                let (takes, gives) = op.types();
                expect(takes, self.operand(*value)?, "number")?;
                Ok(gives)
            }
            Rvalue::ReadFloat(text, _) => {
                expect(Ty::String, self.operand(*text)?, "number")?;
                Ok(Ty::Variant(
                    Variants::result(Some(Ty::Float), Ty::Int).into(),
                ))
            }
            Rvalue::WriteFile { name, text, .. } => {
                expect(Ty::String, self.operand(*name)?, "file name")?;
                expect(Ty::String, self.operand(*text)?, "file text")?;
                Ok(Ty::Variant(Variants::result(None, Ty::Int).into()))
            }
            Rvalue::ReadFile(name, _) => {
                expect(Ty::String, self.operand(*name)?, "file name")?;
                Ok(Ty::Variant(
                    Variants::result(Some(Ty::String), Ty::Int).into(),
                ))
            }
            Rvalue::RunProgram { name, args, .. } => {
                expect(Ty::String, self.operand(*name)?, "program name")?;
                expect(Ty::String, self.item(args)?, "program argument")?;
                Ok(Ty::Variant(Variants::result(Some(Ty::Int), Ty::Int).into()))
            }
            Rvalue::ProgramText { .. } => Ok(Ty::String),
            Rvalue::ReadInput { .. } => Ok(Ty::Variant(Variants::option(Ty::String).into())),
            Rvalue::EmptyArray(item, _) => Ok(Ty::Array(item.clone().into())),
            Rvalue::Len(place) => match self.place(place)? {
                Ty::Array(_) | Ty::Map(_) => Ok(Ty::Int),
                _ => Err("length requires a collection".into()),
            },
            Rvalue::EmptyMap(types, _) => Ok(Ty::Map(types.clone())),
            Rvalue::Map { place, op, .. } => {
                let Ty::Map(types) = self.place(place)? else {
                    return Err("expected map".into());
                };
                match *op {
                    MapOp::First => return Ok(Ty::Int),
                    MapOp::Next(slot) | MapOp::Key(slot) => {
                        expect(Ty::Int, self.operand(slot)?, "map slot")?;
                        return Ok(if matches!(op, MapOp::Next(_)) {
                            Ty::Int
                        } else {
                            types.key.clone()
                        });
                    }
                    MapOp::Has(key)
                    | MapOp::Get(key)
                    | MapOp::GetOr(key, _)
                    | MapOp::Remove(key)
                    | MapOp::Index(key) => {
                        expect(types.key.clone(), self.operand(key)?, "map key")?;
                    }
                }
                if matches!(op, MapOp::Get(_) | MapOp::GetOr(..)) && types.value.move_only() {
                    return Err("copy of a move-only map value".into());
                }
                if matches!(op, MapOp::Remove(_)) {
                    self.writable(place.root)?;
                }
                Ok(match *op {
                    MapOp::Has(_) => Ty::Bool,
                    MapOp::Index(_) => Ty::Int,
                    MapOp::GetOr(_, fallback) => {
                        expect(types.value.clone(), self.operand(fallback)?, "map fallback")?;
                        types.value.clone()
                    }
                    MapOp::Get(_) | MapOp::Remove(_) => {
                        Ty::Variant(Variants::option(types.value.clone()).into())
                    }
                    _ => unreachable!(),
                })
            }
            Rvalue::CopyArray { place, .. } => {
                let item = self.item(place)?;
                if item.move_only() {
                    return Err("copy of a move-only element".into());
                }
                Ok(Ty::Array(item.into()))
            }
            Rvalue::Remove { place, index, .. } => {
                self.writable(place.root)?;
                expect(Ty::Int, self.operand(*index)?, "removed index")?;
                self.item(place)
            }
            Rvalue::Use(operand) => self.operand(*operand),
            Rvalue::Field(place) => {
                let ty = self.place(place)?;
                if ty.move_only() {
                    return Err("copy of a move-only field".into());
                }
                Ok(ty)
            }
            Rvalue::Variant { ty, tag, value } => {
                if *tag >= ty.case_count() {
                    return Err("unknown variant tag".into());
                }
                match (ty.case(*tag).1, value) {
                    (Some(ty), Some(op)) => {
                        expect(ty.clone(), self.operand(*op)?, "variant payload")?
                    }
                    (None, None) => {}
                    _ => return Err("wrong number of variant payloads".into()),
                }
                Ok(ty.clone())
            }
            Rvalue::Struct { def, fields } => {
                if !def.members.cases().is_empty() || fields.len() != def.members.fields().len() {
                    return Err(format!("wrong field count for {}", def.name));
                }
                for (field, (_, ty)) in fields.iter().zip(def.members.fields()) {
                    expect(ty.clone(), self.operand(*field)?, "struct field")?;
                }
                Ok(Ty::Named(def.clone()))
            }
            Rvalue::Binary { op, lhs, rhs, .. } => {
                let lhs = self.operand(*lhs)?;
                let rhs = self.operand(*rhs)?;
                match op {
                    BinOp::Eq | BinOp::Ne => {
                        if !matches!(lhs, Ty::Int | Ty::Float | Ty::Bool) && !lhs.plain_enum() {
                            return Err(format!("equality on {lhs}"));
                        }
                        expect(lhs, rhs, "equality operand")?;
                        Ok(Ty::Bool)
                    }
                    _ => {
                        if !matches!(lhs, Ty::Int | Ty::Float) {
                            return Err(format!("arithmetic on {lhs}"));
                        }
                        expect(lhs.clone(), rhs, "arithmetic operand")?;
                        Ok(match op {
                            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => Ty::Bool,
                            _ => lhs,
                        })
                    }
                }
            }
            Rvalue::Neg { operand, .. } => {
                let ty = self.operand(*operand)?;
                if !matches!(ty, Ty::Int | Ty::Float) {
                    return Err(format!("negation of {ty}"));
                }
                Ok(ty)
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

    fn call(&self, callee: &Callee, args: &[Argument]) -> Result<Option<Ty>, String> {
        let (name, params, ret): (&str, Vec<(Ty, Mode)>, _) = match callee {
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
                    let params = function
                        .locals
                        .iter()
                        .map(|local| local.ty.clone())
                        .zip(function.param_modes.iter().copied())
                        .collect();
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
                        .zip(export.signature.modes.iter().copied())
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
        for (i, (arg, (param, mode))) in args.iter().zip(params).enumerate() {
            let (ty, actual) = match arg {
                Argument::Value(value) => (self.operand(*value)?, Mode::Value),
                Argument::Borrow { place, mutable } => {
                    if *mutable {
                        self.writable(place.root)?;
                    }
                    for earlier in &args[..i] {
                        if let Argument::Borrow {
                            place: other,
                            mutable: writes,
                        } = earlier
                            && (*mutable || *writes)
                            && place.overlaps(other)
                        {
                            return Err(format!("overlapping borrows in call to `{name}`"));
                        }
                    }
                    (
                        self.place(place)?,
                        if *mutable { Mode::Mut } else { Mode::Read },
                    )
                }
            };
            if actual != mode {
                return Err(format!("wrong argument mode for `{name}`"));
            }
            expect(param, ty, "argument")?;
        }
        Ok(ret)
    }

    fn operand(&self, operand: Operand) -> Result<Ty, String> {
        match operand {
            Operand::Local(id) | Operand::Take(id) => {
                let ty = self.local(id)?;
                let take = matches!(operand, Operand::Take(_));
                if ty.move_only() != take {
                    return Err(format!("invalid ownership transfer of {ty}"));
                }
                if take
                    && matches!(
                        self.function.param_modes.get(id),
                        Some(Mode::Read | Mode::Mut)
                    )
                {
                    return Err("move from a borrowed parameter".into());
                }
                Ok(ty)
            }
            Operand::Int(_) => Ok(Ty::Int),
            Operand::Float(bits) if f64::from_bits(bits).is_finite() => Ok(Ty::Float),
            Operand::Float(_) => Err("a number that isn't finite".into()),
            Operand::Bool(_) => Ok(Ty::Bool),
            Operand::Str(id) if id < self.module.strings.len() => {
                if let Some(summary) = self.summary {
                    summary.literal(&self.module.strings[id]);
                }
                Ok(Ty::String)
            }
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

/// Every path through `stmts` ends the function. Loops never count.
fn returns(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Return(_) | Stmt::Fail { .. } => true,
        Stmt::Match { arms, .. } => arms.iter().all(|arm| returns(&arm.body)),
        Stmt::Provide { body, .. } => returns(body),
        Stmt::If {
            then_body,
            else_body,
            ..
        } => returns(then_body) && returns(else_body),
        Stmt::CheckBorrow(_)
        | Stmt::Unpack { .. }
        | Stmt::CompareOwned { .. }
        | Stmt::Push { .. }
        | Stmt::Swap { .. }
        | Stmt::Insert { .. }
        | Stmt::Drop(_)
        | Stmt::Assign { .. }
        | Stmt::Replace { .. }
        | Stmt::SetField { .. }
        | Stmt::Call { .. }
        | Stmt::Print { .. }
        | Stmt::Loop(_)
        | Stmt::Break
        | Stmt::Continue => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lowering_error_cannot_give_two_writers_the_same_slot() {
        let source = "fn swap(a: &mut Int, b: &mut Int) {}\nfn main() { let x = 1\nlet y = 2\nswap(&mut x, &mut y) }";
        let mut program = crate::compile(source, &[], true).unwrap();
        let functions = &mut program.modules.get_mut("").unwrap().functions;
        let main = functions.get_mut("main").unwrap();
        let Some(Stmt::Call { args, .. }) = main.body.last_mut() else {
            panic!("expected swap")
        };
        args[1] = args[0].clone();
        assert!(
            partial(&program, &Interfaces::new(), None)
                .unwrap_err()
                .contains("overlapping borrows")
        );
    }
}
