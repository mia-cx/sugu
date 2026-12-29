#!/usr/bin/env python3
"""Agent token-cost eval: the same small programs in Sugu, Lua, Rust and TypeScript.

An agent gets a task, replies with a whole program, and sees the compiler error or the
first wrong output line until it passes or runs out of attempts. Every token in that
loop counts, including the language reference.
"""

import argparse
import concurrent.futures
import datetime
import json
import sys

import common
from common import EVAL, EXT, ROOT, Work, ask, compare, extract, sandbox

TASKS = EVAL / "tasks"
# `sugu` gets the short reference, `sugu-alpha` the language section of docs/alpha.md,
# and `sugu-none` only the language's name and its error messages.
ARMS = ("sugu", "sugu-alpha", "sugu-none", "lua", "rust", "typescript")

COMMON = (
    "You write complete single-file programs. The program reads no input and "
    "writes to standard output. Reply with exactly one fenced code block that "
    "holds the whole program, and nothing else.\n\n"
)
TOOLCHAINS = {
    "lua": "Write Lua 5.4. It runs with `lua program.lua`.",
    "rust": "Write Rust (edition 2021, standard library only). It builds with "
            "`rustc --edition 2021 program.rs` and then runs.",
    "typescript": "Write TypeScript. It is checked with `tsc --strict` and runs in Node by removing its types, "
                  "so `enum`, namespaces and constructor parameter properties are not allowed.",
    "sugu": "Write Sugu, a new language. It runs with `sugu run program.sg`.",
}


def system_prompt(arm):
    lang = arm.split("-")[0]
    text = COMMON + TOOLCHAINS[lang]
    if arm == "sugu":
        text += "\n\n" + common.reference("core", "program")
    if arm == "sugu-alpha":
        alpha = (ROOT / "docs/alpha.md").read_text()
        example = (ROOT / "examples/fizzbuzz.sg").read_text()
        text += (" This is its complete reference.\n\n"
                 + alpha[alpha.index("## Language"): alpha.index("## Implementation")]
                 + "\n## Example\n\n```sugu\n" + example + "```")
    return text


def run(lang, source):
    """Return (exit status, stdout, stderr) for one program."""
    name = f"program.{EXT[lang]}"
    files = {name: source, "package.json": '{"type":"module"}'} if lang == "typescript" else {name: source}
    command = {
        "sugu": f"/opt/sugu/sugu run {name}",
        "lua": f"/opt/lua/lua {name}",
        "rust": f"rustc --edition 2021 -o /tmp/program {name} && timeout 10 /tmp/program",
        "typescript": f"{' '.join(common.TSC)} --moduleDetection force {name} && timeout 10 node {name}",
    }[lang]
    with Work(files) as work:
        return sandbox(work, ["/bin/bash", "-c", command], 120 if lang in ("rust", "typescript") else 10)


def judge(lang, source, expected):
    """Return None when the program passes, else feedback for the agent."""
    status, out, err = run(lang, source)
    if status != 0:
        # tsc writes its messages to stdout.
        message = err if err.strip() or lang != "typescript" else out
        return f"The program failed (exit status {status}):\n```\n{message[-2000:]}\n```"
    return compare(out, expected)


def attempt(task, arm, trial, args):
    lang = arm.split("-")[0]
    expected = (TASKS / task / "expected.txt").read_text()
    conversation = [{"role": "user", "content": (TASKS / task / "task.md").read_text()}]
    record = {"task": task, "lang": arm, "trial": trial, "model": args.model, "passed": False,
              "attempts": 0, "requests": [], "feedback": [], "replies": []}
    for _ in range(args.max_attempts):
        content, reply, tokens = ask(args.model, system_prompt(arm), conversation, args.effort)
        record["attempts"] += 1
        record["requests"].append(tokens)
        record["replies"].append(reply)
        feedback = judge(lang, extract(reply), expected)
        if feedback is None:
            record["passed"] = True
            break
        record["feedback"].append(feedback)
        conversation += [
            {"role": "assistant", "content": content},
            {"role": "user", "content": feedback + "\n\nReply with the whole corrected program."},
        ]
    return record


def self_test(tasks, jobs):
    """Every reference solution passes in every language."""
    def check(task, lang):
        source = (TASKS / task / f"solution.{EXT[lang]}").read_text()
        return judge(lang, source, (TASKS / task / "expected.txt").read_text())

    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        futures = {f"{lang} {task}": pool.submit(check, task, lang) for task in tasks for lang in EXT}
        problems = {label: future.result() for label, future in futures.items()}
    for label, problem in problems.items():
        print(f"{'FAIL' if problem else 'ok  '} {label}" + (f": {problem}" if problem else ""))
    return not any(problems.values())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", default="claude-haiku-5-5")
    parser.add_argument("--effort", default="medium")
    parser.add_argument("--langs", default=",".join(ARMS))
    parser.add_argument("--tasks", default="", help="comma-separated task names; default all")
    parser.add_argument("--trials", type=int, default=1)
    parser.add_argument("--max-attempts", type=int, default=3)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--self-test", action="store_true", help="check the reference solutions; no API calls")
    args = parser.parse_args()

    tasks = args.tasks.split(",") if args.tasks else sorted(p.name for p in TASKS.iterdir() if p.is_dir())
    common.build_tools()
    if args.self_test:
        raise SystemExit(0 if self_test(tasks, args.jobs) else 1)
    common.RESULTS.mkdir(exist_ok=True)
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    out = common.RESULTS / f"programs-{stamp}-{args.model}.jsonl"
    jobs = [(t, arm, n) for t in tasks for arm in args.langs.split(",") for n in range(1, args.trials + 1)]
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool, open(out, "w") as file:
        futures = {pool.submit(attempt, *job, args): job for job in jobs}
        for future in concurrent.futures.as_completed(futures):
            try:
                record = future.result()
            except Exception as error:  # A run that the API stopped is not a result.
                print(f"skipped {futures[future]}: {error}", file=sys.stderr)
                continue
            file.write(json.dumps(record) + "\n")
            file.flush()
            print(f"{record['task']} {record['lang']}: {record['attempts']} attempts, passed {record['passed']}")
    print(f"Wrote {out.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
