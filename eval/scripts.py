#!/usr/bin/env python3
"""What a guide costs and what it is worth when an agent writes a new script.

Each task asks for a script and the exact command that runs it, so the flags are part of the
answer. The agent may ask for `sugu interface NAME`, as it could in a shell, and sees what the
compiler says about its script. Then the command runs once in the sandbox and must give the
expected output and exit status. Everything the agent reads and writes counts.

    python3 eval/scripts.py --self-test
    python3 eval/scripts.py --guides shipped=docs/for-agents.md,short=/tmp/short.md
"""

import argparse
import concurrent.futures
import datetime
import json
import pathlib
import random
import re
import shlex
import statistics

import common
from common import EVAL, RESULTS, Work, ask, sandbox

TASKS = sorted(p for p in (EVAL / "today/scripts").iterdir() if p.is_dir())
PROTOCOL = """You write a script in Sugu, a small language you may not know. Reply in one of two ways.

To look up calls first, reply only with one or more lines like these. You then see what they print.
LOOK UP sugu interface std::text

To answer, reply only with this:
COMMAND the exact command
FILE main.sg
```
the whole script
```

You will see compiler errors, if any, and can then reply again.

"""


def files_of(task):
    folder = task / "files"
    return {p.name: p.read_text() for p in folder.iterdir()} if folder.exists() else {}


def compiler(version, files, *command, stdin="", timeout=30):
    with Work({**files, ".stdin": stdin}) as work:
        line = shlex.join([f"/opt/sugu/sugu-{version}", *command]) + " < .stdin"
        return sandbox(work, ["/bin/sh", "-c", line], timeout)


def judge(version, task, command, script):
    """What is wrong with the answer, or None."""
    try:
        words = shlex.split(command)
    except ValueError as error:
        return f"unreadable command: {error}"
    if not words or words[0] != "sugu":
        return f"not a sugu command: {command}"
    stdin = (task / "stdin").read_text() if (task / "stdin").exists() else ""
    if len(words) > 2 and words[-2] == "<":
        # A shell would open this file. Where the task pipes its input, the name is the agent's own.
        name, words, files = words[-1], words[:-2], files_of(task)
        if name in files:
            stdin = files[name]
        elif not (task / "stdin").exists():
            return f"no such file: {name}"
    status, out, err = compiler(version, {**files_of(task), "main.sg": script}, *words[1:], stdin=stdin)
    if out != (task / "expected.txt").read_text():
        return f"wrong output {out[:200]!r}, stderr {err[:300]!r}"
    wanted = int((task / "status").read_text())
    return None if status == wanted else f"exit status {status}, not {wanted}"


def attempt(task, arm, guide, trial, args):
    head = PROTOCOL + guide
    text = {"type": "text", "text": (task / "task.md").read_text(), "cache_control": {"type": "ephemeral"}}
    talk = [{"role": "user", "content": [text]}]
    record = {"task": task.name, "arm": arm, "trial": trial, "model": args.model, "version": args.version,
              "requests": [], "looked_up": [], "feedback": [], "replies": [], "outcome": "never compiled"}
    for _ in range(args.max_attempts):
        try:
            content, reply, tokens = ask(args.model, head, talk, args.effort)
        except Exception as error:
            # What was paid for so far stays in the record.
            record["outcome"] = f"stopped: {error}"
            break
        record["requests"].append(tokens)
        record["replies"].append(reply)
        found = re.search(r"(?ms)^COMMAND (.+?)$.*?^FILE main\.sg\s*\n```\w*\n(.*?)^```", reply)
        names = re.findall(r"(?m)^LOOK UP sugu interface ((?:--no-docs )?[\w:]+)\s*$", reply)
        if found:
            quoted = re.match(r"`([^`]+)`", found[1].strip())
            command, script = quoted[1] if quoted else found[1].strip(), found[2]
            status, _, err = compiler(args.version, {"main.sg": script}, "check", "main.sg")
            if status == 0:
                record["outcome"] = judge(args.version, task, command, script) or "passed"
                break
            answer = f"The compiler says:\n\n```\n{err.strip()[:6000]}\n```\n\nReply with the whole answer again."
            record["feedback"].append(answer)
        elif names:
            record["looked_up"] += names
            shown = [f"$ sugu interface {n}\n" + "".join(compiler(args.version, {}, "interface", *n.split())[1:]) for n in names]
            answer = "\n".join(shown)
        else:
            answer = "Reply in one of the two forms."
            record["feedback"].append(answer)
        talk += [{"role": "assistant", "content": content}, {"role": "user", "content": answer}]
    return record


