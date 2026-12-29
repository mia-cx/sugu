#!/usr/bin/env python3
"""Compiles Sugu's emitted C as one file per module, in parallel, as a release
build could. usage: split.py WORK_DIR (after gen.py WORK_DIR/big)"""
import re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

JOBS = 12
work = Path(sys.argv[1]) / "split"
work.mkdir(exist_ok=True)
source = subprocess.run(["sugu", "emit", "c", f"{sys.argv[1]}/big/sugu/main.sg"], capture_output=True, text=True, check=True).stdout
source = re.sub(r"^static (int32_t|void) sugu_fn", r"\1 sugu_fn", source, flags=re.M)
source = source.replace("static uint32_t sugu_depth = 1;", "extern uint32_t sugu_depth;")
blocks = re.split(r"\n(?=(?:int32_t|void) sugu_fn_\w+\([^)]*\) \{|int main)", source)
modules = {}
for block in blocks[1:]:
    name = re.search(r"sugu_fn_(m\d+)_", block.split("{")[0])
    modules.setdefault(name.group(1) if name else "main", []).append(block)
modules["main"].append("uint32_t sugu_depth = 1;\n")
for name, parts in modules.items():
    (work / f"{name}.c").write_text(blocks[0] + "\n" + "\n".join(parts))
for cc, level in (("clang", "-O0"), ("gcc", "-O2"), ("clang", "-O2")):
    compile = lambda name: subprocess.run([cc, "-std=c11", level, "-c", f"{work}/{name}.c", "-o", f"{work}/{name}.o"], check=True)
    start = time.perf_counter()
    with ThreadPoolExecutor(JOBS) as pool:
        list(pool.map(compile, modules))
    subprocess.run(["cc", "-o", work / "app", *work.glob("*.o")], check=True)
    full = time.perf_counter() - start
    start = time.perf_counter()
    compile("m25")
    subprocess.run(["cc", "-o", work / "app", *work.glob("*.o")], check=True)
    edit = time.perf_counter() - start
    answer = subprocess.run([work / "app"], capture_output=True, text=True).stdout.strip()
    print(f"{cc} {level}, {len(modules)} files, {JOBS} jobs: full {full:.2f} s, one module {edit*1000:.0f} ms, prints {answer}", flush=True)
