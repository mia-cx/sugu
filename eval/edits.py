#!/usr/bin/env python3
"""Changes to existing multi-module code in Sugu, Rust and TypeScript.

An agent gets a task, the module to change, and the modules it uses, either as
interfaces or as full source. It replies with search-and-replace edits and sees the
compiler's errors until the project compiles or it runs out of attempts. Then a hidden
check runs once. The agent never sees that check or its result.
"""

import argparse
import concurrent.futures
import datetime
import json
import pathlib
import re
import sys

import common
from common import EVAL, EXT, ROOT, Work, ask, compare, sandbox
from variants import VARIANTS

TASKS = EVAL / "edits" / "tasks"
BASE = EVAL / "edits" / "base"
SAMPLES = ROOT / "docs/research/module-interface/samples/src/ditherette"
MODULES = ("pixels", "palette", "dither", "history", "palette_files", "atlas")
# `--today` uses these instead, which the real compiler accepts. What the folder doesn't
# have in Rust or TypeScript comes from BASE.
TODAY = EVAL / "today"
TODAY_MODULES = ("pixels", "palette", "dither", "history", "palette_text")
COMPILER = "/opt/sugu/sugu"
today = False
CHECKER = "/opt/sugu/sugu-modules"
NAMES = {"sugu": "Sugu", "rust": "Rust (edition 2021, standard library only)", "typescript": "TypeScript (strict)"}

PROTOCOL = """You change code in an existing {name} project. Reply only with edits in this form:

FILE {path}
<<<<<<< SEARCH
lines copied exactly from the file
=======
the lines that replace them
>>>>>>> REPLACE

SEARCH must match the file once, including indentation. Use several short blocks for several places. For a new file, leave SEARCH empty. You can only change the file the task names. You will see compiler errors, if any, and can then reply with more edits against the changed file.
"""
NOTES = {
    "sugu": "",
    "rust": "\nModules are declared in the crate root for you; use `crate::name`.\n",
    "typescript": "\nImport modules as `./name.ts`. The code runs in Node by removing its types, so `enum`, namespaces and "
                  "constructor parameter properties are not allowed.\n",
}


def path_of(lang, module):
    if today and lang == "sugu":
        return f"{module}.sg"
    folder = {"sugu": "src/ditherette/", "rust": "src/", "typescript": "src/"}[lang]
    if lang == "sugu" and module == "files":
        folder = "src/std/"
    return f"{folder}{module}.{EXT[lang]}"


def base(lang):
    files = {}
    if today:
        for module in TODAY_MODULES:
            name = f"{module}.{EXT[lang]}"
            own = TODAY / "base" / lang / name
            files[path_of(lang, module)] = (own if own.exists() else BASE / lang / name).read_text()
        return files
    for module in MODULES + (("files",) if lang != "sugu" else ()):
        folder = SAMPLES if lang == "sugu" and module != "atlas" else BASE / lang
        files[path_of(lang, module)] = (folder / f"{module}.{EXT[lang]}").read_text()
    return files


def parse_edits(reply):
    """[(path, old, new)], or raises ValueError with advice."""
    edits, path = [], None
    pattern = re.compile(r"^FILE +`?([^\n`]+?)`? *$|^<<<<<<< SEARCH\n(.*?)^=======\n(.*?)^>>>>>>> REPLACE",
                         re.S | re.M)
    for m in pattern.finditer(reply):
        if m[1]:
            path = m[1].strip()
        elif path is None:
            raise ValueError("Write a FILE line before the first block.")
        else:
            edits.append((path, m[2], m[3]))
    if not edits:
        raise ValueError("No edit found. Use FILE lines and SEARCH/REPLACE blocks as described.")
    return edits


def apply(files, edits, allowed=None):
    files = dict(files)
    for path, old, new in edits:
        if allowed and path != allowed:
            raise ValueError(f"You can only change {allowed}, not {path}. No edit was applied.")
        text = files.get(path, "")
        if not old.strip():
            if text.strip():
                raise ValueError(f"SEARCH is empty, but {path} already exists. No edit was applied.")
            files[path] = new
            continue
        found = text.count(old)
        if found != 1:
            first = old.strip().splitlines()[0]
            raise ValueError(f"The SEARCH block starting with `{first}` matches {path} {found} times; "
                             "it must match once. No edit was applied.")
        files[path] = text.replace(old, new)
    return files


