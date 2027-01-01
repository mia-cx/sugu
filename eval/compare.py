#!/usr/bin/env python3
"""The pilot for docs/eval-plan.md: agents build, change and repair programs in four languages.

An agent gets a brief that names no language, a folder, a shell without network and the same
budget in every language, and submits once. It never learns whether the hidden cases pass. Then
a fresh agent makes a later change to the result, with the same budget again.

A block is one task in every language. Blocks run one after the other, and one starts only if
the money covers all of it at the highest price seen so far.

With --versions a block is two first attempts in Sugu, each with its own compiler, guide
and references. With --early-draft or --guide-example only the guide in the prompt changes. With
--compare-effort a block contains both efforts in both Sugu and Rust.
These pairs have no later change. The same interruption and budget rules apply.

    python3 eval/compare.py --self-test      # graders and toolchains; no API calls
    python3 eval/compare.py --show           # the prompts; no API calls
    python3 eval/compare.py --versions --self-test    # both Sugu builds and their starters
    python3 eval/compare.py --round-five --self-test # all four languages, no API calls
    python3 eval/compare.py --compare-effort --self-test # Sugu and Rust, no API calls
    python3 eval/compare.py --trials 2 --paired --max-dollars 10 --max-requests LIMIT
    python3 eval/compare.py --resume FILE
    python3 eval/compare.py --report FILE

The tasks are public practice tasks, so this shows whether the method works, and what a full
run costs. It is no evidence for or against a language.

It departs from the plan in three ways. There is one model. Only Sugu comes with a local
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
import math
import os
import pathlib
import random
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error

import common
import early_draft
import effort
import versions
from common import EVAL, PRICES, RESULTS, ROOT, Work, sandbox

sys.path.insert(0, str(EVAL / "practice"))
import check as rules  # noqa: E402

PRACTICE = EVAL / "practice"
SEED = 45
TASKS = sorted(p.parent.name for p in PRACTICE.glob("[0-9][0-9][0-9]-*/task.json") if int(p.parent.name[:3]) <= 24)
ROUND_THREE = {3, 7, 8, 11, 13, 15, 16, 17, 18}
PAIRS = [name for name in TASKS if int(name[:3]) not in ROUND_THREE]
LOOKUP = "Check unfamiliar syntax and library calls before planning your solution."
VERSION = versions.OLD
ROUND_FIVE = "519548a"
ROUND_FIVE_BUDGET = 15
ROUND_FIVE_SHA256 = "89294d863c2bc85d35449689ae604b4af9fb151b103c8892f122b395909e6d81"
LANGS = ("sugu", "rust", "typescript", "python")

# The same for every language, and again for the later change.
REQUESTS, OUTPUT_TOKENS, SECONDS = 40, 60_000, 1200
LONGEST_PROMPT = 1_000_000  # what the model accepts
COMMAND_SECONDS, SHOWN = 60, 8000
TRIES, RETRY_SECONDS = 8, 300

SYSTEM = """You build a program in {name}. Work in the current folder with the `bash` tool. There is no network. Only the current folder and `/tmp` are kept between commands.

- The program starts in `{main}`. You may add other files.{exists}
- It reads the whole input from standard input and writes only the output to standard output. {form}
- `check` checks the program and must pass. `run < FILE` runs it as it will be judged.
- Hidden cases judge every requirement in the brief, also odd ones that its examples don't show.
- Call `submit` when you are done. You have at most {requests} replies and {tokens:,} tokens of output.

