"""Times one edit at a time on a 500-module project. Prints Markdown tables.

Usage: python3 bench.py [runs]   (build with `cargo build --release` first)
Wall time covers the whole process: start, read every source, recheck, save, exit.
"""
import os, re, statistics, subprocess, sys, tempfile, time

RUNS = int(sys.argv[1]) if len(sys.argv) > 1 else 15
TOOL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "target/release/module-interface")
EDITS = ["private body", "comment", "new private function", "doc comment", "new exported function",
         "default value", "new parameter with a default", "changed parameter type", "new permission"]


def check(project, *flags):
    start = time.perf_counter()
    out = subprocess.run([TOOL, "check", project, "--quiet", *flags], capture_output=True, text=True, check=True).stdout
    wall = (time.perf_counter() - start) * 1e3
    fields = dict(re.findall(r"(\w+)=(\[[^]]*\]|\S+)", out))
    return wall, int(fields["rechecked"]), int(fields["errors"]), int(fields["peak"][:-2]) / 1024, fields


def show(samples):
    wall = [s[0] for s in samples]
    return f"{statistics.median(wall):.1f} ({min(wall):.1f}–{max(wall):.1f})"


load = lambda: " ".join(f"{x:.1f}" for x in os.getloadavg())
with tempfile.TemporaryDirectory() as root:
    project = os.path.join(root, "project")
    subprocess.run([TOOL, "gen", project, "500"], check=True)
    print(f"load before: {load()}, {os.cpu_count()} threads, {RUNS} runs, median (range)\n")
    print("| Full check | ms | peak MB |\n| --- | ---: | ---: |")
    for threads in ["1", "8"]:
        s = [check(project, "--fresh", "-j", threads) for _ in range(RUNS)]
        print(f"| {threads} thread(s) | {show(s)} | {max(x[3] for x in s):.0f} |")
        print(f"  phases of the last run: {s[-1][4]['phases']}, {s[-1][4]['lines']} lines", file=sys.stderr)
    s = [check(project) for _ in range(RUNS)]
    print(f"| nothing changed | {show(s)} | {max(x[3] for x in s):.0f} |")
    app = os.path.join(project, "src/app")
    imports = [m for f in os.listdir(app) for m in re.findall(r"import app::(\w+)\n", open(os.path.join(app, f)).read())]
    # A module that a fifth of the project imports, and an ordinary one.
    ordinary = next(m for m in (f"m{i}" for i in range(250, 500)) if imports.count(m) == 3)
    for target in ["m003", ordinary]:
        users = imports.count(target)
        print(f"\nEdits to {target}, imported by {users} modules\n")
        print("| Edit | rechecked by item | ms | errors | rechecked by module | ms |\n| --- | ---: | ---: | ---: | ---: | ---: |")
        for edit in EDITS:
            row = []
            for flags in [[], ["--by-module"]]:
                samples = []
                for _ in range(RUNS):
                    subprocess.run([TOOL, "edit", project, target, edit], check=True)
                    samples.append(check(project, *flags))
                    subprocess.run([TOOL, "edit", project, target, edit], check=True)
                    clean = check(project)
                    assert clean[2] == 0, clean
                assert len({x[1:3] for x in samples}) == 1
                row.append(samples)
            item, module = row
            assert item[0][2] == module[0][2]
            print(edit, "last run by item:", item[-1][4]["phases"], file=sys.stderr)
            print(f"| {edit} | {item[0][1]} | {show(item)} | {item[0][2]} | {module[0][1]} | {show(module)} |")
    print(f"\nload after: {load()}")
