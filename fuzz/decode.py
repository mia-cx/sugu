"""Compares `json#decode` with a model of its rules, for random types and documents.

    python3 fuzz/decode.py --seconds 60
    python3 fuzz/decode.py --seed 1234      # one program again

The model was written from the rules alone, before there was a compiler for them. Each program
declares one random type and decodes many documents into it. Most documents fit the type or
nearly do, and some are damaged as text. The program shows every value, or the place and the
reason of the error. What `json#parse` says about the same text is shown as well, because a
mistake in the syntax must give the same error in both.
"""

import argparse
import os
import random
import re
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
BETWEEN = "\n@@next@@\n"
SCALARS = ["String", "Bool", "Int", "Float"]
NAMES = ["n", "name", "createdAt", "x1", "is_open", "N", "labels", "id"]
KEYS = [*NAMES, "", "a.b", "é", 'q"', "日本", "\n", "[0]"]
TEXTS = ["", "a", 'say "hi"', "é日👍", "\\", "\t\u2028", "\b\f\x01\x7f", "null", "1"]
LIMIT = 128


# Types are strings for scalars, or tuples: ("Array", T), ("Map", T), ("Option", T) and
# ("Struct", name, [(field, T)]).

class Types:
    def __init__(self, random):
        self.random, self.structs = random, []

    def make(self, depth):
        random = self.random
        if depth == 0 or random.random() < 0.2:
            return random.choice(SCALARS)
        kind = random.choice(["Array", "Map", "Option", "Struct", "Struct", "Struct"])
        if kind != "Struct":
            return kind, self.make(depth - 1)
        if self.structs and random.random() < 0.2:
            return random.choice(self.structs)
        names = random.sample(NAMES, random.randint(1, 5))
        fields = [(name, self.make(depth - 1)) for name in names]
        made = "Struct", f"S{len(self.structs)}", fields
        self.structs.append(made)
        return made


def written(ty):
    match ty:
        case str():
            return ty
        case "Map", inner:
            return f"Map<String, {written(inner)}>"
        case "Struct", name, _:
            return name
        case kind, inner:
            return f"{kind}<{written(inner)}>"


def owns(ty):
    match ty:
        case str():
            return False
        case ("Array" | "Map"), _:
            return True
        case "Option", inner:
            return owns(inner)
        case "Struct", _, fields:
            return any(owns(inner) for _, inner in fields)


# The model reads JSON itself, because it needs to know where each value begins. It only has
# to decide whether a text is valid. What is wrong with an invalid one is up to `parse`.

class Invalid(Exception):
    pass


