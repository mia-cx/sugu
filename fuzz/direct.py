"""Compares the direct generator with the interpreter on random programs.

    python3 fuzz/direct.py --seconds 60
    python3 fuzz/direct.py --seed 1234      # a failure again

Every program stays inside what the generator accepts today: functions that call each
other and give a number, a boolean, text, a list of these or nothing, structs, borrows, all
operators, everything in `String` and `Array`, `if`, loops, `return` and `print`. Status, output
and the place of a panic must be the same. The generator itself reports text that is still alive at the end.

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
NUMBERS = [0, 1, -1, 7, 2**31 - 1, -(2**31) + 1, "(-2147483647 - 1)"]
# A function with very many variables is the only thing that it may refuse.
TOO_LARGE = (1, b"", b"sugu: error: direct generator stack frame exceeds 4080 bytes\n")
# What a list can hold.
KINDS = ["Int", "Bool", "String"]
# Parameters that take, lend or change a list or a single value.
LENT = [f"{mode}Array<{kind}>" for kind in KINDS for mode in ("", "&", "&mut ")] + ["&mut Int", "&mut String", "&String"]
# Empty, short, longer than a word of memory, and with characters of several bytes.
TEXTS = ["", "a", "b", "ab", "0", "seventeen letters", "é", "日本", "👍", 'say \\"hi\\"\\n']
# A call beyond this many returns at once.
CALLS = 200


class Writer:
    def __init__(self, random):
        self.random, self.names, self.loops, self.nested = random, 0, 0, 0
        self.functions = []
        # Functions with a result, as (parameters, result). Each calls only earlier ones.
        self.results = []
        # What `return` gives in the function that is being written.
        self.returns = None
        fields = [(f"a{n}", random.choice(["Int", "Int", "Bool", "String"])) for n in range(random.randint(1, 7))]
        self.fields = [*fields, ("n", "Int"), ("s", "String"), ("calls", "Int")]
        random.shuffle(self.fields)

    def constant(self, ty):
        if ty == "Int":
            odd = self.random.random() < 0.04
            return str(self.random.choice(NUMBERS) if odd else self.random.randint(-1000, 1000))
        if ty == "Bool":
            return self.random.choice(["true", "false"])
        if self.random.random() < 0.6:
            return f'"{self.random.choice(TEXTS)}"'
        return f"String#fromInt({self.random.randint(-99, 99_999)})"

    def value(self, scope, ty):
        """Something of this type: a variable, a field of a row, or something new."""
        found = [name for name, has in scope.items() if has in (ty, f"&{ty}", f"&mut {ty}")]
        # An element of a list, which can be missing.
        found += [f"{name}[{self.element(name)}]" for name, has in scope.items() if has.endswith(f"Array<{ty}>")]
        found += [f"{row}.{field}" for row, has in scope.items() if has.endswith("Row")
                  for field, kind in self.fields if kind == ty and field != "calls"]
        if ty == "String" and self.random.random() < 0.2:
            return f"String#fromInt({self.value(scope, 'Int')})"
        return self.random.choice(found) if found and self.random.random() < 0.85 else self.constant(ty)

    def new(self, scope, ty):
        self.names += 1
        scope[f"v{self.names}"] = ty
        return f"v{self.names}"

    def expression(self, scope, ty, depth=2):
        """Operators around values and calls. The calls print, so their order shows."""
        random, chance = self.random, self.random.random()
        if depth == 0 or chance < 0.25:
            return self.value(scope, ty)
        if chance < 0.4 and (call := self.result(scope, ty)):
            return call
        inner = lambda kind: self.expression(scope, kind, depth - 1)
        # Text in a variable, so its length can say where it ends.
        texts = [name for name, has in scope.items() if has in ("String", "&String", "&mut String")]
        if texts and ty != "Bool" and random.random() < 0.15:
            return self.part(random.choice(texts), ty)
        lists = [name for name, has in scope.items() if "Array<" in has]
        if ty == "Int" and lists and random.random() < 0.15:
            return f"Array#len(&{random.choice(lists)})"
        words = [name for name in lists if scope[name].endswith("Array<String>")]
        if ty == "String" and words and random.random() < 0.15:
            return f"String#join(&{random.choice(words)}, {self.constant('String')})"
        if ty == "String":
            # Mostly something short, so text in a loop grows without doubling each time.
            more = inner("String") if random.random() < 0.15 else self.constant("String")
            return f"({inner('String')} + {more})" if chance < 0.8 else f"({more} + {inner('String')})"
        if ty == "Int" and random.random() < 0.15:
            return f"String#len({inner('String')})"
        if ty == "Int":
            sign = random.choice("++--*/%-")
            if chance > 0.95:
                return f"-({inner('Int')})"
            # Small divisors and products keep most programs alive.
            right = self.value(scope, "Int") if random.random() < 0.3 else str(random.choice([-3, -1, 1, 2, 7, 10]))
            return f"({inner('Int')} {sign} {right if sign in '*/%' else inner('Int')})"
        if chance < 0.6:
            return f"({inner('Int')} {random.choice(['<', '<=', '>', '>=', '==', '!='])} {inner('Int')})"
        if chance < 0.7:
            kind = random.choice(["Bool", "String", "String"])
            return f"({inner(kind)} {random.choice(['==', '!='])} {inner(kind)})"
        if chance < 0.8:
            return f"(not {inner('Bool')})"
        return f"({inner('Bool')} {random.choice(['and', 'or'])} {inner('Bool')})"

    def part(self, text, ty):
        """A byte or a slice. Some lie outside or cut a character in two, which is a panic."""
        random, size = self.random, f"String#len({text})"
        if ty == "Int":
            # With a letter in front, even an empty text has a first and a last byte.
            places = ["0", size] if random.random() < 0.9 else ["-1", "3", f"{size} + 1"]
            return f'String#byteAt("x" + {text}, {random.choice(places)})'
        if random.random() < 0.9:
            return f"String#slice({text}, {random.choice(['0', size])}, {size})"
        return f"String#slice({text}, {random.choice(['0', '1', '-1'])}, {random.choice(['1', '2', f'{size} + 1', '0'])})"

    def result(self, scope, ty):
        """A call that gives this type, or nothing."""
        known = [n for n, (_, gives) in enumerate(self.results) if gives == ty]
        if not known:
            return None
        n = self.random.choice(known)
        arguments = self.arguments(scope, self.results[n][0].values())
        return None if arguments is None else f"g{n}({', '.join(arguments)})"

    def arguments(self, scope, kinds):
        """One for each parameter, or None if this place can't lend what is needed. What is
        lent is not used by the others. The same text often goes in twice."""
        random, free, lent = self.random, dict(scope), {}
        for at, kind in enumerate(kinds):
            if kind.startswith("&"):
                mode = "mut " if kind.startswith("&mut ") else ""
                place = self.lendable(free, kind.removeprefix(f"&{mode}"), writes=bool(mode))
                if not place:
                    return None
                name, text = place
                del free[name]
                lent[at] = f"&{mode}{text}"
        return [lent.get(at) or (self.list(free, kind) if kind.startswith("Array<") else self.value(free, kind))
                for at, kind in enumerate(kinds)]

    def lendable(self, scope, ty, writes):
        """A variable of this type or an element of a list, with the name that is then taken."""
        fits = lambda has, ty: has in (ty, f"&mut {ty}") or not writes and has == f"&{ty}"
        # The counter of a loop stays its own.
        places = [(name, name) for name, has in scope.items() if fits(has, ty) and name[0] != "i"]
        places += [(name, f"{name}[{self.random.choice(['0', '0', f'Array#len(&{name}) - 1', '1'])}]")
                   for name, has in scope.items() if ty in KINDS and fits(has, f"Array<{ty}>")]
        return self.random.choice(places) if places else None

    def list(self, scope, ty):
        """A new list: written out, copied, or from a function."""
        self.nested += 1
        try:
            return self.made(scope, ty)
        finally:
            self.nested -= 1

    def made(self, scope, ty):
        random, item = self.random, ty[6:-1]
        known = [name for name, has in scope.items() if has.endswith(ty)]
        if known and random.random() < 0.4:
            return f"Array#copy(&{random.choice(known)})"
        if self.nested < 3 and random.random() < 0.2 and (call := self.result(scope, ty)):
            return call
        return f"[{', '.join(self.expression(scope, item, int(self.nested < 3)) for _ in range(random.choice([1, 2, 3, 3, 5])))}]"

    def element(self, name):
        """An index that is mostly right."""
        return self.random.choice(["0"] * 8 + [f"Array#len(&{name}) - 1"] * 8 + ["1", "1", "2", "-1", f"Array#len(&{name})"])

    def edit(self, scope, depth):
        """A statement about a list, if there is one."""
        random = self.random
        item = random.choice(KINDS)
        ty = f"Array<{item}>"
        owned = [name for name, has in scope.items() if has == ty]
        changed = owned + [name for name, has in scope.items() if has == f"&mut {ty}"]
        seen = changed + [name for name, has in scope.items() if has == f"&{ty}"]
        chance = random.random()
        if not changed or chance < 0.15:
            made = self.list(scope, ty)
            return [f"let {self.new(scope, ty)}: {ty} = {made}"]
        name = random.choice(changed)
        others = {known: has for known, has in scope.items() if known != name}
        if chance < 0.35:
            return [f"Array#push(&mut {name}, {self.expression(others, item)})"]
        if chance < 0.45:
            removed = f"Array#remove(&mut {name}, {self.element(name)})"
            return [removed if random.random() < 0.5 else f"let {self.new(scope, item)} = {removed}"]
        if chance < 0.6:
            return [f"{name}[{self.element(name)}] = {self.expression(scope, item)}"]
        if chance < 0.68:
            fresh = self.list(others, ty)
            return [f"let {self.new(scope, ty)} = replace(&mut {name}, {fresh})"]
        if chance < 0.74 and owned:
            # It is whole again before anything else can look at it.
            name = random.choice(owned)
            others = {known: has for known, has in scope.items() if known != name}
            fresh = self.list(others, ty)
            return [f"let {self.new(scope, ty)} = move {name}", f"{name} = {fresh}"]
        if chance < 0.8:
            return [f"{name} = {self.list(scope, ty)}"]
        if not depth:
            return [f"print(Array#len(&{name}))"]
        self.names += 1
        each, writes = f"e{self.names}", random.random() < 0.5
        name = random.choice(changed if writes else seen)
        inner = {known: has for known, has in scope.items() if known != name}
        if not writes:
            inner[name] = f"&{ty}"
        inner[each] = f"&mut {item}" if writes else f"&{item}"
        self.loops += 1
        body = self.block(inner, depth - 1)
        if writes:
            body.insert(0, f"{each} = {self.expression(inner, item)}")
        self.loops -= 1
        return [f"for {each} in &{'mut ' * writes}{name} {{", *body, "}"]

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
        arguments = self.arguments(scope, self.functions[into].values())
        return [] if arguments is None else [f"f{into}({', '.join(arguments)})"]

    def block(self, scope, depth):
        random, lines, scope = self.random, [], dict(scope)
        for _ in range(random.randint(1, 6)):
            chance, rows = random.random(), [name for name, ty in scope.items() if ty in ("Row", "&mut Row")]
            if chance < 0.35 and rows:
                field, ty = random.choice([known for known in self.fields if known[0] != "calls"])
                value = self.expression(scope, ty)
                lines.append(f"{random.choice(rows)}.{field} = {value}")
            elif chance < 0.5:
                ty = random.choice(["Int", "Int", "Bool"])
                value = self.expression(scope, ty)
                lines.append(f"let {self.new(scope, ty)} = {value}")
            elif chance < 0.6:
                # Replace a variable while others may still have its text.
                known = [name for name, ty in scope.items() if ty in ("String", "&mut String")]
                if known and random.random() < 0.4:
                    lines.append(f"{random.choice(known)} = {self.expression(scope, 'String')}")
                    continue
                text = self.expression(scope, "String")
                lines.append(f"let {self.new(scope, 'String')} = {text}")
            elif chance < 0.68:
                lines += self.edit(scope, depth)
            elif chance < 0.76 and depth:
                lines += [f"if {self.expression(scope, 'Bool')} {{", *self.block(scope, depth - 1), "}"]
                if random.random() < 0.4:
                    lines[-1:] = ["} else {", *self.block(scope, depth - 1), "}"]
            elif chance < 0.82 and depth:
                lines += self.loop(scope, depth)
            elif chance < 0.84 and (unused := self.result(scope, random.choice(KINDS + ["Array<Int>", "Array<String>"]))):
                lines.append(unused)
            elif chance < 0.88 and self.functions and "calls" in scope:
                lines += self.call(scope, random.randrange(len(self.functions)))
            else:
                kinds = random.choices(["Int", "Bool", "String"], k=random.randint(1, 4))
                values = [self.expression(scope, ty, 1) for ty in kinds]
                lines.append(f"print({', '.join(values)})")
        if self.loops and random.random() < 0.15:
            lines.append(random.choice(["break", "continue"]))
        elif depth < 2 and random.random() < 0.06:
            lines.append(self.leave(scope))
        return lines

    def leave(self, scope):
        if self.returns == "status":
            # Now and then it is out of range, which is a panic.
            return f"return {self.random.choice([0, 0, 1, 3, 101, 255, 256, -1])}"
        if self.returns and self.returns.startswith("Array<"):
            owned = [name for name, has in scope.items() if has == self.returns]
            if owned and self.random.random() < 0.6:
                return f"return move {self.random.choice(owned)}"
            return f"return {self.list(scope, self.returns)}"
        return f"return {self.expression(scope, self.returns)}" if self.returns else "return"

    def parameters(self):
        """Up to 15, so some travel on the stack on both processors. A row that can be
        written is the only row."""
        kinds = [self.random.choice(["Int", "Int", "Bool", "String", "&Row"] * 2 + LENT) for _ in range(self.random.randint(0, 15))]
        if kinds and self.random.random() < 0.6:
            kinds = ["Int" if kind == "&Row" else kind for kind in kinds]
            kinds[self.random.randrange(len(kinds))] = "&mut Row"
        return {f"p{n}": kind for n, kind in enumerate(kinds)}

    def shorten(self, row):
        """Text that grows in every call would soon fill the output."""
        return [line for field, ty in self.fields if ty == "String"
                for line in (f"if String#len({row}.{field}) > 500 {{", f'{row}.{field} = ""', "}")]

    def with_result(self):
        random = self.random
        kinds = random.choices(["Int", "Int", "Bool", "String", "String"] * 2 + LENT, k=random.randint(0, 9))
        if random.random() < 0.4:
            kinds.insert(random.randint(0, len(kinds)), "&mut Row")
        parameters, gives = {f"q{n}": kind for n, kind in enumerate(kinds)}, random.choice(["Int", "Bool", "String", "String", "Array<Int>", "Array<Bool>", "Array<String>"])
        self.returns = gives
        header = ", ".join(f"{name}: {ty}" for name, ty in parameters.items())
        written = [line for name, ty in parameters.items() if ty == "&mut Row" for line in self.shorten(name)]
        body = [*written, *self.block(parameters, 2), self.leave(parameters)]
        self.returns = None
        self.results.append((parameters, gives))
        return [f"fn g{len(self.results) - 1}({header}) -> {gives} {{", *body, "}"]

    def function(self, n):
        parameters = self.functions[n]
        header = ", ".join(f"{name}: {ty}" for name, ty in parameters.items())
        written = next((name for name, ty in parameters.items() if ty == "&mut Row"), None)
        count, scope = [], dict(parameters)
        if written:
            count = [f"{written}.calls = {written}.calls + 1", f"if {written}.calls > {CALLS} {{", "return", "}"]
            count += self.shorten(written)
            # Only a function that counts may call others.
            scope["calls"] = "none"
        return [f"fn f{n}({header}) {{", *count, *self.block(scope, 2), "}"]

    def program(self):
        random = self.random
        lines = ["struct Row {", *(f"{field}: {ty}" for field, ty in self.fields), "}"]
        for _ in range(random.randint(0, 3)):
            lines += self.with_result()
        self.functions = [self.parameters() for _ in range(random.randint(1, 4))]
        for n in range(len(self.functions)):
            lines += self.function(n)
        # Ends normally, or at the limit for active calls.
        lines += ["fn deep(n: Int) {", "if n > 0 {", "deep(n - 1)", "}", "}"]
        self.returns = "status" if random.random() < 0.3 else None
        lines.append("fn main() -> Int {" if self.returns else "fn main() {")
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
        if random.random() < 0.02:
            # Grows until the memory for lists is used up.
            some = random.choice(['7', 'true', '"text"', "String#fromInt(i)"])
            lines += [f"let many = [{some.replace('(i)', '(1)')}]", f"for i in 0..{random.choice([10, 5000, 9000000])} {{",
                      f"Array#push(&mut many, {some})", "}", "print(Array#len(&many))"]
        if random.random() < 0.03:
            # Doubles until the memory for text is used up, unless it stops before.
            rounds = random.choice([5, 12, 40])
            lines += ['let long = "0123456789"', f"for i in 0..{rounds} {{", "long = long + long", "}",
                      "print(String#len(long))"]
        if random.random() < 0.1:
            lines.append(f"deep({random.choice([9000, 9998, 9999, 20_000])})")
        lines += ["print(r0.n, r0.s, r1.n, r1.s)", *([self.leave(rows)] if self.returns else []), "}"]
        return "\n".join(lines) + "\n"


def compare(sugu, folder, seed):
    """How both ended, or "too large", or what differs."""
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
    status, _, message = ends[0]
    # Otherwise a program that the interpreter can't run, or that crashes both, would
    # count as fine. A crash has a negative status.
    valid = status >= 0 if not message else status == 101 and message.startswith(b"panic: ")
    if valid and ends[1] == TOO_LARGE:
        return "too large", None
    if valid and ends[0] == ends[1]:
        return "panicked" if message else "ended", None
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
    print(f"{counts['ended']:,} programs ended normally and {counts['panicked']:,} panicked, all as in the interpreter. "
          f"{counts['too large']:,} were too large.")
    if counts["too large"] > max(1, counts.total() / 100):
        sys.exit("too many programs were too large, so stack frames may have grown by mistake")


if __name__ == "__main__":
    main()
