#!/usr/bin/env python3
"""Whether a change to Sugu saves agents tokens, on small changes to existing code.

Each task runs with Sugu from before the change and with today's, with the same starter and
hidden check, and with Rust and TypeScript for a second table. Everything the agent reads and
writes counts, also the guide, compiler messages, repairs and runs that failed. Different
tasks use different versions from before, so the results stay apart by task.

`sugu-guide` is the compiler of December 31 with the guide it ships, as `sugu guide` prints
it. The other two Sugu arms get a guide written for this eval, which describes the same
language at two moments. `sugu-short` has the shorter guide that replaces the shipped one.
So `sugu-guide` against `sugu-now` compares guides more than languages.

Three of the tasks were chosen because they need what is new. So the first table shows what
the change can save, not what it saves on average. `fix-undo` needs none of it and shows what
the longer guide costs.
"""

import argparse
import concurrent.futures
import datetime
import json
import random
import re
import sys

import common
import edits
from common import RESULTS, Work, ask, compare, sandbox

edits.today = True
NOW = "344b0c7"
GUIDE = "f0ff3c7"
# What `reference/today.md` calls each version at the start of a line.
MARKS = {"c869368": "a", "df771e9": "b", NOW: "c"}
ARMS = ("sugu-before", "sugu-now", "sugu-guide", "sugu-short", "rust", "typescript")
TASKS = ("rank-issues", "test-times", "report-errors", "fix-undo")


class Case:
    """One task in one arm."""

    def __init__(self, name, arm):
        self.name, self.arm, self.folder = name, arm, edits.TODAY / "tasks" / name
        self.lang = arm.split("-")[0]
        self.meta = json.loads((self.folder / "task.json").read_text())
        self.version = {"sugu-before": self.meta.get("before", "c869368"), "sugu-guide": GUIDE, "sugu-short": GUIDE}.get(arm, NOW)
        self.path = edits.path_of(self.lang, self.meta["edit"])
        own = self.folder / self.lang
        api = own / "api.txt"
        lines = "\n".join(f"- {line}" for line in api.read_text().splitlines()) if api.exists() else ""
        self.text = (self.folder / "task.md").read_text().replace("{api}", lines)
        self.expected = (self.folder / "expected.txt").read_text()
        wanted = self.meta.get("modules", edits.TODAY_MODULES)
        self.files = edits.base(self.lang) if wanted else {}
        self.files = {path: self.files[path] for path in (edits.path_of(self.lang, m) for m in wanted)}
        if (own / "start.edits").exists():
            self.files = edits.apply(self.files, edits.parse_edits((own / "start.edits").read_text()))
        older = own / "before.edits"
        fix = older if arm == "sugu-before" and older.exists() else own / "solution.edits"
        self.solution = edits.apply(self.files, edits.parse_edits(fix.read_text()))
        self.check = (own / f"check.{common.EXT[self.lang]}").read_text()

    def sugu(self, files, *command, timeout=30):
        with Work(files) as work:
            return sandbox(work, [f"/opt/sugu/sugu-{self.version}", *command], timeout)

    def messages(self, files):
        """What the compiler says, or None if it says nothing."""
        if self.lang != "sugu":
            text = edits.compile_project(self.lang, files)
        else:
            status, _, err = self.sugu({**files, "main.sg": "fn main() {}\n"}, "check", ".")
            text = None if status == 0 else err.strip() or f"exit status {status}"
        return text and "\n".join(text.splitlines()[:40])[:6000]

    def judge(self, files):
        if self.lang == "sugu":
            status, out, err = self.sugu({**files, "main.sg": self.check}, "run", ".", timeout=60)
        else:
            status, out, err = edits.run_check(self.lang, files, self.check)
        if status != 0:
            return f"check failed: {(err or out)[-1500:]}"
        difference = compare(out, self.expected)
        return f"wrong result: {difference}" if difference else None

    def interfaces(self, modules):
        if not modules or self.lang != "sugu":
            return edits.interfaces(self.lang, self.files, modules) if modules else {}
        status, out, err = self.sugu({**self.files, "main.sg": "fn main() {}\n"}, "interface", ".")
        assert status == 0, err
        found = re.split(r"(?m)^// (?:\./)?(\S+)\.sg\n", out)
        found = dict(zip(found[1::2], found[2::2]))
        return {m: found[m].strip() for m in modules}

    def reference(self):
        """The guide for this version, and the library modules that the starter imports or
        the task names. Never what a solution uses."""
        if self.lang != "sugu":
            return ""
        if self.arm == "sugu-guide":
            status, out, err = self.sugu({}, "guide")
            assert status == 0, err
            lines, own = [out.strip()], ""
        elif self.arm == "sugu-short":
            lines, own = [common.reference("short").strip()], ""
        else:
            lines, own = [], common.reference("today")
        for line in own.splitlines():
            only = re.match(r"([abc]+)\|", line)
            if not only or MARKS[self.version] in only[1]:
                lines.append(line[only.end():] if only else line)
        imported = re.findall(r"(?m)^import std::(\w+)", self.files.get(self.path, ""))
        for module in sorted({*imported, *self.meta.get("std", [])}):
            status, out, err = self.sugu({}, "interface", "--no-docs", f"std::{module}")
            assert status == 0, err
            lines += ["", out.strip()]
        return "\n".join(lines) + "\n"

    def system(self):
        lang = self.lang
        text = edits.PROTOCOL.format(name=edits.NAMES[lang], path=edits.path_of(lang, "example")) + edits.NOTES[lang]
        return text + ("\n" + self.reference() if lang == "sugu" else "")

    def prompt(self):
        parts = [self.text + "\n", "The file to change, " + edits.fenced(self.path, self.files[self.path])]
        shown = self.interfaces(self.meta["deps"])
        if shown:
            parts.append("It can use these modules.\n\n")
        parts += [edits.fenced(edits.path_of(self.lang, m), text, ", public interface only") for m, text in shown.items()]
        return "".join(parts).strip()