class Reader:
    """Gives values as (kind, start, content). An array is its items and the place of its `]`.
    An object is a list of (key, value) in the order of first appearance, with the last value
    of each key, and the place of its `}`."""

    def __init__(self, text):
        self.text, self.at = text.encode(), 0

    def whole(self):
        value = self.value(0)
        self.space()
        if self.at != len(self.text):
            raise Invalid
        return value

    def peek(self):
        return self.text[self.at:self.at + 1]

    def space(self):
        while self.peek() and self.peek() in b" \t\n\r":
            self.at += 1

    def take(self, wanted):
        if self.text[self.at:self.at + len(wanted)] != wanted:
            raise Invalid
        self.at += len(wanted)

    def value(self, depth):
        self.space()
        start, first = self.at, self.peek()
        if first == b'"':
            return "string", start, self.string()
        for word, kind, content in (b"true", "boolean", True), (b"false", "boolean", False), (b"null", "null", None):
            if first == word[:1]:
                self.take(word)
                return kind, start, content
        if first in (b"[", b"{"):
            if depth == LIMIT:
                raise Invalid
            self.at += 1
            return self.array(start, depth + 1) if first == b"[" else self.object(start, depth + 1)
        number = re.compile(rb"-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?").match(self.text, self.at)
        if not number:
            raise Invalid
        self.at = number.end()
        return "number", start, number.group().decode()

    def array(self, start, depth):
        items = []
        self.space()
        if self.peek() == b"]":
            self.at += 1
            return "array", start, (items, self.at - 1)
        while True:
            items.append(self.value(depth))
            self.space()
            if self.peek() == b"]":
                self.at += 1
                return "array", start, (items, self.at - 1)
            self.take(b",")

    def object(self, start, depth):
        members = {}
        self.space()
        if self.peek() == b"}":
            self.at += 1
            return "object", start, (members, self.at - 1)
        while True:
            self.space()
            if self.peek() != b'"':
                raise Invalid
            key = self.string()
            self.space()
            self.take(b":")
            # A dictionary keeps the place of a key that comes again.
            members[key] = self.value(depth)
            self.space()
            if self.peek() == b"}":
                self.at += 1
                return "object", start, (members, self.at - 1)
            self.take(b",")

    def string(self):
        self.at += 1
        out = bytearray()
        while True:
            byte = self.peek()
            if not byte or byte < b" ":
                raise Invalid
            self.at += 1
            if byte == b'"':
                return out.decode()
            if byte != b"\\":
                out += byte
                continue
            escape = self.peek()
            self.at += 1
            simple = {b'"': b'"', b"\\": b"\\", b"/": b"/", b"b": b"\b", b"f": b"\f", b"n": b"\n", b"r": b"\r", b"t": b"\t"}
            if escape in simple and escape:
                out += simple[escape]
            elif escape == b"u":
                unit = self.unit()
                if 0xD800 <= unit < 0xDC00:
                    self.take(b"\\u")
                    low = self.unit()
                    if not 0xDC00 <= low < 0xE000:
                        raise Invalid
                    unit = 0x10000 + ((unit - 0xD800) << 10) + low - 0xDC00
                elif 0xDC00 <= unit < 0xE000:
                    raise Invalid
                out += chr(unit).encode()
            else:
                raise Invalid

    def unit(self):
        digits = re.compile(rb"[0-9a-fA-F]{4}").match(self.text, self.at)
        if not digits:
            raise Invalid
        self.at = digits.end()
        return int(digits.group(), 16)


class Wrong(Exception):
    """A value of another shape, as (byte, reason)."""


def quoted(key):
    """As `json#quote` writes it."""
    simple = {'"': '\\"', "\\": "\\\\", "\n": "\\n", "\r": "\\r", "\t": "\\t"}
    return '"' + "".join(simple.get(c) or (f"\\u{ord(c):04x}" if c < " " else c) for c in key) + '"'


EXPECTED = {"Array": "array", "Map": "object", "Struct": "object or array"}
KIND = {"String": "string", "Bool": "boolean", "Int": "number", "Float": "number", "Array": "array", "Map": "object", "Struct": "object"}


def expectation(ty):
    while ty[0] == "Option":
        ty = ty[1]
    return ty if isinstance(ty, str) else EXPECTED[ty[0]]


def fit(ty, value, path):
    """The value as the lines that the program shows, or `Wrong`."""
    kind, start, content = value
    if ty[0] == "Option":
        return ["None"] if kind == "null" else ["Some", *fit(ty[1], value, path)]
    wrong = lambda got: Wrong(start, f"{path}: expected {expectation(ty)}, got {got}")
    row = ty[0] == "Struct" and kind == "array"
    if not row and kind != KIND[ty if isinstance(ty, str) else ty[0]]:
        raise wrong(kind)
    match ty:
        case "String":
            return [quoted(content)]
        case "Bool":
            return [str(content).lower()]
        case "Int":
            if re.search(r"[.eE]", content):
                raise wrong("number with a fraction or exponent")
            if not -2**31 <= int(content) < 2**31:
                raise wrong("number out of range. A Float is exact up to 2^53, and json#number keeps the text")
            return [str(int(content))]
        case "Float":
            if float(content) in (float("inf"), float("-inf")):
                raise wrong("number out of range")
            # Compared as a number, since both sides may spell it in their own way.
            return [("float", float(content) + 0.0)]
        case "Array", inner:
            items, _ = content
            lines = [f"array {len(items)}"]
            for at, item in enumerate(items):
                lines += fit(inner, item, f"{path}[{at}]")
            return lines
        case "Map", inner:
            members, _ = content
            lines = [f"map {len(members)}"]
            for key, item in members.items():
                lines += [quoted(key), *fit(inner, item, f"{path}[{quoted(key)}]")]
            return lines
        case "Struct", name, fields:
            members, end = content
            if row:
                # The items are the fields in order.
                if len(members) > len(fields):
                    raise Wrong(members[len(fields)][1], f"{path}: expected {len(fields)} item{'s' * (len(fields) != 1)}, got more")
                members = {field: item for (field, _), item in zip(fields, members)}
            lines = [name]
            for field, inner in fields:
                if field in members:
                    lines += fit(inner, members[field], f"{path}.{field}")
                elif inner[0] == "Option":
                    lines.append("None")
                else:
                    raise Wrong(end, f"{path}.{field}: expected {expectation(inner)}, got missing")
            return lines