def tasks_folder():
    return TODAY / "tasks" if today else TASKS


class Task:
    def __init__(self, name, lang):
        self.name, self.lang, self.folder = name, lang, tasks_folder() / name
        self.meta = json.loads((self.folder / "task.json").read_text())
        self.path = path_of(lang, self.meta["edit"])
        own = self.folder / lang
        api = own / "api.txt"
        lines = "\n".join(f"- {line}" for line in api.read_text().splitlines()) if api.exists() else ""
        self.text = (self.folder / "task.md").read_text().replace("{api}", lines)
        self.expected = (self.folder / "expected.txt").read_text() if (self.folder / "expected.txt").exists() else None
        self.files = base(lang)
        if (own / "start.edits").exists():
            self.files = apply(self.files, parse_edits((own / "start.edits").read_text()))
        self.solution = apply(self.files, parse_edits((own / "solution.edits").read_text()))
        self.check = (own / f"check.{EXT[lang]}").read_text()
        self.probe = (own / f"probe.{EXT[lang]}").read_text() if self.meta.get("probe") else None
        self.probe_expect = (own / "probe.expect").read_text().strip() if self.probe else None


# ---- Building and running a project ----

def crate(files, extra=""):
    modules = sorted(re.match(r"src/(\w+)\.rs", f)[1] for f in files)
    return "".join(f"pub mod {m};\n" for m in modules) + extra


def compile_project(lang, files, flags=()):
    """None when it compiles, else the compiler's messages."""
    if lang == "sugu" and today:
        with Work({**files, "main.sg": "fn main() {}\n"}) as work:
            status, _, err = sandbox(work, [COMPILER, "check", "."], 20)
    elif lang == "sugu":
        with Work(files) as work:
            status, _, err = sandbox(work, [CHECKER, "check", "/work", *flags], 20)
    elif lang == "rust":
        with Work({**files, "src/lib.rs": crate(files)}) as work:
            status, _, err = sandbox(work, ["/opt/rust/bin/rustc", "--edition", "2021", "--crate-type", "lib", "--cap-lints",
                                            "allow", "--emit=metadata", "-o", "/tmp/lib.rmeta", "src/lib.rs"], 120)
    else:
        with Work({**files, "package.json": '{"type":"module"}'}) as work:
            status, err, more = sandbox(work, [*common.TSC, *sorted(files)], 120)
            err += more
    return None if status == 0 else err.strip() or f"exit status {status}"


def run_check(lang, files, check, flags=()):
    """(status, stdout, stderr) of a project with one more module that calls it."""
    if lang == "sugu" and today:
        with Work({**files, "main.sg": check}) as work:
            return sandbox(work, [COMPILER, "run", "."], 60)
    if lang == "sugu":
        with Work({**files, "src/check.sg": check}) as work:
            return sandbox(work, [CHECKER, "run", "/work", "check", *flags], 60)
    if lang == "rust":
        main = crate({**files, "src/check.rs": check}, "fn main() { check::run() }\n")
        with Work({**files, "src/check.rs": check, "src/main.rs": main}) as work:
            build = "rustc --edition 2021 --cap-lints allow -o /tmp/main src/main.rs && /tmp/main"
            return sandbox(work, ["/bin/bash", "-c", build], 180)
    with Work({**files, "src/check.ts": check, "package.json": '{"type":"module"}'}) as work:
        build = " ".join([*common.TSC, *sorted(files), "src/check.ts"]) + " && node src/check.ts"
        return sandbox(work, ["/bin/bash", "-c", build], 180)


def judge(task, files, variant):
    """None when the hidden check passes, else what went wrong."""
    check, probe = task.check, task.probe
    flags = [f for f in variant.flags if not f.startswith("--labels")]
    if task.lang == "sugu" and flags:
        check = variant.prepare({**task.solution, "src/check.sg": check})["src/check.sg"]
    status, out, err = run_check(task.lang, files, check, flags)
    if status != 0:
        return f"check failed: {(err or out)[-1500:]}"
    difference = compare(out, task.expected)
    if difference:
        return f"wrong result: {difference}"
    if probe:
        status, out, err = run_check(task.lang, files, probe, flags)
        if status == 0 or task.probe_expect not in out + err:
            return "its fields are not hidden"
    return None


