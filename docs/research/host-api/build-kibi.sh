#!/bin/sh
# Builds kibi four ways into work/: as published, with plugins compiled out,
# with Lua, with Sugu. Usage: build-kibi.sh KIBI_CHECKOUT
set -eu
here=$(cd "$(dirname "$0")" && pwd); kibi=$1; work=$here/work
mkdir -p "$work"
command rm -rf "$work/kibi" "$work/kibi-plain"
cp -r "$kibi" "$work/kibi-plain"
cp -r "$kibi" "$work/kibi"
patch -s -p1 -d "$work/kibi" < "$here/kibi/hooks.patch"
cp "$here"/kibi/*.rs "$here/editor.sg" "$work/kibi/src/"
sed -i "s|\"../library\"|\"$here/library\"|" "$work/kibi/Cargo.toml"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s
build() { # name, folder, plugin folder, cargo arguments
  name=$1 folder=$2; export PLUGIN_FOLDER="$3"; shift 3
  (cd "$work/$folder" && cargo build -q --release --target-dir "$work/target-$name" "$@")
  cp "$work/target-$name/release/kibi" "$work/$name"
}
build kibi-original kibi-plain plugins &
build kibi-off kibi plugins &
build kibi-lua kibi plugins-kibi-lua --features lua &
build kibi-sugu kibi plugins-kibi-sugu --features sugu &
wait
command rm -rf "$work/plugins-kibi-lua" "$work/plugins-kibi-sugu"
cp -r "$here/lua-plugins" "$work/plugins-kibi-lua"
cp -r "$here/plugins" "$work/plugins-kibi-sugu"
ls -l "$work"/kibi-original "$work"/kibi-off "$work"/kibi-lua "$work"/kibi-sugu