class Documents:
    """Writes texts for a type."""

    def __init__(self, random):
        self.random = random

    def space(self):
        return self.random.choice(["", "", "", "", " ", "\n", "\t\r "])

    def string(self, text):
        out = ""
        for c in text:
            if self.random.random() < 0.15 and ord(c) < 0x10000:
                out += f"\\u{ord(c):04{self.random.choice('xX')}}"
            else:
                out += quoted(c)[1:-1]
        return f'"{out}"'

    def anything(self, depth=2):
        random = self.random
        kind = random.randrange(7 if depth else 5)
        if kind == 0:
            return random.choice(["true", "false", "null"])
        if kind == 1:
            return self.string(random.choice(TEXTS))
        if kind < 5:
            return self.number()
        if kind == 5:
            return self.list([self.anything(depth - 1) for _ in range(random.randint(0, 3))])
        return self.members([(random.choice(KEYS), self.anything(depth - 1)) for _ in range(random.randint(0, 3))])

    def number(self):
        return self.random.choice(["0", "-0", "7", "-12", "2147483647", "2147483648", "-2147483648", "-2147483649", "1.5",
                                   "1.0", "1e3", "-0.0", "1E400", "0.1", "123456789012345678901234567890", "5e-324", "1e-400"])

    def list(self, items):
        return "[" + self.space() + f"{self.space()},{self.space()}".join(items) + self.space() + "]"

    def members(self, pairs):
        return "{" + self.space() + f"{self.space()},{self.space()}".join(
            f"{self.string(key)}{self.space()}:{self.space()}{value}" for key, value in pairs) + self.space() + "}"

    def fitting(self, ty, wrong):
        """A text for this type. `wrong` is how likely each value is something else."""
        random = self.random
        if random.random() < wrong:
            return self.anything()
        again = lambda inner: self.fitting(inner, wrong)
        match ty:
            case "String":
                return self.string(random.choice(TEXTS))
            case "Bool":
                return random.choice(["true", "false"])
            case "Int":
                return random.choice(["0", "-0", "7", "-12", "2147483647", "-2147483648"])
            case "Float":
                return random.choice(["0", "1.5", "-0.0", "1e3", "0.1", "2147483648", "5e-324", "1.7976931348623157e308"])
            case "Option", inner:
                return "null" if random.random() < 0.3 else again(inner)
            case "Array", inner:
                return self.list([again(inner) for _ in range(random.choice([0, 1, 2, 3]))])
            case "Map", inner:
                return self.members([(random.choice(KEYS), again(inner)) for _ in range(random.randint(0, 4))])
            case "Struct", _, fields if random.random() < 0.35:
                # As a row, sometimes one item too short or too long.
                items = [again(inner) for _, inner in fields]
                while items and random.random() < (0.5 if fields[len(items) - 1][1][0] == "Option" else wrong):
                    items.pop()
                return self.list(items + [self.anything()] * (random.random() < wrong))
            case "Struct", _, fields:
                pairs = [(field, again(inner)) for field, inner in fields
                         if random.random() > (0.4 if inner[0] == "Option" else wrong)]
                if pairs and random.random() < 0.15:
                    # The same key again. The last one counts, whatever the first one was.
                    field, inner = random.choice(fields)
                    pairs.insert(0, (field, self.anything()))
                    pairs.append((field, again(inner)))
                pairs += [(random.choice(KEYS), self.anything()) for _ in range(random.choice([0, 0, 1, 2]))
                          ] if random.random() < 0.5 else []
                if random.random() < 0.5:
                    random.shuffle(pairs)
                return self.members(pairs)

    def damaged(self, text):
        random, at = self.random, self.random.randrange(len(text) + 1)
        match random.randrange(4):
            case 0:
                return text[:at] + text[at + 1:]
            case 1:
                return text[:at]
            case 2:
                return text[:at] + random.choice(list('[]{},:"\\0-.eEu/ ') + ["\x01", "//", "\\ud800", "tru", "NaN", "\ufeff"]) + text[at:]
        return text + random.choice([" x", "]", "1", ","])

    def deep(self):
        depth = self.random.choice([127, 128, 129, 200])
        inside = self.random.choice(["", "1"])
        return "[" * depth + inside + "]" * depth


