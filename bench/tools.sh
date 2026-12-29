#!/bin/sh
# Installs the pinned Blood release, and Clang when the machine has none, into
# one folder in user space. Safe to rerun. Nothing here is committed.
# usage: tools.sh DIRECTORY
set -eu
umask 022 # Blood refuses to read files that others can change
BLOOD_VERSION=0.0.26
BLOOD_SHA256=48d8559540831112ae35d5699db990eec5176566eee8e3ac29505fd34e62c1e6
CLANG_PACKAGES="clang-19 libclang-cpp19 libclang-common-19-dev libclang1-19 libllvm19 llvm-19-linker-tools lld-19"

mkdir -p "$1"
tools=$(cd "$1" && pwd)
download=$(mktemp -d "$tools/download.XXXXXX")
trap 'rm -rf "$download"' EXIT

blood="$tools/blood-$BLOOD_VERSION"
if [ ! -d "$blood" ]; then
    [ "$(uname -sm)" = "Linux x86_64" ] || { echo "Blood is pinned for Linux x86_64 only" >&2; exit 1; }
    archive="$download/blood.tar.gz"
    curl -fsSL -o "$archive" "https://github.com/anomalyco/blood/releases/download/v$BLOOD_VERSION/blood-$BLOOD_VERSION-linux-x86_64.tar.gz"
    echo "$BLOOD_SHA256  $archive" | sha256sum -c --quiet
    mkdir "$download/blood"
    tar -xzf "$archive" -C "$download/blood"
    mv "$download/blood" "$blood"
fi

# Blood links with Clang, and Sugu's release builds are specified to use it.
if ! command -v clang >/dev/null && [ ! -d "$tools/clang" ]; then
    command -v apt-get >/dev/null || { echo "install Clang 16 or later" >&2; exit 1; }
    mkdir "$download/debs" "$download/clang" "$download/clang/bin"
    # apt checks each package against Debian's signed index.
    (cd "$download/debs" && apt-get download -qq $CLANG_PACKAGES)
    for package in "$download"/debs/*.deb; do dpkg-deb -x "$package" "$download/clang"; done
    ln -s ../usr/lib/llvm-19/bin/clang "$download/clang/bin/clang"
    ln -s ../usr/lib/llvm-19/bin/ld.lld "$download/clang/bin/ld.lld"
    mv "$download/clang" "$tools/clang"
fi
