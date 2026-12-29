#!/bin/sh
set -eu
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

rustc --edition 2024 -D warnings model.rs -o "$out/model"
"$out/model"

rustc -V
measure() {
    name=$1
    shift
    rustc --edition 2024 -D warnings -C opt-level=s -C lto=fat -C codegen-units=1 \
        -C strip=symbols "$@" cost.rs -o "$out/$name"
    echo "$name"
    wc -c < "$out/$name"
    size -A "$out/$name" | grep -E '^\.(text|eh_frame|gcc_except_table) '
    "$out/$name"
}
measure status -C panic=abort
measure tables -C panic=unwind
measure caught -C panic=unwind --cfg native
