"""Compares the direct generator with the interpreter on random programs.

    python3 fuzz/direct.py --seconds 60
    python3 fuzz/direct.py --seed 1234      # a failure again

Every program stays inside what the generator accepts today: functions without a result
that call each other, structs of numbers, booleans and text, borrows, `+`, comparisons,
`String#fromInt`, `if`, loops, `return` and `print`. Status, output and the place of a
panic must be the same. The generator itself reports text that is still alive at the end.

Every program ends. Loops have few rounds, and a row counts the calls it went through.

Widen the programs together with the generator. It works on Linux amd64 and on Apple
silicon.
"""

import argparse
import os
import random
import subprocess
import sys
import tempfile
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
# Large ones make an overflow likely at any plus sign.
NUMBERS = [0, 1, -1, 7, 2**31 - 1, -(2**31) + 1]
# A function with very many variables is the only thing that it may refuse.
TOO_LARGE = (1, b"", b"sugu: error: direct generator stack frame exceeds 4080 bytes\n")
# A call beyond this many returns at once.
CALLS = 200


class Writer:
    def __init__(self, random):
        self.random, self.names, self.loops = random, 0, 0
        self.functions = []
        fields = [(f"a{n}", random.choice(["Int", "Int", "Bool", "String"])) for n in range(random.randint(1, 7))]
        self.fields = [*fields, ("n", "Int"), ("s", "String"), ("calls", "Int")]
        random.shuffle(self.fields)

    def constant(self, ty):
        if ty == "Int":
            odd = self.random.random() < 0.04
            return str(self.random.choice(NUMBERS) if odd else self.random.randint(-1000, 1000))
        if ty == "Bool":
            return self.random.choice(["true", "false"])
        return f"String#fromInt({self.random.randint(-99, 99_999)})"

    def value(self, scope, ty):
        """Something of this type: a variable, a field of a row, or something new."""
        found = [name for name, has in scope.items() if has == ty]
        found += [f"{row}.{field}" for row, has in scope.items() if has.endswith("Row")
                  for field, kind in self.fields if kind == ty and field != "calls"]
        if ty == "String" and (not found or self.random.random() < 0.3):
            return f"String#fromInt({self.value(scope, 'Int')})"
        return self.random.choice(found) if found and self.random.random() < 0.85 else self.constant(ty)

    def new(self, scope, ty):
        self.names += 1
        scope[f"v{self.names}"] = ty
        return f"v{self.names}"

    def condition(self, scope):
        chance = self.random.random()
        if chance < 0.6:
            sign = self.random.choice(["<", "<=", ">", ">=", "==", "!="])
            return f"{self.value(scope, 'Int')} {sign} {self.value(scope, 'Int')}"
        if chance < 0.8:
            return f"{self.value(scope, 'Bool')} {self.random.choice(['==', '!='])} {self.value(scope, 'Bool')}"
        return self.value(scope, "Bool")

    def loop(self, scope, depth):
        """A few rounds, now and then with an end that lies before the start."""
        self.names += 1
        counter, rounds = f"i{self.names}", self.random.randint(-1, 4)
        inner = {**scope, counter: "Int"}
        self.loops += 1
        if self.random.random() < 0.5:
            start = self.random.randint(-3, 3)
            lines = [f"for {counter} in {start}..{start + rounds} {{", *self.block(inner, depth - 1), "}"]
        else:
            # It counts first, so `continue` can't make it run forever. Nothing else may
            # change the counter.
            lines = [f"let {counter} = 0", f"while {counter} < {rounds} {{", f"{counter} = {counter} + 1",
                     *self.block(inner, depth - 1), "}"]
        self.loops -= 1
        return lines

    def call(self, scope, into):
        """A call of any function whose rows this place can lend."""
        random, arguments = self.random, []
        for ty in self.functions[into].values():
            if not ty.endswith("Row"):
                arguments.append(self.value(scope, ty))
                continue
            rows = [name for name, has in scope.items() if has in ("Row", "&mut Row") or has == ty]
            if not rows:
                return []
            arguments.append(ty.removesuffix("Row") + random.choice(rows))
        return [f"f{into}({', '.join(arguments)})"]

    def block(self, scope, depth):
        random, lines, scope = self.random, [], dict(scope)
        for _ in range(random.randint(1, 6)):
            chance, rows = random.random(), [name for name, ty in scope.items() if ty in ("Row", "&mut Row")]
            if chance < 0.35 and rows:
                field, ty = random.choice([known for known in self.fields if known[0] != "calls"])
                more = f" + {self.value(scope, 'Int')}" if ty == "Int" else ""
                lines.append(f"{random.choice(rows)}.{field} = {self.value(scope, ty)}{more}")
            elif chance < 0.5:
                total = " + ".join(self.value(scope, "Int") for _ in range(3))
                lines.append(f"let {self.new(scope, 'Int')} = {total}")
            elif chance < 0.6:
                text = self.value(scope, "String")
                lines.append(f"let {self.new(scope, 'String')} = {text}")
            elif chance < 0.72 and depth:
                lines += [f"if {self.condition(scope)} {{", *self.block(scope, depth - 1), "}"]
                if random.random() < 0.4:
                    lines[-1:] = ["} else {", *self.block(scope, depth - 1), "}"]
            elif chance < 0.82 and depth:
                lines += self.loop(scope, depth)
            elif chance < 0.88 and self.functions and "calls" in scope:
                lines += self.call(scope, random.randrange(len(self.functions)))
            else:
                values = [self.value(scope, random.choice(["Int", "String"])) for _ in range(random.randint(1, 4))]
                lines.append(f"print({', '.join(values)})")
        if self.loops and random.random() < 0.15:
            lines.append(random.choice(["break", "continue"]))
        elif depth < 2 and random.random() < 0.06:
            lines.append("return")
        return lines

    def parameters(self):
        """Up to 15, so some travel on the stack on both processors. A row that can be
        written is the only row."""
        kinds = [self.random.choice(["Int", "Int", "Bool", "&Row"]) for _ in range(self.random.randint(0, 15))]
        if kinds and self.random.random() < 0.6:
            kinds = ["Int" if kind == "&Row" else kind for kind in kinds]
            kinds[self.random.randrange(len(kinds))] = "&mut Row"
        return {f"p{n}": kind for n, kind in enumerate(kinds)}

    def function(self, n):
        parameters = self.functions[n]
        header = ", ".join(f"{name}: {ty}" for name, ty in parameters.items())
        written = next((name for name, ty in parameters.items() if ty == "&mut Row"), None)
        count, scope = [], dict(parameters)
        if written:
            count = [f"{written}.calls = {written}.calls + 1", f"if {written}.calls > {CALLS} {{", "return", "}"]
            # Only a function that counts may call others.
            scope["calls"] = "none"
        return [f"fn f{n}({header}) {{", *count, *self.block(scope, 2), "}"]

    def program(self):
        random = self.random
        lines = ["struct Row {", *(f"{field}: {ty}" for field, ty in self.fields), "}"]
        self.functions = [self.parameters() for _ in range(random.randint(1, 4))]
        for n in range(len(self.functions)):
            lines += self.function(n)
        # Ends normally, or at the limit for active calls.
        lines += ["fn deep(n: Int) {", "if n > 0 {", "deep(n + -1)", "}", "}", "fn main() {"]
        rows = {"r0": "Row", "r1": "Row", "calls": "none"}
        for row in ("r0", "r1"):
            fields = ", ".join(f"{field}: {'0' if field == 'calls' else self.constant(ty)}" for field, ty in self.fields)
            lines.append(f"let {row} = Row({fields})")
        for _ in range(random.randint(1, 4)):
            # A block of its own, whose variables end before the call.
            lines += ["if true {", *self.block(rows, 2), "}"]
            lines += self.call(rows, random.randrange(len(self.functions)))
        if random.random() < 0.1:
            # Text that is replaced this often must not pile up.
            lines += ["for i in 0..3000 {", "r0.s = String#fromInt(i)", "}"]
        if random.random() < 0.1:
            lines.append(f"deep({random.choice([9000, 9998, 9999, 20_000])})")
        return "\n".join([*lines, "print(r0.n, r0.s, r1.n, r1.s)", "}"]) + "\n"


