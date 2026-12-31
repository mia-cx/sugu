#!/usr/bin/env python3
"""The pilot for docs/eval-plan.md: agents build the same programs in four languages.

An agent gets a brief that names no language, a folder, a shell without network and the same
budget in every language. It submits twice: when it thinks it is done, and after it was told to
look again. It never learns whether the hidden cases pass. Both answers are graded, and so is a
later change that a fresh agent makes to the last one.

    python3 eval/compare.py --self-test      # graders and toolchains; no API calls
    python3 eval/compare.py --show           # the prompts; no API calls
    python3 eval/compare.py --max-dollars 1
    python3 eval/compare.py --report FILE

The tasks are public practice tasks, so this shows whether the method works, and what a full
run costs. It is no evidence for or against a language.

It departs from the plan in four ways. The tasks are only new programs, because changes and
repairs have starting code in Python only. There is one model. Only Sugu comes with a local
reference. Rust gets `serde`, because it has no JSON of its own.

What differs between the languages, on purpose: `check` finds type errors in all but Python,
which only parses. Sugu's guide is part of the prompt and counts, and its reference lies in a
folder, because models don't know the language. Any exit status but 0 fails a case.

The practice rules count processor time without starting up. Here a case with a stated limit may
take that long by the clock plus five seconds, starting included. A case without one gets ten
plus five. The report counts the cases that were stopped.
"""

import argparse
import concurrent.futures
import datetime
import hashlib
import http.client
import json
import os
import pathlib
import random
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error

import common
from common import EVAL, PRICES, RESULTS, ROOT, Work, sandbox

sys.path.insert(0, str(EVAL / "practice"))
import check as rules  # noqa: E402

PRACTICE = EVAL / "practice"
# The tasks that start from nothing, by size. Changes and repairs have a start in Python only.
NEW = {"small": ["002-seed-tags", "007-bolt-credit", "019-bell-strips"],
       "medium": ["014-night-market", "015-tote-origin", "020-scarf-window"],
       "large": ["005-listening-booth", "008-print-room"]}
SEED = 45
_draw = random.Random(SEED)
TASKS = [name for size in NEW for name in sorted(_draw.sample(NEW[size], 2))]
LANGS = ("sugu", "rust", "typescript", "python")

# The same for every language. The later change gets half.
REQUESTS, OUTPUT_TOKENS, SECONDS = 40, 60_000, 1200
COMMAND_SECONDS, SHOWN = 60, 8000

SYSTEM = """You build a program in {name}. Work in the current folder with the `bash` tool. There is no network. Everything outside the current folder is read-only or temporary.

- The program starts in `{main}`. You may add other files.
- It reads the whole input from standard input and writes only the output to standard output. {form}
- `check` checks the program and must pass. `run < FILE` runs it as it will be judged.
- Hidden cases judge every requirement in the brief, also odd ones that its examples don't show.
- Call `submit` when you are done. You have at most {requests} replies and {tokens:,} tokens of output.

{notes}"""
FORMS = {
    ("json", "json"): "The input is one JSON value on one line. The output is one JSON value, whose spacing and order of keys don't matter.",
    ("text", "json"): "The input is plain text. The output is one JSON value, whose spacing and order of keys don't matter.",
    ("text", "text"): "The input and the output are plain text.",
    ("json", "text"): "The input is one JSON value on one line. The output is plain text.",
}
NOTES = {
    "python": "Python 3.13 with its standard library.",
    "typescript": "TypeScript 5.9 on Node 24, which runs it directly, so use only syntax that can be erased. `check` is strict about types. The packages are Node's own, with their types.",
    "rust": "Rust 1.97, edition 2024, with its standard library, `serde` 1.0.230 with `derive`, and `serde_json` 1.0.145. `check` builds with optimization.",
    "sugu": "Sugu, a small language you may not know. This is its guide. `/opt/docs` has the full reference in `alpha.md` and longer examples in `cookbook.md`.\n\n",
}
NAMES = {"python": "Python", "typescript": "TypeScript", "rust": "Rust", "sugu": "Sugu"}
MAIN = {"python": "main.py", "typescript": "main.ts", "rust": "main.rs", "sugu": "main.sg"}
AGAIN = "Recorded. Now read the brief again, line by line, and test what you haven't tested yet. Then call `submit` once more, whether or not you changed something."
TOOLS = [
    {"name": "bash", "description": "Runs a command in the current folder and shows its output and exit status.",
     "input_schema": {"type": "object", "properties": {"command": {"type": "string"}}, "required": ["command"]}},
    {"name": "submit", "description": "Hands in the program as it is in the current folder.",
     "input_schema": {"type": "object", "properties": {}}},
]