{notes}"""
CHANGE = "\n- Start from the files already in the current folder, if any."
FORMS = {
    ("json", "json"): "The input is one JSON value on one line. The output is one JSON value, whose spacing and order of keys don't matter.",
    ("text", "json"): "The input is plain text. The output is one JSON value, whose spacing and order of keys don't matter.",
    ("text", "text"): "The input and the output are plain text.",
    ("json", "text"): "The input is one JSON value on one line. The output is plain text.",
}
NOTES = {
    "python": "Python 3.13 with its standard library.",
    "typescript": "TypeScript 5.9 on Node 24, which runs it directly, so use only syntax that can be erased. `check` is strict about types. The packages are Node's own, with their types.",
    "rust": "Rust 1.97, edition 2024, with its standard library, `serde` 1.0.230 with `derive`, and `serde_json` 1.0.145. `check` builds with optimization and links both without Cargo, which has no network here.",
    "sugu": "Sugu, a small language you may not know. This is its guide. `/opt/docs` has the full reference in `alpha.md` and longer examples in `cookbook.md`.\n\n",
}
NAMES = {"python": "Python", "typescript": "TypeScript", "rust": "Rust", "sugu": "Sugu"}
SOURCE = {"python": ".py", "typescript": ".ts", "rust": ".rs", "sugu": ".sg"}
MAIN = {"python": "main.py", "typescript": "main.ts", "rust": "main.rs", "sugu": "main.sg"}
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


def shell(work, lang, version, command, timeout, stdin=None, *, tools=None, tmp=None):
    """Runs a command in the sandbox as the agent does."""
    setup = f"export PATH=/opt/compare/{lang}:$PATH; "
    if lang == "sugu":
        setup += f"mkdir -p /tmp/bin; ln -sf /opt/sugu/sugu-{version} /tmp/bin/sugu; export PATH=/tmp/bin:$PATH; "
    if lang == "typescript":
        setup += "export npm_config_offline=true npm_config_prefix=/opt/typescript PATH=/opt/typescript/bin:$PATH; "
    if stdin is not None:
        (pathlib.Path(work) / ".stdin").write_text(stdin)
        command = f"{command} < .stdin"
    return sandbox(work, ["/bin/bash", "-c", setup + command], timeout, tools=tools, tmp=tmp)


def snapshot(work, suffix=""):
    """The files an agent left, without following links out of its folder."""
    files = {}
    for folder, names, found in os.walk(work, followlinks=False):
        names[:] = [n for n in names if not n.startswith(".") and n != "__pycache__"]
        for name in found:
            path = pathlib.Path(folder) / name
            if not name.endswith(suffix) or name.startswith(".") or path.is_symlink() or not path.is_file() or path.stat().st_size > 200_000:
                continue
            try:
                files[str(path.relative_to(work))] = path.read_text()
            except UnicodeDecodeError:
                pass
    return files


def grade(task, lang, version, files, later=False, *, tools=None):
    """Which cases fail and why, and the weighted share of requirements whose cases all pass."""
    cases = task.later if later else task.cases
    needs = task.meta["requirements"] | (task.meta["followup"]["requirements"] if later else {})
    needs = {name: r["weight"] for name, r in needs.items() if any(c["requirement"] == name for c in cases.values())}
    with Work(files) as built:
        status, out, err = shell(built, lang, version, "check", 120, tools=tools)
        if status != 0:
            return {"score": 0.0, "complete": False, "failed": dict.fromkeys(cases, "does not compile"), "error": (err or out)[-1500:]}

        def one(name):
            case, limit = cases[name], task.meta["limits"].get(name)
            data = case["input"] if task.meta["input"] == "text" else json.dumps(case["input"])
            with tempfile.TemporaryDirectory(prefix="sugu-eval-") as own:
                shutil.copytree(built, own, dirs_exist_ok=True)
                # Starting up and reading the input don't count towards a limit.
                seconds = limit / 1000 if limit else rules.HANG_SECONDS
                status, out, err = shell(own, lang, version, "run", seconds + rules.STARTUP_SECONDS, data, tools=tools)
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

        # One after the other, so that four languages never need more memory than four commands may have.
        failed = {name: why for name in cases if (why := one(name))}
    lost = {cases[name]["requirement"] for name in failed}
    return {"score": sum(w for n, w in needs.items() if n not in lost) / sum(needs.values()), "complete": not failed, "failed": failed}


# ---- The agent ----

class Broke(Exception):
    """The next request could cost more than what is left."""


class Purse:
    """Never spends more than it holds, also with several agents at once. The most that a request
    can cost is set aside first, and what it didn't use comes back."""

    def __init__(self, dollars, journal=None):
        """`journal` gets a line for each sum set aside and each one settled, which outlives a run that breaks off."""
        self.left, self.held, self.changed, self.journal = dollars, 0, threading.Condition(), journal

    def note(self, **entry):
        if self.journal:
            with open(self.journal, "a") as file:
                file.write(json.dumps(entry) + "\n")

    def reserve(self, body, written):
        """Waits while others may still give something back. Returns the sum and the seconds waited.
        `written` is what the model wrote so far, whose hidden thinking counts as input again."""
        # A token is at least one byte. The rest is for what the API adds.
        most = dearest_request(body["model"], len(json.dumps(body)) + written + 4000, body["max_tokens"])
        start = time.monotonic()
        with self.changed:
            self.changed.wait_for(lambda: most <= self.left or not self.held)
            if most > self.left:
                raise Broke
            self.left -= most
            self.held += 1
            self.note(reserved=most)
        return most, time.monotonic() - start

    def settle(self, reserved, cost):
        with self.changed:
            self.left += reserved - cost
            self.held -= 1
            self.note(settled=reserved, cost=cost)
            self.changed.notify_all()


def dearest_request(model, prompt, answer):
    """The most that a request can cost with prompts and answers of at most this many tokens."""
    fresh, _, out = PRICES[model]
    prompt = min(prompt, LONGEST_PROMPT)
    return (prompt * 1.25 * fresh + answer * out) * dear(prompt) / 1e6


def dear(tokens):
    """Haiku 5.5 costs five times as much for a prompt of more than 100,000 tokens."""
    return 5 if tokens > 100_000 else 1


def cost_of(model, usage):
    fresh, read, out = PRICES[model]
    prompt = usage["input"] + usage["cache_write"] + usage["cache_read"]
    return (usage["input"] * fresh + usage["cache_write"] * 1.25 * fresh + usage["cache_read"] * read + usage["output"] * out) * dear(prompt) / 1e6


class Late(Exception):
    """The agent's time is over."""


class Clock:
    """Time at work, excluding failed requests, backoff and waits for other agents' reservations."""

    def __init__(self, seconds):
        self.start, self.seconds, self.paused = time.monotonic(), seconds, 0
        self.failures, self.retry_seconds = 0, 0

    def used(self):
        return time.monotonic() - self.start - self.paused

    def left(self):
        return self.seconds - self.used()


def reply(body, purse, lost, written, clock):
    """One answer and its usage. `lost` gets what a request may have cost whose answer never came."""
    for attempt in range(TRIES):
        if clock.left() <= 0:
            raise Late
        reserved, waited = purse.reserve(body, written)
        clock.paused += waited
        if clock.left() <= 0:
            purse.settle(reserved, 0)
            raise Late
        start = time.monotonic()
        try:
            common.spend(body["model"])
            response = common.api("messages", body, attempts=1, timeout=max(1, min(600, clock.left())))
        except common.Refused as error:
            purse.settle(reserved, 0)
            clock.failures += 1
            delay = 2**attempt
            waiting = clock.retry_seconds + (time.monotonic() - start) + delay
            if error.code not in common.BUSY or attempt + 1 == TRIES or waiting > RETRY_SECONDS:
                raise
            time.sleep(delay)
        except (urllib.error.URLError, TimeoutError, ConnectionError, http.client.HTTPException, ValueError):
            # The provider might have billed this request. A new block must start from scratch.
            clock.failures += 1
            lost.append(reserved)
            purse.settle(reserved, reserved)
            raise
        except BaseException:
            purse.settle(reserved, 0)
            raise
        else:
            u = response["usage"]
            usage = {"failed_tries": attempt, "input": u["input_tokens"], "cache_write": u.get("cache_creation_input_tokens") or 0,
                     "cache_read": u.get("cache_read_input_tokens") or 0, "output": u["output_tokens"]}
            usage["cost"] = cost_of(body["model"], usage)
            purse.settle(reserved, usage["cost"])
            return response, usage
        elapsed = time.monotonic() - start
        clock.paused += elapsed
        clock.retry_seconds += elapsed


