//! A by-value use can inherit an owner's text references when every path
//! overwrites or drops that owner before reading it again.

use std::collections::BTreeMap;

use crate::ir::{Argument, Function, LocalId, MapOp, Mode, Operand, Rvalue, Stmt, TextOp};

/// Identify individual uses in the immutable IR without cloning its bodies.
#[derive(Default)]
pub(super) struct Transfers(BTreeMap<*const Stmt, Vec<LocalId>>);

impl Transfers {
    pub(super) fn find(function: &Function) -> Self {
        let mut transfers = Self::default();
        if function.locals.iter().any(|l| l.ty.has_text()) {
            let mut state = vec![Use::Dead; function.locals.len()];
            transfers.block(function, &function.body, &mut state);
        }
        transfers
    }

    pub(super) fn at(&self, stmt: &Stmt) -> &[LocalId] {
        self.0
            .get(&std::ptr::from_ref(stmt))
            .map_or(&[], Vec::as_slice)
    }

    fn block(&mut self, f: &Function, body: &[Stmt], state: &mut [Use]) {
        for stmt in body.iter().rev() {
            match stmt {
                Stmt::Match { source, arms, .. } => {
                    let after = state.to_vec();
                    state.fill(Use::Dead);
                    for arm in arms {
                        let mut path = after.clone();
                        self.block(f, &arm.body, &mut path);
                        for (here, there) in state.iter_mut().zip(path) {
                            if there == Use::Live {
                                *here = Use::Live;
                            }
                        }
                    }
                    state[source.root] = Use::Live;
                }
                Stmt::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    let mut other = state.to_vec();
                    self.block(f, then_body, state);
                    self.block(f, else_body, &mut other);
                    for (here, there) in state.iter_mut().zip(other) {
                        if there == Use::Live {
                            *here = Use::Live;
                        }
                    }
                }
                // Assume every local may be read on the next iteration or
                // after the loop. A write inside it still kills the old value.
                Stmt::Loop(body) => {
                    state.fill(Use::Live);
                    self.block(f, body, state);
                }
                Stmt::Break | Stmt::Continue => state.fill(Use::Live),
                Stmt::Return(value) => {
                    state.fill(Use::Dead);
                    if let Some(op) = value {
                        read(state, op);
                    }
                }
                Stmt::Unpack {
                    value, payloads, ..
                } => {
                    for &id in payloads.iter().flatten() {
                        state[id] = Use::Dead;
                    }
                    read(state, value);
                }
                Stmt::Drop(id) => state[*id] = Use::Dead,
                Stmt::Assign { dst, value } => {
                    // The RHS may itself consume the old destination, as
                    // in `a = next(a)`.
                    state[*dst] = Use::Dead;
                    match value {
                        Rvalue::Use(op)
                        | Rvalue::Variant {
                            value: Some(op), ..
                        } => self.values(f, stmt, state, [op]),
                        Rvalue::Struct { fields, .. } => self.values(f, stmt, state, fields),
                        Rvalue::Call { args, .. } => self.call(f, stmt, state, args),
                        Rvalue::Field(place) => state[place.root] = Use::Live,
                        Rvalue::ReadFile(name, _) | Rvalue::ReadFloat(name, _) => {
                            read(state, name);
                        }
                        Rvalue::RunProgram { name, args, .. } => {
                            read(state, name);
                            state[args.root] = Use::Live;
                        }
                        Rvalue::WriteFile { name, text, .. } => {
                            read(state, name);
                            read(state, text);
                        }
                        Rvalue::Map { place, op, .. } => {
                            state[place.root] = Use::Live;
                            match op {
                                MapOp::Has(key)
                                | MapOp::Get(key)
                                | MapOp::Remove(key)
                                | MapOp::Index(key) => read(state, key),
                                MapOp::GetOr(key, fallback) => {
                                    read(state, key);
                                    self.values(f, stmt, state, [fallback]);
                                }
                                MapOp::First | MapOp::Next(_) | MapOp::Key(_) => {}
                            }
                        }
                        Rvalue::Text(op, _) => match op {
                            TextOp::Len(s)
                            | TextOp::ByteAt(s, _)
                            | TextOp::Slice(s, ..)
                            | TextOp::Join(_, s) => read(state, s),
                            TextOp::Concat(a, b)
                            | TextOp::Equal(a, b, _)
                            | TextOp::Less(a, b, _) => {
                                read(state, a);
                                read(state, b);
                            }
                            TextOp::FromInt(_)
                            | TextOp::Encode(_)
                            | TextOp::FromFloat(_)
                            | TextOp::Fixed(..) => {}
                        },
                        // Numbers, indices and array owners cannot be text copies.
                        Rvalue::Variant { value: None, .. }
                        | Rvalue::ReadInput { .. }
                        | Rvalue::ProgramText { .. }
                        | Rvalue::Float(..)
                        | Rvalue::EmptyArray(..)
                        | Rvalue::EmptyMap(..)
                        | Rvalue::Len(_)
                        | Rvalue::CopyArray { .. }
                        | Rvalue::Remove { .. }
                        | Rvalue::Binary { .. }
                        | Rvalue::Neg { .. }
                        | Rvalue::Not(_) => {}
                    }
                }
                Stmt::Call { args, .. } => self.call(f, stmt, state, args),
                Stmt::Insert {
                    place, key, value, ..
                } => {
                    state[place.root] = Use::Live;
                    self.values(f, stmt, state, [key, value]);
                }
                Stmt::SetField { place, value }
                | Stmt::Push { place, value, .. }
                | Stmt::Replace {
                    place, next: value, ..
                } => {
                    state[place.root] = Use::Live;
                    self.values(f, stmt, state, [value]);
                }
                Stmt::Swap { place, .. } | Stmt::CheckBorrow(place) => {
                    state[place.root] = Use::Live;
                }
                Stmt::CompareOwned { .. } | Stmt::Fail { .. } => {
                    unreachable!("tests are interpreted")
                }
                Stmt::Provide { .. } => unreachable!("tests are interpreted"),
                Stmt::Print { values, .. } => {
                    for op in values {
                        read(state, op);
                    }
                }
            }
        }
    }

    fn call(&mut self, f: &Function, stmt: &Stmt, state: &mut [Use], args: &[Argument]) {
        for arg in args {
            if let Argument::Borrow { place, .. } = arg {
                state[place.root] = Use::Live;
            }
        }
        self.values(
            f,
            stmt,
            state,
            args.iter().filter_map(|arg| match arg {
                Argument::Value(op) => Some(op),
                Argument::Borrow { .. } => None,
            }),
        );
    }

    fn values<'a>(
        &mut self,
        f: &Function,
        stmt: &Stmt,
        state: &mut [Use],
        values: impl IntoIterator<Item = &'a Operand> + Clone,
    ) {
        // C can evaluate arguments and fields in either order. Never clear
        // a slot that another operand of the same expression still needs.
        for op in values.clone() {
            if let Operand::Local(id) = *op {
                state[id] = if state[id] == Use::Dead {
                    Use::Once
                } else {
                    Use::Live
                };
            }
        }
        for op in values {
            if let Operand::Local(id) = *op
                && state[id] == Use::Once
            {
                state[id] = Use::Live;
                if f.locals[id].ty.has_text()
                    && !matches!(f.param_modes.get(id), Some(Mode::Read | Mode::Mut))
                {
                    self.0.entry(std::ptr::from_ref(stmt)).or_default().push(id);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Live,
    Dead,
    Once,
}

fn read(state: &mut [Use], op: &Operand) {
    if let Operand::Local(id) | Operand::Take(id) = *op {
        state[id] = Use::Live;
    }
}
