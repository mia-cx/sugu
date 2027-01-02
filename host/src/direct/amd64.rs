//! System V AMD64. RAX holds the current result, R10 the other operand.
use super::{BinOp, Branch, Code};

pub(super) const A: u8 = 0;
pub(super) const B: u8 = 10;
pub(super) const FUEL: u8 = 15;
/// Of every loop, in the finished image. Modules start at a multiple of it too.
pub(super) const LOOP_ALIGNMENT: usize = 32;
pub(super) const SP: u8 = 4;
pub(super) const FP: u8 = 5;
pub(super) const ARGS: &[u8] = &[7, 6, 2, 1, 8, 9];

impl Code {
    pub fn enter(&mut self) {
        self.bytes.extend([0x55, 0x48, 0x89, 0xe5]); // push rbp, mov rbp,rsp
    }

    pub fn grow_page(&mut self) {
        self.grow(super::PAGE as u32);
        self.bytes.extend([0x48, 0x83, 0x0c, 0x24, 0]); // or qword [rsp],0
    }

    pub fn grow(&mut self, bytes: u32) {
        self.bytes.extend([0x48, 0x81, 0xec]); // sub rsp,bytes
        self.bytes.extend(bytes.to_le_bytes());
    }

    pub fn leave(&mut self) {
        self.bytes.extend([0xc9, 0xc3]); // leave, ret
    }

    pub fn constant(&mut self, value: u32) {
        self.bytes.push(0xb8);
        self.bytes.extend(value.to_le_bytes());
    }

    pub fn float_bits(&mut self, bits: u64) {
        self.bytes.extend([0x48, 0xb8]); // movabs rax,bits
        self.bytes.extend(bits.to_le_bytes());
    }

    pub fn discard_sign(&mut self) {
        self.bytes.extend([0x48, 0x01, 0xc0]); // add rax,rax
    }

    fn float_result(&mut self) {
        self.bytes.extend([0x66, 0x48, 0x0f, 0x7e, 0xc0]); // movq rax,xmm0
    }

    pub fn int_to_float(&mut self) {
        self.bytes.extend([0xf2, 0x0f, 0x2a, 0xc0]); // cvtsi2sd xmm0,eax
        self.float_result();
    }

    pub fn sqrt(&mut self) {
        self.bytes.extend([0x66, 0x48, 0x0f, 0x6e, 0xc0]); // movq xmm0,rax
        self.bytes.extend([0xf2, 0x0f, 0x51, 0xc0]); // sqrtsd xmm0,xmm0
        self.float_result();
    }

    pub fn float_binary(&mut self, op: BinOp) {
        self.bytes.extend([0x66, 0x48, 0x0f, 0x6e, 0xc0]); // movq xmm0,rax
        self.bytes.extend([0x66, 0x49, 0x0f, 0x6e, 0xca]); // movq xmm1,r10
        let opcode = match op {
            BinOp::Add => 0x58,
            BinOp::Sub => 0x5c,
            BinOp::Mul => 0x59,
            BinOp::Div => 0x5e,
            _ => {
                self.bytes.extend([0x66, 0x0f, 0x2e, 0xc1]); // ucomisd xmm0,xmm1
                // Both inputs are finite. UCOMISD sets the unsigned flags.
                self.set_bool(match op {
                    BinOp::Eq => 0x94,
                    BinOp::Ne => 0x95,
                    BinOp::Lt => 0x92,
                    BinOp::Ge => 0x93,
                    BinOp::Le => 0x96,
                    BinOp::Gt => 0x97,
                    _ => unreachable!(),
                });
                return;
            }
        };
        self.bytes.extend([0xf2, 0x0f, opcode, 0xc1]);
        self.float_result();
    }

    pub fn finite(&mut self) {
        // A finite number has at least one zero in its eleven exponent bits.
        self.copy(B, A);
        self.bytes.extend([0x49, 0xf7, 0xd2]); // not r10
        self.bytes.extend([0x49, 0xc1, 0xea, 52]); // shr r10,52
        self.bytes.extend([0x41, 0xf7, 0xc2, 0xff, 0x07, 0, 0]); // test r10d,0x7ff
    }

    fn op(&mut self, opcode: u8, reg: u8, base: u8, mode: u8) {
        let rex = 0x48 | (reg >> 3) << 2 | (base >> 3);
        self.bytes
            .extend([rex, opcode, mode | (reg & 7) << 3 | (base & 7)]);
    }

    pub fn copy(&mut self, dst: u8, src: u8) {
        self.op(0x89, src, dst, 0xc0);
    }

    // Always use a 32-bit displacement. RSP also needs a SIB byte.
    fn memory(&mut self, opcode: u8, reg: u8, base: u8, slot: usize) {
        self.op(opcode, reg, base, 0x80);
        if base == SP {
            self.bytes.push(0x24);
        }
        self.bytes.extend((slot as u32 * 8).to_le_bytes());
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
        self.bytes.extend([0x44, 0x01, 0xd0]); // add eax,r10d
    }

