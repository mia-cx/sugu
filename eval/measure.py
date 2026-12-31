#!/usr/bin/env python3
"""How fast and how large the programs are that agents wrote in `compare.py`. No API calls.

Only programs that met every requirement count, and only tasks where every language has one. All
of them get the same inputs on one processor, in the same sandbox. Starting the program counts.

    python3 eval/measure.py eval/results/compare-*.jsonl
    python3 eval/measure.py --json out.json FILE...
"""

import argparse
import json
import pathlib
import statistics
import sys

import common
import compare
from common import Work, sandbox

# Starts one command and says what it took. It is this small because Linux counts what the starting
# process held as the memory of the command.
LAUNCH = r'''
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
int main(int argc, char **argv) {
    struct timespec a, b;
    struct rusage used;
    int status;
    clock_gettime(CLOCK_MONOTONIC, &a);
    pid_t child = fork();
    if (child == 0) { execl("/bin/sh", "sh", "-c", argv[1], (char *)0); _exit(127); }
    wait4(child, &status, 0, &used);
    clock_gettime(CLOCK_MONOTONIC, &b);
    FILE *report = fopen(argv[2], "w");
    fprintf(report, "%d %.6f %.6f %ld", status, (b.tv_sec - a.tv_sec) + (b.tv_nsec - a.tv_nsec) / 1e9,
            used.ru_utime.tv_sec + used.ru_stime.tv_sec + (used.ru_utime.tv_usec + used.ru_stime.tv_usec) / 1e6, used.ru_maxrss);
    return fclose(report);
}
'''
# Runs in the sandbox. Each command gets its input and is measured by itself, in turns.
PROBE = r'''
import hashlib, json, subprocess, sys
jobs, rounds = json.load(open(".jobs.json"))
results = {name: [] for name, _, _, _ in jobs}
for turn in range(rounds + 1):
    for name, command, given, clean in jobs[turn % len(jobs):] + jobs[:turn % len(jobs)]:
        if clean:
            subprocess.run(clean, shell=True, check=True)
        subprocess.run(["/tmp/launch", f"exec {command} < {given or '/dev/null'} > /tmp/out 2> /tmp/err", "/tmp/report"], check=True)
        status, seconds, processor, memory = open("/tmp/report").read().split()
        if status != "0":
            sys.exit(f"{name}: {command}: {open('/tmp/err').read()[-300:]}")
        # The first turn only warms up.
        if turn:
            results[name].append([float(seconds), float(processor), int(memory) / 1024, hashlib.sha1(open("/tmp/out", "rb").read()).hexdigest()])
print(json.dumps(results))
'''
# How a program is built, if at all, and run. Sugu has two ways: as machine code made for this run,
# like during development, and as a native program.
LANES = {
    "sugu run": ("sugu", None, "sugu run $PROGRAM"),
    "Sugu native": ("sugu", "sugu build $PROGRAM -o .native", "./.native"),
    "Rust": ("rust", "check", "./.out"),
    "TypeScript": ("typescript", None, "node main.ts"),
    "Python": ("python", None, "python3 -B main.py"),
}
# From source to something that runs, with nothing kept from before. `sugu run` and the two
# interpreters need no such step, so the first answer after a change is there as well.
BUILDS = {
    "sugu check": ("sugu", "sugu check $PROGRAM", "rm -rf /tmp/cache", False),
    "sugu run, first answer": ("sugu", "sugu run $PROGRAM", "rm -rf /tmp/cache", True),
    "sugu build": ("sugu", "sugu build $PROGRAM -o .native", "rm -rf /tmp/cache .native", False),
    "rustc": ("rust", "sh .fast", "rm -f .out", False),
    "rustc -O": ("rust", "check", "rm -f .out", False),
    "tsc": ("typescript", "check", "true", False),
}


def programs(paths):
    """The finished programs that met every requirement, by task and language."""
    found = {}
    for path in paths:
        for line in open(path):
            r = json.loads(line)
            build = r["build"]
            result = build.get("result") or build["last"]
            if build["end"].startswith("stopped") or not result["complete"]:
                continue
            files = build["files"] if "files" in build else (build["answers"][-1]["files"] if build["answers"] else build["left"])
            found.setdefault(r["task"], {}).setdefault(r["lang"], []).append(files)
    return found


