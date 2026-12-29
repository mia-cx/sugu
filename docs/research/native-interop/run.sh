#!/usr/bin/env bash
# Builds and runs the proof. Native needs rustc and a C compiler. The web half also needs the
# wasm32-unknown-unknown Rust target, Node, and ZIG="zig" (or "python -m ziglang") as a Wasm C
# compiler and linker; it is skipped when ZIG is unset.
set -euo pipefail
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
warn=(-std=c11 -Wall -Wextra -Werror -O2)

rustc --edition 2024 -O --crate-type staticlib engine.rs -o "$out/libengine.a"
"${CC:-cc}" "${warn[@]}" -fsanitize=undefined -fno-sanitize-recover app.c native.c "$out/libengine.a" \
	-lpthread -ldl -lm -o "$out/native"
"$out/native"

[ -n "${ZIG:-}" ] || { echo "skip web: ZIG is unset"; exit 0; }
wasm=(--edition 2024 -O --target wasm32-unknown-unknown)
rustc "${wasm[@]}" --crate-type staticlib engine.rs -o "$out/libengine-wasm.a"
rustc "${wasm[@]}" --crate-type cdylib engine.rs -o "$out/engine.wasm"
$ZIG cc -target wasm32-freestanding "${warn[@]}" -nostdlib -Wl,--no-entry -Wl,--import-symbols \
	app.c "$out/libengine-wasm.a" -o "$out/linked.wasm"
node web.mjs "$out"
