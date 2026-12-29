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
import os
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

# Runs in the solution's folder: reads the input, prints [seconds, output]. It counts processor
# time, so that a busy machine doesn't matter.
WORKER = f"""
import json, resource, sys, time
resource.setrlimit(resource.RLIMIT_AS, ({MEMORY_BYTES}, {MEMORY_BYTES}))
value = json.load(sys.stdin)
from main import solve
start = time.process_time()
output = solve(value)
print(json.dumps([time.process_time() - start, output]))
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


def read_json(path):
    """Reject duplicate names instead of silently dropping a case or requirement."""
    def unique(pairs):
        found = dict(pairs)
        if len(found) != len(pairs):
            raise ValueError(f"{path}: a key appears twice: {[k for k, _ in pairs]}")
        return found

    return json.loads(path.read_text(), object_pairs_hook=unique)


def load_cases(folder):
    """Read cases.json, filling in the inputs that generate.py makes."""
    cases = read_json(folder / "cases.json")
    for name, case in cases.items():
        if "generate" in case:
            if case.pop("generate") is not True or "input" in case:
                raise ValueError(f"{folder}/{name}: generate must be true and replace input")
            script = f"import json, generate; print(json.dumps(generate.generate({name!r})))"
            made = subprocess.run([sys.executable, "-Bc", script], cwd=folder, capture_output=True, text=True, check=True)
            case["input"] = json.loads(made.stdout)
    return cases


def run_case(solution, case, form, limit_ms, reference=False):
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
    if done.stderr or done.stdout.count("\n") != 1 or not done.stdout.startswith("["):
        return "printed something of its own"
    try:
        seconds, output = json.loads(done.stdout)
    except ValueError:
        return "printed something of its own"
    if seconds > limit:
        return f"took {seconds:.1f} s, limit {limit:g} s"
    if reference and limit_ms and seconds >= limit / 4:
        return f"reference took {seconds:.3f} s, must take less than {limit / 4:g} s"
    if not matches(output, case["expected"], form):
        return f"expected {json.dumps(case['expected'])[:300]}\n      got      {json.dumps(output)[:300]}"
    return None


def failures(solution, cases, task, reference=False):
    with ThreadPoolExecutor(4) as pool:
        results = pool.map(lambda n: run_case(solution, cases[n], task["output"], task["limits"].get(n), reference), cases)
        return {name: why for name, why in zip(cases, results) if why}


def after_followup(task, cases, later):
    return {n: c for n, c in cases.items() if n not in task["followup"]["replaces"]} | later


def table_row(folder, task, author="AUTHOR"):
    needs = ", ".join(task["needs"])
    return f"| [{folder.name}]({folder.name}/brief.md) | {author} | {task['kind']} | {task['size']} | {task['area']} | {needs} |"


def in_table(folder, task):
    """Whether README.md has the task's row, by whichever author."""
    row = re.escape(table_row(folder, task)).replace("AUTHOR", r"[^|]*[^|\s][^|]*")
    return re.search(f"^{row}$", (folder.parent / "README.md").read_text(), re.M)


def structure_problems(folder, task, cases, later):
    needed = ["brief.md", "followup.md", "solve.md", "oracle/main.py", "followup-oracle/main.py", "mutants/caught.json"]
    if task["kind"] != "new":
        needed += ["contract.md", "start/python/main.py"]
    missing = [name for name in needed if not (folder / name).is_file() or not (folder / name).stat().st_size]
    if missing:
        yield f"missing or empty: {', '.join(missing)}"
        return

    first, added = task["requirements"], task["followup"]["requirements"]
    if not isinstance(task["family"], str) or not task["family"].strip():
        yield "family must be a non-empty name"
    area = task["area"]
    if task["kind"] not in KINDS or task["size"] not in SIZES or type(area) is not int or area not in range(1, 11):
        yield "kind, size or area is unknown"
    if not isinstance(task["needs"], list) or not set(task["needs"]) <= NEEDS:
        yield f"needs must come from {sorted(NEEDS)}"
    for side, field in (("input", "input"), ("output", "expected")):
        if task[side] not in ("text", "json"):
            yield f"{side} must be text or json"
        for name, case in (cases | later).items():
            if field not in case or (task[side] == "text" and not isinstance(case[field], str)):
                yield f"{name} needs {field} in the declared format"
    if first.keys() & added.keys():
        yield "follow-up requirements must have new names"
    requirements = (first | added).values()
    weights = (r["weight"] for r in requirements)
    if not 3 <= len(first) <= 10 or any(type(w) is not int or w not in (1, 2, 3) for w in weights):
        yield "a task has 3 to 10 requirements, each with a weight from 1 to 3"
    if any(not isinstance(r.get("outcome"), str) or not r["outcome"].strip() for r in requirements):
        yield "every requirement needs an outcome"
    if {c["requirement"] for c in cases.values()} != set(first):
        yield "the cases and the requirements don't cover each other"
    named_later = {c["requirement"] for c in later.values()}
    if not later or not set(added) <= named_later <= set(first | added):
        yield "the follow-up's cases and requirements don't cover each other"
    if cases.keys() & later.keys():
        yield "a follow-up case reuses the name of an earlier case"
    replaces = task["followup"]["replaces"]
    if not isinstance(replaces, list) or not set(replaces) <= cases.keys() or not task["limits"].keys() <= (cases | later).keys():
        yield "replaces or limits names a case that doesn't exist"
    if any(type(ms) is not int or ms <= 0 for ms in task["limits"].values()):
        yield "limits must be positive whole milliseconds"
    if "slow-method-fails" in task["needs"] and not task["limits"].keys() & cases.keys():
        yield "slow-method-fails needs a timed case before the follow-up"

    brief = (folder / "brief.md").read_text()
    if found := LANGUAGES.search(brief + "\n" + (folder / "followup.md").read_text()):
        yield f"the brief names a language: {found[0]}"
    blocks = re.findall(r"^```\w*\n(.*?)^```$", brief, re.M | re.S)
    examples = [c for n, c in cases.items() if n.startswith("example-")]
    if not 2 <= len(examples) <= min(3, len(cases) * 2 / 3):
        yield "needs two or three example- cases, and at least a third others"
    pairs = list(zip(blocks, blocks[1:]))
    for case in examples:
        for pair in pairs:
            if shows(pair[0], case["input"], task["input"]) and shows(pair[1], case["expected"], task["output"]):
                pairs.remove(pair)
                break
        else:
            yield f"the brief needs the example input and answer together for {json.dumps(case['input'])[:80]}"


