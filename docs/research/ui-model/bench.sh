#!/bin/sh
# Builds the text stack for the web, prints its compressed size, and runs the browser timings.
# Usage: bench.sh <font.ttf>
set -eu
cd "$(dirname "$0")"
out="${TMPDIR:-/tmp}/sugu-ui-model"
build() {
  CARGO_TARGET_DIR="$out/$1" cargo build --release --target wasm32-unknown-unknown \
    --manifest-path text-stack/Cargo.toml --features "$1"
}
cargo fetch --manifest-path text-stack/Cargo.toml
build text & text=$!
build draw & draw=$!
wait "$text"
wait "$draw"
for features in text draw; do
  node -e 'const z=require("zlib"),b=require("fs").readFileSync(process.argv[2]);
    console.log(process.argv[1],"raw",b.length,"brotli",z.brotliCompressSync(b).length)' \
    "$features" "$out/$features/wasm32-unknown-unknown/release/text_stack.wasm"
done
node bench.mjs "$out/draw/wasm32-unknown-unknown/release/text_stack.wasm" "$1"