def probe(lang, version, files, jobs, prepare, rounds, core):
    with Work(files) as work:
        (pathlib.Path(work) / ".jobs.json").write_text(json.dumps([jobs, rounds]))
        (pathlib.Path(work) / ".probe.py").write_text(PROBE)
        (pathlib.Path(work) / ".launch.c").write_text(LAUNCH)
        if lang == "rust":
            optimized = (common.EVAL / "compare/rust/check").read_text()
            (pathlib.Path(work) / ".fast").write_text(optimized.replace("rustc -O ", "rustc "))
        # The same rule as in compare/sugu/run.
        several = any(line.startswith("import ") and not line.startswith("import std::") for line in files.get("main.sg", "").splitlines())
        command = (f"export XDG_CACHE_HOME=/tmp/cache PROGRAM={'.' if several else 'main.sg'}; cc -O1 -o /tmp/launch .launch.c && "
                   f"{prepare or 'true'} && taskset -c {core} python3 .probe.py")
        status, out, err = compare.shell(work, lang, version, command, 900)
    if status != 0:
        raise SystemExit(f"{lang}: {err[-600:] or out[-600:]}")
    return json.loads(out.splitlines()[-1])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="+")
    parser.add_argument("--version", default="7fda342", help="the commit of the Sugu compiler")
    parser.add_argument("--rounds", type=int, default=7)
    parser.add_argument("--core", type=int, default=10)
    parser.add_argument("--json", metavar="FILE", help="also write every median here")
    args = parser.parse_args()
    median = lambda rows, at: statistics.median(row[at] for row in rows)
    middle = statistics.geometric_mean
    everything = {}
    for name, by_lang in sorted(programs(args.files).items()):
        missing = [lang for lang in compare.LANGS if lang not in by_lang]
        if missing:
            print(f"- {name}: left out, no complete program in {', '.join(missing)}")
            continue
        task = compare.Task(name)
        text = lambda case: case["input"] if task.meta["input"] == "text" else json.dumps(case["input"])
        # The largest input shows the work, the smallest mostly how long starting takes.
        order = sorted(task.cases, key=lambda n: len(text(task.cases[n])))
        chosen = {"smallest": order[0], "largest": order[-1]}
        inputs = {f".{size}": text(task.cases[case]) for size, case in chosen.items()}
        rows = {}
        for lane, (lang, prepare, command) in LANES.items():
            for index, files in enumerate(by_lang[lang]):
                jobs = [[size, command, f".{size}", None] for size in chosen]
                rows.setdefault(lane, []).append(probe(lang, args.version, files | inputs, jobs, prepare, args.rounds, args.core))
        for lane, (lang, command, clean, runs) in BUILDS.items():
            for files in by_lang[lang]:
                rows.setdefault(lane, []).append(probe(lang, args.version, files | inputs, [["build", command, ".smallest" if runs else None, clean]], None, min(args.rounds, 5), args.core))
        everything[name] = {lane: [{job: [median(r, 0), median(r, 1), median(r, 2)] for job, r in one.items()} for one in runs] for lane, runs in rows.items()}
        sizes = {size: len(text(task.cases[case])) for size, case in chosen.items()}
        print(f"\n**{name}**, inputs of {sizes['smallest']:,} and {sizes['largest']:,} bytes. Programs: " + ", ".join(f"{len(by_lang[lang])} {lang}" for lang in compare.LANGS) + "\n")
        print("| | Smallest input | Largest input | Memory, largest |\n| --- | ---: | ---: | ---: |")
        for lane in LANES:
            at = lambda job, what: middle([one[job][what] for one in everything[name][lane]])
            print(f"| {lane} | {1000 * at('smallest', 0):.0f} ms | {1000 * at('largest', 0):.0f} ms | {at('largest', 2):.0f} MiB |")
        print("\n| Compiling | |\n| --- | ---: |")
        for lane in BUILDS:
            print(f"| {lane} | {1000 * middle([one['build'][0] for one in everything[name][lane]]):.0f} ms |")
    if everything:
        print(f"\n**All {len(everything)} tasks**, geometric mean, every task counts the same\n\n| | Smallest input | Largest input | Memory, largest |\n| --- | ---: | ---: | ---: |")
        for lane in LANES:
            at = lambda job, what: middle([middle([one[job][what] for one in runs[lane]]) for runs in everything.values()])
            print(f"| {lane} | {1000 * at('smallest', 0):.0f} ms | {1000 * at('largest', 0):.0f} ms | {at('largest', 2):.0f} MiB |")
        print("\n| Compiling | |\n| --- | ---: |")
        for lane in BUILDS:
            print(f"| {lane} | {1000 * middle([middle([one['build'][0] for one in runs[lane]]) for runs in everything.values()]):.0f} ms |")
    if args.json:
        pathlib.Path(args.json).write_text(json.dumps(everything, indent=1))


if __name__ == "__main__":
    sys.exit(main())
