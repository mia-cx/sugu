"""Linux/glibc throwaway benchmark. Run with python3 run.py [image|rest|sanitize]."""
import csv
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

policies = ["region", "system", "classes", "mixed"]
cases = [(w, n) for w in ("image", "map", "leaf") for n in (10000, 20000)]
cases += [(w, 32768 << i) for w in ("symbols", "tree") for i in range(3)]
cases += [("ui", 2000)]
meters = "live peak backing peak_backing slack copied drops dead".split()
hashes = {}


def run(name, case):
    work, n = case
    with sp.Popen([out / name, work, str(n)], text=True, stdin=sp.PIPE,
                  stdout=sp.PIPE, env={**os.environ, "GOMAXPROCS": "1"}) as p:
        first = p.stdout.readline()
        if not first:
            raise RuntimeError((name, case, p.wait()))
        digest, heap, inuse, allocated, *counts = map(int, first.split())
        proc = Path("/proc") / str(p.pid)
        # RSS counters in status can lag real page faults. Also read page tables.
        rss = next(int(s.split()[1]) for s in (proc/"smaps_rollup").read_text().splitlines()
                   if s.startswith("Rss:"))
        peak = next(int(s.split()[1]) for s in (proc/"status").read_text().splitlines()
                    if s.startswith("VmHWM:"))
        timing, _ = p.communicate("\n")
        if p.returncode or hashes.setdefault(case, digest) != digest:
            raise RuntimeError((name, case, digest, p.returncode))
        return [digest, heap, inuse, allocated, max(peak, rss), rss, *timing.split()], counts


def build(sanitize):
    cc = ["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror"]
    if sanitize:
        cc += ["-O1", "-g", "-fsanitize=address,undefined", "-fno-sanitize-recover=all",
               "-fno-omit-frame-pointer", "-no-pie"]
    else:
        cc += ["-O2"]
    for policy in policies:
        common = [*cc, "-DMODE=" + policy.upper(), "bench.c", "heap.c", "-o"]
        sp.run([*common, out / ("meter-" + policy), "-DMETER"], check=True)
        if not sanitize:
            sp.run([*common, out / policy], check=True)
    if sanitize:
        return
    sp.run([*cc, "-c", "heap.c", "-o", out / "heap.o"], check=True)
    sp.run(["rustc", "--edition=2024", "-O", "bench.rs", "-C", f"link-arg={out}/heap.o",
            "-o", out / "rust"], check=True)
    sp.run(["go", "build", "-o", out / "go", "bench.go"], check=True)


def measure(mode):
    sanitize = mode == "sanitize"
    selected = [(i, case) for i, case in enumerate(cases)
                if mode in ("all", "sanitize") or (mode == "image") == (case[0] == "image")]
    if sanitize:
        os.environ["ASAN_OPTIONS"] = "detect_leaks=1:quarantine_size_mb=32"
    counts = {}
    for _, case in selected:
        for policy in policies:
            _, c = run("meter-" + policy, case)
            counts[policy, case] = c
            # Same live graph, explicit copies and logical releases in each mode.
            ref = counts["region", case]
            assert c[:2] == ref[:2] and c[5:7] == ref[5:7]
    if sanitize:
        print("ASan + UBSan passed", len(counts), "runs")
        return

    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["round", "work", "n", "runtime", "load1", "hash", "heap", "go_inuse",
                     "go_alloc", "hwm_kib", "rss_kib", "mean_ns", "p99_ns", "tail_ns", *meters])
    lanes = policies + ["rust", "go"]
    for r in range(len(lanes)):
        print("round", r + 1, os.getloadavg(), file=sys.stderr)
        for i, case in selected:
            offset = (r+i) % len(lanes)
            for name in lanes[offset:] + lanes[:offset]:
                stats, _ = run(name, case)
                c = counts.get((name, case))
                if c is None:
                    # Same algorithm. Only logical, layout-independent counts transfer.
                    live, peak, _, _, _, copies, drops, _ = counts["system", case]
                    c = [live, peak, "", "", "", copies, drops, ""]
                writer.writerow([r+1, *case, name, round(os.getloadavg()[0], 2), *stats, *c])
            sys.stdout.flush()


if __name__ == "__main__":
    os.chdir(Path(__file__).parent)
    start = time.monotonic()
    mode = sys.argv[1] if len(sys.argv) > 1 else "all"
    if mode not in ("all", "image", "rest", "sanitize"):
        sys.exit(__doc__)
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)
        build(mode == "sanitize")
        os.sched_setaffinity(0, {max(os.sched_getaffinity(0))})
        print("CPU", os.sched_getaffinity(0), os.getloadavg(), file=sys.stderr)
        measure(mode)
    print("done", round(time.monotonic()-start, 1), "seconds", os.getloadavg(), file=sys.stderr)
