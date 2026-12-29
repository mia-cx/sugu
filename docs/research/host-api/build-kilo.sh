#!/bin/sh
# Builds kilo three ways into work/: as published, with Lua, with Sugu.
# Usage: build-kilo.sh KILO_CHECKOUT LUA_SOURCE
set -eu
here=$(cd "$(dirname "$0")" && pwd); kilo=$1; lua=$2; work=$here/work
flags="-Os -std=gnu11 -ffunction-sections -fdata-sections -Wl,--gc-sections -s -Wall -Wextra -Wno-unused-result"
mkdir -p "$work/kilo"
cp "$kilo/kilo.c" "$here"/kilo/*.[ch] "$here/library/include/sugu.h" "$work/kilo/"
gcc $flags "$work/kilo/kilo.c" -o "$work/kilo-original"
patch -s "$work/kilo/kilo.c" "$here/kilo/hooks.patch"
sed 's/.*/"&\\n"/' "$here/editor.sg" > "$work/kilo/editor.sg.h"
gcc $flags "$work/kilo/kilo.c" -o "$work/kilo-off"
[ -f "$lua/src/liblua.a" ] || make -s -C "$lua/src" MYCFLAGS="-Os -ffunction-sections -fdata-sections" linux-noreadline >/dev/null
gcc $flags -DPLUGINS='"plugins_lua.c"' -DPLUGIN_FOLDER='"plugins-kilo-lua"' -I"$lua/src" \
  "$work/kilo/kilo.c" "$lua/src/liblua.a" -lm -ldl -o "$work/kilo-lua"
(cd "$here" && cargo build -q --release)
gcc $flags -DPLUGINS='"plugins_sugu.c"' -DPLUGIN_FOLDER='"plugins-kilo-sugu"' \
  "$work/kilo/kilo.c" "$here/target/release/libsugu_host.a" -lm -lpthread -ldl -o "$work/kilo-sugu"
command rm -rf "$work/plugins-kilo-lua" "$work/plugins-kilo-sugu"
cp -r "$here/lua-plugins" "$work/plugins-kilo-lua"
cp -r "$here/plugins" "$work/plugins-kilo-sugu"
ls -l "$work"/kilo-*
cmp "$work/kilo-original" "$work/kilo-off" && echo "kilo without plugins is byte-identical to the original"
