//! A call passes the runtime, remaining depth, a pointer to the caller's
//! result slot and one word per argument.
//! A nonzero return unwinds through every caller's cleanup block.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "amd64.rs"]
mod arch;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "arm64.rs"]
mod arch;
mod entry;
pub(crate) use entry::Entry;
mod float;
mod helper;
mod layout;
mod link;
mod memory;
mod runtime;
mod services;
mod stack;
mod variant;

use crate::Span;
use crate::interp::Trap;
use crate::ir::{
    Argument, BinOp, Callee, Function, MapOp, Mode, Offset, Operand, PANIC_CALL_DEPTH,
    PANIC_DIVIDE_BY_ZERO, PANIC_INDEX, PANIC_KEY, PANIC_MEMORY, PANIC_OVERFLOW, PANIC_STACK,
    PANIC_STATUS, Place, Rvalue, Step, Stmt, TextOp, Ty,
};
use crate::package::Plan;
pub use crate::world::{Outcome, Refused, World};
use arch::{A, ARGS, B, FP, FUEL, SP};
use helper::Helper;
use layout::{Kind, Layout, Layouts};
use link::{Call, Object, Reference};
use runtime::Runtime;
use std::rc::Rc;

const ALIGNMENT: usize = 16;
const WORD: usize = 8;
/// The smallest page of memory. A stack ends with one that nothing may touch.
const PAGE: usize = 4096;
// Leave space for the saved frame pointer and return address. ARM64 loads and stores
// reach 4,095 words from the stack pointer.
const MAX_FRAME: usize = 8 * PAGE - 2 * WORD;
/// An app calls an entry on a stack of its own, which can be small.
const MAX_ENTRY_FRAME: usize = PAGE - 2 * WORD;
const FRAME_TOO_LARGE: &str = "direct generator stack frame exceeds 32752 bytes";
// SP points at outgoing stack arguments. Both ABIs have enough argument
// registers to leave room for the result pointer and three private words.
const MAX_PARAMS: usize = 16;
const HIDDEN: usize = 3;
const RESULT: usize = 15;
const _: () = assert!(MAX_PARAMS + HIDDEN <= ARGS.len() + RESULT);
// Projected arguments can use the outgoing words plus STATUS.
const _: () = assert!(MAX_PARAMS <= RESULT + 1);
const CONTEXT: usize = RESULT + 1;
const DEPTH: usize = CONTEXT + 1;
const STATUS: usize = DEPTH + 1;
const FIRST_LOCAL: usize = STATUS + 1;
const RUNTIME_STOP: usize = std::mem::offset_of!(Runtime<'static>, stop) / WORD;
const RUNTIME_FUEL: usize = std::mem::offset_of!(Runtime<'static>, fuel) / WORD;
// Transfers use two scratch words. Removing an element and replacing a
// field keep their operands across a transfer in separate outgoing slots.
const TRANSFER_DST: usize = 0;
const TRANSFER_SRC: usize = STATUS;
const REMOVE_LIST: usize = 1;
const REMOVE_INDEX: usize = 2;
const REPLACE_SLOT: usize = 3;
// Only calls cross function boundaries. On ARM64, BL has a signed
// 26-bit word displacement and conditional branches have 19 bits.
const MAX_FUNCTION: usize = 512 * 1024;
const MAX_CODE: usize = 128 * 1024 * 1024;
/// How many statements a text can stay in place for. This keeps compiling fast.
const MAX_LOOKAHEAD: usize = 32;
const UNSUPPORTED: &str = "program outside the direct generator's supported subset";
type Result<T> = std::result::Result<T, &'static str>;
type Site = (Rc<str>, Span, &'static str);

// Aggregates travel by address even if a particular type takes one word.
fn indirect(ty: &Ty) -> bool {
    matches!(ty, Ty::Named(_) | Ty::Variant(_))
}

enum Branch {
    Call,
    Always,
    Borrow,
    Zero,
    Nonzero,
    Nonzero64,
    Zero64,
    NoOverflow,
    Equal,
    NotEqual,
}

#[derive(Default)]
struct Code {
    bytes: Vec<u8>,
    references: Vec<(usize, Reference)>,
}

impl Code {
    fn patch(&mut self, at: usize) {
        self.patch_to(at, self.bytes.len());
    }

    fn argument(&mut self, index: usize) {
        if let Some(&reg) = ARGS.get(index) {
            self.copy(reg, A);
        } else {
            self.store(A, SP, index - ARGS.len());
        }
    }

    fn helper(&mut self, helper: Helper) {
        self.load(ARGS[0], SP, CONTEXT);
        self.host(helper);
    }

    fn put(&mut self, base: u8, slot: usize, kind: Kind, take: bool) {
        if kind == Kind::Word {
            self.store(A, base, slot);
            return;
        }
        self.argument(2);
        self.address(ARGS[1], base, slot);
        self.helper(if matches!(kind, Kind::List | Kind::Map) {
            Helper::MoveBuffer
        } else if take {
            Helper::MoveText
        } else {
            Helper::Assign
        });
    }

    /// Lets go of what a slot owns. An empty one needs no helper.
    fn clear(&mut self, base: u8, slot: usize, kind: Kind) {
        self.load(A, base, slot);
        let empty = self.branch(Branch::Zero64);
        self.constant(0);
        self.put(base, slot, kind, false);
        self.patch(empty);
    }

    // ARGS[1] points to the destination and ARGS[2] to the source.
    // Helpers can clobber both, so keep them in the idle outgoing area.
    fn transfer(&mut self, layout: &Layout, take: bool) {
        self.store(ARGS[1], SP, TRANSFER_DST);
        self.store(ARGS[2], SP, TRANSFER_SRC);
        for (i, &kind) in layout.words.iter().enumerate() {
            self.load(B, SP, TRANSFER_SRC);
            self.load(A, B, i);
            if take && kind != Kind::Word {
                self.copy(ARGS[2], A);
                self.constant(0);
                self.store(A, B, i);
                self.copy(A, ARGS[2]);
            }
            self.load(B, SP, TRANSFER_DST);
            self.put(B, i, kind, take);
        }
    }
}

/// Check every reachable function before mapping any executable memory. `world` has
/// what `main` needs, and arguments only if it takes them. An error means that
/// nothing of the program ran.
pub fn run<'a>(plan: &'a Plan, world: World<'a>) -> std::result::Result<Outcome, Refused> {
    let entry = plan.main();
    let memory = world.memory;
    let mut runtime = Runtime::new(Some(world), memory);
    let image = link::build(plan, &mut runtime)?;
    let mapping = memory::map(&image.bytes)
        .map_err(|error| Refused(format!("cannot run generated code: {error}")))?;
    let argument = match plan.takes_arguments() {
        true => runtime.arguments(),
        false => 0,
    };
    if argument == 0 && plan.takes_arguments() {
        let (message, span) = (PANIC_MEMORY, plan.origin());
        return Ok(Outcome {
            result: Err((entry.module.clone(), Trap::Panic { message, span })),
            leaked: false,
            #[cfg(test)]
            releases: runtime.releases,
        });
    }
    let mut result = 0;
    // SAFETY: all calls target complete procedures. Main takes the three hidden arguments
    // and at most one list, which it owns from then on. MAX_CALL_DEPTH allows 10,000 calls of
    // at most 32 KiB, so they use less than 320 MiB of the CLI worker's 512 MiB stack.
    let status = unsafe {
        mapping.call(
            image.start,
            &mut runtime,
            crate::ir::MAX_CALL_DEPTH as usize,
            &mut result,
            [argument, 0, 0, 0],
        )
    };
    let leaked = !runtime.all_released(memory);
    let result = if let Some(error) = runtime.error {
        Err((entry.module.clone(), Trap::Output(error)))
    } else if status != 0 {
        let (module, span, message) = runtime.trap(&image.traps, status);
        // A helper can report a more specific error than the allocation at this site.
        let message = runtime.message.unwrap_or(message);
        Err((module, Trap::Panic { message, span }))
    } else {
        u8::try_from(result as i32).map_err(|_| {
            (
                entry.module.clone(),
                Trap::Panic {
                    message: PANIC_STATUS,
                    span: plan.origin(),
                },
            )
        })
    };
    Ok(Outcome {
        result,
        leaked,
        #[cfg(test)]
        releases: runtime.releases,
    })
}

#[derive(PartialEq)]
enum Fuel {
    Unmetered,
    Entry,
    Shared,
}

impl Object {
    fn function(
        &mut self,
        f: &Function,
        layouts: &mut Layouts,
        fuel: Fuel,
        cancellable: bool,
    ) -> Result<usize> {
        if let Some(ty) = &f.ret {
            layouts.check(ty)?;
        }
        if f.param_modes.len() > MAX_PARAMS {
            return Err(UNSUPPORTED);
        }
        let mut locals = Vec::new();
        let mut owned = Vec::new();
        let mut temporaries = Vec::<usize>::new();
        let mut next = FIRST_LOCAL + usize::from(fuel == Fuel::Entry);
        let most = match fuel {
            Fuel::Unmetered => MAX_FRAME,
            _ => MAX_ENTRY_FRAME,
        };
        for (id, local) in f.locals.iter().enumerate() {
            let mode = f.param_modes.get(id);
            layouts.check(&local.ty)?;
            let layout = layouts.get(&local.ty);
            if local.reusable_from != usize::MAX {
                // Cleanup visits each physical word once, whatever path
                // through the function reached it. Its kind must never change.
                if let Some(previous) = temporaries.iter_mut().find(|prev| {
                    let old = &f.locals[**prev];
                    old.reusable_from <= id && layouts.get(&old.ty).words == layout.words
                }) {
                    locals.push(locals[*previous]);
                    *previous = id;
                    continue;
                }
                temporaries.push(id);
            }
            locals.push(next);
            if matches!(mode, Some(Mode::Read | Mode::Mut)) {
                next += 1;
            } else {
                for (i, &kind) in layout.words.iter().enumerate() {
                    if kind != Kind::Word {
                        owned.push((next + i, kind));
                    }
                }
                next += layout.words.len();
            }
            if next > most / WORD {
                return Err(FRAME_TOO_LARGE);
            }
        }

        let start = self.code.bytes.len();
        let frame = (next * WORD).next_multiple_of(ALIGNMENT);
        // Touch every page of the new frame in order, so that no step skips a guard page.
        self.code.enter();
        for _ in 0..frame / PAGE {
            self.code.grow_page();
        }
        self.code.grow((frame % PAGE) as u32);
        self.code.store(ARGS[0], SP, CONTEXT);
        self.code.store(ARGS[1], SP, DEPTH);
        // Rust helpers preserve this register. Generated callees share it, so
        // only the entry saves the host's register and reads the initial budget.
        if fuel == Fuel::Entry {
            self.code.store(FUEL, SP, FIRST_LOCAL);
            self.code.load(FUEL, ARGS[0], RUNTIME_FUEL);
        }
        if f.ret.is_some() {
            self.code.store(ARGS[2], SP, RESULT);
        }
        for (i, &slot) in locals.iter().take(f.param_modes.len()).enumerate() {
            let arg = i + HIDDEN;
            if let Some(&reg) = ARGS.get(arg) {
                self.code.store(reg, SP, slot);
            } else {
                // Saved FP and return address precede the incoming stack words.
                self.code.load(A, FP, 2 + arg - ARGS.len());
                self.code.store(A, SP, slot);
            }
        }
        // Save every incoming register before calling helpers. Each text
        // argument owns a reference even when two refer to the same buffer.
        // A whole aggregate travels as a pointer to the caller's slot.
        // Consume or duplicate its fields before any user code runs.
        for (i, &mode) in f.param_modes.iter().enumerate() {
            if mode != Mode::Value {
                continue;
            }
            let slot = locals[i];
            let ty = &f.locals[i].ty;
            match ty {
                _ if indirect(ty) => {
                    let layout = layouts.get(ty);
                    self.code.load(ARGS[2], SP, slot);
                    self.code.constant(0);
                    for (j, &kind) in layout.words.iter().enumerate() {
                        if kind != Kind::Word {
                            self.code.store(A, SP, slot + j);
                        }
                    }
                    self.code.address(ARGS[1], SP, slot);
                    self.code.transfer(layout, ty.move_only());
                }
                Ty::String => {
                    self.code.load(ARGS[1], SP, slot);
                    self.code.helper(Helper::Retain);
                }
                _ => {}
            }
        }
        let first = locals.get(f.param_modes.len()).copied().unwrap_or(next);
        self.code.constant(0);
        for &(slot, _) in &owned {
            if slot >= first {
                self.code.store(A, SP, slot);
            }
        }
        let mut body = Body {
            metered: fuel != Fuel::Unmetered,
            exhausted: Vec::new(),
            cancelled: cancellable.then(Vec::new),
            layouts,
            check_stack: self.check_stack,
            start,
            code: &mut self.code,
            calls: &mut self.calls,
            exits: Vec::new(),
            f,
            locals,
            in_place: None,
            unset: vec![false; f.locals.len()],
        };
        if f.stands_for_readers {
            // Only its place matters. The message comes from what stopped the reader.
            body.code.reference(Reference::Trap(f.origin, PANIC_MEMORY));
            body.code.argument(1);
            body.code.helper(Helper::Site);
        }
        body.check_stop();
        body.statements(&f.body, None)?;
        body.code.constant(0);
        for (branches, status) in [
            (body.exhausted, entry::OUT_OF_FUEL),
            (body.cancelled.unwrap_or_default(), entry::CANCELLED),
        ] {
            if !branches.is_empty() {
                body.exits.push(body.code.branch(Branch::Always));
                for at in branches {
                    body.code.patch(at);
                }
                body.code.constant(status);
            }
        }
        for at in body.exits {
            body.code.patch(at);
        }
        // A panic may skip any number of explicit IR drops. An empty
        // slot is always safe to release, even before initialization.
        self.code.store(A, SP, STATUS);
        for (slot, kind) in owned {
            self.code.clear(SP, slot, kind);
        }
        self.code.load(A, SP, STATUS);
        if fuel == Fuel::Entry {
            // Export pays for the returned list from the remaining budget.
            self.code.load(B, SP, CONTEXT);
            self.code.store(FUEL, B, RUNTIME_FUEL);
            self.code.load(FUEL, SP, FIRST_LOCAL);
        }
        self.code.leave();
        if self.code.bytes.len() - start > MAX_FUNCTION {
            return Err("direct generator function limit exceeded");
        }
        Ok(start)
    }
}

struct Loop {
    start: usize,
    breaks: Vec<usize>,
}

struct Body<'a, 'p> {
    metered: bool,
    exhausted: Vec<usize>,
    cancelled: Option<Vec<usize>>,
    layouts: &'a Layouts,
    check_stack: bool,
    start: usize,
    code: &'a mut Code,
    calls: &'a mut Vec<Call>,
    exits: Vec<usize>,
    f: &'p Function,
    locals: Vec<usize>,
    /// The place of a text that its next reader takes from there. The temporary stays empty.
    in_place: Option<(usize, &'p Place)>,
    /// Which temporaries stayed empty. Nothing else can read them.
    unset: Vec<bool>,
}

impl<'p> Body<'_, 'p> {
    fn require(&mut self, ok: Branch, span: Offset, message: &'static str) {
        let next = self.code.branch(ok);
        self.code
            .reference(Reference::Trap(span.at(self.f.origin), message));
        self.exits.push(self.code.branch(Branch::Always));
        self.code.patch(next);
    }

    fn borrowed(&self, id: usize) -> bool {
        matches!(self.f.param_modes.get(id), Some(Mode::Read | Mode::Mut))
    }

    fn pointer(&mut self, reg: u8, id: usize) {
        if self.borrowed(id) {
            self.code.load(reg, SP, self.locals[id]);
        } else {
            self.code.address(reg, SP, self.locals[id]);
        }
    }

    fn operand(&mut self, value: Operand) -> Result<()> {
        match value {
            Operand::Local(id) | Operand::Take(id) if self.unset[id] => return Err(UNSUPPORTED),
            Operand::Int(n) => self.code.constant(n as u32),
            Operand::Float(bits) => self.code.float_bits(bits),
            Operand::Bool(b) => self.code.constant(b.into()),
            Operand::Str(id) => self.code.reference(Reference::Literal(id)),
            Operand::Local(id) if self.layouts.get(&self.f.locals[id].ty).words.len() == 1 => {
                self.code.load(A, SP, self.locals[id]);
                if self.borrowed(id) {
                    self.code.load(A, A, 0);
                }
            }
            Operand::Take(id) if matches!(self.f.locals[id].ty, Ty::Array(_) | Ty::Map(_)) => {
                self.code.load(B, SP, self.locals[id]);
                self.code.constant(0);
                self.code.store(A, SP, self.locals[id]);
                self.code.copy(A, B);
            }
            _ => return Err(UNSUPPORTED),
        }
        Ok(())
    }

    fn buffer(&mut self, place: &Place) -> Result<&'p Ty> {
        let ty = self.address(place)?;
        self.code.load(ARGS[1], ARGS[1], 0);
        Ok(ty)
    }

    // Leave the selected address in ARGS[1]. Resolve it only when used,
    // since the right side of a store can change a list after indexing.
    fn address(&mut self, place: &Place) -> Result<&'p Ty> {
        if self.unset[place.root] {
            return Err(UNSUPPORTED);
        }
        self.pointer(ARGS[1], place.root);
        let mut ty = &self.f.locals[place.root].ty;
        for step in &place.path {
            ty = match (ty, *step) {
                (Ty::Named(def), Step::Field(i)) => {
                    let offset = self.layouts.get(ty).offsets[i];
                    self.code.address(ARGS[1], ARGS[1], offset);
                    &def.members.fields()[i].1
                }
                (_, Step::Payload(i)) => {
                    let offset = self.layouts.get(ty).offsets[i];
                    self.code.address(ARGS[1], ARGS[1], offset);
                    ty.case(i).1.expect("validated payload")
                }
                (_, Step::Index(index, span)) => {
                    self.code.load(ARGS[1], ARGS[1], 0);
                    self.operand(index)?;
                    self.code.argument(2);
                    self.code.helper(Helper::Element);
                    // A map subscript has already checked the key and saved its slot.
                    let item = match ty {
                        Ty::Array(item) => {
                            self.require(Branch::Nonzero64, span, PANIC_INDEX);
                            item.as_ref()
                        }
                        Ty::Map(types) => &types.value,
                        _ => unreachable!(),
                    };
                    self.code.argument(1);
                    item
                }
                _ => return Err(UNSUPPORTED),
            };
        }
        Ok(ty)
    }

    fn write(&mut self, op: Operand) -> Result<()> {
        let ty = self.f.operand_ty(op);
        let layout = self.layouts.get(&ty);
        if let Operand::Local(id) | Operand::Take(id) = op
            && indirect(&ty)
        {
            self.pointer(ARGS[2], id);
            self.code.transfer(layout, matches!(op, Operand::Take(_)));
        } else {
            self.operand(op)?;
            self.code.put(ARGS[1], 0, layout.words[0], false);
        }
        Ok(())
    }

    fn store(&mut self, dst: usize) {
        let kind = self.layouts.get(&self.f.locals[dst].ty).words[0];
        if self.borrowed(dst) {
            self.code.load(B, SP, self.locals[dst]);
            self.code.put(B, 0, kind, false);
        } else {
            self.code.put(SP, self.locals[dst], kind, false);
        }
    }

    fn assign(&mut self, dst: usize, value: &Rvalue) -> Result<()> {
        let ty = &self.f.locals[dst].ty;
        match value {
            Rvalue::Variant { tag, value, .. } => return self.variant(dst, *tag, *value),
            Rvalue::Use(op) if indirect(ty) => {
                self.pointer(ARGS[1], dst);
                return self.write(*op);
            }
            Rvalue::Use(op) => self.operand(*op)?,
            Rvalue::Field(place) => {
                self.address(place)?;
                if indirect(ty) {
                    self.code.copy(ARGS[2], ARGS[1]);
                    self.pointer(ARGS[1], dst);
                    self.code.transfer(self.layouts.get(ty), false);
                    return Ok(());
                }
                self.code.load(A, ARGS[1], 0);
            }
            Rvalue::EmptyArray(item, _) => {
                self.code
                    .reference(Reference::Layout(self.layouts.id(item)));
                self.code.argument(1);
                self.code.helper(Helper::Empty);
            }
            Rvalue::EmptyMap(types, _) => {
                self.code
                    .reference(Reference::Layout(self.layouts.id(&types.key)));
                self.code.argument(1);
                self.code
                    .reference(Reference::Layout(self.layouts.id(&types.value)));
                self.code.argument(2);
                self.code.helper(Helper::EmptyMap);
            }
            Rvalue::Map { place, op, span } => return self.map(dst, place, *op, *span),
            Rvalue::ReadInput { all, span } => {
                self.read_input(dst, *all, *span);
                return Ok(());
            }
            Rvalue::ReadFile(name, span) => return self.read_file(dst, *name, *span),
            Rvalue::RunProgram { name, args, .. } => return self.run_program(dst, *name, args),
            Rvalue::ProgramText { errors, span } => {
                self.program_text(dst, *errors, *span);
                return Ok(());
            }
            Rvalue::WriteFile {
                name,
                text,
                overwrite,
                ..
            } => return self.write_file(dst, *name, *text, *overwrite),
            Rvalue::Len(place) => {
                self.buffer(place)?;
                self.code.helper(Helper::Length);
            }
            Rvalue::CopyArray { place, span } => {
                self.buffer(place)?;
                self.code.helper(Helper::CopyList);
                self.require(Branch::Nonzero, *span, PANIC_MEMORY);
            }
            Rvalue::Remove { place, index, span } => {
                self.buffer(place)?;
                self.operand(*index)?;
                self.code.argument(2);
                self.code.store(ARGS[1], SP, REMOVE_LIST);
                self.code.store(ARGS[2], SP, REMOVE_INDEX);
                self.code.helper(Helper::Element);
                self.require(Branch::Nonzero64, *span, PANIC_INDEX);
                self.code.argument(2);
                self.pointer(ARGS[1], dst);
                self.code.transfer(self.layouts.get(ty), true);
                self.code.load(ARGS[1], SP, REMOVE_LIST);
                self.code.load(ARGS[2], SP, REMOVE_INDEX);
                self.code.helper(Helper::Erase);
                return Ok(());
            }
            Rvalue::Struct { fields, .. } => {
                for (i, &op) in fields.iter().enumerate() {
                    self.pointer(ARGS[1], dst);
                    self.code
                        .address(ARGS[1], ARGS[1], self.layouts.get(ty).offsets[i]);
                    self.write(op)?;
                }
                return Ok(());
            }
            Rvalue::Text(op, span) => return self.text(dst, op, *span),
            Rvalue::Call {
                callee: Callee::Fn(id),
                args,
                span,
                ..
            } => {
                return self.call(*id, args, *span, Some(dst));
            }
            Rvalue::ReadFloat(text, _) => {
                self.operand(*text)?;
                self.code.argument(1);
                self.pointer(ARGS[2], dst);
                self.code.helper(Helper::ReadFloat);
                return Ok(());
            }
            Rvalue::Float(op, value, span) => return self.float(dst, *op, *value, *span),
            Rvalue::Neg { operand, .. } if *ty == Ty::Float => {
                self.operand(*operand)?;
                self.code.copy(B, A);
                self.code.constant(0);
                self.code.float_binary(BinOp::Sub);
            }
            Rvalue::Neg { operand, span } => {
                self.operand(*operand)?;
                self.code.negate();
                self.require(Branch::NoOverflow, *span, PANIC_OVERFLOW);
            }
            Rvalue::Not(operand) => {
                self.operand(*operand)?;
                self.code.invert_bool();
            }
            Rvalue::Binary { op, lhs, rhs, span } if self.f.operand_ty(*lhs) == Ty::Float => {
                self.float_binary(*op, *lhs, *rhs, *span)?;
            }
            Rvalue::Binary { op, lhs, rhs, span } => {
                self.operand(*rhs)?;
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    self.require(Branch::Nonzero, *span, PANIC_DIVIDE_BY_ZERO);
                }
                self.code.copy(B, A);
                self.operand(*lhs)?;
                match op {
                    BinOp::Add => {
                        self.code.add();
                        self.require(Branch::NoOverflow, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Sub => {
                        self.code.subtract();
                        self.require(Branch::NoOverflow, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Mul => {
                        let fits = self.code.multiply();
                        self.require(fits, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Div => {
                        self.code.divide(false);
                        self.require(Branch::Equal, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Rem => self.code.divide(true),
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                        self.code.compare(*op)
                    }
                }
            }
            _ => return Err(UNSUPPORTED),
        }
        self.store(dst);
        Ok(())
    }

    fn map(&mut self, dst: usize, place: &Place, op: MapOp, span: Offset) -> Result<()> {
        let Ty::Map(types) = self.buffer(place)? else {
            unreachable!("validated map")
        };
        let (helper, arg) = match op {
            MapOp::Has(key) => (Helper::Has, key),
            MapOp::Index(key) => {
                self.pointer(ARGS[3], dst);
                (Helper::Index, key)
            }
            MapOp::Get(key) | MapOp::GetOr(key, _) => (Helper::Get, key),
            MapOp::Remove(key) => (Helper::Remove, key),
            MapOp::First => (Helper::Next, Operand::Int(-1)),
            MapOp::Next(slot) => (Helper::Next, slot),
            MapOp::Key(slot) => (Helper::Key, slot),
        };
        self.operand(arg)?;
        self.code.argument(2);
        self.code.helper(helper);
        match op {
            MapOp::Index(_) => self.require(Branch::Nonzero, span, PANIC_KEY),
            MapOp::Get(_) | MapOp::Remove(_) | MapOp::GetOr(..) => {
                let found = self.code.branch(Branch::Nonzero64);
                if let MapOp::GetOr(_, fallback) = op {
                    self.pointer(ARGS[1], dst);
                    self.write(fallback)?;
                } else {
                    self.variant(dst, 1, None)?;
                }
                let end = self.code.branch(Branch::Always);
                self.code.patch(found);
                self.code.argument(2);
                self.pointer(ARGS[1], dst);
                if !matches!(op, MapOp::GetOr(..)) {
                    // Some has tag zero and its payload immediately follows.
                    self.code.constant(0);
                    self.code.store(A, ARGS[1], 0);
                    self.code.address(ARGS[1], ARGS[1], 1);
                }
                self.code.transfer(
                    self.layouts.get(&types.value),
                    matches!(op, MapOp::Remove(_)),
                );
                self.code.patch(end);
            }
            _ => self.store(dst),
        }
        Ok(())
    }

    fn text(&mut self, dst: usize, op: &TextOp, span: Offset) -> Result<()> {
        let (helper, args): (_, &[_]) = match *op {
            TextOp::FromInt(n) => (Helper::FromInt, &[n]),
            TextOp::Encode(n) => (Helper::Encode, &[n]),
            TextOp::FromFloat(n) => (Helper::FromFloat, &[n]),
            TextOp::Fixed(n, digits) => (Helper::Fixed, &[n, digits]),
            TextOp::Len(s) => (Helper::Len, &[s]),
            TextOp::Equal(a, b, _) => (Helper::Equal, &[a, b]),
            TextOp::Less(a, b, _) => (Helper::Less, &[a, b]),
            TextOp::Concat(a, b) => (Helper::Concat, &[a, b]),
            TextOp::Slice(s, start, end) => (Helper::Slice, &[s, start, end]),
            TextOp::ByteAt(s, index) => (Helper::ByteAt, &[s, index]),
            TextOp::Join(ref place, sep) => {
                self.buffer(place)?;
                self.operand(sep)?;
                self.code.argument(2);
                (Helper::Join, &[])
            }
        };
        for (i, &arg) in args.iter().enumerate() {
            match (arg, self.in_place) {
                (Operand::Local(id), Some((text, place))) if i == 0 && id == text => {
                    self.in_place = None;
                    self.address(place)?;
                    self.code.load(A, ARGS[1], 0);
                }
                _ => self.operand(arg)?,
            }
            self.code.argument(i + 1);
        }
        if matches!(op, TextOp::ByteAt(..)) {
            self.pointer(ARGS[3], dst);
        }
        self.code.helper(helper);
        match op {
            TextOp::ByteAt(..) => {
                self.require(Branch::Nonzero, span, PANIC_INDEX);
                return Ok(());
            }
            TextOp::Equal(_, _, false) | TextOp::Less(_, _, false) => self.code.invert_bool(),
            TextOp::Equal(..) | TextOp::Less(..) | TextOp::Len(_) => {}
            _ => self.require(Branch::Nonzero, span, PANIC_MEMORY),
        }
        self.store(dst);
        Ok(())
    }

    fn call(
        &mut self,
        id: usize,
        args: &[Argument],
        span: Offset,
        result: Option<usize>,
    ) -> Result<()> {
        if args.len() > MAX_PARAMS {
            return Err(UNSUPPORTED);
        }
        // Element lookup calls a helper. Save projected addresses before
        // filling registers or moving any owner. Stack arguments go to
        // lower slots than their saved addresses, so load in order.
        let saved = |i| if i == RESULT { STATUS } else { i };
        for (i, arg) in args.iter().enumerate() {
            if let Argument::Borrow { place, .. } = arg
                && !place.path.is_empty()
            {
                self.address(place)?;
                self.code.store(ARGS[1], SP, saved(i));
            }
        }
        // The current frame counts towards the limit. No global counter
        // needs restoring on early returns or panics.
        self.code.constant(u32::MAX);
        self.code.copy(B, A);
        self.code.load(A, SP, DEPTH);
        self.code.add();
        self.require(Branch::Nonzero, span, PANIC_CALL_DEPTH);
        let mut check = None;
        if self.check_stack {
            self.code.argument(2);
            check = Some((self.code.bytes.len(), stack::loans(args)));
            self.code.constant(0);
            self.code.argument(1);
            self.code.helper(Helper::Enter);
            self.require(Branch::Nonzero, span, PANIC_STACK);
        }
        self.code.argument(1);
        for (i, arg) in args.iter().enumerate() {
            match arg {
                Argument::Value(Operand::Local(id) | Operand::Take(id))
                    if indirect(&self.f.locals[*id].ty) =>
                {
                    self.pointer(A, *id)
                }
                Argument::Value(op) => self.operand(*op)?,
                Argument::Borrow { place, .. } if place.path.is_empty() => {
                    self.pointer(A, place.root)
                }
                Argument::Borrow { .. } => self.code.load(A, SP, saved(i)),
            }
            self.code.argument(i + HIDDEN);
        }
        if let Some(dst) = result {
            self.pointer(ARGS[2], dst);
        } else {
            self.code.address(ARGS[2], SP, STATUS);
        }
        self.code.load(ARGS[0], SP, CONTEXT);
        self.calls.push(Call {
            at: self.code.branch(Branch::Call),
            target: self.f.callees[id].clone(),
            check,
        });
        self.exits.push(self.code.branch(Branch::Nonzero));
        Ok(())
    }

    fn drop_local(&mut self, id: usize) {
        let layout = self.layouts.get(&self.f.locals[id].ty);
        for (i, &kind) in layout.words.iter().enumerate() {
            if kind != Kind::Word {
                self.code.clear(SP, self.locals[id] + i, kind);
            }
        }
    }

    // At the start of a temporary's lifetime, its previous occupant
    // must already have released or transferred every owned word.
    #[cfg(debug_assertions)]
    fn check_empty(&mut self, id: usize) {
        let local = &self.f.locals[id];
        if local.reusable_from == usize::MAX {
            return;
        }
        for (i, &kind) in self.layouts.get(&local.ty).words.iter().enumerate() {
            if kind != Kind::Word {
                self.code.load(ARGS[0], SP, self.locals[id] + i);
                self.code.host(Helper::CheckEmpty);
            }
        }
    }

    // After the arguments have owners, and at every loop head. A relaxed
    // byte load suffices: the flag carries no other data into this call.
    fn check_stop(&mut self) {
        if let Some(branches) = &mut self.cancelled {
            self.code.load(A, SP, CONTEXT);
            self.code.load(A, A, RUNTIME_STOP);
            branches.push(self.code.branch_if_stopped());
        }
    }

    // Each debit precedes its operation, even if the operation itself would panic.
    fn charge(&mut self) {
        if self.metered {
            self.exhausted.push(self.code.charge());
        }
    }

    /// Whether the text in this temporary can stay where it is, which saves counting one more
    /// reference. Until its only reader, nothing may change the text or panic at another place.
    /// Until the temporary is dropped, nothing may let go of the text, because the memory it
    /// takes counts towards the limit.
    fn stays_in_place(&self, id: usize, place: &Place, after: &[Stmt]) -> bool {
        let local = &self.f.locals[id];
        if local.ty != Ty::String || local.reusable_from == usize::MAX {
            return false;
        }
        let indexed = place.path.iter().any(|s| matches!(s, Step::Index(..)));
        let mut read = false;
        for stmt in after.iter().take(MAX_LOOKAHEAD) {
            match stmt {
                Stmt::Drop(dropped) if read && *dropped == id => return true,
                Stmt::Drop(dropped) if read && *dropped != place.root => {}
                Stmt::Assign { dst, value } if *dst != place.root => match value {
                    Rvalue::Text(
                        TextOp::Len(text)
                        | TextOp::ByteAt(text, _)
                        | TextOp::Slice(text, ..)
                        | TextOp::Equal(text, ..)
                        | TextOp::Less(text, ..),
                        _,
                    ) if *text == Operand::Local(id) => read = true,
                    Rvalue::Field(_) | Rvalue::Binary { .. } | Rvalue::Neg { .. }
                        if read
                            || !indexed && matches!(self.f.locals[*dst].ty, Ty::Int | Ty::Bool) => {
                    }
                    Rvalue::Text(..) | Rvalue::Not(_) | Rvalue::Len(_) if read => {}
                    _ => return false,
                },
                _ => return false,
            }
        }
        false
    }

    fn statements(&mut self, body: &'p [Stmt], mut enclosing: Option<&mut Loop>) -> Result<()> {
        for (at, stmt) in body.iter().enumerate() {
            if self.metered && !entry::supported(stmt) {
                return Err(UNSUPPORTED);
            }
            self.charge();
            if self.code.bytes.len() - self.start > MAX_FUNCTION {
                return Err("direct generator function limit exceeded");
            }
            #[cfg(debug_assertions)]
            match stmt {
                Stmt::Assign { dst, .. } | Stmt::Replace { dst, .. } => self.check_empty(*dst),
                Stmt::Unpack { payloads, .. } => {
                    for &dst in payloads.iter().flatten() {
                        self.check_empty(dst);
                    }
                }
                _ => {}
            }
            match stmt {
                Stmt::Assign {
                    dst,
                    value: Rvalue::Field(place),
                } if self.stays_in_place(*dst, place, &body[at + 1..]) => {
                    self.in_place = Some((*dst, place));
                    self.unset[*dst] = true;
                }
                Stmt::Drop(id) if self.unset[*id] => {}
                Stmt::Assign { dst, value } => self.assign(*dst, value)?,
                Stmt::Match { source, mode, arms } => {
                    self.match_cases(source, *mode, arms, enclosing.as_deref_mut())?;
                }
                Stmt::Unpack {
                    value,
                    tag,
                    payloads,
                } => self.unpack(*value, *tag, *payloads)?,
                Stmt::CheckBorrow(place) => {
                    self.address(place)?;
                }
                Stmt::Swap { place, a, b, span } => {
                    self.buffer(place)?;
                    self.operand(*a)?;
                    self.code.argument(2);
                    self.operand(*b)?;
                    self.code.argument(3);
                    self.code.helper(Helper::Swap);
                    self.require(Branch::Nonzero, *span, PANIC_INDEX);
                }
                Stmt::Push { place, value, span }
                | Stmt::Insert {
                    place, value, span, ..
                } => {
                    self.buffer(place)?;
                    if let Stmt::Insert { key, .. } = stmt {
                        self.operand(*key)?;
                        self.code.argument(2);
                        self.code.helper(Helper::Insert);
                    } else {
                        self.code.helper(Helper::Push);
                    }
                    self.require(Branch::Nonzero64, *span, PANIC_MEMORY);
                    self.code.argument(1);
                    self.write(*value)?;
                }
                Stmt::SetField { place, value } => {
                    self.address(place)?;
                    self.write(*value)?;
                }
                Stmt::Replace { dst, place, next } => {
                    // Materialize the replacement before changing the old
                    // slot. The two values can share text, or be identical.
                    self.address(place)?;
                    self.code.store(ARGS[1], SP, REPLACE_SLOT);
                    self.pointer(ARGS[1], *dst);
                    self.write(*next)?;
                    self.code.load(ARGS[1], SP, REPLACE_SLOT);
                    let width = self.layouts.get(&self.f.locals[*dst].ty).words.len();
                    for i in 0..width {
                        let slot = self.locals[*dst] + i;
                        self.code.load(A, SP, slot);
                        self.code.load(B, ARGS[1], i);
                        self.code.store(A, ARGS[1], i);
                        self.code.store(B, SP, slot);
                    }
                }
                Stmt::Drop(id) => self.drop_local(*id),
                // Discarded scalar results may use the status slot. Its
                // value is written only once this procedure is exiting.
                Stmt::Call {
                    callee: Callee::Fn(id),
                    args,
                    span,
                } => self.call(*id, args, *span, None)?,
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    self.operand(*cond)?;
                    // Loop conditions lower to an empty then arm and a break.
                    if then_body.is_empty() {
                        let skip = self.code.branch(Branch::Nonzero);
                        self.statements(else_body, enclosing.as_deref_mut())?;
                        self.code.patch(skip);
                        continue;
                    }
                    let skip = self.code.branch(Branch::Zero);
                    self.statements(then_body, enclosing.as_deref_mut())?;
                    let end = (!else_body.is_empty()).then(|| self.code.branch(Branch::Always));
                    self.code.patch(skip);
                    if let Some(end) = end {
                        self.statements(else_body, enclosing.as_deref_mut())?;
                        self.code.patch(end);
                    }
                }
                Stmt::Loop(body) => {
                    self.code.align_loop();
                    let mut current = Loop {
                        start: self.code.bytes.len(),
                        breaks: Vec::new(),
                    };
                    // Both a fallthrough and a continue target this check.
                    self.check_stop();
                    self.charge();
                    self.statements(body, Some(&mut current))?;
                    let back = self.code.branch(Branch::Always);
                    self.code.patch_to(back, current.start);
                    for at in current.breaks {
                        self.code.patch(at);
                    }
                }
                Stmt::Break => {
                    let current = enclosing.as_deref_mut().expect("break inside loop");
                    current.breaks.push(self.code.branch(Branch::Always));
                }
                Stmt::Continue => {
                    let current = enclosing.as_ref().expect("continue inside loop");
                    let back = self.code.branch(Branch::Always);
                    self.code.patch_to(back, current.start);
                }
                Stmt::Return(value) => {
                    if let Some(value) = value {
                        self.code.load(ARGS[1], SP, RESULT);
                        self.write(*value)?;
                    }
                    self.code.constant(0);
                    self.exits.push(self.code.branch(Branch::Always));
                }
                Stmt::Print { values, error } if !values.is_empty() => {
                    for (i, &op) in values.iter().enumerate() {
                        let kind = match self.f.operand_ty(op) {
                            Ty::Int => runtime::INT,
                            Ty::Float => runtime::FLOAT,
                            Ty::String => runtime::TEXT,
                            Ty::Bool => runtime::BOOL,
                            _ => return Err(UNSUPPORTED),
                        };
                        self.code.constant((i + 1 == values.len()).into());
                        self.code.argument(3);
                        let error = if *error { runtime::ERROR } else { 0 };
                        self.code.constant(kind | error);
                        self.code.argument(2);
                        self.operand(op)?;
                        self.code.argument(1);
                        self.code.helper(Helper::Print);
                        self.exits.push(self.code.branch(Branch::Nonzero));
                    }
                }
                _ => return Err(UNSUPPORTED),
            }
        }
        Ok(())
    }
}

#[test]
fn replacement_and_both_exits_release_each_buffer_at_its_last_owner() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("sugu-releases-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("edit.sg"),
        include_str!("../../tests/direct/edit.sg"),
    )
    .unwrap();
    let main = include_str!("../../tests/direct/main.sg");
    for (flag, printed) in [("false", 2), ("true", 1)] {
        fs::write(root.join("main.sg"), main.replace("false", flag)).unwrap();
        let program = crate::package::plan(&root, false).unwrap();
        let world = World {
            arguments: &[],
            input: &mut crate::interp::Input::new(std::io::empty()),
            files: None,
            writer: None,
            programs: None,
            out: &mut std::io::sink(),
            err: &mut std::io::sink(),
            memory: crate::interp::DEFAULT_HEAP_LIMIT,
        };
        let outcome = run(&program, world).unwrap();
        // The old label dies before printing. The temporary dies after
        // the first line. Only the normal return prints a second line.
        assert_eq!(
            outcome.releases,
            [("0".into(), 0), ("36".into(), 1), ("37".into(), printed)]
        );
    }
    fs::remove_dir_all(root).unwrap();
}