class Task:
    def __init__(self, name):
        self.folder = PRACTICE / name
        self.name = name
        self.meta = rules.read_json(self.folder / "task.json")
        self.brief = (self.folder / "brief.md").read_text()
        self.followup = (self.folder / "followup.md").read_text()
        self.cases = rules.load_cases(self.folder / "cases")
        self.later = rules.after_followup(self.meta, self.cases, rules.load_cases(self.folder / "followup-cases"))


def shell(work, lang, version, command, timeout, stdin=None):
    """Runs a command in the sandbox as the agent does."""
    setup = f"export PATH=/opt/compare/{lang}:$PATH; "
    if lang == "sugu":
        setup += f"mkdir -p /tmp/bin; ln -s /opt/sugu/sugu-{version} /tmp/bin/sugu; export PATH=/tmp/bin:$PATH; "
    if stdin is not None:
        (pathlib.Path(work) / ".stdin").write_text(stdin)
        command = f"{command} < .stdin"
    return sandbox(work, ["/bin/bash", "-c", setup + command], timeout)


def snapshot(work):
    """The files an agent left, without following links out of its folder."""
    files = {}
    for folder, names, found in os.walk(work, followlinks=False):
        names[:] = [n for n in names if not n.startswith(".") and n != "__pycache__"]
        for name in found:
            path = pathlib.Path(folder) / name
            if name.startswith(".") or path.is_symlink() or not path.is_file() or path.stat().st_size > 200_000:
                continue
            try:
                files[str(path.relative_to(work))] = path.read_text()
            except UnicodeDecodeError:
                pass
    return files


def grade(task, lang, version, files, later=False):
    """Which cases fail and why, and the weighted share of requirements whose cases all pass."""
    cases = task.later if later else task.cases
    needs = task.meta["requirements"] | (task.meta["followup"]["requirements"] if later else {})
    needs = {name: r["weight"] for name, r in needs.items() if any(c["requirement"] == name for c in cases.values())}
    with Work(files) as built:
        status, out, err = shell(built, lang, version, "check", 120)
        if status != 0:
            return {"score": 0.0, "complete": False, "failed": dict.fromkeys(cases, "does not compile"), "error": (err or out)[-1500:]}

        def one(name):
            case, limit = cases[name], task.meta["limits"].get(name)
            data = case["input"] if task.meta["input"] == "text" else json.dumps(case["input"])
            with tempfile.TemporaryDirectory(prefix="sugu-eval-") as own:
                shutil.copytree(built, own, dirs_exist_ok=True)
                # Starting up and reading the input don't count towards a limit.
                seconds = limit / 1000 if limit else rules.HANG_SECONDS
                status, out, err = shell(own, lang, version, "run", seconds + rules.STARTUP_SECONDS, data)
            if status is None:
                return "stopped at the time limit"
            if status != 0:
                return f"exit status {status}: {err.strip()[-300:]}"
            if task.meta["output"] == "json":
                try:
                    out = json.loads(out)
                except ValueError:
                    return f"not JSON: {out[:200]!r}"
            if not rules.matches(out, case["expected"], task.meta["output"]):
                return f"wrong: {str(out)[:200]}"

        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            failed = {name: why for name, why in zip(cases, pool.map(one, cases)) if why}
    lost = {cases[name]["requirement"] for name in failed}
    return {"score": sum(w for n, w in needs.items() if n not in lost) / sum(needs.values()), "complete": not failed, "failed": failed}


# ---- The agent ----

class Broke(Exception):
    """The next request could cost more than what is left."""