# ---- What the agent reads ----

def fenced(path, text, note=""):
    return f"`{path}`{note}:\n\n```\n{text.rstrip()}\n```\n\n"


def interfaces(lang, files, modules):
    """Module path to its public declarations without bodies, with documentation."""
    if lang == "rust":
        return {m: rust_interface(files[path_of(lang, m)]) for m in modules}
    if lang == "typescript":
        command = [c for c in common.TSC if c != "--noEmit"]
        command += ["--rewriteRelativeImportExtensions", "--declaration", "--emitDeclarationOnly", "--outDir", "/work/out"]
        with Work({**files, "package.json": '{"type":"module"}'}) as work:
            sandbox(work, [*command, *(path_of(lang, m) for m in modules)], 120)
            out = {}
            for m in modules:
                text = next(pathlib.Path(work, "out").rglob(f"{m}.d.ts")).read_text()
                # Private members are only a brand in a declaration file.
                out[m] = re.sub(r"(?m)^ +#private;\n", "", text)
            return out
    shown = {}
    if today:
        with Work({**files, "main.sg": "fn main() {}\n"}) as work:
            status, out, err = sandbox(work, [COMPILER, "interface", "."], 20)
        assert status == 0, err
        # Every module starts with a comment that names its file.
        found = re.split(r"(?m)^// (?:\./)?(\S+)\.sg\n", out)
        found = dict(zip(found[1::2], found[2::2]))
        return {m: found[m].strip() for m in modules}
    with Work(files) as work:
        for m in modules:
            module = f"std::{m}" if m in ("files", "text") else f"ditherette::{m}"
            shown[m] = sandbox(work, [CHECKER, "show", "/work", module], 20)[1]
    return shown


def rust_interface(text):
    """Public items without bodies or private fields. Expects rustfmt's layout."""
    out, docs, lines, i = [], [], text.splitlines(), 0
    in_impl = False
    while i < len(lines):
        line = lines[i]
        body = line.strip()
        if body.startswith(("///", "#[")):
            docs.append(line)
        elif line.startswith("impl"):
            out += [line]
            in_impl, docs = True, []
        elif in_impl and line == "}":
            out += ["}", ""]
            in_impl = False
        elif body.startswith("pub fn"):
            out += docs + [re.sub(r" \{$", ";", line)]
            docs = []
            close = line[: len(line) - len(line.lstrip())] + "}"
            while lines[i] != close:
                i += 1
        elif body.startswith("pub struct"):
            fields = []
            i += 1
            while lines[i] != "}":
                fields.append(lines[i])
                i += 1
            public = [f for f in fields if f.strip().startswith(("pub ", "///"))]
            hidden = [] if len(public) == len(fields) else ["    // private fields"]
            out += docs + [line, *public, *hidden, "}", ""]
            docs = []
        elif body.startswith("use ") and not in_impl:
            out += [line]
        elif body:
            docs = []
            if line.startswith(("fn ", "    fn ")):
                close = line[: len(line) - len(line.lstrip())] + "}"
                while lines[i] != close:
                    i += 1
        elif out and out[-1] and not in_impl:
            out.append("")
        i += 1
    return re.sub(r"(?m)^impl .*\{\n(?:.*\n)??\}\n", "", "\n".join(out)).strip()


def prompt(task, context, variant, files):
    """The user message: the task, the module to change, and the modules it uses."""
    lang, meta = task.lang, task.meta
    parts = [variant.show(task.text) + "\n"]
    if meta.get("new"):
        parts.append(f"Create `{task.path}`. ")
    else:
        parts.append("The file to change, " + fenced(task.path, variant.show(files[task.path])))
    parts.append("It can use these modules.\n\n")
    host = meta.get("host", [])
    wanted = meta["deps"] + host
    shown = interfaces(lang, files, wanted)
    for m in wanted:
        path = path_of(lang, m)
        if context == "source" and m not in host:
            parts.append(fenced(path, variant.show(files[path])))
        else:
            parts.append(fenced(path, variant.show(shown[m]), ", public interface only"))
    if meta.get("diagnostics"):
        parts.append("The compiler now says:\n\n```\n" + messages(task, files, variant)[0] + "\n```\n")
    return "".join(parts).strip()


