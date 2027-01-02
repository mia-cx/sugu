#!/bin/sh
# run.sh [PROGRAM]: builds a Sugu program for a machine without an operating system and starts it in QEMU.
# Needs clang, lld and qemu-system-aarch64. SUGU and CC choose other compilers.
set -eu
here=$(dirname "$0")
program=${1:-$here/main.sg}
stack=$((1 << 20))
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
# The machine has no heap. This names the line that would need one.
"${SUGU:-sugu}" check --no-alloc "$program"
"${SUGU:-sugu}" emit c "$program" > "$out/program.c"
# Start and serial port use a little of the stack as well. Decimal numbers round as in `sugu build`,
# and the processor takes square roots by itself.
"${CC:-clang}" --target=aarch64-none-elf -std=gnu11 -O2 -Wall -Wextra -Werror -Wno-unused-function \
    -ffp-contract=off -fno-math-errno -ffreestanding -mstrict-align -fno-stack-protector -nostdlib -fuse-ld=lld -static \
    -DSUGU_STACK_SIZE=$((stack - 4096)) -Wl,--defsym=STACK_SIZE=$stack -Wl,-T,"$here/machine.ld" \
    -I "$here/include" "$out/program.c" "$here/machine.c" -o "$out/image"
qemu-system-aarch64 -machine virt -cpu cortex-a53 -m 32M -nic none -nographic -semihosting -kernel "$out/image"