def report(path):
    records = [json.loads(line) for line in open(path)]
    stopped = [r for r in records if r["outcome"].startswith("stopped: ")]
    if stopped:
        print(f"**{len(stopped)} of {len(records)} runs were stopped from outside, after {sum(len(r['requests']) for r in stopped)} paid requests. Run them again before you compare.**\n")
        records = [r for r in records if r not in stopped]
    if not records:
        return
    price_in, price_read, price_out = common.PRICES[records[0]["model"]]
    spent = 0
    print("| Task | Guide | Correct | Requests | Looked up | Tokens per correct script | Written | Cents |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    arms = list(dict.fromkeys(r["arm"] for r in sorted(records, key=lambda r: r["arm"])))
    for task in [*sorted({r["task"] for r in records}), None]:
        for arm in arms:
            runs = [r for r in records if r["arm"] == arm and task in (None, r["task"])]
            if not runs:
                continue
            good = sum(r["outcome"] == "passed" for r in runs)
            asked = [q for r in runs for q in r["requests"]]
            total = sum(q["input"] + q["cache_write"] + q["cache_read"] + q["output"] for q in asked)
            cost = sum(q["input"] * price_in + q["cache_write"] * 1.25 * price_in + q["cache_read"] * price_read + q["output"] * price_out for q in asked) / 1e4
            spent += cost if task else 0
            each = lambda n: f"{round(n / good):,}" if good else "none"
            looked = statistics.mean(len(r["looked_up"]) for r in runs)
            print(f"| {task or 'all'} | {arm} | {good} of {len(runs)} | {len(asked) / len(runs):.1f} | {looked:.1f} | {each(total)} | {each(sum(q['output'] for q in asked))} | {cost / len(runs):.2f} |")
    print(f"\n{len(records)} runs, {spent:.1f} cents.")
    for r in records:
        if r["outcome"] != "passed":
            print(f"- {r['task']} {r['arm']} #{r['trial']}: {r['outcome'][:300]}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--guides", default="", help="NAME=FILE, separated by commas")
    parser.add_argument("--tasks", default=",".join(t.name for t in TASKS))
    parser.add_argument("--version", default="f0ff3c7")
    parser.add_argument("--model", default="claude-haiku-5-5")
    parser.add_argument("--effort", default="medium")
    parser.add_argument("--trials", type=int, default=5)
    parser.add_argument("--max-attempts", type=int, default=6)
    parser.add_argument("--max-requests", type=int, default=common.MAX_REQUESTS)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--report", metavar="FILE")
    args = parser.parse_args()
    if args.report:
        return report(args.report)
    if args.self_test:
        failed = False
        for task in TASKS:
            said = judge(args.version, task, (task / "command").read_text().strip(), (task / "solution.sg").read_text())
            empty = judge(args.version, task, "sugu main.sg", "fn main() {}\n")
            print(task.name, said or "ok", "" if empty else "BUT AN EMPTY SCRIPT PASSES")
            failed |= bool(said) or not empty
        raise SystemExit(failed)
    guides = dict(pair.split("=", 1) for pair in args.guides.split(","))
    guides = {name: pathlib.Path(path).read_text() for name, path in guides.items()}
    common.MAX_REQUESTS = args.max_requests
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    RESULTS.mkdir(exist_ok=True)
    out = RESULTS / f"scripts-{stamp}-{args.model}.jsonl"
    jobs = [(task, arm, guide, trial) for task in TASKS if task.name in args.tasks.split(',') for arm, guide in guides.items() for trial in range(1, args.trials + 1)]
    random.Random(stamp).shuffle(jobs)
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool, open(out, "w") as file:
        futures = {pool.submit(attempt, *job, args): job for job in jobs}
        for future in concurrent.futures.as_completed(futures):
            task, arm, _, trial = futures[future]
            try:
                record = future.result()
            except Exception as error:
                record = {"task": task.name, "arm": arm, "trial": trial, "model": args.model, "requests": [], "looked_up": [], "outcome": f"stopped: {error}"}
            file.write(json.dumps(record) + "\n")
            file.flush()
    report(out)
    print(out)


if __name__ == "__main__":
    main()
