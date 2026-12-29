#!/usr/bin/env python3
"""Check eval tasks against the rules in eval/AUTHORING.md.

    check.py                        check every task next to this file
    check.py 003 020                check these tasks
    check.py 003 --solution DIR     run DIR/main.py against the cases of task 003
    check.py 003 --solution DIR --followup    the same after the follow-up
    check.py --tasks DIR            check another folder of tasks
"""

import argparse
import json
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from shutil import copytree

HANG_SECONDS = 10  # for cases without a stated limit
STARTUP_SECONDS = 5  # starting Python and decoding the input don't count towards a limit
MEMORY_BYTES = 4 << 30
KINDS, SIZES = ("new", "change", "repair"), ("small", "medium", "large")
NEEDS = {"shared-callers", "cancel-cleanup", "non-ascii-malformed", "slow-method-fails"}
LANGUAGES = re.compile(r"\b(Python|TypeScript|JavaScript|Rust|Golang|Sugu)\b")

# Runs in the solution's folder: reads the input, prints [seconds, output].
WORKER = f"""
import json, resource, sys, time
resource.setrlimit(resource.RLIMIT_AS, ({MEMORY_BYTES}, {MEMORY_BYTES}))
value = json.load(sys.stdin)
from main import solve
start = time.perf_counter()
output = solve(value)
print(json.dumps([time.perf_counter() - start, output]))
"""


def same(a, b):
    """Compare JSON values. 1 equals 1.0, but not true."""
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(same(a[k], b[k]) for k in a)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(map(same, a, b))
    return isinstance(a, bool) == isinstance(b, bool) and a == b


def matches(output, expected, form):
    if form == "text":
        return isinstance(output, str) and output.removesuffix("\n") == expected.removesuffix("\n")
    return same(output, expected)


def load_cases(folder):
    """Read cases.json, filling in the inputs that generate.py makes."""

    def unique(pairs):
        found = dict(pairs)
        if len(found) != len(pairs):
            raise ValueError(f"{folder}: a key appears twice: {[k for k, _ in pairs]}")
        return found

    cases = json.loads((folder / "cases.json").read_text(), object_pairs_hook=unique)
    for name, case in cases.items():
        if case.pop("generate", False):
            script = f"import json, generate; print(json.dumps(generate.generate({name!r})))"
            made = subprocess.run([sys.executable, "-Bc", script], cwd=folder, capture_output=True, text=True, check=True)
            case["input"] = json.loads(made.stdout)
    return cases


def run_case(solution, case, form, limit_ms):
    """Return None when the case passes, otherwise what went wrong."""
    limit = limit_ms / 1000 if limit_ms else HANG_SECONDS
    try:
        done = subprocess.run(
            [sys.executable, "-Bc", WORKER], cwd=solution, input=json.dumps(case["input"]),
            capture_output=True, text=True, timeout=limit + STARTUP_SECONDS,
        )
    except subprocess.TimeoutExpired:
        return "stopped at the time limit"
    if done.returncode:
        return (done.stderr.strip().splitlines() or ["crashed"])[-1]
    try:
        seconds, output = json.loads(done.stdout)
    except ValueError:
        return "printed something of its own"
    if seconds > limit:
        return f"took {seconds:.1f} s, limit {limit:g} s"
    if not matches(output, case["expected"], form):
        return f"expected {json.dumps(case['expected'])[:300]}\n      got      {json.dumps(output)[:300]}"
    return None


def failures(solution, cases, task):
    with ThreadPoolExecutor(4) as pool:
        results = pool.map(lambda n: run_case(solution, cases[n], task["output"], task["limits"].get(n)), cases)
        return {name: why for name, why in zip(cases, results) if why}


def after_followup(task, cases, later):
    return {n: c for n, c in cases.items() if n not in task["followup"]["replaces"]} | later


def table_row(folder, task):
    author = "GPT-6.3 Astra" if int(folder.name[:3]) % 2 else "Claude Opus 5.6"
    needs = ", ".join(task["needs"])
    return f"| [{folder.name}]({folder.name}/brief.md) | {author} | {task['kind']} | {task['size']} | {task['area']} | {needs} |"