def attempt(case, trial, args):
    text = {"type": "text", "text": case.prompt(), "cache_control": {"type": "ephemeral"}}
    conversation, head, files = [{"role": "user", "content": [text]}], case.system(), dict(case.files)
    record = {"task": case.name, "arm": case.arm, "version": case.version if case.lang == "sugu" else None,
              "trial": trial, "model": args.model, "requests": [], "feedback": [], "replies": [], "outcome": "never compiled"}
    for _ in range(args.max_attempts):
        content, reply, tokens = ask(args.model, head, conversation, args.effort)
        record["requests"].append(tokens)
        record["replies"].append(reply)
        try:
            files = edits.apply(files, edits.parse_edits(reply), case.path)
            found = case.messages(files)
            feedback = found and f"The compiler says:\n\n```\n{found}\n```\n\nReply with edits that fix this."
        except ValueError as error:
            feedback = str(error)
        if feedback is None:
            record["outcome"] = case.judge(files) or "passed"
            break
        record["feedback"].append(feedback)
        conversation += [{"role": "assistant", "content": content}, {"role": "user", "content": feedback}]
    return record


def self_test(cases, jobs):
    """Every starter compiles and fails its check, and every known fix passes. No API calls."""
    def problem(case):
        said = case.messages(case.files)
        if said:
            return f"the starter doesn't compile: {said}"
        if not case.judge(case.files):
            return "the starter already passes"
        said = case.messages(case.solution) or case.judge(case.solution)
        if said:
            return f"the known fix fails: {said}"
        missing = [m for m, text in case.interfaces(case.meta["deps"]).items() if text not in case.prompt()]
        return f"nothing shown for {missing}" if missing else None

    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        found = list(pool.map(problem, cases))
    for case, text in zip(cases, found):
        print(f"{'FAIL' if text else 'ok  '} {case.name} {case.arm} {case.version if case.lang == 'sugu' else ''}" + (f": {text}" if text else ""))
    return not any(found)