class Purse:
    """Never spends more than it holds, also with several agents at once. The most that a request
    can cost is set aside first, and what it didn't use comes back."""

    def __init__(self, dollars):
        self.left, self.held, self.changed = dollars, 0, threading.Condition()

    def reserve(self, body, written):
        """Waits while others may still give something back. Returns the sum and the seconds waited.
        `written` is what the model wrote so far, whose hidden thinking counts as input again."""
        fresh, _, out = PRICES[body["model"]]
        # A token is at least one byte. The rest is for what the API adds.
        tokens = min(len(json.dumps(body)) + written + 4000, 1_000_000)
        most = (tokens * 1.25 * fresh + body["max_tokens"] * out) * dear(tokens) / 1e6
        start = time.monotonic()
        with self.changed:
            self.changed.wait_for(lambda: most <= self.left or not self.held)
            if most > self.left:
                raise Broke
            self.left -= most
            self.held += 1
        return most, time.monotonic() - start

    def settle(self, reserved, cost):
        with self.changed:
            self.left += reserved - cost
            self.held -= 1
            self.changed.notify_all()


def dear(tokens):
    """Haiku 5.5 costs five times as much for a prompt of more than 100,000 tokens."""
    return 5 if tokens > 100_000 else 1


def cost_of(model, usage):
    fresh, read, out = PRICES[model]
    prompt = usage["input"] + usage["cache_write"] + usage["cache_read"]
    return (usage["input"] * fresh + usage["cache_write"] * 1.25 * fresh + usage["cache_read"] * read + usage["output"] * out) * dear(prompt) / 1e6


def reply(body, purse, lost, written):
    """One answer, its usage and the seconds spent waiting for money. `lost` gets what a request
    may have cost whose answer never came."""
    waited = 0
    for attempt in range(8):
        reserved, seconds = purse.reserve(body, written)
        waited += seconds
        try:
            common.spend(body["model"])
            response = common.api("messages", body, attempts=1)
        except common.Refused as error:
            purse.settle(reserved, 0)
            if error.code not in common.BUSY or attempt == 7:
                raise
        except (urllib.error.URLError, TimeoutError, ConnectionError, http.client.HTTPException, ValueError):
            lost.append(reserved)
            purse.settle(reserved, reserved)
            if attempt == 7:
                raise
        except BaseException:
            purse.settle(reserved, 0)
            raise
        else:
            u = response["usage"]
            usage = {"input": u["input_tokens"], "cache_write": u.get("cache_creation_input_tokens") or 0,
                     "cache_read": u.get("cache_read_input_tokens") or 0, "output": u["output_tokens"]}
            usage["cost"] = cost_of(body["model"], usage)
            purse.settle(reserved, usage["cost"])
            return response, usage, waited
        time.sleep(2**attempt)