def structure_problems(folder, task, cases, later):
    needed = ["brief.md", "followup.md", "solve.md", "oracle/main.py", "followup-oracle/main.py", "mutants/caught.json"]
    if task["kind"] != "new":
        needed += ["contract.md", "start/python/main.py"]
    yield from (f"{name} is missing" for name in needed if not (folder / name).is_file())

    first, added = task["requirements"], task["followup"]["requirements"]
    if task["kind"] not in KINDS or task["size"] not in SIZES or task["area"] not in range(1, 11):
        yield "kind, size or area is unknown"
    if not set(task["needs"]) <= NEEDS:
        yield f"needs must come from {sorted(NEEDS)}"
    if not 3 <= len(first) <= 10 or any(r["weight"] not in (1, 2, 3) for r in (first | added).values()):
        yield "a task has 3 to 10 requirements, each with a weight from 1 to 3"
    if {c["requirement"] for c in cases.values()} != set(first):
        yield "the cases and the requirements don't cover each other"
    named_later = {c["requirement"] for c in later.values()}
    if not set(added) <= named_later <= set(first | added):
        yield "the follow-up's cases and requirements don't cover each other"
    if cases.keys() & later.keys():
        yield "a follow-up case reuses the name of an earlier case"
    if not set(task["followup"]["replaces"]) <= cases.keys() or not task["limits"].keys() <= (cases | later).keys():
        yield "replaces or limits names a case that doesn't exist"

    brief = (folder / "brief.md").read_text()
    if found := LANGUAGES.search(brief + (folder / "followup.md").read_text()):
        yield f"the brief names a language: {found[0]}"
    blocks = re.findall(r"^```\w*\n(.*?)^```$", brief, re.M | re.S)
    examples = [c for n, c in cases.items() if n.startswith("example-")]
    if not 2 <= len(examples) <= len(cases) * 2 / 3:
        yield "needs at least two example- cases, and at least a third others"
    for case in examples:
        for side, form in (("input", task["input"]), ("expected", task["output"])):
            if not any(shows(block, case[side], form) for block in blocks):
                yield f"the brief doesn't show the {side} {json.dumps(case[side])[:80]}"


def shows(block, value, form):
    if form == "text":
        return block.removesuffix("\n") == value.removesuffix("\n")
    try:
        return same(json.loads(block), value)
    except ValueError:
        return False


def check(folder):
    """Yield every problem with one task."""
    task = json.loads((folder / "task.json").read_text())
    cases, later = load_cases(folder / "cases"), load_cases(folder / "followup-cases")
    problems = list(structure_problems(folder, task, cases, later))
    yield from problems
    if any("missing" in p for p in problems):
        return
    if table_row(folder, task) not in (folder.parent / "README.md").read_text().splitlines():
        yield f"README.md needs the row {table_row(folder, task)}"

    for name, active in (("oracle", cases), ("followup-oracle", after_followup(task, cases, later))):
        for case, why in failures(folder / name, active, task).items():
            yield f"{name} fails {case}: {why}"

    if task["kind"] != "new":
        listed = re.findall(r"^fails = (\[.*\])$", (folder / "contract.md").read_text(), re.M)
        failed = failures(folder / "start/python", cases, task)
        if len(listed) != 1 or set(json.loads(listed[0])) != failed.keys() or not failed:
            yield f"contract.md must list the cases the starter fails: {json.dumps(list(failed))}"

    caught = json.loads((folder / "mutants/caught.json").read_text())
    if len(caught) < 3 or caught.keys() != {p.name for p in (folder / "mutants").glob("*.patch")}:
        yield "needs at least three patches in mutants/, all listed in caught.json"
        return
    for patch, expected in caught.items():
        with tempfile.TemporaryDirectory() as scratch:
            copytree(folder / "oracle", scratch, dirs_exist_ok=True)
            applied = subprocess.run(["git", "apply", str((folder / "mutants" / patch).resolve())], cwd=scratch, capture_output=True, text=True)
            if applied.returncode:
                yield f"{patch} doesn't apply: {applied.stderr.strip()}"
                continue
            failed = failures(Path(scratch), cases, task)
        if set(expected) != failed.keys() or not 0 < len(failed) < len(cases):
            yield f"{patch} must fail some cases, and caught.json must list them: {json.dumps(list(failed))}"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("numbers", nargs="*")
    parser.add_argument("--tasks", type=Path, default=Path(__file__).parent)
    parser.add_argument("--solution", type=Path)
    parser.add_argument("--followup", action="store_true")
    options = parser.parse_args()
    folders = [f for f in sorted(options.tasks.glob("[0-9][0-9][0-9]-*")) if not options.numbers or f.name[:3] in options.numbers]
    if not folders:
        parser.error("no such task")

    bad = 0
    for folder in folders:
        if options.solution:
            task, cases = json.loads((folder / "task.json").read_text()), load_cases(folder / "cases")
            if options.followup:
                cases = after_followup(task, cases, load_cases(folder / "followup-cases"))
            failed = failures(options.solution, cases, task)
            problems = [f"{name} ({cases[name]['requirement']}): {why}" for name, why in failed.items()]
            print(f"{folder.name}: {len(cases) - len(failed)} of {len(cases)} cases pass")
        else:
            problems = list(check(folder))
            print(f"{folder.name}: {'ok' if not problems else 'PROBLEMS'}", flush=True)
        for problem in problems:
            print(f"  - {problem}")
        bad += bool(problems)
    if not options.solution:
        print(f"{len(folders) - bad} of {len(folders)} tasks are fine")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
