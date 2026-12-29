#!/bin/sh
# What linking costs a development build, with the Rust engine from ../native-interop.
# usage: link.sh WORK_DIR (after backends.sh; ld.bfd, ld.lld and mold on PATH)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$1/link
mkdir -p "$work"
engine="$here/../native-interop/engine.rs"
rustc -O --crate-type staticlib -o "$work/libengine.a" "$engine"
rustc -O -C prefer-dynamic=no --crate-type cdylib -o "$work/libengine.so" "$engine"
cat > "$work/load.c" <<'C'
#include <dlfcn.h>
#include <stdio.h>
int main(int argc, char **argv) { return dlopen(argv[1], RTLD_NOW) ? 0 : (puts(dlerror()), 1); }
C
cc -o "$work/load" "$work/load.c"
printf 'whole library: '; ls -l "$work/libengine.a" "$work/libengine.so" | awk '{printf "%d KB  ", $5/1024}'; echo
cc -c -o "$work/runtime.o" "$here/runtime.c"
objects="$1/backends/big.o $work/runtime.o"
for linker in bfd lld mold; do
    mkdir -p "$work/ld-$linker"
    [ $linker = mold ] && found=$(command -v mold) || found=$(command -v ld.$linker)
    ln -sf "$found" "$work/ld-$linker/ld"
    hyperfine -N --warmup 2 --runs 10 --export-json "$work/$linker.json" \
        "cc -B$work/ld-$linker -o $work/static-$linker $objects -Wl,--whole-archive $work/libengine.a -Wl,--no-whole-archive" \
        "cc -B$work/ld-$linker -o $work/shared-$linker $objects $work/libengine.so" >/dev/null 2>&1 || echo "$linker failed"
    printf '%s, 50,000 lines and Rust engine, ms static then shared: ' $linker
    python3 -I -c 'import json,sys; print(*[round(r["median"]*1000,1) for r in json.load(open(sys.argv[1]))["results"]])' "$work/$linker.json"
done
printf 'start a process and dlopen the engine: '; hyperfine -N --warmup 5 --runs 200 "$work/load $work/libengine.so" 2>/dev/null | grep 'Time'