def system(task, lang, version, share=1):
    notes = NOTES[lang]
    if lang == "sugu":
        with Work({}) as work:
            status, guide, err = sandbox(work, [f"/opt/sugu/sugu-{version}", "guide"], 20)
        assert status == 0, err
        notes += guide
    form = FORMS[task.meta["input"], task.meta["output"]]
    return SYSTEM.format(name=NAMES[lang], main=MAIN[lang], form=form, notes=notes, requests=REQUESTS // share, tokens=OUTPUT_TOKENS // share)


def session(task, lang, args, purse, files, request, submits, share=1):
    """One agent at work. Returns what it submitted each time, and what that took."""
    head = [{"type": "text", "text": system(task, lang, args.version, share), "cache_control": {"type": "ephemeral"}}]
    talk = [{"role": "user", "content": request}]
    answers, requests, commands, lost, end, start = [], [], [], [], "out of replies", time.monotonic()
    # Waiting for money that others hold isn't the agent's time.
    paused = 0
    late = lambda: time.monotonic() - start - paused > SECONDS / share
    with Work(files) as work:
        while len(requests) < REQUESTS // share:
            written = sum(q["output"] for q in requests)
            tokens = min(16000, OUTPUT_TOKENS // share - written)
            if tokens < 200:
                end = "out of tokens"
                break
            if late():
                end = "out of time"
                break
            try:
                response, usage, waited = reply({
                    "model": args.model, "max_tokens": tokens, "output_config": {"effort": args.effort},
                    "cache_control": {"type": "ephemeral"}, "system": head, "tools": TOOLS, "messages": talk}, purse, lost, written)
                paused += waited
            except Broke:
                end = "stopped: the money is spent"
                break
            except Exception as error:
                end = f"stopped: {error!r}"
                break
            requests.append(usage | {"stop": response["stop_reason"], "at": round(time.monotonic() - start, 1)})
            if late():
                # What came too late is neither run nor handed in.
                end = "out of time"
                break
            if response["content"]:
                talk.append({"role": "assistant", "content": response["content"]})
            results, handed_in = [], False
            for block in response["content"]:
                if block["type"] != "tool_use":
                    continue
                if late():
                    break
                if response["stop_reason"] != "tool_use":
                    shown = "This call was cut off. Send it again in smaller parts."
                elif block["name"] == "submit" and handed_in:
                    shown = "You have just done that."
                elif block["name"] == "submit":
                    answers.append({"files": snapshot(work), "requests": len(requests)})
                    shown, handed_in = AGAIN, True
                else:
                    command = str(block["input"].get("command", ""))
                    status, out, err = shell(work, lang, args.version, command, COMMAND_SECONDS)
                    text = out + err
                    if len(text) > SHOWN:
                        text = text[: SHOWN // 2] + "\n[left out]\n" + text[-SHOWN // 2 :]
                    shown = f"{text}\n[exit status {status}]"
                    commands.append([command, status])
                results.append({"type": "tool_result", "tool_use_id": block["id"], "content": shown})
            if len(answers) >= submits:
                end = "submitted"
                break
            if late():
                end = "out of time"
                break
            talk.append({"role": "user", "content": results or "Go on, and call `submit` when you are done."})
        left = snapshot(work)
    return {"answers": answers, "left": left, "requests": requests, "commands": commands, "lost": lost, "end": end, "seconds": round(time.monotonic() - start - paused, 1)}


def starter(lang):
    return {"package.json": '{"type": "module"}\n'} if lang == "typescript" else {}


def attempt(task, lang, trial, args, purse):
    record = {"task": task.name, "size": task.meta["size"], "lang": lang, "trial": trial, "model": args.model, "effort": args.effort,
              "version": args.version, "harness": args.harness}
    build = session(task, lang, args, purse, starter(lang), task.brief, 2)
    record["build"] = build
    final = build["answers"][-1]["files"] if build["answers"] else build["left"]
    if not build["end"].startswith("stopped") and args.followup:
        request = f"The program in the current folder was built from this brief:\n\n<brief>\n{task.brief}\n</brief>\n\nChange it as follows. Everything that this doesn't mention stays as it is.\n\n<change>\n{task.followup}\n</change>"
        record["change"] = session(task, lang, args, purse, final, request, 1, share=2)
    return record


def judge(record):
    """Grades every answer. Without one, what is in the folder at the end counts as the first and
    the last, and the run is marked."""
    task, lang, version = Task(record["task"]), record["lang"], record["version"]
    build = record["build"]
    answers = [a["files"] for a in build["answers"]] or [build["left"]]
    build["submitted"] = len(build["answers"])
    build["first"] = grade(task, lang, version, answers[0])
    build["last"] = build["first"] if answers[-1] == answers[0] else grade(task, lang, version, answers[-1])
    if "change" in record:
        change = record["change"]
        change["submitted"] = len(change["answers"])
        change["last"] = grade(task, lang, version, change["answers"][-1]["files"] if change["answers"] else change["left"], later=True)
    return record


# ---- Checks without a model ----

ECHO = {
    "python": 'import json, sys\nvalue = json.load(sys.stdin)\nprint(json.dumps({"n": value["n"] + 1, "s": value["s"]}))\n',
    "typescript": 'import { readFileSync } from "node:fs";\nconst value = JSON.parse(readFileSync(0, "utf8")) as { n: number; s: string };\nconsole.log(JSON.stringify({ n: value.n + 1, s: value.s }));\n',
    "rust": 'use serde::{Deserialize, Serialize};\n#[derive(Deserialize, Serialize)]\nstruct Value {\n    n: i32,\n    s: String,\n}\nfn main() {\n    let mut value: Value = serde_json::from_reader(std::io::stdin()).unwrap();\n    value.n += 1;\n    println!("{}", serde_json::to_string(&value).unwrap());\n}\n',
    "sugu": 'import std::input\nimport std::json\n\nstruct Value {\n    n: Int\n    s: String\n}\n\nfn main() -> Result<Nothing, String> {\n    let line = try input#line() else Err("no input")\n    let value: Value = try json#decode(line) else e => Err(e.reason)\n    print("{\\"n\\":\\(value.n + 1),\\"s\\":\\(json#quote(value.s))}")\n    return Ok()\n}\n',
}


def oracle(folder, task):
    """A reference solution as a program that reads and writes like the agents' ones."""
    files = {p.name: p.read_text() for p in folder.glob("*.py")}
    files["oracle_main.py"] = files.pop("main.py")
    read = "json.load(sys.stdin)" if task.meta["input"] == "json" else "sys.stdin.buffer.read().decode()"
    write = "print(json.dumps(result))" if task.meta["output"] == "json" else "sys.stdout.buffer.write(result.encode())"
    files["main.py"] = f"import json, sys\nfrom oracle_main import solve\nresult = solve({read})\n{write}\n"
    return files


def self_test(version):
    good = True

    def say(ok, text):
        nonlocal good
        good &= ok
        print("ok  " if ok else "FAIL", text)

    for lang in LANGS:
        with Work(starter(lang) | {MAIN[lang]: ECHO[lang]}) as work:
            status, out, err = shell(work, lang, version, "check && run", 120, '{"n": 41, "s": "caf\\u00e9 \\"q\\""}')
        say(status == 0 and json.loads(out or "0") == {"n": 42, "s": 'café "q"'}, f"{lang} reads and writes JSON {'' if status == 0 else err[-500:]}")
        with Work(starter(lang) | {MAIN[lang]: "this is no program"}) as work:
            say(shell(work, lang, version, "check", 120)[0] != 0, f"{lang} refuses nonsense")
    for lang, stray in {"python": "scratch.py", "typescript": "scratch.ts", "rust": "scratch.rs", "sugu": "scratch.sg"}.items():
        with Work(starter(lang) | {MAIN[lang]: ECHO[lang], stray: "this is no program", "test-1" + stray[-3:]: "nor this"}) as work:
            say(shell(work, lang, version, "check && run", 120, '{"n": 1, "s": ""}')[0] == 0, f"{lang} ignores a stray file")
    with Work({"main.sg": "import part\n\nfn main() {\n    print(part#n())\n}\n", "part.sg": "export fn n() -> Int {\n    return 7\n}\n"}) as work:
        say(shell(work, "sugu", version, "check && run", 60, "")[:2] == (0, "7\n"), "sugu runs a program of two files")
    with Work({"a.py": "1"}) as work:
        os.symlink("/etc/passwd", f"{work}/b.py")
        say(snapshot(work) == {"a.py": "1"}, "a link out of the folder isn't read")
    for name in [n for names in NEW.values() for n in names]:
        task = Task(name)
        result = grade(task, "python", version, oracle(task.folder / "oracle", task))
        say(result["complete"] and result["score"] == 1, f"{name}: the reference passes {len(task.cases)} cases {result['failed'] or ''}")
        result = grade(task, "python", version, oracle(task.folder / "followup-oracle", task), later=True)
        say(result["complete"], f"{name}: so does the changed one, {len(task.later)} cases {result['failed'] or ''}")
        for patch, caught in rules.read_json(task.folder / "mutants/caught.json").items():
            with tempfile.TemporaryDirectory(prefix="sugu-eval-") as copy:
                shutil.copytree(task.folder / "oracle", copy, dirs_exist_ok=True)
                subprocess.run(["patch", "-sp1", "-i", str(task.folder / "mutants" / patch)], cwd=copy, check=True)
                result = grade(task, "python", version, oracle(pathlib.Path(copy), task))
            say(sorted(result["failed"]) == sorted(caught) and result["score"] < 1, f"{name}: {patch} scores {result['score']:.2f}")
    return good


# ---- The results ----

def table(head, rows):
    print("| " + " | ".join(head) + " |\n| --- |" + " ---: |" * (len(head) - 1))
    for row in rows:
        print("| " + " | ".join(map(str, row)) + " |")
    print()


def report(path):
    records = [json.loads(line) for line in open(path)]
    mean = statistics.mean
    cost = lambda s: sum(q["cost"] for q in s["requests"])
    fresh = lambda s: sum(q["input"] + q["cache_write"] for q in s["requests"])
    cached = lambda s: sum(q["cache_read"] for q in s["requests"])
    written = lambda s: sum(q["output"] for q in s["requests"])
    langs = [lang for lang in LANGS if any(r["lang"] == lang for r in records)]
    print("A method check on public practice tasks, not evidence for or against a language.\n")

    def comparable(part):
        """The runs of one part that nothing stopped, for the tasks where every language has equally many."""
        whole = [r for r in records if part in r and not r[part]["end"].startswith("stopped")]
        for r in records:
            if r not in whole:
                print(f"- Left out of the {part}: {r['task']} {r['lang']} #{r['trial']}, {r[part]['end'] if part in r else 'never started'}")
        count = lambda task, lang: sum((r["task"], r["lang"]) == (task, lang) for r in whole)
        even = [t for t in dict.fromkeys(r["task"] for r in records) if len({count(t, lang) for lang in langs}) == 1 and count(t, langs[0])]
        for t in sorted({r["task"] for r in whole} - set(even)):
            print(f"- {t} isn't compared in the {part}, because the languages have {', '.join(f'{count(t, lang)} {lang}' for lang in langs)} runs")
        return [r for r in whole if r["task"] in even]

    def by_task(runs, value):
        """Every task counts the same."""
        return mean(mean(value(r) for r in runs if r["task"] == t) for t in sorted({r["task"] for r in runs}))

    def stopped_cases(runs, part, which):
        return sum(why == "stopped at the time limit" for r in runs for why in r[part][which]["failed"].values())

    runs = comparable("build")
    print()
    rows = []
    for lang in langs if runs else []:
        own = [r for r in runs if r["lang"] == lang]
        done, spent = sum(r["build"]["last"]["complete"] for r in own), sum(cost(r["build"]) for r in own)
        rows.append([NAMES[lang], len(own), f"{by_task(own, lambda r: r['build']['first']['score']):.0%}", f"{by_task(own, lambda r: r['build']['last']['score']):.0%}",
                     sum(r["build"]["first"]["complete"] for r in own), done, sum(not r["build"]["submitted"] for r in own), stopped_cases(own, "build", "last"),
                     f"{mean(len(r['build']['requests']) for r in own):.1f}", f"{mean(fresh(r['build']) for r in own):,.0f}", f"{mean(cached(r['build']) for r in own):,.0f}", f"{mean(written(r['build']) for r in own):,.0f}",
                     f"{100 * spent / len(own):.2f}", f"{100 * spent / done:.2f}" if done else "none"])
    table(["Building", "Runs", "Requirements met, first answer", "Last answer", "Complete, first", "Complete, last", "Never submitted", "Cases stopped by the clock",
           "Replies", "Tokens read", "Read from the cache", "Written", "Cents per run", "Cents per complete run"], rows)
    pairs = [r for r in runs if r["build"]["submitted"] == 2]
    table(["Reading the brief again", "Runs with two answers", "Changed something", "Better", "Worse"],
          [[NAMES[lang], len(own), sum(r["build"]["answers"][0]["files"] != r["build"]["answers"][1]["files"] for r in own),
            sum(r["build"]["last"]["score"] > r["build"]["first"]["score"] for r in own), sum(r["build"]["last"]["score"] < r["build"]["first"]["score"] for r in own)]
           for lang in langs for own in [[r for r in pairs if r["lang"] == lang]]])
    table(["Last answer of each run", *(NAMES[lang] for lang in langs)],
          [[task, *(", ".join(f"{r['build']['last']['score']:.0%}" for r in sorted(records, key=lambda r: r["trial"])
                              if (r["task"], r["lang"]) == (task, lang) and not r["build"]["end"].startswith("stopped")) or "none" for lang in langs)]
           for task in sorted({r["task"] for r in records}, key=lambda t: ([*NEW].index(Task(t).meta["size"]), t))])
    if any("change" in r for r in records):
        runs = comparable("change")
        print()
        rows = []
        for lang in langs if runs else []:
            own = [r for r in runs if r["lang"] == lang]
            before = [r for r in own if r["build"]["last"]["complete"]]
            rows.append([NAMES[lang], len(own), f"{by_task(own, lambda r: r['change']['last']['score']):.0%}", sum(r["change"]["last"]["complete"] for r in own),
                         f"{sum(r['change']['last']['complete'] for r in before)} of {len(before)}", sum(not r["change"]["submitted"] for r in own),
                         stopped_cases(own, "change", "last"), f"{100 * mean(cost(r['change']) for r in own):.2f}"])
        table(["Later change", "Runs", "Requirements met", "Complete", "Complete, of those complete before", "Never submitted", "Cases stopped by the clock", "Cents per run"], rows)
    parts = [r[p] for r in records for p in ("build", "change") if p in r]
    ends = {}
    for r in records:
        ends[r["build"]["end"]] = ends.get(r["build"]["end"], 0) + 1
    print("How the building ended:", ", ".join(f"{end} {n}" for end, n in sorted(ends.items())))
    unknown = sum(sum(p["lost"]) for p in parts)
    print(f"{len(records)} runs, ${sum(map(cost, parts)):.2f}" + (f", and at most ${unknown:.2f} for requests whose answer never came." if unknown else "."))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--tasks", default=",".join(TASKS))
    parser.add_argument("--langs", default=",".join(LANGS))
    parser.add_argument("--version", default="1d89ef4", help="the commit of the Sugu compiler")
    parser.add_argument("--model", default="claude-haiku-5-5")
    parser.add_argument("--effort", default="medium")
    parser.add_argument("--trials", type=int, default=2)
    parser.add_argument("--max-dollars", type=float, default=1.0)
    parser.add_argument("--max-requests", type=int, default=6000, help="for this model, with all earlier evals")
    parser.add_argument("--jobs", type=int, default=6)
    parser.add_argument("--no-followup", dest="followup", action="store_false")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--show", action="store_true")
    parser.add_argument("--report", metavar="FILE")
    args = parser.parse_args()
    if args.report:
        return report(args.report)
    if args.self_test:
        raise SystemExit(0 if self_test(args.version) else 1)
    tasks, langs = [Task(name) for name in args.tasks.split(",")], args.langs.split(",")
    if args.show:
        for task in tasks:
            for lang in langs:
                print(f"######## {task.name} {lang}\n{system(task, lang, args.version)}\n---- user\n{task.brief}\n")
        return
    args.harness = hashlib.sha256(b"".join(p.read_bytes() for p in [pathlib.Path(__file__), *sorted((EVAL / "compare").rglob("*")), EVAL / "sandbox.sh"] if p.is_file())).hexdigest()[:12]
    common.MAX_REQUESTS = args.max_requests
    purse, stamp = Purse(args.max_dollars), datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    RESULTS.mkdir(exist_ok=True)
    out = RESULTS / f"compare-{stamp}-{args.model}.jsonl"
    jobs = [(task, lang, trial) for trial in range(1, args.trials + 1) for task in tasks for lang in langs]
    random.Random(SEED).shuffle(jobs)
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool, open(out, "w") as file:
        futures = {pool.submit(lambda job: judge(attempt(*job, args, purse)), job): job for job in jobs}
        for future in concurrent.futures.as_completed(futures):
            task, lang, trial = futures[future]
            try:
                record = future.result()
            except Exception as error:
                print(f"{task.name} {lang} #{trial}: the harness failed: {error!r}")
                continue
            file.write(json.dumps(record) + "\n")
            file.flush()
            print(f"{task.name} {lang} #{trial}: {record['build']['last']['score']:.0%}, {len(record['build']['requests'])} replies, {record['build']['end']}")
    print(f"Wrote {out}. At most ${args.max_dollars - purse.left:.2f} spent.")


if __name__ == "__main__":
    main()
