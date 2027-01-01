#!/bin/bash
# Runs a command that a model wrote or may have influenced. It sees no network, no
# environment, and no files except the system's /usr, the toolchains (read-only) and
# its own work folder, mounted at /work.
#
# sandbox.sh WORK_FOLDER TOOLS_FOLDER TMP_FOLDER COMMAND...
# TOOLS_FOLDER holds one symlink per toolchain; each appears as /opt/<name>.
# TMP_FOLDER appears as /tmp and keeps its files for the next command. Without one, as "",
# /tmp starts empty.
set -eu
if [ "${1:-}" != "--inside" ]; then
    exec unshare --user --map-root-user --net --mount --pid --ipc --uts --fork --kill-child \
        env -i /bin/bash "$0" --inside "$@"
fi
shift
work=$(realpath "$1") tools=$(realpath "$2") tmp=${3:+$(realpath "$3")}
shift 3
# Every Linux has this folder and nothing here needs it. Only this process sees the mount, so
# nothing is left behind, even after a kill.
root=/sys
mount -t tmpfs -o size=1g tmpfs "$root"
mkdir -p "$root"/{usr,work,proc,dev,tmp,etc,opt}
ln -s usr/bin "$root/bin"
ln -s usr/lib "$root/lib"
ln -s usr/lib64 "$root/lib64"
bind() { mount --rbind "$1" "$2"; mount -o remount,bind,ro "$2" 2>/dev/null || true; }
bind /usr "$root/usr"
mkdir -p "$root/etc/alternatives"
bind /etc/alternatives "$root/etc/alternatives"
for tool in "$tools"/*; do
    mkdir "$root/opt/${tool##*/}"
    bind "$(realpath "$tool")" "$root/opt/${tool##*/}"
done
for device in null zero urandom; do touch "$root/dev/$device"; mount --bind "/dev/$device" "$root/dev/$device"; done
mount --bind "$work" "$root/work"
[ -z "$tmp" ] || mount --bind "$tmp" "$root/tmp"
mount -t proc proc "$root/proc"
ulimit -t 120 -f 200000 -u 4000
exec chroot "$root" /usr/bin/setpriv --no-new-privs --bounding-set=-all --inh-caps=-all \
    /usr/bin/env -i PATH=/opt/rust/bin:/usr/bin:/opt/node/bin HOME=/tmp TMPDIR=/tmp \
    /bin/bash -c 'cd /work && exec "$@"' bash "$@"
