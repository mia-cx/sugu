#!/usr/bin/env python3
"""Time a million map updates and a complete script. Run with python3 bench/maps.py."""

import json
import os
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

from bench import PROGRAMS, REPO, RESEARCH, SUGU, release_compiler


def measure(work, commands, expected):
    """Warm up once, then rotate the starting program on each of nine timed turns."""
    times = {name: [] for name in commands}
    order = list(commands)
    for turn in range(10):
        for name in order:
            start = time.perf_counter()
            got = subprocess.check_output(commands[name], cwd=work, text=True)
            elapsed = time.perf_counter() - start
            if got != expected:
                raise SystemExit(f"{name} printed {got!r}, expected {expected!r}")
            if turn:
                times[name].append(elapsed)
        order.append(order.pop(0))
    for name, samples in times.items():
        print(f"{name:32} {statistics.median(samples) * 1000:6.1f} ms")


def log(path, count, full):
    """One shuffled result per test, or four records per test grouped by package."""
    with path.open("w") as file:
        def emit(**event):
            print(json.dumps(event, separators=(",", ":")), file=file)

        k = 0
        for i in range(count):
            if not full:
                k = (k * 241 + 101) % count
                emit(Action="pass", Test=f"TestConvert/case_{10000 + k}", Package=f"example.org/job{k % 100}")
                continue
            test = f"TestConvert/case_{10000 + i}"
            fields = dict(Time="2026-12-30T00:00:00Z", Package=f"example.org/job{i // 100}", Test=test)
            emit(**fields, Action="run")
            emit(**fields, Action="output", Output=f"=== RUN   {test}\n")
            emit(**fields, Action="output", Output=f"--- PASS: {test} (0.00s)\n")
            emit(**fields, Action="pass")


def main():
    subprocess.run(["cargo", "build", "--release", "--quiet", "--target-dir", REPO / "target"], cwd=REPO, check=True)
    compiler, libraries = release_compiler()
    print(f"Sugu native builds use {compiler}")
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        env = dict(os.environ, CC=compiler, XDG_CACHE_HOME=directory) | libraries
        count, compare = PROGRAMS / "count.sg", RESEARCH / "real-scripts/compare.sg"
        for source in (count, compare):
            subprocess.run([SUGU, "build", source, "-o", work / source.stem], cwd=work, env=env, check=True)

        print("\n1,000,000 updates over 120,000 keys")
        commands = {"Sugu native": [work / "count"], "sugu run": [SUGU, "run", count]}
        for kind in ("HashMap", "BTreeMap"):
            for update in ("entry", "get then insert"):
                name = f"Rust {kind} {update}"
                flags = ["--cfg", "tree"] if kind == "BTreeMap" else []
                if update == "get then insert":
                    flags += ["--cfg", "two"]
                subprocess.run(["rustc", "-O", PROGRAMS / "count.rs", *flags, "-o", work / name], check=True)
                commands[name] = [work / name]
        measure(work, commands, "120000 47993703\n")

        for size, full in [(30_000, False), (10_000, True)]:
            records = "four records" if full else "one record"
            print(f"\ncompare.sg on two logs of {size:,} tests, {records} per test")
            log(work / "go.log", size, full)
            args = ["go.log", "go.log"]
            measure(work, {"Sugu native": [work / "compare", *args],
                           "sugu run": [SUGU, "run", "--read", ".", compare, *args]},
                    f"{size} tests, 0 still failing\n")


if __name__ == "__main__":
    main()
