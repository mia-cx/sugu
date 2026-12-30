"""Compares the direct generator with the interpreter on random programs.

    python3 fuzz/direct.py --seconds 60
    python3 fuzz/direct.py --seed 1234      # a failure again

Every program stays inside what the generator accepts today: a `main` that calls
functions which call nothing, structs of numbers, booleans and text, borrows, `+`,
`String#fromInt`, `if` and `print`. Status, output and the place of a panic must be the
same. The generator itself reports text that is still alive at the end.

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


class Writer:
    def __init__(self, random):
        self.random, self.names = random, 0
        fields = [(f"a{n}", random.choice(["Int", "Int", "Bool", "String"])) for n in range(random.randint(1, 7))]
        self.fields = [*fields, ("n", "Int"), ("s", "String")]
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
                  for field, kind in self.fields if kind == ty]
        if ty == "String" and (not found or self.random.random() < 0.3):
            return f"String#fromInt({self.value(scope, 'Int')})"
        return self.random.choice(found) if found and self.random.random() < 0.85 else self.constant(ty)

    def new(self, scope, ty):
        self.names += 1
        scope[f"v{self.names}"] = ty
        return f"v{self.names}"

    def block(self, scope, depth):
        random, lines, scope = self.random, [], dict(scope)
        for _ in range(random.randint(1, 6)):
            chance, rows = random.random(), [name for name, ty in scope.items() if ty in ("Row", "&mut Row")]
            if chance < 0.35 and rows:
                field, ty = random.choice(self.fields)
                more = f" + {self.value(scope, 'Int')}" if ty == "Int" else ""
                lines.append(f"{random.choice(rows)}.{field} = {self.value(scope, ty)}{more}")
            elif chance < 0.5:
                total = " + ".join(self.value(scope, "Int") for _ in range(3))
                lines.append(f"let {self.new(scope, 'Int')} = {total}")
            elif chance < 0.6:
                text = self.value(scope, "String")
                lines.append(f"let {self.new(scope, 'String')} = {text}")
            elif chance < 0.75 and depth:
                lines += [f"if {self.value(scope, 'Bool')} {{", *self.block(scope, depth - 1), "}"]
            else:
                values = [self.value(scope, random.choice(["Int", "String"])) for _ in range(random.randint(1, 4))]
                lines.append(f"print({', '.join(values)})")
        return lines

    def parameters(self):
        """Up to 15, so some travel on the stack on both processors. A row that can be
        written is the only row."""
        kinds = [self.random.choice(["Int", "Int", "Bool", "&Row"]) for _ in range(self.random.randint(0, 15))]
        if kinds and self.random.random() < 0.6:
            kinds = ["Int" if kind == "&Row" else kind for kind in kinds]
            kinds[self.random.randrange(len(kinds))] = "&mut Row"
        return {f"p{n}": kind for n, kind in enumerate(kinds)}

    def program(self):
        random = self.random
        lines = ["struct Row {", *(f"{field}: {ty}" for field, ty in self.fields), "}"]
        functions = [self.parameters() for _ in range(random.randint(1, 3))]
        for n, parameters in enumerate(functions):
            header = ", ".join(f"{name}: {ty}" for name, ty in parameters.items())
            lines += [f"fn f{n}({header}) {{", *self.block(parameters, 2), "}"]
        lines.append("fn main() {")
        rows = {"r0": "Row", "r1": "Row"}
        for row in rows:
            fields = ", ".join(f"{field}: {self.constant(ty)}" for field, ty in self.fields)
            lines.append(f"let {row} = Row({fields})")
        for _ in range(random.randint(1, 4)):
            # A block of its own, whose variables end before the call.
            lines += ["if true {", *self.block(rows, 1), "}"]
            n = random.randrange(len(functions))
            arguments = [ty.removesuffix("Row") + random.choice(list(rows)) if ty.endswith("Row") else self.constant(ty)
                         for ty in functions[n].values()]
            lines.append(f"f{n}({', '.join(arguments)})")
        return "\n".join([*lines, "print(r0.n, r0.s, r1.n, r1.s)", "}"]) + "\n"


def compare(sugu, folder, seed):
    """The status both ended with, or what differs."""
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
    print(f"{counts[0]:,} programs ended normally and {counts[101]:,} panicked, all as in the interpreter")


if __name__ == "__main__":
    main()