def messages(task, files, variant):
    """The compiler's messages as the agent sees them, or None when there are none."""
    errors = []
    if task.lang == "sugu":
        files = dict(files)
        if task.path in files:
            files[task.path], errors = variant.read(files[task.path])
    found = [f"{task.path}:{line}: S001: {message}" for line, message in errors]
    if not found:
        text = compile_project(task.lang, files, variant.flags)
        if text is None:
            return None, files
        found = text.splitlines()
    if task.lang == "sugu":
        found = [variant.show(line) for line in found[:20]]
        if variant.bare:
            found = [re.sub(r"^(\S+:\d+: \w+):.*", r"\1", line) for line in found]
    text = "\n".join(found)
    return (text if len(text) < 6000 else text[:6000] + "\n[more messages left out]"), files


def system(lang, refs, variant):
    text = PROTOCOL.format(name=NAMES[lang], path=path_of(lang, "example")) + NOTES[lang]
    if lang != "sugu":
        return text
    if not refs:
        return text + "\nSugu is a new language. Learn it from the code you see.\n"
    if today:
        with Work({}) as work:
            status, library, err = sandbox(work, [COMPILER, "interface", "std"], 20)
        assert status == 0, err
        return text + "\n" + "\n".join(common.versioned("c")) + "\n" + library
    parts = {"short": ("core", "modules"), "tiny": ("tiny",)}[refs]
    full = common.reference(*parts)
    return text + "\n" + (variant.reference(full) if refs == "short" else full)


# ---- The loop ----

def attempt(task, arm, trial, args):
    variant = VARIANTS[arm["variant"]]()
    files = variant.prepare(task.files) if task.lang == "sugu" else task.files
    text = {"type": "text", "text": prompt(task, arm["context"], variant, files), "cache_control": {"type": "ephemeral"}}
    conversation = [{"role": "user", "content": [text]}]
    record = {"task": task.name, "lang": task.lang, "trial": trial, "model": args.model, **arm,
              "passed": False, "attempts": 0, "requests": [], "feedback": [], "replies": []}
    # The agent edits what it was shown, so its copy of the file stays in the variation's syntax.
    own = dict(files)
    if task.path in own:
        own[task.path] = variant.show(own[task.path])
    head = system(task.lang, arm["reference"], variant)
    for _ in range(args.max_attempts):
        content, reply, tokens = ask(args.model, head, conversation, args.effort)
        record["attempts"] += 1
        record["requests"].append(tokens)
        record["replies"].append(reply)
        try:
            own = apply(own, parse_edits(reply), task.path)
            feedback, checked = messages(task, own, variant)
            feedback = feedback and "The compiler says:\n\n```\n" + feedback + "\n```\n\nReply with edits that fix this."
        except ValueError as error:
            feedback = str(error)
        if feedback is None:
            record["outcome"] = judge(task, checked, variant) or "passed"
            record["passed"] = record["outcome"] == "passed"
            break
        record["feedback"].append(feedback)
        conversation += [{"role": "assistant", "content": content}, {"role": "user", "content": feedback}]
    else:
        record["outcome"] = "never compiled"
    return record