def program(ty, structs):
    """Shows each document as a value of this type."""
    lines = ["import std::files", "import std::json", "import std::text", ""]
    for _, name, fields in structs:
        move = "move " if any(owns(inner) for _, inner in fields) else ""
        lines += [f"{move}struct {name} {{", *(f"{field}: {written(inner)}" for field, inner in fields), "}", ""]
    shown = {}

    def show(ty):
        if ty == "String":
            return "print(json#quote({0}))"
        if ty == "Float":
            return 'print("float", {0})'
        if isinstance(ty, str):
            return "print({0})"
        known = written(ty)
        if known not in shown:
            shown[known] = None
            name = f"show{len(shown)}"
            shown[known] = name
            match ty:
                case "Option", inner:
                    body = ["if let Some(inner) = &value {", 'print("Some")', call(inner, "inner"), "} else {", 'print("None")', "}"]
                case "Array", inner:
                    body = ['print("array", Array#len(&value))', "for item in &value {", call(inner, "item"), "}"]
                case "Map", inner:
                    body = ['print("map", Map#len(&value))', "for key, item in &value {", "print(json#quote(key))", call(inner, "item"), "}"]
                case "Struct", struct, fields:
                    body = [f'print("{struct}")', *(call(inner, f"value.{field}") for field, inner in fields)]
            lines.extend([f"fn {name}(value: &{known}) {{", *body, "}", ""])
        return shown[known] + "(&{0})"

    def call(ty, place):
        return show(ty).format(place)

    whole = written(ty)
    last = call(ty, "value")
    lines += [f"fn decoded(text: String) -> Result<{whole}, json::Error> {{", "return json#decode(text)", "}", "",
              "fn one(text: String) -> Result<Nothing, json::Error> {", f"let value: {whole} = try json#decode(text)", last, "return Ok()", "}", "",
              "fn main() {", 'match files#read("cases") {', "Ok(all) => {",
              f'for text in &text#split(all, "{BETWEEN[1:-1]}") {{', 'print("---")',
              "match one(text) {", "Ok => {}", 'Err(e) => print("error", e.at, e.reason)', "}",
              "match json#parse(text) {", 'Ok(doc) => print("parses")', 'Err(e) => print("parse", e.at, e.reason)', "}",
              # The other way to give the target.
              "match decoded(text) {", 'Ok(value) => print("fits")', 'Err(e) => print("fails", e.at)', "}",
              "}", "}", 'Err(e) => print("no cases")', "}", "}"]
    return "\n".join(lines) + "\n"


def expected(ty, text):
    """The lines for one document, with `None` where only `parse` knows the error."""
    try:
        value = Reader(text).whole()
    except Invalid:
        return None
    try:
        return [*fit(ty, value, "$"), "parses", "fits"]
    except Wrong as wrong:
        at, reason = wrong.args
        return [f"error {at} {reason}", "parses", f"fails {at}"]


def agrees(want, got):
    if want is None:
        # Three times the same error.
        parse = next((line for line in got if line.startswith("parse ")), None)
        if parse is None or len(got) != 3:
            return False
        _, at, reason = parse.split(" ", 2)
        return got == [f"error {at} {reason}", parse, f"fails {at}"]
    if len(want) != len(got):
        return False
    for one, other in zip(want, got):
        if isinstance(one, tuple):
            if not other.startswith("float ") or float(other[6:]) != one[1]:
                return False
        elif one != other:
            return False
    return True