    /// Short loops took up to a fifth longer where they crossed a 32-byte block.
    pub fn align_loop(&mut self) {
        let mut gap = self.bytes.len().wrapping_neg() % LOOP_ALIGNMENT;
        // One instruction of up to nine bytes that does nothing.
        const NOP: [u8; 9] = [0x66, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0];
        while gap >= NOP.len() {
            self.bytes.extend(NOP);
            gap -= NOP.len();
        }
        self.bytes.extend(match gap {
            0 => &[][..],
            1 => &[0x90],
            2 => &[0x66, 0x90],
            3 => &[0x0f, 0x1f, 0],
            4 => &[0x0f, 0x1f, 0x40, 0],
            5 => &[0x0f, 0x1f, 0x44, 0, 0],
            6 => &[0x66, 0x0f, 0x1f, 0x44, 0, 0],
            7 => &[0x0f, 0x1f, 0x80, 0, 0, 0, 0],
            _ => &NOP[1..],
        });
    }

    pub fn branch_if_stopped(&mut self) -> usize {
        self.bytes.extend([0x80, 0x38, 0x00]); // cmp byte ptr [rax],0
        self.branch(Branch::NotEqual)
    }

    pub fn charge(&mut self) -> usize {
        self.bytes.extend([0x49, 0x83, 0xef, 0x01]); // sub r15,1
        self.branch(Branch::Borrow)
    }

    pub fn subtract(&mut self) {
        self.bytes.extend([0x44, 0x29, 0xd0]); // sub eax,r10d
    }

    pub fn negate(&mut self) {
        self.bytes.extend([0xf7, 0xd8]); // neg eax
    }

    pub fn invert_bool(&mut self) {
        self.bytes.extend([0x83, 0xf0, 0x01]); // xor eax,1
    }

    pub fn multiply(&mut self) -> Branch {
        self.bytes.extend([0x41, 0x0f, 0xaf, 0xc2]); // imul eax,r10d
        Branch::NoOverflow
    }

    pub fn divide(&mut self, remainder: bool) {
        // Widen first so MIN / -1 produces 2147483648 instead of a CPU trap.
        self.bytes.extend([0x48, 0x98]); // cdqe
        self.bytes.extend([0x4d, 0x63, 0xd2]); // movsxd r10,r10d
        self.bytes.extend([0x48, 0x99]); // cqo
        self.bytes.extend([0x49, 0xf7, 0xfa]); // idiv r10
        if remainder {
            self.bytes.extend([0x89, 0xd0]); // mov eax,edx
        } else {
            self.bytes.extend([0x4c, 0x63, 0xd0]); // movsxd r10,eax
            self.bytes.extend([0x4c, 0x39, 0xd0]); // cmp rax,r10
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
        self.bytes.extend([0x44, 0x39, 0xd0]); // cmp eax,r10d
        self.set_bool(set);
    }

    fn set_bool(&mut self, set: u8) {
        self.bytes.extend([0x0f, set, 0xc0, 0x0f, 0xb6, 0xc0]); // setcc al; movzx eax,al
    }

    pub fn branch(&mut self, when: Branch) -> usize {
        match when {
            Branch::Call => self.bytes.push(0xe8),
            Branch::Always => self.bytes.push(0xe9),
            Branch::Borrow => self.bytes.extend([0x0f, 0x82]), // jb
            Branch::NoOverflow => self.bytes.extend([0x0f, 0x81]),
            Branch::Equal => self.bytes.extend([0x0f, 0x84]),
            Branch::NotEqual => self.bytes.extend([0x0f, 0x85]),
            Branch::Zero => self.bytes.extend([0x85, 0xc0, 0x0f, 0x84]),
            Branch::Nonzero => self.bytes.extend([0x85, 0xc0, 0x0f, 0x85]),
            Branch::Nonzero64 => self.bytes.extend([0x48, 0x85, 0xc0, 0x0f, 0x85]), // test rax,rax; jnz
            Branch::Zero64 => self.bytes.extend([0x48, 0x85, 0xc0, 0x0f, 0x84]),
        }
        let at = self.bytes.len();
        self.bytes.extend([0; 4]);
        at
    }

    pub fn patch_to(&mut self, at: usize, target: usize) {
        let distance = target as i32 - at as i32 - 4;
        self.bytes[at..at + 4].copy_from_slice(&distance.to_le_bytes());
    }

    pub fn call_host(&mut self, address: usize) {
        self.bytes.extend([0x49, 0xbb]); // movabs r11, address
        self.bytes.extend(address.to_le_bytes());
        self.bytes.extend([0x41, 0xff, 0xd3]); // call r11
    }
}
