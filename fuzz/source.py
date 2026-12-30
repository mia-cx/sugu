"""Hostile source. Whatever the text, each command ends in time, with a result or an
ordinary error."""

import json
import re
import shutil
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
TOKEN = re.compile(r'"(?:\\.|[^"\\\n])*"|//[^\n]*|\w+|::|->|[=!<>]=|\s+|.', re.S)
ODD = """( ) { } , ; : . .. ... = == & &mut && || ! # :: -> @ $ ` ' /* */ // /// " \\ \\" - -- not and or
import export struct fn return if else match move replace while true self test main print expect Int
2147483648 -2147483648 99999999999999999999 0x10 1_000 "\\u{0}" "\\n" a.b.c.d a#b a::b (((( )))) {{{{ }}}}
""".split() + ["\0", "\ufeff", "é", "\u202e", "\r", "\t", "\n\n\n", 'test "x" {', "- -", "not not"]


def nested(random):
    """One thing inside another, far deeper than anyone writes."""
    n = random.choice([50, 199, 200, 201, 500, 5_000, 100_000])
    chain = lambda fields: "\n".join(
        f"struct S{i} {{\n" + "".join(f"{f}: S{i - 1}\n" if i else f"{f}: Int\n" for f in fields) + "}"
        for i in range(min(n, 5_000)))
    return random.choice([
        lambda: "fn main() { print(" + "(" * n + "1" + ")" * n + ") }",
        lambda: "fn main() { print(" + "-" * n + "1) }",
        lambda: "fn main() { print(" + "not " * n + "true) }",
        lambda: "fn main() { print(1" + " + 1" * n + ") }",
        lambda: "fn f(n: Int) -> Int { return n }\nfn main() { print(" + "f(" * n + "1" + ")" * n + ") }",
        lambda: "fn main() { " + "if true { " * n + "}" * n + " }",
        lambda: "fn main() { " + "while false { " * n + "}" * n + " }",
        lambda: "fn main() { if true {}" + " else if true {}" * n + " }",
        lambda: "struct S {\na: Int\n}\nfn main() { let s = S(a: 1)\nprint(s" + ".a" * n + ") }",
        lambda: 'fn main() { print("' + "a" * n + '") }',
        lambda: chain("a") + "\nfn main() {}",
        lambda: chain("ab") + "\nfn main() {}",
    ])()


def damaged(random, programs):
    tokens = TOKEN.findall(random.choice(programs))
    for _ in range(random.randint(1, 8)):
        tokens = tokens or ["x"]
        at = random.randrange(len(tokens))
        part = slice(at, at + random.randint(1, 12))
        match random.randrange(5):
            case 0:
                tokens.insert(at, random.choice(ODD))
            case 1:
                del tokens[part]
            case 2:
                tokens[at:at] = tokens[part] * random.choice([1, 2, 30])
            case 3:
                other = TOKEN.findall(random.choice(programs))
                start = random.randrange(len(other))
                tokens[part] = other[start:start + random.randint(1, 30)]
            case 4:
                other = random.randrange(len(tokens))
                tokens[at], tokens[other] = tokens[other], tokens[at]
    return "".join(tokens)


def text(random, programs):
    chance = random.random()
    if chance < 0.08:
        return nested(random)
    if chance < 0.14:
        return "".join(random.choice(ODD) + random.choice(["", " ", "\n"]) for _ in range(random.randrange(80)))
    return damaged(random, programs)


def attack(random, sugu, failure):
    files = [path for folder in ("examples", "tests", "host/tests/fmt") for path in (REPO / folder).rglob("*.sg")]
    programs = [path.read_text(errors="replace") for path in sorted(files)]
    file = sugu.folder / "a.sg"
    while True:
        data = text(random, programs).encode()
        if random.random() < 0.03:
            at = random.randrange(len(data) + 1)
            data = data[:at] + bytes([random.randrange(128, 256)]) + data[at:]
        file.write_bytes(data)

        def run(*args, given=(), seconds=20):
            done = sugu(*args, "a.sg", *given, seconds=seconds)
            # A program can end with any status, and 101 is a panic of a test. A panic of the
            # compiler says so.
            ordinary = {"run": range(256), "test": (0, 1, 101)}.get(args[0], (0, 1))
            if done and (done.returncode not in ordinary or b"internal compiler error" in done.stderr):
                problem = f"status {done.returncode}\n{done.stderr[:500].decode(errors='replace')}"
                raise failure(f"`{' '.join(args)}`: {problem}\n{data[:1500]!r}")
            return done

        def check():
            done = run("check", "--json")
            if done is None:
                raise failure(f"`check` never ends\n{data[:1500]!r}")
            try:
                errors = json.loads(done.stdout)
            except ValueError:
                raise failure(f"`check --json` prints something else: {done.stdout[:500]!r}\n{data[:1500]!r}")
            if bool(errors) != (done.returncode == 1) or done.stderr:
                raise failure(f"`check` contradicts itself: {done}\n{data[:1500]!r}")
            return not errors

        correct = check()
        counts = {"inputs": 1}
        formatted = run("fmt")
        if formatted is None:
            raise failure(f"`fmt` never ends\n{data[:1500]!r}")
        if formatted.returncode == 0:
            counts["formatted"] = 1
            once = file.read_bytes()
            if check() != correct:
                raise failure(f"formatting changes the verdict\n{data[:1500]!r}")
            again = run("fmt")
            if again is None or again.returncode or file.read_bytes() != once:
                raise failure(f"formatting twice differs\n{data[:1500]!r}")
        if correct:
            counts["correct"] = 1
            if run("interface") is None:
                raise failure(f"`interface` never ends\n{data[:1500]!r}")
            # A program may run forever. That says nothing about the compiler.
            for command in (["test"], ["test", "--faults"]):
                run(*command, seconds=2)
            files = sugu.folder / "files"
            shutil.rmtree(files, ignore_errors=True)
            files.mkdir()
            given = ["one"] if b"fn main(args" in data else []
            run("run", "--read", "files", "--write", "files", given=given, seconds=2)
        yield counts
