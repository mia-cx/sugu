//! Apple silicon. All arguments occupy one 64-bit word, including stack arguments.
use super::{Branch, Code, FRAME};

pub(super) const A: u8 = 0;
pub(super) const B: u8 = 9;
pub(super) const SP: u8 = 31;
pub(super) const FP: u8 = 29;
pub(super) const ARGS: &[u8] = &[0, 1, 2, 3, 4, 5, 6, 7];

impl Code {
    fn emit(&mut self, word: u32) {
        self.0.extend(word.to_le_bytes());
    }

    pub fn enter(&mut self) {
        self.emit(0xa9bf7bfd); // stp fp,lr,[sp,#-16]!
        self.emit(0x910003fd); // mov fp,sp
        self.emit(0xd10003ff | FRAME << 10); // sub sp,sp,#frame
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
        self.emit(0x91000000 | (slot as u32 * 8) << 10 | (base as u32) << 5 | dst as u32);
    }

    pub fn add(&mut self) {
        self.emit(0x2b090000); // adds w0,w0,w9
    }

    pub fn branch(&mut self, when: Branch) -> usize {
        let at = self.0.len();
        self.emit(match when {
            Branch::Always => 0x5400000e,     // b.al
            Branch::NoOverflow => 0x54000007, // b.vc
            Branch::Zero => 0x34000000,       // cbz w0
            Branch::Nonzero => 0x35000000,    // cbnz w0
        });
        at
    }

    pub fn patch(&mut self, at: usize) {
        // All four forms use the same signed 19-bit word displacement.
        let words = (self.0.len() - at) as u32 / 4;
        let instruction = &mut self.0[at..at + 4];
        let word = u32::from_le_bytes(instruction.try_into().unwrap());
        instruction.copy_from_slice(&(word | words << 5).to_le_bytes());
    }

    pub fn call(&mut self, target: usize) {
        let words = (target as i32 - self.0.len() as i32) / 4;
        self.emit(0x94000000 | words as u32 & 0x03ffffff); // bl
    }

    pub fn host(&mut self, address: usize) {
        for shift in 0..4 {
            let half = ((address >> (shift * 16)) & 0xffff) as u32;
            let opcode = if shift == 0 { 0xd2800000 } else { 0xf2800000 };
            self.emit(opcode | shift << 21 | half << 5 | 16); // movz/movk x16
        }
        self.emit(0xd63f0200); // blr x16
    }
}
