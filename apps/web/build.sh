#!/bin/sh
# Builds the interpreter that the page runs, and copies the guide for agents. The rest of
# public/ is served as it is.
set -eu
cd "$(dirname "$0")/../.."
# The checker recurses, and wasm's default 1 MB stack is smaller than a native one.
RUSTFLAGS="-C link-arg=-zstack-size=4194304" \
  cargo build --locked -p sugu-web-engine --profile web --target wasm32-unknown-unknown
cp "${CARGO_TARGET_DIR:-target}"/wasm32-unknown-unknown/web/sugu_web_engine.wasm apps/web/public/sugu.wasm
cp docs/for-agents.md apps/web/public/llms.txt
