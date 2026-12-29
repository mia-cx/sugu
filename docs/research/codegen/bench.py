#!/usr/bin/env python3
"""Times check, full build, no-op and one-line rebuild for each toolchain.

usage: bench.py WORK_DIR big|hello [TOOLCHAIN...]
WORK_DIR/big comes from gen.py; WORK_DIR/hello is written here. Tools are found on
PATH. Runs one job at a time and prints medians. Peak memory is the largest single
process, as wait4 reports it."""
import json, os, re, shutil, statistics, subprocess, sys, time
from pathlib import Path

work, size, only = Path(sys.argv[1]).resolve(), sys.argv[2], sys.argv[3:]
root, RUNS = work / size, 5
ENV = dict(os.environ, GOCACHE=str(work / "gocache"), GOFLAGS="-buildvcs=false", XDG_CACHE_HOME=str(work / "xdg"))
ZIG = f"--cache-dir {work}/zigcache --global-cache-dir {work}/zigglobal"

HELLO = {
    "sugu/main.sg": 'fn main() {\n    print("Hello")\n}\n',
    "go/go.mod": "module gen\n\ngo 1.26\n",
    "go/main.go": 'package main\n\nimport "fmt"\n\nfunc main() { fmt.Println("Hello") }\n',
    "rust/Cargo.toml": '[package]\nname = "gen"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n',
    "rust/src/main.rs": 'fn main() {\n    println!("Hello");\n}\n',
    "zig/main.zig": 'const std = @import("std");\npub fn main() void {\n    std.debug.print("Hello\\n", .{});\n}\n',
    "blood/package.blood": 'Package {\n    name: "gen"\n    version: "0.1.0"\n    entry: "gen.main"\n}\n',
    "blood/main.blood": 'namespace gen.main\n\npub fn main() needs { std.sys.Stdio } fails { std.sys.IoError } {\n    std.sys.Stdio.write_out("Hello\\n")?\n}\n',
    "c/main.c": '#include <stdio.h>\nint main(void) {\n    puts("Hello");\n    return 0;\n}\n',
}

# name: (source dir, file to edit, check, build, output, paths to clear before a full build)
def ninja(name, cc, flags, link=""):
    def setup():
        src, out = root / "c", root / f"out-{name}"
        out.mkdir(exist_ok=True)
        text = f"rule cc\n  command = {cc} {flags} -c $in -o $out\nrule ld\n  command = {cc} {link} $in -o $out\n"
        files = sorted(src.glob("*.c"))
        text += "".join(f"build {out}/{f.stem}.o: cc {f}\n" for f in files)
        text += f"build {out}/app: ld " + " ".join(f"{out}/{f.stem}.o" for f in files) + "\n"
        (root / f"{name}.ninja").write_text(text)
    return setup, f"ninja -f {root}/{name}.ninja", root / f"out-{name}/app"

