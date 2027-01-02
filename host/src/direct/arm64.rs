//! Apple silicon. All arguments occupy one 64-bit word, including stack arguments.
use super::{BinOp, Branch, Code};

const BL: u32 = 0x94000000;

pub(super) const A: u8 = 0;
pub(super) const B: u8 = 9;
pub(super) const FUEL: u8 = 19;
/// As an instruction lands. Nobody has measured more on Apple silicon yet.
pub(super) const LOOP_ALIGNMENT: usize = 4;
pub(super) const SP: u8 = 31;
pub(super) const FP: u8 = 29;
pub(super) const ARGS: &[u8] = &[0, 1, 2, 3, 4, 5, 6, 7];

impl Code {
    fn emit(&mut self, word: u32) {
        self.bytes.extend(word.to_le_bytes());
    }

    pub fn enter(&mut self) {
        self.emit(0xa9bf7bfd); // stp fp,lr,[sp,#-16]!
        self.emit(0x910003fd); // mov fp,sp
    }

    pub fn grow_page(&mut self) {
        self.emit(0xd14007ff); // sub sp,sp,#1,lsl #12
        self.emit(0xf90003ff); // str xzr,[sp]
    }

    /// Less than a page.
    pub fn grow(&mut self, bytes: u32) {
        self.emit(0xd10003ff | bytes << 10); // sub sp,sp,#bytes
    }

    pub fn leave(&mut self) {
        self.emit(0x910003bf); // mov sp,fp
        self.emit(0xa8c17bfd); // ldp fp,lr,[sp],#16
        self.emit(0xd65f03c0); // ret
    }

    pub fn constant(&mut self, value: u32) {
        self.emit(0x52800000 | (value & 0xffff) << 5); // movz w0
        self.emit(0x72a00000 | (value >> 16) << 5); // movk w0,lsl #16
    }

    pub fn float_bits(&mut self, bits: u64) {
        self.constant(bits as u32);
        self.emit(0xf2c00000 | ((bits >> 32) as u32 & 0xffff) << 5); // movk x0,lsl #32
        self.emit(0xf2e00000 | ((bits >> 48) as u32) << 5); // movk x0,lsl #48
    }

    pub fn discard_sign(&mut self) {
        self.emit(0xd37ff800); // lsl x0,x0,#1
    }

    pub fn int_to_float(&mut self) {
        self.emit(0x1e620000); // scvtf d0,w0
        self.emit(0x9e660000); // fmov x0,d0
    }

    pub fn sqrt(&mut self) {
        self.emit(0x9e670000); // fmov d0,x0
        self.emit(0x1e61c000); // fsqrt d0,d0
        self.emit(0x9e660000); // fmov x0,d0
    }

    pub fn float_binary(&mut self, op: BinOp) {
        self.emit(0x9e670000); // fmov d0,x0
        self.emit(0x9e670121); // fmov d1,x9
        let instruction = match op {
            BinOp::Add => 0x1e612800,
            BinOp::Sub => 0x1e613800,
            BinOp::Mul => 0x1e610800,
            BinOp::Div => 0x1e611800,
            _ => {
                self.emit(0x1e612000); // fcmp d0,d1
                // For finite inputs these flags also give signed integer order.
                self.set_bool(op);
                return;
            }
        };
        self.emit(instruction);
        self.emit(0x9e660000); // fmov x0,d0
    }

    pub fn finite(&mut self) {
        self.emit(0xd374f809); // ubfx x9,x0,#52,#11
        self.emit(0xf11ffd3f); // cmp x9,#2047
    }

    pub fn copy(&mut self, dst: u8, src: u8) {
        self.emit(0xaa0003e0 | (src as u32) << 16 | dst as u32);
    }

    pub fn load(&mut self, dst: u8, base: u8, slot: usize) {
        self.emit(0xf9400000 | (slot as u32) << 10 | (base as u32) << 5 | dst as u32);
    }

    pub fn store(&mut self, src: u8, base: u8, slot: usize) {
        self.emit(0xf9000000 | (slot as u32) << 10 | (base as u32) << 5 | src as u32);
    }

