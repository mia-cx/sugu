#!/bin/sh
# Compare the same revision and release profile with the generator off and on.
set -eu
compiler="${CARGO_TARGET_DIR:-target}/release/sugu"
cargo build --release --bin sugu --no-default-features
base=$(wc -c < "$compiler")
cargo build --release --bin sugu
total=$(wc -c < "$compiler")
added=$((total - base))
echo "Compiler bytes without direct $base, with direct $total, added $added"
test "$total" -le $((2 * 1024 * 1024)) && test "$added" -le $((128 * 1024))