def self_test(tasks, langs, write, jobs):
    """The start fails, the solution passes, and every variation keeps both true."""
    if write:
        for name in tasks:
            task = Task(name, langs[0])
            if task.expected is None:
                status, out, err = run_check(langs[0], task.solution, task.check)
                assert status == 0, err or out
                (task.folder / "expected.txt").write_text(out)

    def solution(task):
        return compile_project(task.lang, task.solution) or judge(task, task.solution, VARIANTS["current"]())

    def start(task):
        broken = task.meta.get("new") or compile_project(task.lang, task.files)
        return None if broken or judge(task, task.files, VARIANTS["current"]()) else "it already passes"

    def prompted(task):
        """What the agent reads declares something for every module the task can use."""
        shown = interfaces(task.lang, task.files, task.meta["deps"])
        declares = r"(?m)^\s*(export |pub |declare )*(move )?(struct|fn|class|interface|function|constructor)\b"
        missing = [m for m in task.meta["deps"] if not re.search(declares, shown.get(m, ""))]
        text = prompt(task, "interfaces", VARIANTS["current"](), task.files)
        missing += [m for m in task.meta["deps"] if shown[m].strip() not in text]
        return f"nothing shown for {', '.join(missing)}" if missing else None

    def varied(task, label):
        variant, files = VARIANTS[label](), {}
        for path, text in variant.prepare(task.solution).items():
            files[path], errors = variant.read(variant.show(text))
            if errors:
                return str(errors)
        return compile_project(task.lang, files, variant.flags) or judge(task, files, variant)

    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        checks = {}
        for name in tasks:
            for lang in langs:
                task = Task(name, lang)
                checks[f"{name} {lang}: solution passes"] = pool.submit(solution, task)
                checks[f"{name} {lang}: start fails"] = pool.submit(start, task)
                checks[f"{name} {lang}: prompt shows its modules"] = pool.submit(prompted, task)
                for label in VARIANTS if lang == "sugu" and not today else ():
                    checks[f"{name} sugu in {label}"] = pool.submit(varied, task, label)
        problems = {label: future.result() for label, future in checks.items()}
    for label, problem in problems.items():
        print(f"{'FAIL' if problem else 'ok  '} {label}" + (f": {problem}" if problem else ""))
    return not any(problems.values())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", default="claude-haiku-5-5")
    parser.add_argument("--effort", default="medium")
    parser.add_argument("--langs", default="sugu,rust,typescript")
    parser.add_argument("--tasks", default="")
    parser.add_argument("--contexts", default="interfaces,source")
    parser.add_argument("--reference", default="short", choices=["short", "tiny", "none"], help="for Sugu")
    parser.add_argument("--variants", default="current", help="for Sugu: " + ",".join(VARIANTS))
    parser.add_argument("--trials", type=int, default=2)
    parser.add_argument("--max-attempts", type=int, default=4)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--today", action="store_true", help="the tasks for today's compiler")
    parser.add_argument("--self-test", action="store_true", help="check tasks and solutions; no API calls")
    parser.add_argument("--write-expected", action="store_true", help="with --self-test, fill in missing expected.txt")
    parser.add_argument("--show", action="store_true", help="print the prompts; no API calls")
    args = parser.parse_args()
    global today
    today = args.today

    tasks = args.tasks.split(",") if args.tasks else sorted(p.name for p in tasks_folder().iterdir())
    langs = args.langs.split(",")
    common.build_tools()
    if args.self_test:
        raise SystemExit(0 if self_test(tasks, langs, args.write_expected, args.jobs) else 1)
    arms = [{"context": c, "variant": v, "reference": None if args.reference == "none" else args.reference}
            for c in args.contexts.split(",") for v in args.variants.split(",")]
    loaded = {(name, lang): Task(name, lang) for name in tasks for lang in langs}
    if args.show:
        for task in loaded.values():
            for arm in arms:
                variant = VARIANTS[arm["variant"]]()
                files = variant.prepare(task.files) if task.lang == "sugu" else task.files
                print(f"######## {task.name} {task.lang} {arm}\n{system(task.lang, arm['reference'], variant)}\n---- user\n"
                      f"{prompt(task, arm['context'], variant, files)}\n")
        return
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    common.RESULTS.mkdir(exist_ok=True)
    out = common.RESULTS / f"edits-{stamp}-{args.model}.jsonl"
    jobs = [(loaded[t, lang], arm, n) for t in tasks for lang in langs for arm in arms for n in range(1, args.trials + 1)]
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool, open(out, "w") as file:
        futures = {pool.submit(attempt, *job, args): job for job in jobs}
        for future in concurrent.futures.as_completed(futures):
            task, arm, trial = futures[future]
            label = f"{task.name} {task.lang} {arm['context']} {arm['variant']} {arm['reference']} #{trial}"
            try:
                record = future.result()
            except Exception as error:  # A run that the API stopped is not a result.
                print(f"skipped {label}: {error}", file=sys.stderr)
                continue
            file.write(json.dumps(record) + "\n")
            file.flush()
            print(f"{label}: {record['attempts']} attempts, {record['outcome'][:150]!r}")
    print(f"Wrote {out.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
