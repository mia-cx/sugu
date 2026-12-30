//! System V AMD64. RAX holds the current result, R10 the other operand.
use super::{BinOp, Branch, Code};

pub(super) const A: u8 = 0;
pub(super) const B: u8 = 10;
pub(super) const SP: u8 = 4;
pub(super) const FP: u8 = 5;
pub(super) const ARGS: &[u8] = &[7, 6, 2, 1, 8, 9];

impl Code {
    pub fn enter(&mut self, frame: u32) {
        self.0.extend([0x55, 0x48, 0x89, 0xe5]); // push rbp, mov rbp,rsp
        self.0.extend([0x48, 0x81, 0xec]);
        self.0.extend(frame.to_le_bytes());
    }

    pub fn leave(&mut self) {
        self.0.extend([0xc9, 0xc3]); // leave, ret
    }

    pub fn constant(&mut self, value: u32) {
        self.0.push(0xb8);
        self.0.extend(value.to_le_bytes());
    }

    fn op(&mut self, opcode: u8, reg: u8, base: u8, mode: u8) {
        let rex = 0x48 | (reg >> 3) << 2 | (base >> 3);
        self.0
            .extend([rex, opcode, mode | (reg & 7) << 3 | (base & 7)]);
    }

    pub fn copy(&mut self, dst: u8, src: u8) {
        self.op(0x89, src, dst, 0xc0);
    }

    // Always use a 32-bit displacement. RSP also needs a SIB byte.
    fn memory(&mut self, opcode: u8, reg: u8, base: u8, slot: usize) {
        self.op(opcode, reg, base, 0x80);
        if base == SP {
            self.0.push(0x24);
        }
        self.0.extend((slot as u32 * 8).to_le_bytes());
    }

    pub fn load(&mut self, dst: u8, base: u8, slot: usize) {
        self.memory(0x8b, dst, base, slot);
    }

    pub fn store(&mut self, src: u8, base: u8, slot: usize) {
        self.memory(0x89, src, base, slot);
    }

    pub fn address(&mut self, dst: u8, base: u8, slot: usize) {
        self.memory(0x8d, dst, base, slot);
    }

    pub fn add(&mut self) {
        self.0.extend([0x44, 0x01, 0xd0]); // add eax,r10d
    }

    pub fn subtract(&mut self) {
        self.0.extend([0x44, 0x29, 0xd0]); // sub eax,r10d
    }

    pub fn negate(&mut self) {
        self.0.extend([0xf7, 0xd8]); // neg eax
    }

    pub fn invert_bool(&mut self) {
        self.0.extend([0x83, 0xf0, 0x01]); // xor eax,1
    }

    pub fn multiply(&mut self) -> Branch {
        self.0.extend([0x41, 0x0f, 0xaf, 0xc2]); // imul eax,r10d
        Branch::NoOverflow
    }

    pub fn divide(&mut self, remainder: bool) {
        // Widen first so MIN / -1 produces 2147483648 instead of a CPU trap.
        self.0.extend([0x48, 0x98]); // cdqe
        self.0.extend([0x4d, 0x63, 0xd2]); // movsxd r10,r10d
        self.0.extend([0x48, 0x99]); // cqo
        self.0.extend([0x49, 0xf7, 0xfa]); // idiv r10
        if remainder {
            self.0.extend([0x89, 0xd0]); // mov eax,edx
        } else {
            self.0.extend([0x4c, 0x63, 0xd0]); // movsxd r10,eax
            self.0.extend([0x4c, 0x39, 0xd0]); // cmp rax,r10
        }
    }

    pub fn compare(&mut self, op: BinOp) {
        let set = match op {
            BinOp::Eq => 0x94,
            BinOp::Ne => 0x95,
            BinOp::Lt => 0x9c,
            BinOp::Ge => 0x9d,
            BinOp::Le => 0x9e,
            BinOp::Gt => 0x9f,
            _ => unreachable!(),
        };
        self.0
            .extend([0x44, 0x39, 0xd0, 0x0f, set, 0xc0, 0x0f, 0xb6, 0xc0]); // cmp eax,r10d; setcc al; movzx eax,al
    }

    pub fn branch(&mut self, when: Branch) -> usize {
        match when {
            Branch::Call => self.0.push(0xe8),
            Branch::Always => self.0.push(0xe9),
            Branch::NoOverflow => self.0.extend([0x0f, 0x81]),
            Branch::Equal => self.0.extend([0x0f, 0x84]),
            Branch::Zero => self.0.extend([0x85, 0xc0, 0x0f, 0x84]),
            Branch::Nonzero => self.0.extend([0x85, 0xc0, 0x0f, 0x85]),
            Branch::Address => self.0.extend([0x48, 0x85, 0xc0, 0x0f, 0x85]), // test rax,rax; jnz
        }
        let at = self.0.len();
        self.0.extend([0; 4]);
        at
    }

    pub fn patch_to(&mut self, at: usize, target: usize) {
        let distance = target as i32 - at as i32 - 4;
        self.0[at..at + 4].copy_from_slice(&distance.to_le_bytes());
    }

    pub fn host(&mut self, address: usize) {
        self.0.extend([0x49, 0xbb]); // movabs r11, address
        self.0.extend(address.to_le_bytes());
        self.0.extend([0x41, 0xff, 0xd3]); // call r11
    }
}