def report(path, reference):
    """A row for each task and arm. `reference` has the tokens of each guide, if counted."""
    records = [json.loads(line) for line in open(path)]
    stopped = [r for r in records if r["outcome"].startswith("stopped: ")]
    if stopped:
        print(f"**{len(stopped)} of {len(records)} runs were stopped from outside. Run them again before you compare.**\n")
        records = [r for r in records if r not in stopped]
    price_in, price_read, price_out = common.PRICES[records[0]["model"]]
    price = {"input": price_in, "cache_write": 1.25 * price_in, "cache_read": price_read, "output": price_out}
    print("| Task | Arm | Correct | First try | Tokens per correct change | Without guide | Written | Cents per run |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    spent = 0
    for task in TASKS:
        for arm in ARMS:
            runs = [r for r in records if (r["task"], r["arm"]) == (task, arm)]
            if not runs:
                continue
            passed = [r for r in runs if r["outcome"] == "passed"]
            requests = [q for r in runs for q in r["requests"]]
            total = sum(q["input"] + q["cache_write"] + q["cache_read"] + q["output"] for q in requests)
            guide = reference.get(f"{task} {arm}", 0) * len(requests)
            cost = sum(q[kind] * each_price for q in requests for kind, each_price in price.items()) / 1e6
            spent += cost
            each = lambda n: f"{round(n / len(passed)):,}" if passed else "none"
            first = sum(len(r["requests"]) == 1 for r in passed)
            print(f"| {task} | {arm} | {len(passed)} of {len(runs)} | {first} | {each(total)} | {each(total - guide)} | "
                  f"{each(sum(q['output'] for q in requests))} | {100 * cost / len(runs):.2f} |")
    print(f"\n{len(records)} runs, {sum(len(r['requests']) for r in records)} requests, ${spent:.2f}.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tasks", default=",".join(TASKS))
    parser.add_argument("--arms", default=",".join(ARMS))
    parser.add_argument("--model", default="claude-haiku-5-5")
    parser.add_argument("--effort", default="medium")
    parser.add_argument("--trials", type=int, default=5)
    parser.add_argument("--max-attempts", type=int, default=4)
    parser.add_argument("--max-requests", type=int, default=common.MAX_REQUESTS, help="for this model, with all earlier evals")
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--self-test", action="store_true", help="check tasks and fixes; no API calls")
    parser.add_argument("--show", action="store_true", help="print the prompts; no API calls")
    parser.add_argument("--report", metavar="FILE", help="tables for the results in this file")
    args = parser.parse_args()
    cases = [Case(task, arm) for task in args.tasks.split(",") for arm in args.arms.split(",")]
    if args.self_test:
        raise SystemExit(0 if self_test(cases, args.jobs) else 1)
    if args.show:
        for case in cases:
            print(f"######## {case.name} {case.arm}\n{case.system()}\n---- user\n{case.prompt()}\n")
        return
    if args.report:
        return report(args.report, {f"{c.name} {c.arm}": common.count(args.model, c.reference()) for c in cases if c.lang == "sugu"})
    ledger = RESULTS / "ledger.json"
    used = json.loads(ledger.read_text()).get(args.model, 0) if ledger.exists() else 0
    worst = len(cases) * args.trials * args.max_attempts
    if used + worst > args.max_requests:
        raise SystemExit(f"This can take {worst} requests, and {used} of {args.max_requests} are used. Nothing was sent.")
    common.MAX_REQUESTS = args.max_requests
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    RESULTS.mkdir(exist_ok=True)
    out = RESULTS / f"pilot-{stamp}-{args.model}.jsonl"
    jobs = [(case, trial) for case in cases for trial in range(1, args.trials + 1)]
    # Neither version gets the busier hour of the API.
    random.Random(stamp).shuffle(jobs)
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool, open(out, "w") as file:
        futures = {pool.submit(attempt, *job, args): job for job in jobs}
        for future in concurrent.futures.as_completed(futures):
            case, trial = futures[future]
            try:
                record = future.result()
            except Exception as error:
                # It stays in the file, so that nobody takes the others for all of them.
                record = {"task": case.name, "arm": case.arm, "trial": trial, "model": args.model,
                          "requests": [], "outcome": f"stopped: {error}"}
            file.write(json.dumps(record) + "\n")
            file.flush()
            print(f"{case.name} {case.arm} #{trial}: {len(record['requests'])} attempts, {record['outcome'][:120]!r}")
    print(f"Wrote {out}")


if __name__ == "__main__":
    main()
