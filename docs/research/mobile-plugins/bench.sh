#!/usr/bin/env bash
# Builds dither.c natively and to WebAssembly, then times it on each engine.
#
#   ZIG=... WASM3=... WASMI=... [SUGU=...] ./bench.sh OUT_DIR [SLOW_HEIGHT]
#
# Also needs gcc, wasmtime, node and bun on PATH. Interpreters dither only
# SLOW_HEIGHT rows (default 256); times are scaled to 4096 rows. Every run at
# the same height must produce the same hash. Timings run one at a time.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
out=${1:?usage: bench.sh OUT_DIR [SLOW_HEIGHT]}
slow=${2:-256}
wasm=$out/dither.wasm
mkdir -p "$out"

gcc -O2 -o "$out/dither-gcc" "$here/dither.c" & gcc_pid=$!
"$ZIG" cc -O2 -mcpu=baseline -o "$out/dither-clang" "$here/dither.c" & clang_pid=$!
"$ZIG" cc -O2 -target wasm32-wasi -o "$wasm" "$here/dither.c" & wasm_pid=$!
wait $gcc_pid; wait $clang_pid; wait $wasm_pid

# measure NAME HEIGHT COMMAND...: median of three runs, for both modes.
measure() {
    local name=$1 height=$2 mode
    shift 2
    for mode in 2 16; do
        for _ in 1 2 3; do timeout 55 "$@" "$mode" "$height" 2>/dev/null; done |
            sort -k3 -n |
            awk -v name="$name" '{ ms[NR] = $3; hash[$4]; mode = $1; rows = $2; last = $4 }
                END { n = 0; for (h in hash) n++
                      if (NR != 3 || n != 1) { print name ": FAILED"; exit 1 }
                      printf "%-34s mode %-2d rows %-4d  %9.0f ms at 4096 rows  %7.1f ns/px  (%.0f-%.0f)  %s\n",
                          name, mode, rows, ms[2] * 4096 / rows, ms[2] * 1e6 / rows / 4096,
                          ms[1] * 4096 / rows, ms[3] * 4096 / rows, last }'
    done
}

echo "before: $(uptime)"
measure "native, gcc -O2" 4096 "$out/dither-gcc"
measure "native, clang -O2" 4096 "$out/dither-clang"
measure "native, clang -O2, short" "$slow" "$out/dither-clang"
measure "Wasm JIT, wasmtime Cranelift" 4096 wasmtime run "$wasm"
measure "Wasm JIT, V8 (node)" 4096 node "$here/run-wasi.mjs" "$wasm"
measure "Wasm JIT, JavaScriptCore (bun)" 4096 bun "$here/run-wasi.mjs" "$wasm"
measure "JS JIT, V8 (node)" 4096 node "$here/dither.mjs"
measure "JS JIT, JavaScriptCore (bun)" 4096 bun "$here/dither.mjs"
measure "JS interp, JavaScriptCore" "$slow" env BUN_JSC_useJIT=0 bun "$here/dither.mjs"
measure "Wasm interp, wasm3" "$slow" "$WASM3" "$wasm"
measure "Wasm interp, wasmi" "$slow" "$WASMI" "$wasm"
measure "Wasm interp, wasmtime Pulley" "$slow" wasmtime run --target pulley64 "$wasm"
measure "Wasm interp, JavaScriptCore IPInt" "$slow" env BUN_JSC_useJIT=0 bun "$here/run-wasi.mjs" "$wasm"

# Sugu's typed-IR interpreter against its own C backend, whole process.
if [ -n "${SUGU:-}" ]; then
    "$SUGU" build "$here/diffuse.sg" -o "$out/diffuse"
    for _ in 1 2 3; do
        for run in "$SUGU run $here/diffuse.sg" "$out/diffuse"; do
            start=$(date +%s%N); result=$($run); end=$(date +%s%N)
            printf "sugu %-12s %7.1f ns/px  result %s\n" "$(basename "${run##* }")" \
                "$(awk -v ns=$((end - start)) 'BEGIN { print ns / 4194304 }')" "$result"
        done
    done
fi
echo "after:  $(uptime)"