def shows(block, value, form):
    if form == "text":
        return matches(block, value, form) if isinstance(value, str) else False
    try:
        return same(json.loads(block), value)
    except ValueError:
        return False


def check(folder):
    """Yield every problem with one task."""
    task = read_json(folder / "task.json")
    cases, later = load_cases(folder / "cases"), load_cases(folder / "followup-cases")
    problems = list(structure_problems(folder, task, cases, later))
    yield from problems
    if problems:
        return
    if not in_table(folder, task):
        yield f"README.md needs the row {table_row(folder, task)}"

    for name, active in (("oracle", cases), ("followup-oracle", after_followup(task, cases, later))):
        for case, why in failures(folder / name, active, task, reference=True).items():
            yield f"{name} fails {case}: {why}"

    if task["kind"] != "new":
        listed = re.findall(r"^fails = (\[.*\])$", (folder / "contract.md").read_text(), re.M)
        failed = failures(folder / "start/python", cases, task)
        if len(listed) != 1 or set(json.loads(listed[0])) != failed.keys() or not failed:
            yield f"contract.md must list the cases the starter fails: {json.dumps(list(failed))}"

    caught = read_json(folder / "mutants/caught.json")
    if len(caught) < 3 or caught.keys() != {p.name for p in (folder / "mutants").glob("*.patch")}:
        yield "needs at least three patches in mutants/, all listed in caught.json"
        return
    if len({(folder / "mutants" / p).read_bytes() for p in caught}) != len(caught):
        yield "each mutant needs a distinct patch"
    for patch, expected in caught.items():
        with tempfile.TemporaryDirectory() as scratch:
            copytree(folder / "oracle", scratch, dirs_exist_ok=True)
            applied = subprocess.run(
                ["git", "apply", str((folder / "mutants" / patch).resolve())],
                cwd=scratch, capture_output=True, text=True,
                env={**os.environ, "GIT_CEILING_DIRECTORIES": str(Path(scratch).resolve().parent)},
            )
            if applied.returncode:
                yield f"{patch} doesn't apply: {applied.stderr.strip()}"
                continue
            failed = failures(Path(scratch), cases, task)
        if not isinstance(expected, list) or set(expected) != failed.keys() or not 0 < len(failed) < len(cases):
            yield f"{patch} must fail some cases, and caught.json must list them: {json.dumps(list(failed))}"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("numbers", nargs="*")
    parser.add_argument("--tasks", type=Path, default=Path(__file__).parent)
    parser.add_argument("--solution", type=Path)
    parser.add_argument("--followup", action="store_true")
    options = parser.parse_args()
    folders = [f for f in sorted(options.tasks.glob("[0-9][0-9][0-9]-*")) if not options.numbers or f.name[:3] in options.numbers]
    if not folders or set(options.numbers) - {f.name[:3] for f in folders}:
        parser.error("no such task")

    def examine(folder):
        """Return the line that sums up one task, and its problems."""
        if not options.solution:
            try:
                problems = list(check(folder))
            except (AttributeError, KeyError, TypeError, ValueError, OSError, subprocess.CalledProcessError) as error:
                problems = [f"invalid task: {error}"]
            return "PROBLEMS" if problems else "ok", problems
        task, cases = read_json(folder / "task.json"), load_cases(folder / "cases")
        if options.followup:
            cases = after_followup(task, cases, load_cases(folder / "followup-cases"))
        failed = failures(options.solution, cases, task)
        problems = [f"{name} ({cases[name]['requirement']}): {why}" for name, why in failed.items()]
        return f"{len(cases) - len(failed)} of {len(cases)} cases pass", problems

    bad = 0
    with ThreadPoolExecutor(3) as pool:
        for folder, (summary, problems) in zip(folders, pool.map(examine, folders)):
            print(f"{folder.name}: {summary}", flush=True)
            for problem in problems:
                print(f"  - {problem}")
            bad += bool(problems)
    if not options.solution:
        print(f"{len(folders) - bad} of {len(folders)} tasks are fine")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