def system(task, lang, version, exists, *, tools=None, arm=None):
    notes = NOTES[lang]
    if lang == "sugu":
        with Work({}) as work:
            status, guide, err = sandbox(work, [f"/opt/sugu/sugu-{version}", "guide"], 20, tools=tools)
        assert status == 0, err
        if arm == early_draft.EARLY:
            title, rest = guide.split("\n\n", 1)
            guide = f"{title}\n\n{early_draft.SENTENCE}\n\n{rest}"
        elif arm == early_draft.EXAMPLE:
            guide = early_draft.with_example(guide)
        notes += guide
    form = FORMS[task.meta["input"], task.meta["output"]]
    return SYSTEM.format(name=NAMES[lang], main=MAIN[lang], form=form, notes=notes, requests=REQUESTS, tokens=OUTPUT_TOKENS, exists=CHANGE if exists else "")


def session(task, lang, args, purse, files, request, exists, *, tools=None, arm=None):
    """One agent at work. Returns what it submitted, or else what it left, and what that took."""
    prompt = system(task, lang, args.version, exists, tools=tools, arm=arm)
    head = [{"type": "text", "text": prompt, "cache_control": {"type": "ephemeral"}}]
    talk = [{"role": "user", "content": request}]
    requests, commands, lost, end, clock = [], [], [], "out of replies", Clock(SECONDS)
    late = lambda: clock.left() <= 0
    draft = None
    with Work(files) as work, Work({}) as tmp:
        source = snapshot(work, SOURCE[lang])
        while len(requests) < REQUESTS and end != "submitted":
            written = sum(q["output"] for q in requests)
            tokens = OUTPUT_TOKENS - written
            if tokens < 200:
                end = "out of tokens"
                break
            if late():
                end = "out of time"
                break
            start = clock.used()
            try:
                response, usage = reply({
                    "model": args.model, "max_tokens": tokens, "output_config": {"effort": args.effort},
                    "cache_control": {"type": "ephemeral"}, "system": head, "tools": TOOLS, "messages": talk}, purse, lost, written, clock)
            except Broke:
                end = "stopped: the money is spent"
                break
            except Late:
                end = "out of time"
                break
            except Exception as error:
                end = f"stopped: {error!r}"
                break
            requests.append(usage | {"model": response.get("model"), "stop": response["stop_reason"],
                                     "at": round(clock.used(), 3), "seconds": round(clock.used() - start, 3)})
            if late():
                # What came too late is neither run nor handed in.
                end = "out of time"
                break
            if response["content"]:
                talk.append({"role": "assistant", "content": response["content"]})
            results = []
            for block in response["content"]:
                if block["type"] != "tool_use":
                    continue
                if late():
                    break
                if response["stop_reason"] != "tool_use":
                    shown = "This call was cut off. Send it again in smaller parts."
                elif block["name"] == "submit":
                    if (pathlib.Path(work) / MAIN[lang]).is_file():
                        end = "submitted"
                        break
                    shown = f"There is no `{MAIN[lang]}` in the current folder, so there is nothing to hand in."
                else:
                    command = str(block["input"].get("command", ""))
                    # A command ends with the agent's time, so nothing is written after it.
                    start = clock.used()
                    status, out, err = shell(work, lang, args.version, command, max(0, min(COMMAND_SECONDS, clock.left())), tools=tools, tmp=tmp)
                    elapsed = clock.used() - start
                    now = snapshot(work, SOURCE[lang])
                    if args.versions and draft is None and now != source:
                        draft = now
                    commands.append({"reply": len(requests), "command": command, "status": status,
                                     "seconds": round(elapsed, 3), "source_changed": now != source})
                    if now != source:
                        commands[-1]["copy_only"] = source.items() <= now.items() and set(now.values()) <= set(source.values())
                    source = now
                    text = out + err
                    if len(text) > SHOWN:
                        text = text[: SHOWN // 2] + "\n[left out]\n" + text[-SHOWN // 2 :]
                    commands[-1]["output"] = text
                    shown = f"{text}\n[exit status {status}]"
                results.append({"type": "tool_result", "tool_use_id": block["id"], "content": shown})
            if end == "submitted":
                break
            if late():
                end = "out of time"
                break
            talk.append({"role": "user", "content": results or "Go on, and call `submit` when you are done."})
        left = snapshot(work)
    result = {"files": left, "requests": requests, "commands": commands, "lost": lost, "end": end,
              "seconds": round(clock.used(), 1), "failed_tries": clock.failures, "retry_seconds": round(clock.retry_seconds, 3)}
    if args.versions:
        result["draft"] = draft
    return result


def python_program(folder, task):
    """The practice tasks have a function `solve`. This makes it a program that reads and writes."""
    files = {str(p.relative_to(folder)): p.read_text() for p in folder.rglob("*.py")}
    read = "json.load(sys.stdin)" if task.meta["input"] == "json" else "sys.stdin.buffer.read().decode()"
    write = "print(json.dumps(result))" if task.meta["output"] == "json" else "sys.stdout.buffer.write(result.encode())"
    files["main.py"] = files["main.py"].rstrip() + f'\n\n\nif __name__ == "__main__":\n    import json\n    import sys\n\n    result = solve({read})\n    {write}\n'
    return files


def starter(task, lang):
    """What the folder holds at first. A change or a repair has code to begin with."""
    files = {"package.json": '{"type": "module"}\n'} if lang == "typescript" else {}
    if task.meta["kind"] != "new":
        files |= python_program(task.folder / "start/python", task) if lang == "python" else snapshot(task.folder / "start" / lang)
    return files


def contract(task):
    """Names of the cases the starter must fail, as agreed before porting it."""
    text = (task.folder / "contract.md").read_text()
    return json.loads(re.search(r"(?m)^fails = (\[.*\])$", text)[1])


def pair_order():
    """Keep assignment independent of the shuffled order and of any interrupted blocks."""
    rng = random.Random(SEED)
    return {name: rng.choice(["build", "lookup"]) for name in PAIRS}


def stages(record):
    """Sessions charged to this language, in the order they ran."""
    if "attempts" in record:
        return list(record["attempts"].values())
    names = ("lookup", "build", "change") if record.get("first") == "lookup" else ("build", "lookup", "change")
    return [record[name] for name in names if name in record]


def arm_versions(args, tools):
    """The compiler for each side of a pair."""
    if args.compare_effort:
        return dict.fromkeys(effort.ARMS, args.version)
    if args.early_draft:
        return dict.fromkeys(early_draft.ARMS, args.version)
    if args.guide_example:
        return dict.fromkeys(early_draft.EXAMPLE_ARMS, args.version)
    return {v: v for v in tools}


def attempt(task, lang, trial, args, purse, tools):
    record = {"task": task.name, "kind": task.meta["kind"], "size": task.meta["size"], "lang": lang, "trial": trial, "model": args.model,
              "effort": args.effort, "version": args.version, "harness": args.harness, "langs": args.langs}
    files = starter(task, lang)
    if args.guide_example:
        record["input"] = task.meta["input"]
    if args.versions or args.early_draft or args.guide_example or args.compare_effort:
        record["attempts"] = {}
        builds = arm_versions(args, tools)
        for arm in versions.order(args.tasks.split(","), trial, SEED, tuple(builds))[task.name]:
            version = builds[arm]
            level = arm if args.compare_effort else args.effort
            options = argparse.Namespace(**(vars(args) | {"version": version, "effort": level}))
            run = session(task, lang, options, purse, files, task.brief, task.meta["kind"] != "new",
                          tools=tools[version], arm=arm)
            if args.compare_effort:
                run["effort"] = level
            record["attempts"][arm] = run
            if run["end"].startswith("stopped"):
                break
        return record
    arms = ["build"]
    if args.paired and lang == "sugu" and trial == 1 and task.name in PAIRS:
        record["first"] = pair_order()[task.name]
        arms = [record["first"], "lookup" if record["first"] == "build" else "build"]
    for arm in arms:
        request = task.brief if arm == "build" else f"{LOOKUP}\n\n{task.brief}"
        record[arm] = session(task, lang, args, purse, files, request, task.meta["kind"] != "new", tools=tools.get(args.version))
        if record[arm]["end"].startswith("stopped"):
            return record
    request = f"The original request was:\n\n<request>\n{task.brief}\n</request>\n\nApply the following change. All other requirements still apply.\n\n<change>\n{task.followup}\n</change>"
    record["change"] = session(task, lang, args, purse, record["build"]["files"], request, True, tools=tools.get(args.version))
    return record


def added(args, purse, tools=None):
    """Tokens that the way to the API adds to a request of the kind that agents send, and the cost of asking.
    The mark in front keeps the prompts of the agents out of the cache."""
    head = f"Probe {time.time_ns()}.\n" + system(Task(args.tasks.split(",")[0]), args.langs[0], args.version, False, tools=tools)
    body = {"model": args.model, "system": [{"type": "text", "text": head, "cache_control": {"type": "ephemeral"}}],
            "tools": TOOLS, "messages": [{"role": "user", "content": "Reply with ok."}]}
    counted = common.api("messages/count_tokens", body)["input_tokens"]
    lost = []
    response, usage = reply(body | {"max_tokens": 2000, "output_config": {"effort": args.effort}, "cache_control": {"type": "ephemeral"}}, purse, lost, 0, Clock(300))
    return {"counted": counted, "used": usage["input"] + usage["cache_write"] + usage["cache_read"],
            "cost": usage["cost"], "model": response.get("model"), "failed_tries": usage["failed_tries"], "lost": lost}


def setup(args, tasks, compilers):
    """Everything that a run depends on, to repeat it or to explain a difference."""
    digest = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
    git = lambda *words: subprocess.run(["git", *words], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
    with Work({}) as work:
        version = lambda command: sandbox(work, ["/bin/bash", "-c", command], 60)[1].strip()
        tools = {name: version(command) for name, command in {
            "rust": "rustc --version", "node": "node --version", "python": "python3 --version", "typescript": "node /opt/typescript/lib/tsc.js --version"}.items()}
    inputs = {}
    for task in tasks:
        parts = {"brief": task.brief, "followup": task.followup, "meta": task.meta, "cases": task.cases, "later": task.later}
        for lang in args.langs:
            parts[lang] = dict(sorted(starter(task, lang).items()))
        inputs[task.name] = {key: hashlib.sha256(json.dumps(value).encode()).hexdigest() for key, value in parts.items()}
    def documents(root):
        return {p.name: digest(p) for p in sorted((root / "docs").iterdir())}

    def prompts(version, root, arm=None):
        return {f"{task.name} {lang}": system(task, lang, version, task.meta["kind"] != "new", tools=root, arm=arm)
                for task in tasks for lang in args.langs}

    if compilers:
        builds = {v: digest(root / "sugu" / f"sugu-{v}") for v, root in compilers.items()}
        docs = {v: documents(root) for v, root in compilers.items()}
        heads = {arm: prompts(v, compilers[v], arm) for arm, v in arm_versions(args, compilers).items()}
    else:
        builds = digest(common.TOOLS / "sugu" / f"sugu-{args.version}")
        docs, heads = documents(common.TOOLS), prompts(args.version, common.TOOLS)
    return {"options": vars(args), "commit": git("rev-parse", "HEAD"), "changed": git("status", "--short"), "tools": tools,
            "sugu": builds, "docs": docs, "prompts": heads,
            "limits": {"replies": REQUESTS, "output_tokens": OUTPUT_TOKENS, "seconds": SECONDS, "command_seconds": COMMAND_SECONDS, "command_memory": common.MEMORY, "cases_at_once": 1},
            "list_prices": list(PRICES[args.model]), "inputs": inputs,
            "timing": "Ordinary work on this machine may affect times. Compare only under like load.",
            "lookup": {"sentence": LOOKUP, "first": pair_order()} if args.paired else None}


def touched(lang, before, after):
    """Whether every source file from before is still the same, and which source files are new."""
    source = {n: t for n, t in before.items() if n.endswith(SOURCE[lang])}
    return {"untouched": all(after.get(n) == t for n, t in source.items()),
            "added": sorted(n for n in after if n.endswith(SOURCE[lang]) and n not in before)}


def unmet(cases, failed, requirements):
    return {name for name in requirements if any(cases[n]["requirement"] == name for n in failed)}


def judge(record, tools=None):
    """Grades both sessions. For a program that existed before, `wanted` are the requirements that
    it didn't meet, or that the later change adds. `gained` of them are met now. `broke` lists old
    cases that passed before and still count, but fail now."""
    task, lang, version = Task(record["task"]), record["lang"], record["version"]
    if "attempts" in record:
        for arm, run in record["attempts"].items():
            version = arm if arm in tools else record["version"]
            run["result"] = grade(task, lang, version, run["files"], tools=tools[version])
            draft = run.get("draft")
            if draft is not None:
                run["draft_complete"] = grade(task, lang, version, draft, tools=tools[version])["complete"]
        return record
    if "lookup" in record:
        extra = record["lookup"]
        extra["result"] = grade(task, lang, version, extra["files"])
    if "build" not in record:
        return record
    build = record["build"]
    root = (tools or {}).get(version)
    result = build["result"] = grade(task, lang, version, build["files"], tools=root)
    if record["kind"] != "new":
        before = starter(task, lang)
        old = grade(task, lang, version, before, tools=root)["failed"]
        wanted = unmet(task.cases, old, task.meta["requirements"])
        result |= touched(lang, before, build["files"]) | {
            "wanted": len(wanted), "gained": len(wanted - unmet(task.cases, result["failed"], wanted)),
            "passed_before": len(task.cases) - len(old), "broke": sorted(set(result["failed"]) - set(old))}
    if "change" in record:
        change, wanted = record["change"], set(task.meta["followup"]["requirements"])
        after = change["result"] = grade(task, lang, version, change["files"], later=True, tools=root)
        kept = {n for n in task.cases if n in task.later and n not in result["failed"]}
        after |= touched(lang, build["files"], change["files"]) | {
            "wanted": len(wanted), "gained": len(wanted - unmet(task.later, after["failed"], wanted)),
            "passed_before": len(kept), "broke": sorted(kept & set(after["failed"]))}
    return record


# ---- Checks without a model ----

ECHO = {
    "python": 'import json, sys\nvalue = json.load(sys.stdin)\nprint(json.dumps({"n": value["n"] + 1, "s": value["s"]}))\n',
    "typescript": 'import { readFileSync } from "node:fs";\nconst value = JSON.parse(readFileSync(0, "utf8")) as { n: number; s: string };\nconsole.log(JSON.stringify({ n: value.n + 1, s: value.s }));\n',
    "rust": 'use serde::{Deserialize, Serialize};\n#[derive(Deserialize, Serialize)]\nstruct Value {\n    n: i32,\n    s: String,\n}\nfn main() {\n    let mut value: Value = serde_json::from_reader(std::io::stdin()).unwrap();\n    value.n += 1;\n    println!("{}", serde_json::to_string(&value).unwrap());\n}\n',
    "sugu": 'import std::input\nimport std::json\n\nstruct Value {\n    n: Int\n    s: String\n}\n\nfn main() -> Result<Nothing, String> {\n    let line = try input#line() else Err("no input")\n    let value: Value = try json#decode(line) else e => Err(e.reason)\n    print("{\\"n\\":\\(value.n + 1),\\"s\\":\\(json#quote(value.s))}")\n    return Ok()\n}\n',
}


PLAIN = {lang: {"package.json": '{"type": "module"}\n'} if lang == "typescript" else {} for lang in LANGS}


def self_test(version, tasks):
    good = True

    def say(ok, text):
        nonlocal good
        good &= ok
        print("ok  " if ok else "FAIL", text)

    for lang in LANGS:
        with Work(PLAIN[lang] | {MAIN[lang]: ECHO[lang]}) as work:
            status, out, err = shell(work, lang, version, "check && run", 120, '{"n": 41, "s": "caf\\u00e9 \\"q\\""}')
        say(status == 0 and json.loads(out or "0") == {"n": 42, "s": 'café "q"'}, f"{lang} reads and writes JSON {'' if status == 0 else err[-500:]}")
        with Work(PLAIN[lang] | {MAIN[lang]: "this is no program"}) as work:
            say(shell(work, lang, version, "check", 120)[0] != 0, f"{lang} refuses nonsense")
    for lang, stray in {"python": "scratch.py", "typescript": "scratch.ts", "rust": "scratch.rs", "sugu": "scratch.sg"}.items():
        with Work(PLAIN[lang] | {MAIN[lang]: ECHO[lang], stray: "this is no program", "test-1" + stray[-3:]: "nor this"}) as work:
            say(shell(work, lang, version, "check && run", 120, '{"n": 1, "s": ""}')[0] == 0, f"{lang} ignores a stray file")
    with Work({"main.sg": "import part\n\nfn main() {\n    print(part#n())\n}\n", "part.sg": "export fn n() -> Int {\n    return 7\n}\n"}) as work:
        say(shell(work, "sugu", version, "check && run", 60, "")[:2] == (0, "7\n"), "sugu runs a program of two files")
    with Work({"a.py": "1"}) as work:
        os.symlink("/etc/passwd", f"{work}/b.py")
        say(snapshot(work) == {"a.py": "1"}, "a link out of the folder isn't read")
    with Work(PLAIN["typescript"]) as work:
        say(shell(work, "typescript", version, "npx tsc --version", 10)[:2] == (0, "Version 5.9.3\n"), "npx finds the installed compiler offline")
        status = shell(work, "typescript", version, "npx missing-package", 10)[0]
        say(status is not None and status != 0, "npx rejects a missing package without timing out")
    for name in tasks:
        task = Task(name)
        if task.meta["kind"] != "new":
            wanted = contract(task)
            for lang in LANGS:
                result = grade(task, lang, version, starter(task, lang))
                say(sorted(result["failed"]) == sorted(wanted), f"{name}: the start in {lang} fails exactly the {len(wanted)} cases of the contract {result.get('error') or sorted(set(result['failed']) ^ set(wanted)) or ''}")
        result = grade(task, "python", version, python_program(task.folder / "oracle", task))
        say(result["complete"] and result["score"] == 1, f"{name}: the reference passes {len(task.cases)} cases {result['failed'] or ''}")
        result = grade(task, "python", version, python_program(task.folder / "followup-oracle", task), later=True)
        say(result["complete"], f"{name}: so does the changed one, {len(task.later)} cases {result['failed'] or ''}")
        for patch, caught in rules.read_json(task.folder / "mutants/caught.json").items():
            with tempfile.TemporaryDirectory(prefix="sugu-eval-") as copy:
                shutil.copytree(task.folder / "oracle", copy, dirs_exist_ok=True)
                subprocess.run(["patch", "-sp1", "-i", str(task.folder / "mutants" / patch)], cwd=copy, check=True)
                result = grade(task, "python", version, python_program(pathlib.Path(copy), task))
            say(sorted(result["failed"]) == sorted(caught) and result["score"] < 1, f"{name}: {patch} scores {result['score']:.2f}")
    return good


# ---- The results ----

def table(head, rows):
    print("| " + " | ".join(head) + " |\n| --- |" + " ---: |" * (len(head) - 1))
    for row in rows:
        print("| " + " | ".join(map(str, row)) + " |")
    print()


def whole(record):
    """A session limit still counts. A stopped request or a missing follow-up doesn't."""
    if "attempts" in record:
        if set(record["attempts"]) not in ({versions.OLD, versions.NEW}, set(early_draft.ARMS),
                                           set(early_draft.EXAMPLE_ARMS), set(effort.ARMS)):
            return False
    elif "build" not in record or "change" not in record:
        return False
    return not any(s["lost"] or s["end"].startswith("stopped") for s in stages(record))


def full_blocks(records, langs):
    """Keep the same task and trial in every language, or none of it."""
    blocks = {}
    for r in records:
        blocks.setdefault((r["task"], r["trial"]), []).append(r)
    full = {key: runs for key, runs in blocks.items() if sorted(r["lang"] for r in runs) == sorted(langs) and all(map(whole, runs))}
    for (task, trial), runs in blocks.items():
        if (task, trial) not in full:
            print(f"- Left out: {task} #{trial}, " + ", ".join(f"{r['lang']} {'finished' if whole(r) else stages(r)[-1]['end']}" for r in runs)
                  + "".join(f", {lang} missing" for lang in langs if lang not in {r["lang"] for r in runs}))
    return full


def report(path):
    path = pathlib.Path(path)
    setup_file = path.with_suffix(".setup.json")
    if setup_file.exists():
        info = json.loads(setup_file.read_text())
        if info["options"].get("compare_effort"):
            return effort.report(list(lines(path)), info, charged(path), SEED, ROUND_FIVE, ROUND_FIVE_SHA256)
        if info["options"].get("guide_example"):
            return early_draft.report(list(lines(path)), info, charged(path), SEED, ROUND_FIVE, ROUND_FIVE_SHA256)
        if info["options"].get("early_draft"):
            return early_draft.report(list(lines(path)), info, charged(path), SEED)
        if info["options"].get("versions"):
            return versions.report(list(lines(path)), info["options"], charged(path), SEED)
    records = list(lines(path))
    if not records:
        return print("No finished records.")
    mean = statistics.mean
    cost = lambda s: sum(q["cost"] for q in s["requests"])
    asked = {tuple(r["langs"]) for r in records}
    assert len(asked) == 1, "these runs asked for different languages"
    asked = asked.pop()
    langs = [lang for lang in LANGS if lang in asked]
    print("A method check on public practice tasks, not evidence for or against a language.\n")
    full = full_blocks(records, langs)
    print(f"\n{len(full)} whole blocks: " + ", ".join(f"{task} #{trial}" for task, trial in full) + ".\n")
    parts = {"new programs": [], "changes and repairs": [], "later changes": []}
    for runs in full.values():
        for r in runs:
            parts["new programs" if r["kind"] == "new" else "changes and repairs"].append((r["lang"], r["build"]))
            parts["later changes"].append((r["lang"], r["change"]))
    for name, sessions in parts.items():
        if not sessions:
            continue
        rows, started = [], name != "new programs"
        for lang in langs:
            own = [s for of, s in sessions if of == lang]
            results = [s["result"] for s in own]
            row = [NAMES[lang], len(own), f"{mean(r['score'] for r in results):.0%}", sum(r["complete"] for r in results)]
            if started:
                row += [f"{sum(r['gained'] for r in results)} of {sum(r['wanted'] for r in results)}", f"{sum(len(r['broke']) for r in results)} of {sum(r['passed_before'] for r in results)}", sum(r["untouched"] for r in results), sum(bool(r["added"]) for r in results)]
            capped = [s for s in own if s["end"] == "out of tokens"]
            row += [sum(s["end"] != "submitted" for s in own), len(capped), sum(s["result"]["complete"] for s in capped),
                    sum(why == "stopped at the time limit" for r in results for why in r["failed"].values()), f"{mean(len(s['requests']) for s in own):.1f}"]
            row += [f"{mean(sum(value(q) for q in s['requests']) for s in own):,.0f}" for value in (lambda q: q["input"] + q["cache_write"], lambda q: q["cache_read"], lambda q: q["output"])]
            rows.append(row + [f"{100 * mean(map(cost, own)):.2f}"])
        table([name.capitalize(), "Runs", "Requirements met", "Complete", *(["New or missing requirements met", "Working cases broken", "Left every old file as it was", "Added files"] if started else []), "Never submitted",
               "Out of tokens", "Complete at token limit", "Cases stopped by the clock", "Replies", "Tokens read", "Read from the cache", "Written", "Cents"], rows)
    table(["Task", *(NAMES[lang] for lang in langs)], [[f"{task} #{trial}", *(next(f"{r['build']['result']['score']:.0%}, then {r['change']['result']['score']:.0%}" for r in runs if r["lang"] == lang) for lang in langs)]
                                                      for (task, trial), runs in full.items()])
    every = [s for r in records for s in stages(r)]
    unknown = sum(sum(s["lost"]) for s in every)
    print(f"{len(records)} runs, ${sum(map(cost, every)):.2f}" + (f", and at most ${unknown:.2f} for requests whose answer never came." if unknown else "."))
    if pathlib.Path(path).with_suffix(".requests.jsonl").exists():
        print(f"${charged(pathlib.Path(path)):.2f} charged in all, with the setup probe, interrupted blocks and the most that lost requests can cost.")


def lines(path):
    """A hard stop can leave the last write unfinished. Only newline-terminated entries count."""
    with path.open() as file:
        for line in file:
            if line.endswith("\n"):
                yield json.loads(line)


def charged(path):
    """Everything spent or still reserved by a run and the interrupted ones before it."""
    return math.fsum(entry["reserved"] if "reserved" in entry else entry["cost"] - entry["settled"]
                     for entry in lines(path.with_suffix(".requests.jsonl")))


def resume(path, previous, current, purse):
    """Charge everything already spent or still reserved, even on an interrupted block."""
    for key in current:
        if key not in ("commit", "changed") and current[key] != previous[key]:
            raise ValueError(f"can't resume: {key} changed")
    carried = charged(path)
    purse.left -= carried
    purse.note(settled=0, cost=carried, carried=True)
    records = list(lines(path))
    if any(r["harness"] != current["options"]["harness"] for r in records):
        raise ValueError("can't resume: records from another harness")
    return full_blocks(records, current["options"]["langs"])


def spent(record):
    return sum(q["cost"] for s in stages(record) for q in s["requests"])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--tasks")
    parser.add_argument("--langs")
    parser.add_argument("--version", default=VERSION, help="the commit of the Sugu compiler")
    parser.add_argument("--model", default="claude-haiku-5-5")
    parser.add_argument("--effort", default="medium")
    parser.add_argument("--trials", type=int)
    experiment = parser.add_mutually_exclusive_group()
    experiment.add_argument("--versions", action="store_true", help="compare two Sugu versions on first attempts only")
    experiment.add_argument("--early-draft", action="store_true", help="test one sentence in the guide on 33 tasks")
    experiment.add_argument("--guide-example", action="store_true", help="test a worked example in the guide on 33 tasks")
    experiment.add_argument("--round-five", action="store_true", help="compare four languages twice on all 33 public tasks")
    experiment.add_argument("--compare-effort", action="store_true", help="pair low and medium effort in Sugu and Rust")
    parser.add_argument("--paired", action="store_true", help="also try the extra sentence on the new families in trial one")
    parser.add_argument("--resume", type=pathlib.Path, metavar="FILE", help="continue using the original options and remaining budget")
    parser.add_argument("--max-dollars", type=float, default=1.0)
    parser.add_argument("--max-requests", type=int, default=6000, help="for this model, with all earlier evals")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--show", action="store_true")
    parser.add_argument("--report", metavar="FILE")
    args = parser.parse_args()
    if args.report:
        return report(args.report)
    path = args.resume
    previous = None
    if path:
        if len(sys.argv) != 3:
            parser.error("--resume FILE takes all options from the original setup")
        previous = json.loads(path.with_suffix(".setup.json").read_text())
        args = argparse.Namespace(**(vars(args) | previous["options"]))
    elif args.versions or args.early_draft or args.guide_example or args.round_five or args.compare_effort:
        if args.paired or args.langs or args.trials is not None or args.version != VERSION:
            parser.error("this experiment fixes the compilers, language, prompt and number of trials")
        if args.model != versions.MODEL or args.effort != "medium":
            parser.error("this experiment fixes the model and effort settings")
        if args.versions:
            args.langs, args.trials = ["sugu"], versions.TRIALS
            args.tasks = args.tasks or versions.families(PRACTICE)
        else:
            if args.tasks and not (args.show or args.self_test):
                parser.error("this experiment runs all 33 families")
            if args.compare_effort:
                args.langs, args.version, args.trials = list(effort.LANGS), ROUND_FIVE, 1
            elif args.round_five:
                args.langs, args.version, args.trials = list(LANGS), ROUND_FIVE, 2
            else:
                args.langs, args.trials = ["sugu"], early_draft.TRIALS
                args.version = early_draft.VERSION if args.early_draft else ROUND_FIVE
            args.tasks = args.tasks or ",".join(early_draft.families())
    else:
        args.langs = args.langs.split(",") if args.langs else list(LANGS)
        args.tasks = args.tasks or ",".join(TASKS)
        args.trials = 1 if args.trials is None else args.trials
        if args.self_test:
            raise SystemExit(0 if self_test(args.version, args.tasks.split(",")) else 1)
    if args.round_five and not 0 < args.max_dollars <= ROUND_FIVE_BUDGET:
        parser.error(f"round five allows at most ${ROUND_FIVE_BUDGET}")
    if args.compare_effort and not 0 < args.max_dollars <= effort.BUDGET:
        parser.error(f"the effort comparison allows at most ${effort.BUDGET}")
    if args.guide_example and not 0 < args.max_dollars <= early_draft.EXAMPLE_BUDGET:
        parser.error(f"the guide example allows at most ${early_draft.EXAMPLE_BUDGET}")
    with tempfile.TemporaryDirectory(prefix="sugu-tools-") as folder:
        tools = {}
        if args.versions:
            tools = versions.prepare(pathlib.Path(folder))
        if args.early_draft or args.guide_example or args.round_five or args.compare_effort:
            checksum = early_draft.SHA256 if args.early_draft else ROUND_FIVE_SHA256
            tools = versions.prepare(pathlib.Path(folder), (args.version,))
            root = tools[args.version]
            if hashlib.sha256((root / "sugu" / f"sugu-{args.version}").read_bytes()).hexdigest() != checksum:
                raise SystemExit(f"Wrong release build for {args.version}.")
            if args.round_five or args.compare_effort:
                for name in ("crates", "node", "rust", "types", "typescript"):
                    (root / name).symlink_to((common.TOOLS / name).resolve(strict=True))
        run(args, path, previous, tools)


def check_starters(tasks, tools, langs):
    """Check each port against its contract before paying for any attempts."""
    for task in tasks:
        if task.meta["kind"] == "new":
            continue
        wanted = contract(task)
        for lang in langs:
            files = starter(task, lang)
            for version, root in tools.items():
                result = grade(task, lang, version, files, tools=root)
                if "error" in result or sorted(result["failed"]) != sorted(wanted):
                    raise SystemExit(f"{task.name} {lang} {version}: starter differs from contract: {result}")
                print(f"{task.name} {lang} {version}: starter matches contract")


def run(args, path, previous, tools):
    tasks, langs = [Task(name) for name in args.tasks.split(",")], args.langs
    if args.show:
        for arm, v in (arm_versions(args, tools) or {args.version: args.version}).items():
            for task in tasks:
                for lang in langs:
                    prompt = system(task, lang, v, task.meta["kind"] != "new", tools=tools.get(v), arm=arm)
                    label = f"{lang} {arm}" if tools else lang
                    print(f"######## {task.name} {label}\n{prompt}\n---- user\n{task.brief}\n")
        return
    for task in tasks:
        for lang in langs:
            assert task.meta["kind"] == "new" or MAIN[lang] in starter(task, lang), f"{task.name} has no start in {lang}"
    if tools and not path:
        check_starters(tasks, tools, langs)
        if args.self_test:
            return
    scripts = [pathlib.Path(__file__), EVAL / "common.py", PRACTICE / "check.py", EVAL / "sandbox.sh",
               *sorted((common.TOOLS / "compare").rglob("*"))]
    if tools:
        scripts.extend([EVAL / "versions.py", EVAL / "early_draft.py"])
    if args.compare_effort:
        scripts.append(EVAL / "effort.py")
    if args.guide_example:
        scripts.append(early_draft.EXAMPLE_FILE)
    args.harness = hashlib.sha256(b"".join(p.read_bytes() for p in scripts if p.is_file())).hexdigest()[:12]
    common.MAX_REQUESTS = args.max_requests
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    RESULTS.mkdir(exist_ok=True)
    out = RESULTS / f"compare-{stamp}-{args.model}.jsonl"
    purse = Purse(args.max_dollars, out.with_suffix(".requests.jsonl"))
    info = setup(args, tasks, tools)
    kept = resume(path, previous, info, purse) if path else {}
    info["prompt_tokens"] = previous["prompt_tokens"] if path else added(args, purse, tools.get(args.version))
    if path:
        info["resumed_from"] = str(path)
    out.with_suffix(".setup.json").write_text(json.dumps(info, indent=1))
    order = random.Random(SEED)
    dearest = max((spent(r) for runs in kept.values() for r in runs), default=0)
    with open(out, "w") as file:
        for runs in kept.values():
            for record in runs:
                file.write(json.dumps(record) + "\n")
        file.flush()
        for trial in range(1, args.trials + 1):
            for task in order.sample(tasks, len(tasks)):
                shuffled = order.sample(langs, len(langs))
                if (task.name, trial) in kept:
                    continue
                if purse.left < dearest * len(langs):
                    print(f"{task.name} #{trial} isn't started, because ${purse.left:.2f} may not cover it")
                    continue
                block = f"{task.name} #{trial}"
                before = purse.left
                complete = True
                with concurrent.futures.ThreadPoolExecutor(len(langs)) as pool:
                    for record in pool.map(lambda lang: judge(attempt(task, lang, trial, args, purse, tools), tools), shuffled):
                        file.write(json.dumps(record) + "\n")
                        file.flush()
                        complete &= whole(record)
                        dearest = max(dearest, spent(record))
                        attempts = record.get("attempts") or {record["lang"]: record.get("build") or record["lookup"]}
                        results = ", ".join(f"{label}: {s['result']['score']:.0%} {s['end']}" for label, s in attempts.items())
                        prefix = f"{block} {record['lang']}" if args.compare_effort else block
                        print(f"{prefix} {results}, ${spent(record):.3f}", flush=True)
                print(f"{block} took ${before - purse.left:.3f}", flush=True)
                if not complete:
                    raise SystemExit(f"Interrupted at {block}. Resume with --resume {out}")
    print(f"Wrote {out}. At most ${args.max_dollars - purse.left:.2f} spent.")


if __name__ == "__main__":
    main()