class Failure(Exception):
    pass


def attack(sugu, seed):
    """One type and its documents. Gives how many fit, had another shape or weren't JSON."""
    rng = random.Random(seed)
    types = Types(rng)
    ty = types.make(rng.randint(1, 4))
    documents, texts = Documents(rng), []
    for _ in range(120):
        text = documents.space() + documents.fitting(ty, rng.choice([0, 0, 0.03, 0.15])) + documents.space()
        texts.append(documents.damaged(text) if rng.random() < 0.25 else text)
    texts.append(documents.deep())
    texts = [text for text in texts if BETWEEN[1:-1] not in text]
    source = program(ty, types.structs)
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        (folder / "a.sg").write_text(source)
        # The split leaves the line ends beside the mark to the documents, which allow them.
        (folder / "cases").write_text(BETWEEN[1:-1].join(texts), newline="")
        ways = [["--interpret", "--read", ".", "a.sg"], ["--read", ".", "a.sg"]]
        if rng.random() < 0.2:
            built = subprocess.run([sugu, "build", "--no-cache", "a.sg", "-o", "a"], cwd=folder, capture_output=True, text=True, timeout=60)
            if built.returncode:
                raise Failure(f"seed {seed}: does not build\n{built.stderr[:600]}\n{source}")
            ways.append(None)
        for way in ways:
            run = subprocess.run([sugu, *way] if way else ["./a"], cwd=folder, capture_output=True, text=True, timeout=60)
            if run.returncode or run.stderr:
                raise Failure(f"seed {seed}, {way or 'native'}: status {run.returncode}\n{run.stderr[:600]}\n{source}")
            parts = [part.split("\n")[:-1] for part in run.stdout.split("---\n")[1:]]
            if len(parts) != len(texts):
                raise Failure(f"seed {seed}, {way or 'native'}: {len(parts)} answers to {len(texts)} documents\n{source}")
            for text, got in zip(texts, parts):
                want = expected(ty, text)
                if not agrees(want, got):
                    raise Failure(f"seed {seed}, {way or 'native'}:\n{text!r}\nas {written(ty)}\nmodel: {want}\nSugu:  {got}\n{source}")
    counts = {"fit": 0, "shape": 0, "syntax": 0}
    for text in texts:
        want = expected(ty, text)
        counts["syntax" if want is None else "fit" if want[-1] == "fits" else "shape"] += 1
    return counts


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--seconds", type=float, default=20)
    options.add_argument("--seed", type=int, help="try only this program")
    options.add_argument("--sugu", help="test this program instead of building one")
    options.add_argument("--print", action="store_true", help="show the program of --seed instead of running it")
    options = options.parse_args()
    if options.print:
        rng = random.Random(options.seed)
        types = Types(rng)
        ty = types.make(rng.randint(1, 4))
        sys.stdout.write(program(ty, types.structs))
        return
    if not options.sugu:
        subprocess.run(["cargo", "build", "--release", "--quiet", "-p", "sugu"], cwd=REPO, check=True)
        options.sugu = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target")) / "release/sugu"
    sugu = str(Path(options.sugu).resolve())
    if options.seed is not None:
        print(attack(sugu, options.seed))
        return
    first, end = random.randrange(10**6), time.monotonic() + options.seconds
    print(f"from seed {first}")
    total = {"programs": 0, "fit": 0, "shape": 0, "syntax": 0}

    def work(seed):
        return attack(sugu, seed) if time.monotonic() < end else None

    with ThreadPoolExecutor(8) as pool:
        for counts in pool.map(work, range(first, first + int(options.seconds * 200) + 8)):
            if counts:
                total["programs"] += 1
                for name, count in counts.items():
                    total[name] += count
    print(f"{total['programs']} types: {total['fit']} documents fit, {total['shape']} had another shape and {total['syntax']} weren't JSON")
    if not total["programs"]:
        sys.exit("nothing was compared")


if __name__ == "__main__":
    try:
        main()
    except Failure as failure:
        sys.exit(str(failure))