def compare(sugu, folder, seed):
    """The status both ended with, or "too large", or what differs."""
    source = Writer(random.Random(seed)).program()
    path = folder / f"{seed}.sg"
    path.write_text(source)
    ends = []
    for command in ("run", "direct"):
        try:
            ran = subprocess.run([sugu, command, path.name], cwd=folder, capture_output=True, timeout=20)
        except subprocess.TimeoutExpired:
            return None, f"seed {seed}: `{command}` took too long\n{source}"
        ends.append((ran.returncode, ran.stdout, ran.stderr))
    path.unlink()
    if ends[1] == TOO_LARGE:
        return "too large", None
    if ends[0] == ends[1] and ends[0][0] in (0, 101):
        return ends[0][0], None
    return None, f"seed {seed}\ninterpreter: {ends[0]}\ndirect: {ends[1]}\n{source}"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--seconds", type=float, default=30)
    parser.add_argument("--seed", type=int, help="try only this program")
    options = parser.parse_args()
    subprocess.run(["cargo", "build", "--quiet", "-p", "sugu", "--features", "direct"], cwd=REPO, check=True)
    sugu = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target")).resolve() / "debug/sugu"

    counts, seed = Counter(), options.seed if options.seed is not None else random.randrange(10**9)
    workers = min(8, os.cpu_count() or 1)
    end = time.monotonic() + options.seconds
    with tempfile.TemporaryDirectory(prefix="sugu-direct-") as folder, ThreadPoolExecutor(workers) as pool:
        while True:
            batch = range(seed, seed + (1 if options.seed is not None else workers * 8))
            for status, failure in pool.map(lambda n: compare(sugu, Path(folder), n), batch):
                if failure:
                    sys.exit(failure)
                counts[status] += 1
            seed = batch.stop
            if options.seed is not None or time.monotonic() > end:
                break
    print(f"{counts[0]:,} programs ended normally and {counts[101]:,} panicked, all as in the interpreter. "
          f"{counts['too large']:,} were too large.")
    if counts["too large"] > max(1, counts.total() / 100):
        sys.exit("too many programs were too large, so stack frames may have grown by mistake")


if __name__ == "__main__":
    main()
