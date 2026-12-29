#!/bin/sh
# The WebAssembly route: compile speed of an embedded engine, then output speed.
# Clang stands in for Sugu's future WebAssembly output.
# usage: wasm.sh WORK_DIR (after backends.sh; clang, wasm-ld and wasmtime on PATH)
set -eu
work=$1/wasm
big=$1/big/c
mkdir -p "$work/include"
cat > "$work/include/stdio.h" <<'C'
static volatile int sink;
#define stdout 0
#define stderr 0
#define fflush(file) 0
#define fprintf(...) 0
#define printf(format, value) (sink = (value))
#define fputs(text, file) (sink = !!(text))
#define fwrite(...) 0
#define fputc(...) 0
C
echo '#define exit(code) __builtin_trap()' > "$work/include/stdlib.h"
printf '#include <stdint.h>\n#define PRId32 "d"\n' > "$work/include/inttypes.h"
wasm() { clang --target=wasm32 -ffreestanding -nostdlibinc -isystem "$work/include" -w "$@"; }

for file in "$big"/m*.c; do
    name=$(basename "$file" .c)
    if [ "$name" = main ]; then
        sed 's/int main(void)/__attribute__((export_name("run"))) int run(void)/; s/printf(.*/return sum;/' "$file" > "$work/main.c"
        file=$work/main.c
    fi
    wasm -O1 -c -o "$work/$name.o" "$file"
done
wasm-ld --no-entry -o "$work/big.wasm" "$work"/m*.o
echo "50,000 lines as WebAssembly: $(($(stat -c %s "$work/big.wasm") / 1024)) KB, answer $(wasmtime run --invoke run "$work/big.wasm" 2>/dev/null)"
for compiler in cranelift winch; do for parallel in y n; do
    command time -f "$compiler, parallel=$parallel: %es, peak %M KB" \
        wasmtime compile -C compiler=$compiler -C cache=n -C parallel-compilation=$parallel -o "$work/big.cwasm" "$work/big.wasm"
done; done

for name in diffuse calls; do
    sed 's/int main(void)/__attribute__((export_name("run"))) int run(void)/' "$1/backends/$name.c" > "$work/$name.c"
    for level in 0 1; do
        wasm -O$level -c -o "$work/$name.k" "$work/$name.c"
        wasm-ld --no-entry -o "$work/$name.wasm" "$work/$name.k"
        for compiler in cranelift winch; do
            wasmtime compile -C compiler=$compiler -C cache=n -o "$work/$name.cwasm" "$work/$name.wasm"
            hyperfine -N --warmup 2 --runs 11 --export-json "$work/time.json" \
                "wasmtime run -C compiler=$compiler --allow-precompiled --invoke run $work/$name.cwasm" >/dev/null 2>&1
            python3 -I -c 'import json,sys; print(*sys.argv[2:], round(json.load(open(sys.argv[1]))["results"][0]["median"]*1000,1), "ms with engine start")' \
                "$work/time.json" $name "clang -O$level" $compiler
        done
    done
done