    pub fn address(&mut self, dst: u8, base: u8, slot: usize) {
        let bytes = slot as u32 * 8;
        let mut base = base as u32;
        if bytes >> 12 != 0 {
            self.emit(0x91400000 | (bytes >> 12) << 10 | base << 5 | dst as u32); // add dst,base,#n,lsl #12
            base = dst as u32;
        }
        self.emit(0x91000000 | (bytes & 0xfff) << 10 | base << 5 | dst as u32);
    }

    pub fn add(&mut self) {
        self.emit(0x2b090000); // adds w0,w0,w9
    }

    pub fn align_loop(&mut self) {}

    pub fn branch_if_stopped(&mut self) -> usize {
        self.emit(0x39400000); // ldrb w0,[x0]
        self.branch(Branch::Nonzero)
    }

    pub fn charge(&mut self) -> usize {
        self.emit(0xf1000673); // subs x19,x19,#1
        self.branch(Branch::Borrow)
    }

    pub fn subtract(&mut self) {
        self.emit(0x6b090000); // subs w0,w0,w9
    }

    pub fn negate(&mut self) {
        self.emit(0x6b0003e0); // negs w0,w0
    }

    pub fn invert_bool(&mut self) {
        self.emit(0x52000000); // eor w0,w0,#1
    }

    pub fn multiply(&mut self) -> Branch {
        self.emit(0x9b297c00); // smull x0,w0,w9
        self.emit(0xeb20c01f); // cmp x0,w0,sxtw
        Branch::Equal
    }

    pub fn divide(&mut self, remainder: bool) {
        self.emit(0x93407c00); // sxtw x0,w0
        self.emit(0x93407d29); // sxtw x9,w9
        self.emit(0x9ac90c0a); // sdiv x10,x0,x9
        if remainder {
            self.emit(0x1b098140); // msub w0,w10,w9,w0
        } else {
            self.emit(0xaa0a03e0); // mov x0,x10
            self.emit(0xeb20c01f); // cmp x0,w0,sxtw
        }
    }

    pub fn compare(&mut self, op: BinOp) {
        self.emit(0x6b09001f); // cmp w0,w9
        self.set_bool(op);
    }

    fn set_bool(&mut self, op: BinOp) {
        let cond = match op {
            BinOp::Eq => 0,
            BinOp::Ne => 1,
            BinOp::Ge => 10,
            BinOp::Lt => 11,
            BinOp::Gt => 12,
            BinOp::Le => 13,
            _ => unreachable!(),
        };
        self.emit(0x1a9f07e0 | (cond ^ 1) << 12); // cset w0,cond
    }

    pub fn branch(&mut self, when: Branch) -> usize {
        let at = self.bytes.len();
        self.emit(match when {
            Branch::Call => BL,
            Branch::Always => 0x5400000e,     // b.al
            Branch::Borrow => 0x54000003,     // b.lo
            Branch::NoOverflow => 0x54000007, // b.vc
            Branch::Equal => 0x54000000,      // b.eq
            Branch::NotEqual => 0x54000001,   // b.ne
            Branch::Zero => 0x34000000,       // cbz w0
            Branch::Nonzero => 0x35000000,    // cbnz w0
            Branch::Nonzero64 => 0xb5000000,  // cbnz x0
            Branch::Zero64 => 0xb4000000,     // cbz x0
        });
        at
    }

    pub fn patch_to(&mut self, at: usize, target: usize) {
        let words = ((target as i32 - at as i32) / 4) as u32;
        let instruction = &mut self.bytes[at..at + 4];
        let word = u32::from_le_bytes(instruction.try_into().unwrap());
        // BL has a signed 26-bit displacement, the other forms use 19 bits.
        let offset = if word == BL {
            words & 0x03ffffff
        } else {
            (words & 0x7ffff) << 5
        };
        instruction.copy_from_slice(&(word | offset).to_le_bytes());
    }

    pub fn call_host(&mut self, address: usize) {
        for shift in 0..4 {
            let half = ((address >> (shift * 16)) & 0xffff) as u32;
            let opcode = if shift == 0 { 0xd2800000 } else { 0xf2800000 };
            self.emit(opcode | shift << 21 | half << 5 | 16); // movz/movk x16
        }
        self.emit(0xd63f0200); // blr x16
    }
}
