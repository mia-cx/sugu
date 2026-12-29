"""Summarize run.py output and evaluate the C storage gates."""
import csv
from pathlib import Path
from statistics import median
import sys

from run import cases, policies

rows = []
for path in sys.argv[1:] or [Path(__file__).with_name("results.csv")]:
    with open(path) as f:
        rows.extend(csv.DictReader(f))
lanes = policies + ["rust", "go"]
data = {}
print("work n runtime | ns/op (min..max) p99 worst 1% | peak/final RSS KiB")
for w, n in cases:
    hashes = set()
    for lane in lanes:
        group = [r for r in rows if (r["work"], int(r["n"]), r["runtime"]) == (w, n, lane)]
        assert sorted(int(r["round"]) for r in group) == list(range(1, len(lanes)+1))
        hashes.update(r["hash"] for r in group)
        means = [float(r["mean_ns"]) for r in group]
        m = {k: median(float(r[k]) for r in group)
             for k in ("mean_ns", "p99_ns", "tail_ns", "hwm_kib", "rss_kib")}
        data[lane, w, n] = group[0]
        print(f"{w} {n} {lane} | {m['mean_ns']:.2f} ({min(means):.2f}..{max(means):.2f})"
              f" {m['p99_ns']:g} {m['tail_ns']:.2f} | {m['hwm_kib']:g}/{m['rss_kib']:g}")
    assert len(hashes) == 1

print("\nExtra backing in bytes, then maximum growth per doubling")
limits = {"image": 16 * 256 * 256 * 4, "map": 1024 * 96, "leaf": 64 * (2048 + 8)}
for lane in policies:
    for work, limit in limits.items():
        delta = int(data[lane, work, 20000]["backing"]) - int(data[lane, work, 10000]["backing"])
        print(lane, work, delta, "/", limit, "pass" if delta <= limit else "FAIL")
    for work in ("symbols", "tree"):
        for metric in ("peak_backing", "peak", "copied"):
            values = [int(data[lane, work, n][metric]) for n in (32768, 65536, 131072)]
            pairs = list(zip(values, values[1:]))
            growth = max((b/a for a,b in pairs if a), default=0)
            print(lane, work, metric, values, f"{growth:.4f}x" if growth else "zero",
                  "pass" if all(b <= 3*a for a,b in pairs) else "FAIL")
