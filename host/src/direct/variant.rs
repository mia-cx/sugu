//! A tag selects one contiguous payload. All other words stay empty so
//! switching cases, including in a loop, releases the previous owners.
use super::{A, ARGS, B, BinOp, Body, Branch, Loop, Operand, Place, Result, Ty, UNSUPPORTED};
use sugu::ir::{MatchArm, MatchMode};

impl<'p> Body<'_, 'p> {
    pub(super) fn variant(&mut self, dst: usize, tag: usize, value: Option<Operand>) -> Result<()> {
        let ty = &self.f.locals[dst].ty;
        let layout = self.layouts.get(ty);
        let start = layout.offsets[tag];
        let width = ty
            .case(tag)
            .1
            .map_or(0, |ty| self.layouts.get(ty).words.len());
        self.pointer(B, dst);
        self.code.constant(tag as u32);
        self.code.store(A, B, 0);
        for (i, &kind) in layout.words.iter().enumerate().skip(1) {
            if !(start..start + width).contains(&i) {
                self.pointer(B, dst);
                self.code.constant(0);
                self.code.put(B, i, kind, false);
            }
        }
        if let Some(value) = value {
            self.pointer(ARGS[1], dst);
            self.code.address(ARGS[1], ARGS[1], start);
            self.write(value)?;
        }
        Ok(())
    }

    // ARGS[1] still points at the selected value. A borrowed binding
    // instead uses Step::Payload whenever the arm reads it.
    fn bind(&mut self, ty: &Ty, tag: usize, dst: usize, take: bool) {
        let offset = self.layouts.get(ty).offsets[tag];
        self.code.address(ARGS[2], ARGS[1], offset);
        self.pointer(ARGS[1], dst);
        self.code
            .transfer(self.layouts.get(&self.f.locals[dst].ty), take);
    }

    pub(super) fn match_cases(
        &mut self,
        source: &Place,
        mode: MatchMode,
        arms: &'p [MatchArm],
        mut enclosing: Option<&mut Loop>,
    ) -> Result<()> {
        // Even a single arm must evaluate subscripts and check bounds.
        let ty = self.address(source)?;
        let mut ends = Vec::new();
        for (i, arm) in arms.iter().enumerate() {
            let last = i + 1 == arms.len();
            let skip = (!last).then(|| {
                self.code
                    .constant(arm.tag.expect("only the last arm can be else") as u32);
                self.code.copy(B, A);
                self.code.load(A, ARGS[1], 0);
                self.code.compare(BinOp::Eq);
                self.code.branch(Branch::Zero)
            });
            if let Some(dst) = arm.binding {
                self.bind(ty, arm.tag.unwrap(), dst, mode == MatchMode::Take);
            } else if mode == MatchMode::Take {
                self.drop_local(source.root);
            }
            self.statements(&arm.body, enclosing.as_deref_mut())?;
            if let Some(skip) = skip {
                ends.push(self.code.branch(Branch::Always));
                self.code.patch(skip);
            }
        }
        for end in ends {
            self.code.patch(end);
        }
        Ok(())
    }

    // Lowering emits the early return for try separately. Give it a
    // boolean success flag and initialize only the selected binding.
    pub(super) fn unpack(
        &mut self,
        value: Operand,
        tag: usize,
        [ok, error]: [Option<usize>; 2],
    ) -> Result<()> {
        let (Operand::Local(id) | Operand::Take(id)) = value else {
            return Err(UNSUPPORTED);
        };
        let take = matches!(value, Operand::Take(_));
        let ty = &self.f.locals[id].ty;
        self.pointer(ARGS[1], id);
        self.code.load(A, ARGS[1], 0);
        self.code.invert_bool();
        self.store(tag);
        let failure = self.code.branch(Branch::Zero);
        if let Some(dst) = ok {
            self.bind(ty, 0, dst, take);
        }
        let end = self.code.branch(Branch::Always);
        self.code.patch(failure);
        if let Some(dst) = error {
            self.bind(ty, 1, dst, take);
        }
        self.code.patch(end);
        Ok(())
    }
}
