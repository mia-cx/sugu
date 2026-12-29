#!/bin/sh
# Compile speed on the generated program, then output speed on two small loops.
# usage: backends.sh WORK_DIR   (after gen.py WORK_DIR/big; tools on PATH)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$1/backends
big=$1/big/sugu/main.sg
mkdir -p "$work"
peak() { command time -f '  whole process: %es, peak %M KB' "$@"; }

uptime
echo "== Compile 50,000 lines"
for mode in direct clif-fast clif-none clif-speed; do
    probe "$big" $mode 5 2>&1 >/dev/null
    peak probe "$big" $mode 1 2>&1 >/dev/null | tail -1
done
probe "$big" qbe "$work/big.ssa"
echo "qbe, text to assembly:"; peak qbe -o "$work/big.s" "$work/big.ssa"
echo "as, assembly to object:"; peak as -o "$work/big.o" "$work/big.s"

# TCC has no overflow builtins, so its copy checks 32-bit results in 64 bits.
for_tcc() { sed -E 's/__builtin_(add|sub|mul)_overflow\(a, b, &r\)/(r = (int32_t)((int64_t)a \1 b)) != (int64_t)a \1 b/; s/ add b/ + b/g; s/ sub b/ - b/g; s/ mul b/ * b/g'; }
sugu emit c "$big" | for_tcc > "$work/big.c"
echo "tcc, C text to object:"; peak tcc -c -o "$work/big.tcc.o" "$work/big.c"

echo "== Run time, one process each, median of 11"
for source in "$here/../mobile-plugins/diffuse.sg" "$here/calls.sg"; do
    name=$(basename "$source" .sg)
    sugu emit c "$source" > "$work/$name.c"
    for_tcc < "$work/$name.c" > "$work/$name.tcc.c"
    for cc in gcc clang; do for level in 0 2; do
        $cc -std=c11 -O$level -o "$work/$name-$cc-O$level" "$work/$name.c"
    done; done
    tcc -o "$work/$name-tcc" "$work/$name.tcc.c"
    probe "$source" qbe "$work/$name.ssa"
    qbe -o "$work/$name.s" "$work/$name.ssa"
    gcc -o "$work/$name-qbe" "$work/$name.s" "$here/runtime.c"
    for built in gcc-O0 gcc-O2 clang-O0 clang-O2 tcc qbe; do
        printf '%s %s: ' "$name" $built; footprint 11 "$work/$name-$built"
    done
    for mode in direct clif-fast clif-none clif-speed; do
        for _ in 1 2 3 4 5 6 7 8 9 10 11; do probe "$source" $mode 2>&1 >/dev/null; done |
            sed 's/.*ran //; s/ ms//' | sort -n | sed -n "6s/^/$name $mode: ran /p"
    done
done
uptime