def tools():
    edit = {"sugu": "sugu/main.sg", "go": "go/m25/m.go", "rust": "rust/src/m25.rs", "zig": "zig/m25.zig",
            "blood": "blood/m25.blood", "c": "c/m25.c"}
    if size == "hello":
        edit = {"sugu": "sugu/main.sg", "go": "go/main.go", "rust": "rust/src/main.rs", "zig": "zig/main.zig",
                "blood": "blood/main.blood", "c": "c/main.c"}
    out = {}
    # Clang takes minutes on Sugu's single 50,000-line C file.
    for cc in ("gcc", "clang") if size == "hello" else ("gcc",):
        out[f"sugu-{cc}"] = ("sugu", edit["sugu"], "sugu check main.sg", f"env CC={cc} sugu build main.sg -o ../sugu-{cc}.out", root / f"sugu-{cc}.out", [], None)
    out["go"] = ("go", edit["go"], None, "go build -o ../go.out .", root / "go.out", [], None)
    out["rust-debug"] = ("rust", edit["rust"], "cargo check -q", "cargo build -q", root / "rust/target/debug/gen", [root / "rust/target"], None)
    out["rust-release"] = ("rust", edit["rust"], None, "cargo build -q --release", root / "rust/target/release/gen", [root / "rust/target"], None)
    out["zig-debug"] = ("zig", edit["zig"], f"zig build-exe main.zig -fno-emit-bin {ZIG}", f"zig build-exe main.zig -femit-bin=../zig.out {ZIG}", root / "zig.out", [work / "zigcache"], None)
    out["blood-dev"] = ("blood", edit["blood"], "blood check", "blood build --dev -o ../blood-dev.out", root / "blood-dev.out", [work / "xdg/blood"], None)
    out["blood-release"] = ("blood", edit["blood"], None, "blood build --release -o ../blood-rel.out", root / "blood-rel.out", [work / "xdg/blood"], None)
    for name, cc, flags, link in (("clang-O0", "clang", "-O0", ""), ("clang-O2", "clang", "-O2", ""), ("tcc", "tcc", "", "")):
        setup, build, output = ninja(name, cc, flags, link)
        syntax = "clang -fsyntax-only " + " ".join(sorted(str(f) for f in (root / "c").glob("*.c"))) if name == "clang-O0" else None
        out[name] = ("c", edit["c"], syntax, build, output, [root / f"out-{name}"], setup)
    return out

def run(command, cwd):
    start = time.perf_counter()
    child = subprocess.Popen(command, shell=True, cwd=cwd, env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    error = child.stderr.read()
    _, status, usage = os.wait4(child.pid, 0)
    child.returncode = status
    if status:
        sys.exit(f"{command} failed:\n{error.decode()[-800:]}")
    return time.perf_counter() - start, usage.ru_maxrss / 1024

counter = 7
def edit_line(path):
    """Changes one constant in the middle of the file, to a value not built before."""
    global counter
    counter += 1
    text = path.read_text()
    if size == "hello":
        path.write_text(re.sub(r"Hello\d*", f"Hello{counter}", text, count=1))
        return
    middle = len(text) // 2
    path.write_text(text[:middle] + re.sub(r"(97\)? \+ )\d+", rf"\g<1>{counter}", text[middle:], count=1))

def measure(name, spec):
    source, edited, check, build, output, caches, setup = spec
    cwd, target = root / source, root / edited
    original = target.read_text()
    clear = lambda: [shutil.rmtree(c, ignore_errors=True) for c in caches]
    samples = {k: [] for k in ("check", "check_edit", "full", "noop", "edit")}
    slow = size == "big" and ("release" in name or name.startswith("sugu"))
    runs = 2 if slow and source == "sugu" else 3 if slow else RUNS
    try:
        if name == "go":  # keep the standard library built, as an installed toolchain has it
            run("go build -o /dev/null std", cwd)
        for _ in range(runs):
            if check:
                clear()
                samples["check"].append(run(check, cwd))
                edit_line(target)
                samples["check_edit"].append(run(check, cwd))
            clear()
            if setup: setup()
            if name == "go":  # its cache is keyed by content, so only new content recompiles
                for module in root.glob("go/m*/m.go"):
                    edit_line(module)
            samples["full"].append(run(build, cwd))
            if source != "sugu":  # the alpha has no cache, so a no-op build is a full build
                samples["noop"].append(run(build, cwd))
            edit_line(target)
            samples["edit"].append(run(build, cwd))
    finally:
        target.write_text(original)
    row = {"tool": name, "load": round(os.getloadavg()[0], 1), "out_kb": round(output.stat().st_size / 1024)}
    for key, values in samples.items():
        if values:
            times = [v[0] for v in values]
            row[key] = f"{statistics.median(times)*1000:.0f} ms ({min(times)*1000:.0f}-{max(times)*1000:.0f}), {statistics.median(v[1] for v in values):.0f} MB"
    print(json.dumps(row), flush=True)

if size == "hello":
    for path, text in HELLO.items():
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text(text)
for name, spec in tools().items():
    if not only or name in only:
        measure(name, spec)
