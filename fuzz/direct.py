"""Compares the direct generator with the interpreter on random programs.

    python3 fuzz/direct.py --seconds 60
    python3 fuzz/direct.py --seed 1234      # a failure again

Every program stays inside what the generator accepts today: structs, enums, options, results,
lists and maps in one another, with and without a single owner, sorted, added up, searched and appended, `match` and `try`, functions that take, lend, change and give any of these,
moves, `replace`, all operators, everything in `Float`, `String`, `Array` and `Map`, `if`, loops, `return`,
`print` and `printError`, arguments and lines of input. Status, output and the place of a panic must be the same. The generator itself
reports text, lists and maps that are still alive at the end.

Every program ends. Loops have few rounds, and a row counts the calls it went through.

Widen the programs together with the generator. It works on Linux amd64 and on Apple
silicon.
"""

import argparse
import os
import random
import re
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
TOO_LARGE = (1, b"", b"sugu: error: direct generator stack frame exceeds 32752 bytes\n")
# What a list can hold.
KINDS = ["Int", "Bool", "String", "Float"]
DECIMALS = ["0.0", "1.5", "-2.5", "0.1", "3.0", "1e16", "1e-5", "123456.789", "0.5", "-0.0"]
# Empty, short, longer than a word of memory, and with characters of several bytes.
TEXTS = ["", "a", "b", "ab", "0", "seventeen letters", "é", "日本", "👍", 'say \\"hi\\"\\n']
# So few keys that they often meet, written out or computed.
KEYS = {"Int": ["0", "1", "2", "-7", "(3 - 2)", "(1 + 1)"],
        "String": ['""', '"a"', '"ab"', '"日本"', '("a" + "b")', 'String#slice("xa", 1, 2)', '("日" + "本")', '"b"']}
# A call beyond this many returns at once.
CALLS = 200


class Writer:
    """Writes one program. A scope maps each name to its type, with `&` or `&mut ` in front if
    it is borrowed. A name can also be a field, such as `r0.n`, when only that part is free."""

    def __init__(self, random):
        self.random, self.names, self.loops, self.nested = random, 0, 0, 0
        self.functions = []
        # Functions with a result, as (parameters, result). Each calls only earlier ones.
        self.results = []
        # What `return` gives in the function that is being written.
        self.returns = None
        # Variables that this statement moved away, those it must leave alone, and those that
        # an outer block needs back. Only simple statements move anything.
        self.moved, self.kept, self.outer, self.moving = [], None, set(), False
        self.origins = {}
        # The cases of each enum, option and result, with the type of what is in them, and the
        # enums that have one owner.
        self.cases, self.owners = {}, set()
        # The key and value of each kind of map, and a key that is known to be in one now.
        self.maps, self.known = {}, {}
        # Each struct holds only earlier ones. The fields, and whether it has one owner.
        self.structs, self.types = {}, [f"Array<{kind}>" for kind in KINDS]
        self.error = random.choice(["String", "Int"])
        # Whether it reads lines, and what comes after its name.
        self.reads, self.given = random.random() < 0.5, None
        if random.random() < 0.3:
            self.given = random.choices(["", "one", "two words", "--read", "é", "-7"], k=random.randint(0, 4))
        if self.reads:
            self.cases["Option<String>"] = [("Some", "String"), ("None", None)]
            self.types.append("Option<String>")
        for n in range(random.randint(0, 4)):
            if random.random() < 0.5:
                self.declare_cases(n)
                continue
            if random.random() < 0.5:
                self.declare_map(random.choice(KINDS + self.types))
                continue
            kinds = random.choices(KINDS * 2 + self.types, k=random.randint(1, 5))
            while sum(map(self.words, kinds)) > 8:
                kinds.pop()
            kinds = kinds or ["Int"]
            fields = [(f"b{at}", kind) for at, kind in enumerate(kinds)]
            single = random.random() < 0.2 or any(map(self.single, kinds))
            self.structs[f"S{n}"] = fields, single
            self.types += [f"S{n}", f"S{n}", f"Array<S{n}>"]
        if random.random() < 0.3:
            self.types.append(f"Array<{random.choice(self.types)}>")
        kinds = random.choices(["Int", "Int", "Bool", "String"], k=random.randint(1, 7))
        kinds += random.sample(self.types, random.choice([0, 0, 1, 2]))
        fields = [*((f"a{n}", kind) for n, kind in enumerate(kinds)), ("n", "Int"), ("s", "String"), ("calls", "Int")]
        random.shuffle(fields)
        self.structs["Row"] = fields, any(map(self.single, kinds))

    def declare_cases(self, n):
        """An enum with an option or result of something."""
        random = self.random
        plain = random.random() < 0.4
        kinds = random.choices([None, None, *KINDS, *self.types], k=random.randint(1, 5))
        kinds = [None if plain or kind and self.words(kind) > 7 else kind for kind in kinds]
        name = f"E{n}"
        self.cases[name] = [(f"C{at}", kind) for at, kind in enumerate(kinds)]
        if random.random() < 0.2 or any(kind and self.single(kind) for kind in kinds):
            self.owners.add(name)
        self.types += [name, name]
        if random.random() < 0.4:
            self.error = name
        for _ in range(random.randint(1, 3)):
            kind = random.choice(KINDS + self.types)
            if self.words(kind) > 7:
                continue
            if random.random() < 0.5:
                ty = f"Option<{kind}>"
                self.cases[ty] = [("Some", kind), ("None", None)]
            else:
                kind = random.choice([kind, kind, None])
                ty = f"Result<{kind or 'Nothing'}, {self.error}>"
                self.cases[ty] = [("Ok", kind), ("Err", self.error)]
            self.types.append(ty)

    def named(self):
        """The enums that `print` and strings show by name."""
        return [name for name, cases in self.cases.items()
                if name[0] == "E" and name not in self.owners and not any(kind for _, kind in cases)]

    def declare_map(self, kind):
        """A map to these values, and the option that taking one out gives."""
        if self.words(kind) > 7:
            return
        ty = f"Map<{self.random.choice(['Int', 'String'])}, {kind}>"
        self.maps[ty] = ty[4:-1].split(", ", 1)
        self.cases[f"Option<{kind}>"] = [("Some", kind), ("None", None)]
        self.types += [ty, ty, f"Option<{kind}>"]

    def key(self, scope, ty):
        """A key for this map."""
        kind = self.maps[ty][0]
        return self.random.choice(KEYS[kind]) if self.random.random() < 0.9 else self.value(scope, kind)

    def build(self, ty, case, value):
        """This case, with something in it or not."""
        name, kind = case
        text = f"{ty}#{name}" if ty[0] == "E" else name
        return f"{text}({value(kind)})" if kind else f"{text}()" if name == "Ok" else text

    def words(self, ty):
        """The size, roughly."""
        if ty in self.cases:
            return 1 + max(self.words(kind) if kind else 0 for _, kind in self.cases[ty])
        return sum(self.words(kind) for _, kind in self.structs[ty][0]) if ty in self.structs else 1 if ty in ("Int", "Bool") else 2

    def single(self, ty):
        """Whether it has one owner and moves."""
        if ty[0] != "E" and ty in self.cases:
            return any(kind and self.single(kind) for _, kind in self.cases[ty])
        return ty.startswith(("Array<", "Map<")) or ty in self.owners or ty in self.structs and self.structs[ty][1]

    def constant(self, ty):
        if ty == "Int":
            odd = self.random.random() < 0.04
            return str(self.random.choice(NUMBERS) if odd else self.random.randint(-1000, 1000))
        if ty == "Bool":
            return self.random.choice(["true", "false"])
        if ty == "Float":
            return "1.7976931348623157e308" if self.random.random() < 0.02 else self.random.choice(DECIMALS)
        if ty in self.cases:
            return self.build(ty, self.random.choice(self.cases[ty]), self.constant)
        if ty in self.structs:
            return f"{ty}({', '.join(f'{field}: {self.constant(kind)}' for field, kind in self.structs[ty][0])})"
        if ty in self.maps:
            return "Map()" if self.random.random() < 0.2 else f"m{list(self.maps).index(ty)}()"
        if ty.startswith("Array<"):
            return f"[{', '.join(self.constant(ty[6:-1]) for _ in range(self.random.choice([0] + [1, 2, 3] * 7)))}]"
        if self.random.random() < 0.6:
            return f'"{self.random.choice(TEXTS)}"'
        return f"String#fromInt({self.random.randint(-99, 99_999)})"

    def places(self, scope):
        """All that can be named, at any depth, as (name in the scope, text, type, may
        change). Elements of a list get a random index, which can be out of range."""
        found = []

        def walk(name, text, ty, writes):
            found.append((name, text, ty, writes))
            if ty in self.structs:
                for field, kind in self.structs[ty][0]:
                    # It ends the program, so only the calls count it.
                    if field != "calls":
                        walk(name, f"{text}.{field}", kind, writes)
            elif ty.startswith("Array<"):
                walk(name, f"{text}[{self.element(text)}]", ty[6:-1], writes)
            elif ty in self.maps and (text in self.known or self.random.random() < 0.03):
                kind, value = self.maps[ty]
                # A key that is there is a rare chance to use what is under it.
                for _ in range(4 if text in self.known else 1):
                    walk(name, f"{text}[{self.known.get(text) or self.random.choice(KEYS[kind])}]", value, writes)

        for name, has in scope.items():
            if has != "none" and self.root(name) not in self.moved:
                mode, ty = borrowed(has)
                # The counter of a loop stays its own.
                walk(name, name, ty, mode != "&" and name[0] != "i")
        return found

    def root(self, text):
        """The variable that a place is in. An element of a loop belongs to that of its list."""
        name = re.match(r"\w+", text)[0]
        return self.origins.get(name, name)

    def pick(self, scope, fits, writes=False):
        """One place whose type fits, as (text, type), or None. Each variable is as likely."""
        found = {}
        for name, text, ty, may in self.places(scope):
            if fits(ty) and (may or not writes):
                found.setdefault(name, []).append((text, ty))
        return self.random.choice(self.random.choice(list(found.values()))) if found else None

    def beside(self, scope, text):
        """What is still free while `text` is borrowed to change it: other variables and the
        fields beside it, but nothing else in the same list."""
        name = max((name for name in scope if text == name or text.startswith((f"{name}.", f"{name}["))), key=len)
        rest = dict(scope)
        mode, ty = borrowed(rest.pop(name))
        while field := re.match(r"\.(\w+)", text[len(name):]):
            fields = self.structs[ty][0]
            rest |= {f"{name}.{other}": f"{mode or '&mut '}{kind}" for other, kind in fields if other not in (field[1], "calls")}
            name, ty = f"{name}.{field[1]}", dict(fields)[field[1]]
        return rest

    def reading(self, scope, text):
        """What later arguments can use while `text` is borrowed. They can read the variable
        that it is in, but not change any part of it."""
        return {name: f"&{borrowed(has)[1]}" if self.root(name) == self.root(text) else has for name, has in scope.items()}

    def value(self, scope, ty):
        """Something of this type: a variable, a part of one, or something new."""
        if self.nested < 3 and self.random.random() < 0.04 and (taken := self.taken(scope, ty)):
            return taken
        if self.random.random() < 0.15 and (passed := self.passed(scope, ty)):
            return passed
        if self.random.random() < 0.1 and (replaced := self.replaced(scope, ty)):
            return replaced
        if self.nested < 3 and self.random.random() < 0.15 and (found := self.found(scope, ty)):
            return found
        if ty not in KINDS:
            return self.fresh(scope, ty)
        if ty == "String" and self.random.random() < 0.2:
            return f"String#fromInt({self.value(scope, 'Int')})"
        if ty == "String" and self.random.random() < 0.1:
            return f"String#fromFloat({self.value(scope, 'Float')})"
        found = self.pick(scope, lambda has: has == ty) if self.random.random() < 0.85 else None
        return found[0] if found else self.constant(ty)

    def found(self, scope, ty):
        """A copy of what a map has under some key."""
        if ty in ("Option<Int>", "Option<Float>", "Option<String>") and self.random.random() < 0.3:
            if ty == "Option<Int>" and self.random.random() < 0.5 and (some := self.pick(scope, self.compared)):
                return f"Array#find(&{some[0]}, {self.sought(scope, some)})"
            if some := self.pick(scope, lambda has: has == f"Array<{ty[7:-1]}>"):
                return f"Array#{self.random.choice(['min', 'max'])}(&{some[0]})"
        if self.single(ty):
            return None
        if ty.startswith("Option<") and (some := self.pick(scope, lambda has: has in self.maps and self.maps[has][1] == ty[7:-1])):
            return f"Map#get(&{some[0]}, {self.key(self.reading(scope, some[0]), some[1])})"
        if some := self.pick(scope, lambda has: has in self.maps and self.maps[has][1] == ty):
            seen = self.reading(scope, some[0])
            self.nested += 1
            key, other = self.key(seen, some[1]), self.expression(seen, ty, 1)
            self.nested -= 1
            return f"Map#getOr(&{some[0]}, {key}, {other})"
        return None

    def compared(self, has):
        """Whether this is a list whose elements `==` can compare."""
        item = has[6:-1] if has.startswith("Array<") else ""
        return item in KINDS or item[:1] == "E" and item not in self.owners and not any(kind for _, kind in self.cases[item])

    def sought(self, scope, some):
        self.nested += 1
        value = self.expression(self.reading(scope, some[0]), some[1][6:-1], 1)
        self.nested -= 1
        return value

    def passed(self, scope, ty):
        """A failure can end the function, the loop or just this round."""
        if self.nested > 2:
            return None
        if self.loops and not self.moved and self.random.random() < 0.6:
            return self.turned(scope, ty, jump=True)
        if self.returns not in self.cases or self.returns[0] == "E":
            return None
        optional = self.returns.startswith("Option<")
        if self.random.random() < 0.4 and (turned := self.turned(scope, ty)):
            return turned
        wanted = f"Option<{ty}>" if optional else f"Result<{ty}, {self.cases[self.returns][1][1]}>"
        fits = lambda has: optional and has in self.maps and self.maps[has][1] == ty
        if not self.single(ty) and (some := self.pick(scope, fits)):
            return f"(try Map#get(&{some[0]}, {self.key(self.reading(scope, some[0]), some[1])}))"
        self.nested += 1
        call = self.result(scope, wanted)
        self.nested -= 1
        if call:
            return f"(try {call})"
        place = None if self.single(wanted) or wanted not in self.cases else self.pick(scope, lambda has: has == wanted)
        return f"(try {place[0]})" if place else None

    def replaced(self, scope, ty):
        """An option with another value for `None`, which only then prints or moves."""
        if self.nested > 2 or f"Option<{ty}>" not in self.cases:
            return None
        self.nested += 1
        found = self.result(scope, f"Option<{ty}>")
        self.nested -= 1
        return f"({found} ?? {self.value(scope, ty)})" if found else None

    def turned(self, scope, ty, jump=False):
        """`try` on a call that fails in any way, with an explicit way out."""
        kinds = [has for has in self.cases if has == f"Option<{ty}>" or has.startswith(f"Result<{ty}, ")]
        kind = self.random.choice(kinds) if kinds else None
        # A jump would skip the statements that give moved variables a new value.
        moving = self.moving
        if jump:
            self.moving = False
        self.nested += 1
        try:
            if not kind or not (call := self.result(scope, kind)):
                return None
            if jump:
                return f"(try {call} else {self.random.choice(['break', 'continue'])})"
            name, error = "", self.cases[self.returns][1][1]
            if self.random.random() < 0.3:
                return f"(try {call} else return {self.fresh(scope, self.returns)})"
            if kind.startswith("Result<") and self.random.random() < 0.6:
                self.names += 1
                name = f"r{self.names}"
            if self.returns.startswith("Option<"):
                instead = "None"
            elif name and self.cases[kind][1][1] == error:
                instead = f"Err({'move ' * self.single(error)}{name})"
            else:
                instead = f"Err({self.fresh(scope, error)})"
            return f"(try {call} else {f'{name} => ' * bool(name)}{instead})"
        finally:
            self.moving = moving
            self.nested -= 1

    def new(self, scope, ty):
        self.names += 1
        scope[f"v{self.names}"] = ty
        return f"v{self.names}"

    def expression(self, scope, ty, depth=2):
        """Operators around values and calls. The calls print, so their order shows."""
        random, chance = self.random, self.random.random()
        if depth == 0 or chance < 0.25 or ty not in KINDS:
            return self.value(scope, ty)
        if chance < 0.4 and (call := self.result(scope, ty)):
            return call
        inner = lambda kind: self.expression(scope, kind, depth - 1)
        # Text that has a name, so its length can say where it ends.
        if ty in ("Int", "String") and random.random() < 0.15 and (text := self.pick(scope, lambda has: has == "String")):
            return self.part(text[0], ty)
        if ty == "Int" and self.nested < 3 and random.random() < 0.05:
            kind = random.choice(["Int", "String"])
            many = self.fresh(scope, f"Array<{kind}>")
            if "[]" not in many:
                return f"Array#{random.choice(['len', 'sum']) if kind == 'Int' else 'len'}(&({many}))"
        if ty == "Int" and random.random() < 0.15 and (some := self.pick(scope, lambda has: has.startswith(("Array<", "Map<")))):
            return f"{some[1].split('<')[0]}#len(&{some[0]})"
        if ty in ("Int", "Float") and random.random() < 0.08 and (some := self.pick(scope, lambda has: has == f"Array<{ty}>")):
            return f"Array#sum(&{some[0]})"
        if ty == "Bool" and random.random() < 0.1 and (some := self.pick(scope, self.compared)):
            return f"Array#contains(&{some[0]}, {self.sought(scope, some)})"
        if ty == "Bool" and random.random() < 0.15 and (some := self.pick(scope, lambda has: has in self.maps)):
            return f"Map#has(&{some[0]}, {self.key(self.reading(scope, some[0]), some[1])})"
        if ty == "String" and random.random() < 0.15 and (words := self.pick(scope, lambda has: has == "Array<String>")):
            return f"String#join(&{words[0]}, {self.constant('String')})"
        if ty == "String":
            # Mostly something short, so text in a loop grows without doubling each time.
            if random.random() < 0.06:
                return f"String#fixed({inner('Float')}, digits: {random.choice([0, 1, 2, 5, 20])})"
            if random.random() < 0.3:
                # At most one text, for the same reason.
                kinds = random.choices(["Int", "Int", "Bool", "Float", *self.named()], k=random.randint(0, 2))
                kinds.insert(random.randint(0, len(kinds)), random.choice(["String", "Int"]))
                between = lambda: random.choice(["", "", ": ", "é", "\\\\", " (", ")", "\\\""])
                return '"' + "".join(f"{between()}\\({inner(kind)})" for kind in kinds) + between() + '"'
            more = lambda: inner("String") if random.random() < 0.15 else self.constant("String")
            return f"({inner('String')} + {more()})" if chance < 0.8 else f"({more()} + {inner('String')})"
        if ty == "Float":
            if chance > 0.9:
                return random.choice([f"-({inner('Float')})", f"Float#fromInt({inner('Int')})"])
            if chance > 0.85:
                other = self.value(scope, "Float")
                # Written twice, it would move something twice.
                return f"Float#sqrt({other})" if "move " in other else f"Float#sqrt({other} * {other})"
            sign = random.choice("++--**/%")
            left = inner("Float")
            return f"({left} {sign} {inner('Float') if sign in '+-' else random.choice(['1.5', '0.25', '-3.0', '0.7'])})"
        if ty == "Int" and random.random() < 0.06:
            # Mostly small enough for an `Int`.
            return f"Float#{random.choice(['round', 'floor', 'ceil'])}({inner('Float')} % 1e6)"
        if ty == "Int" and random.random() < 0.15:
            return f"String#len({inner('String')})"
        if ty == "Int":
            sign = random.choice("++--*/%-")
            if chance > 0.95:
                return f"-({inner('Int')})"
            left = inner("Int")
            if sign not in "*/%":
                return f"({left} {sign} {inner('Int')})"
            # Small divisors and products keep most programs alive.
            return f"({left} {sign} {self.value(scope, 'Int') if random.random() < 0.3 else random.choice([-3, -1, 1, 2, 7, 10])})"
        if chance < 0.6:
            kind = random.choice(["Int", "Int", "Float"])
            return f"({inner(kind)} {random.choice(['<', '<=', '>', '>=', '==', '!='])} {inner(kind)})"
        if chance < 0.7:
            kind = random.choice(["Bool", "String", "String"])
            signs = ["==", "!="] if kind == "Bool" else ["==", "!=", "<", "<=", ">", ">="]
            return f"({inner(kind)} {random.choice(signs)} {inner(kind)})"
        plain = lambda ty: ty[0] == "E" and ty not in self.owners and not any(kind for _, kind in self.cases[ty])
        if chance < 0.75 and (some := self.pick(scope, plain)):
            return f"({some[0]} {random.choice(['==', '!='])} {self.constant(some[1])})"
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
        if ty == "Option<String>" and self.reads and self.random.random() < 0.6:
            return "input#line()"
        known = [n for n, (_, gives) in enumerate(self.results) if gives == ty]
        if not known:
            return None
        n = self.random.choice(known)
        arguments = self.arguments(scope, self.results[n][0].values())
        return None if arguments is None else f"g{n}({', '.join(arguments)})"

    def arguments(self, scope, kinds):
        """One for each parameter, or None if this place can't lend what is needed. Values can
        still read what is lent. The same text often goes in twice."""
        free, seen, lent = dict(scope), dict(scope), {}
        kinds = list(kinds)
        for at, kind in enumerate(kinds):
            mode, ty = borrowed(kind)
            if mode == "&" and ty != "Row" and self.nested < 3 and self.random.random() < 0.3:
                # Something that belongs to nobody, made when it is its turn.
                lent[at] = None
            elif mode:
                place = self.pick(free, lambda has: has == ty, writes=mode == "&mut ")
                if not place:
                    return None
                lent[at] = mode + place[0]
                # Two may read the same.
                free = self.beside(free, place[0]) | ({place[0]: kind} if mode == "&" else {})
                seen = self.reading(seen, place[0])
        return [lent.get(at) or (f"&({self.unnamed(seen, kind[1:])})" if at in lent else self.value(seen, kind)) for at, kind in enumerate(kinds)]

    def unnamed(self, scope, ty):
        """A value that no variable holds, or a field of one."""
        holders = [(name, field) for name, (fields, _) in self.structs.items() if name != "Row" for field, kind in fields if kind == ty]
        if holders and self.random.random() < 0.4:
            name, field = self.random.choice(holders)
            return f"({self.unnamed(scope, name)}).{field}"
        value = self.fresh(scope, ty)
        return self.constant(ty) if re.match(r"[a-z]\w*(?![\w#(])", value) and not value.startswith("move ") else value

    def taken(self, scope, ty):
        """What a place held, with something else left there, or an element that goes."""
        if self.random.random() < 0.4 and (some := self.pick(scope, lambda has: has == f"Array<{ty}>", writes=True)):
            return f"Array#remove(&mut {some[0]}, {self.element(some[0])})"
        if ty.startswith("Option<") and (some := self.pick(scope, lambda has: has in self.maps and self.maps[has][1] == ty[7:-1], writes=True)):
            return f"Map#remove(&mut {some[0]}, {self.key(self.reading(scope, some[0]), some[1])})"
        if place := self.pick(scope, lambda has: has == ty, writes=True):
            return f"replace(&mut {place[0]}, {self.fresh(self.reading(scope, place[0]), ty)})"
        return None

    def fresh(self, scope, ty):
        """A value that belongs to nobody yet: built, copied, moved or from a function."""
        self.nested += 1
        try:
            return self.made(scope, ty)
        finally:
            self.nested -= 1

    def made(self, scope, ty):
        random = self.random
        if ty in KINDS:
            return self.value(scope, ty)
        owned = [name for name, has in scope.items() if has == ty and name not in self.moved and name != self.kept]
        if self.single(ty) and self.moving and owned and random.random() < 0.4:
            self.moved.append(random.choice(owned))
            return f"move {self.moved[-1]}"
        if random.random() < 0.35 and (known := self.pick(scope, lambda has: has == ty)):
            if not self.single(ty):
                return known[0]
            if ty.startswith("Array<") and not self.single(ty[6:-1]):
                return f"Array#copy(&{known[0]})"
        if ty in ("Array<Int>", "Array<String>") and random.random() < 0.3:
            if some := self.pick(scope, lambda has: has in self.maps and self.maps[has][0] == ty[6:-1]):
                return f"Map#keys(&{some[0]})"
        if self.nested > 2 or ty in self.maps:
            return self.constant(ty)
        if ty in self.cases and random.random() < 0.8:
            return self.build(ty, random.choice(self.cases[ty]), lambda kind: self.expression(scope, kind, 1))
        if random.random() < 0.2 and (call := self.result(scope, ty)):
            return call
        if random.random() < 0.1 and (taken := self.taken(scope, ty)):
            return taken
        if ty.startswith("Array<"):
            return f"[{', '.join(self.expression(scope, ty[6:-1], 1) for _ in range(random.choice([0] + [1, 2, 3, 5] * 5)))}]"
        if ty in self.cases:
            return self.constant(ty)
        # They run in the order written, whatever the struct says.
        fields = random.sample(self.structs[ty][0], len(self.structs[ty][0]))
        return f"{ty}({', '.join(f'{field}: {self.expression(scope, kind, 1)}' for field, kind in fields)})"

    def element(self, name):
        """An index that is mostly right."""
        return self.random.choice(["0"] * 60 + [f"Array#len(&{name}) - 1"] * 40 + ["1", "-1", f"Array#len(&{name})"])

    def edit(self, scope):
        """A statement about something that isn't only a number, a boolean or text."""
        random, chance = self.random, self.random.random()
        some = lambda ty: ty != "Row" and ty not in KINDS
        place = self.pick(scope, some, writes=True)
        if random.random() < 0.15 and (lines := self.looked(scope)):
            return lines
        if random.random() < 0.4 and (lines := self.attempt(scope)):
            return lines
        rows = lambda ty: ty.startswith("Array<") and self.sortable(ty[6:-1])
        if random.random() < 0.15 and (some := self.pick(scope, rows, writes=True)):
            return [self.order(some[0], some[1][6:-1])]
        if chance < 0.2 or not place:
            ty = random.choice(self.types)
            made = self.fresh(scope, ty)
            return [f"let {self.new(scope, ty)}: {ty} = {made}"]
        text, ty = place
        if chance < 0.5 and (some := self.pick(scope, lambda ty: ty in self.maps, writes=True)):
            text, ty = some
            if random.random() < 0.25:
                by = random.choice(["key", "value"] if self.maps[ty][1] in ("Int", "Float", "String") else ["key"])
                down = random.choice(["", "", ", descending: true", ", descending: false"])
                return [f"Map#sortBy(&mut {text}, by: .{by}{down})"]
            key, value = self.key(self.reading(scope, text), ty), self.maps[ty][1]
            if chance < 0.4:
                return self.assign(scope, f"{text}[{key}]", value)
            return [self.unused(scope, f"Map#remove(&mut {text}, {key})", f"Option<{value}>")]
        if chance < 0.6 and (many := self.pick(scope, lambda ty: ty.startswith("Array<"), writes=True)):
            text, item = many[0], many[1][6:-1]
            if random.random() < 0.3:
                return [self.order(text, item)]
            if random.random() < 0.15 and not self.single(item):
                # The two must not overlap, so the second comes from another variable.
                others = {name: ty for name, ty in scope.items() if self.root(name) != self.root(text)}
                more = self.pick(others, lambda ty: ty == many[1]) if random.random() < 0.6 else None
                return [f"Array#append(&mut {text}, &{more[0] if more else self.fresh(others, many[1])})"]
            if chance < 0.45:
                return [f"Array#push(&mut {text}, {self.expression(self.reading(scope, text), item)})"]
            removed = f"Array#remove(&mut {text}, {self.element(text)})"
            return [self.unused(scope, removed, item)]
        if chance < 0.75:
            old = f"replace(&mut {text}, {self.fresh(self.reading(scope, text), ty)})"
            return [self.unused(scope, old, ty)]
        return self.assign(scope, text, ty)

    def attempt(self, scope):
        """A call that can fail, including inside a loop in a function that returns nothing."""
        if not self.loops and (self.returns not in self.cases or self.returns[0] == "E"):
            return None
        fails = [gives for _, gives in self.results if gives.startswith(("Result<", "Option<"))]
        if not fails:
            return None
        ty = self.cases[self.random.choice(fails)][0][1]
        call = self.turned(scope, ty, jump=bool(self.loops)) if ty else None
        return [f"let {self.new(scope, ty)}: {ty} = {call[1:-1]}"] if call else None

    def looked(self, scope):
        """What a list says about its elements, which is an option."""
        if self.random.random() < 0.5 and (some := self.pick(scope, self.compared)):
            call = f"Array#find(&{some[0]}, {self.sought(scope, some)})"
        elif some := self.pick(scope, lambda has: has in ("Array<Int>", "Array<Float>", "Array<String>")):
            call = f"Array#{self.random.choice(['min', 'max'])}(&{some[0]})"
        else:
            return None
        return [f"match {call} {{", "Some(it) => print(it)", 'None => print("none")', "}"]

    def sortable(self, item):
        """The fields that rows of this type can be sorted by, also inside of others."""
        fields, keys = self.structs[item][0] if item in self.structs else [], []
        for field, kind in fields:
            keys += [field] if kind in ("Int", "Float", "String") else [f"{field}.{key}" for key in self.sortable(kind)]
        return keys

    def order(self, text, item):
        """A list that is sorted or turned around."""
        keys = self.sortable(item)
        down = self.random.choice(["", "", ", descending: true", ", descending: false"])
        if keys and self.random.random() < 0.8:
            return f"Array#sortBy(&mut {text}, by: .{self.random.choice(keys)}{down})"
        if item in ("Int", "Float", "String") and self.random.random() < 0.7:
            return f"Array#sort(&mut {text}{down})"
        return f"Array#reverse(&mut {text})"

    def unused(self, scope, value, ty):
        """Nobody has to look at a value, except at a result."""
        if ty.startswith("Result<") or self.random.random() < 0.6:
            return f"let {self.new(scope, ty)}: {ty} = {value}"
        return value

    def choose(self, scope, depth):
        """A `match` or `if let` on a borrowed, copied, moved or returned value."""
        random, lines, first = self.random, [], []
        inner, given = dict(scope), ""
        wanted = random.choice(list(self.cases))
        owned = [name for name, has in scope.items() if has in self.cases and self.single(has)]
        chance = random.random()
        if chance < 0.2 and (call := self.result(scope, wanted)):
            ty, text = wanted, call
        elif chance < 0.35 and (some := self.pick(scope, lambda ty: ty in self.maps)):
            ty, seen = f"Option<{self.maps[some[1]][1]}>", self.reading(scope, some[0])
            if not self.single(ty):
                text = f"Map#get(&{some[0]}, {self.key(seen, some[1])})"
            elif some := self.pick(scope, lambda ty: ty in self.maps, writes=True):
                ty = f"Option<{self.maps[some[1]][1]}>"
                text = f"Map#remove(&mut {some[0]}, {self.key(self.reading(scope, some[0]), some[1])})"
            else:
                return []
        elif chance < 0.5 and owned:
            name = random.choice(owned)
            ty, text = scope[name], f"move {name}"
            if name in self.outer:
                # Each arm gives it a new value first, so any way out of the arm is fine.
                first = [name, ty]
            else:
                del scope[name], inner[name]
        elif place := self.pick(scope, lambda ty: ty in self.cases):
            text, ty = place
            if self.single(ty) or random.random() < 0.6:
                inner = {**self.beside(scope, text), text: f"&{ty}"}
                given, text = "&", f"&{text}"
        else:
            return []
        if_let = ty.startswith("Option<") and random.random() < 0.5
        cases = self.cases[ty] if if_let else random.sample(self.cases[ty], len(self.cases[ty]))
        named = random.randint(1, len(cases) - 1) if ty[0] == "E" and len(cases) > 1 and random.random() < 0.3 else len(cases)
        for at, (name, kind) in enumerate(cases[:named + 1]):
            known = dict(inner)
            header = name
            if at == named:
                header = "else"
            elif kind:
                self.names += 1
                header = f"{name}(c{self.names})"
                known[f"c{self.names}"] = f"{given}{kind}"
                if given:
                    self.origins[f"c{self.names}"] = self.root(text[1:])
            again = []
            if first:
                self.moved.append(first[0])
                again = [f"{first[0]} = {self.fresh(known, first[1])}"]
                self.moved.pop()
            if if_let:
                # Both branches must restore an owner needed outside the block.
                if at and not first and random.random() < 0.5:
                    break
                start = f"if let {header} = {text} {{" if not at else "} else {"
            else:
                start = f"{header} => {{"
            lines += [start, *again, *self.block(known, depth - 1)]
            if not if_let:
                lines.append("}")
        return [*lines, "}"] if if_let else [f"match {text} {{", *lines, "}"]

    def assign(self, scope, text, ty):
        # A part can only be stored while the whole is there.
        self.kept = None if text in scope else self.root(text)
        update = ty in ("Int", "Float", "String") and text not in self.moved and self.random.random() < 0.3
        if update:
            sign = "+" if ty == "String" else self.random.choice("++--*/%")
            # As in `expression`: short texts, small products.
            small = {"Int": ["2", "-3", "7", "1"], "Float": ["1.5", "0.25", "-3.0"]}.get(ty)
            value = self.random.choice(small) if sign in "*/%" else self.expression(scope, ty) if small else self.constant(ty)
            self.kept = None
            return [f"{text} {sign}= {value}"]
        value = self.expression(scope, ty)
        self.kept = None
        if text in self.moved:
            self.moved.remove(text)
        return [f"{text} = {value}"]

    def simple(self, scope, write):
        """A statement that may move variables away. Each gets a new value, or is not used again."""
        self.moving = True
        lines = write()
        self.moving = False
        while self.moved:
            name = self.moved[-1]
            if name not in self.outer and self.random.random() < 0.5:
                del scope[name]
            else:
                lines.append(f"{name} = {self.fresh(scope, scope[name])}")
            self.moved.pop()
        return lines

    def each(self, scope, depth):
        """A loop over a list, which can be a part of something."""
        random = self.random
        if random.random() < 0.3 and (lines := self.visit(scope, depth)):
            return lines
        writes = random.random() < 0.5
        place = self.pick(scope, lambda ty: ty.startswith("Array<"), writes)
        if not place:
            return []
        text, item = place[0], place[1][6:-1]
        self.names += 1
        name = f"e{self.names}"
        self.origins[name] = self.root(text)
        inner = {**self.beside(scope, text), name: f"&mut {item}" if writes else f"&{item}"}
        if not writes:
            inner[text] = f"&{place[1]}"
        self.loops += 1
        body = self.block(inner, depth - 1)
        if writes:
            body[:0] = self.assign(inner, name, item)
        self.loops -= 1
        return [f"for {name} in &{'mut ' * writes}{text} {{", *body, "}"]

    def visit(self, scope, depth):
        """A loop over a list that has no name, which belongs to the loop."""
        ty = self.random.choice([ty for ty in self.types if ty.startswith("Array<")])
        value = self.unnamed(scope, ty) if self.random.random() < 0.5 else self.fresh(scope, ty)
        # Nothing else says what an empty list could hold.
        if "[]" in value or value.startswith("[") and ty[6:-1] not in KINDS:
            return []
        self.names += 1
        name, item = f"e{self.names}", ty[6:-1]
        self.origins[name] = name
        self.loops += 1
        body = self.block({**scope, name: f"&{item}"}, depth - 1)
        self.loops -= 1
        return [f"for {name} in &({value}) {{", *body, "}"]

    def lookup(self, scope, depth):
        """A loop over keys or entries, or a block for a key that is there."""
        place = self.pick(scope, lambda ty: ty in self.maps)
        if not place:
            return []
        text, ty = place
        before, inner = dict(self.known), dict(scope)
        if self.random.random() < 0.5:
            key = self.known[text] = self.random.choice(KEYS[self.maps[ty][0]])
            lines = [f"if Map#has(&{text}, {key}) {{", *self.block(inner, depth - 1), "}"]
        else:
            self.names += 1
            name = f"k{self.names}"
            inner = {**self.beside(scope, text), text: f"&{ty}", name: f"&{self.maps[ty][0]}"}
            self.known[text] = name
            if self.random.random() < 0.5:
                value = f"v{self.names}"
                self.origins[value] = self.root(text)
                inner[value] = f"&{self.maps[ty][1]}"
                name += f", {value}"
            self.loops += 1
            lines = [f"for {name} in &{text} {{", *self.block(inner, depth - 1), "}"]
            self.loops -= 1
        self.known = before
        return lines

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
        outer, self.outer = self.outer, set(scope)
        lines = self.statements(dict(scope), depth)
        self.outer = outer
        return lines

    def statements(self, scope, depth):
        random, lines = self.random, []

        def store():
            place = self.pick(scope, lambda ty: ty in KINDS, writes=True)
            return self.assign(scope, *place) if place else []

        def declare():
            ty = random.choice(["Int", "Int", "Bool", "String", "String", "Float"])
            value = self.expression(scope, ty)
            return [f"let {self.new(scope, ty)} = {value}"]

        def show():
            kinds = random.choices([*KINDS, *self.named()], k=random.randint(1, 4))
            to = random.choice(["print"] * 5 + ["printError"])
            return [f"{to}({', '.join(self.expression(scope, ty, 1) for ty in kinds)})"]

        for _ in range(random.choice([1, 2, 3, 4, 4])):
            chance = random.random()
            if chance < 0.25:
                lines += self.simple(scope, store)
            elif chance < 0.4:
                lines += self.simple(scope, declare)
            elif chance < 0.6:
                lines += self.simple(scope, lambda: self.edit(scope))
            elif chance < 0.68 and depth and self.cases:
                lines += self.choose(scope, depth)
            elif chance < 0.7 and depth:
                lines += [f"if {self.expression(scope, 'Bool')} {{", *self.block(scope, depth - 1), "}"]
                if random.random() < 0.4:
                    lines[-1:] = ["} else {", *self.block(scope, depth - 1), "}"]
            elif chance < 0.73 and depth:
                lines += self.loop(scope, depth)
            elif chance < 0.77 and depth and self.maps:
                lines += self.lookup(scope, depth)
            elif chance < 0.8 and depth:
                lines += self.each(scope, depth)
            elif chance < 0.83:
                gives = random.choice([gives for _, gives in self.results] or [None])
                lines += self.simple(scope, lambda: [self.unused(scope, call, gives)] if (call := self.result(scope, gives)) else [])
                if (nothing := self.passed(scope, "Nothing")):
                    lines.append(nothing[1:-1])
            elif chance < 0.88 and self.functions and "calls" in scope:
                lines += self.simple(scope, lambda: self.call(scope, random.randrange(len(self.functions))))
            else:
                lines += self.simple(scope, show)
        if self.loops and random.random() < 0.15:
            lines.append(random.choice(["break", "continue"]))
        elif depth < 2 and random.random() < 0.06:
            lines.append(self.leave(scope))
        return lines

    def leave(self, scope):
        if self.returns in ("status", "status or error"):
            # Now and then it is out of range, which is a panic.
            status = self.random.choice([0, 0, 1, 3, 101, 255, 256, -1])
            if self.returns == "status":
                return f"return {status}"
            if self.random.random() < 0.4:
                return f"return Err({self.expression(scope, 'String')})"
            return f"return Ok({status})"
        if not self.returns:
            return "return"
        self.moving = True
        value = self.expression(scope, self.returns)
        self.moving, self.moved = False, []
        return f"return {value}"

    def kinds(self, count):
        """Types of parameters that take, lend or change something."""
        lent = [f"{mode}{ty}" for ty in KINDS + self.types * 2 for mode in ("", "&", "&mut ")]
        return [self.random.choice(["Int", "Int", "Bool", "String"] if self.random.random() < 0.5 else lent) for _ in range(count)]

    def parameters(self):
        """Up to 15, so some travel on the stack on both processors. A row that can be
        written is the only row."""
        kinds = self.kinds(self.random.randint(0, 15))
        if kinds and self.random.random() < 0.6:
            kinds[self.random.randrange(len(kinds))] = "&mut Row"
        else:
            kinds = [self.random.choice([kind] * 5 + ["&Row"]) for kind in kinds]
        return {f"p{n}": kind for n, kind in enumerate(kinds)}

    def shorten(self, text, ty):
        """Text and lists that grow in every call would soon fill the output."""
        if ty in self.maps:
            return [f"if Map#len(&{text}) > {self.random.choice([0, 3])} {{", f"{text} = {self.constant(ty)}", "}"]
        if ty in self.cases and self.words(ty) > 1:
            return [f"{text} = {self.constant(ty)}"] if self.random.random() < 0.5 else []
        if ty == "String":
            return [f"if String#len({text}) > 500 {{", f'{text} = ""', "}"]
        if ty in self.structs:
            return [line for field, kind in self.structs[ty][0] for line in self.shorten(f"{text}.{field}", kind)]
        if not ty.startswith("Array<"):
            return []
        self.names += 1
        name = f"e{self.names}"
        inner = self.shorten(name, ty[6:-1])
        return [f"while Array#len(&{text}) > 9 {{", self.unused({}, f"Array#remove(&mut {text}, 0)", ty[6:-1]), "}",
                *([f"for {name} in &mut {text} {{", *inner, "}"] if inner else [])]

    def with_result(self, fails=False):
        random = self.random
        kinds = random.choices(KINDS, k=random.randint(0, 2)) if fails else self.kinds(random.randint(0, 7))
        if not fails and random.random() < 0.4:
            kinds.insert(random.randint(0, len(kinds)), "&mut Row")
        # Only a function that gives an option or a result can pass a failure on.
        passing = [ty for ty in self.cases if ty[0] != "E"]
        gives = random.choice(passing if passing and (fails or random.random() < 0.5) else KINDS + self.types)
        parameters = {f"q{n}": kind for n, kind in enumerate(kinds)}
        self.returns = gives
        header = ", ".join(f"{name}: {ty}" for name, ty in parameters.items())
        written = [line for name, ty in parameters.items() if ty == "&mut Row" for line in self.shorten(name, "Row")]
        self.outer = set(parameters)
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
            count += self.shorten(written, "Row")
            # Only a function that counts may call others.
            scope["calls"] = "none"
        return [f"fn f{n}({header}) {{", *self.pages(), *count, *self.block(scope, 2), "}"]

    def pages(self):
        """Sometimes enough variables to put what follows beyond the first pages of a frame."""
        count = self.random.choice([500, 700, 1600]) if self.random.random() < 0.06 else 0
        return [f"let page{i} = {i}" for i in range(count)]

    def program(self):
        random = self.random
        lines = ["import std::input"] if self.reads else []
        for name in [name for name in self.cases if name[0] == "E"]:
            cases = [f"{case}({kind})" if kind else case for case, kind in self.cases[name]]
            lines += [f"{'move ' * (name in self.owners)}enum {name} {{", *cases, "}"]
        for name, (fields, single) in random.sample(list(self.structs.items()), len(self.structs)):
            lines += [f"{'move ' * single}struct {name} {{", *(f"{field}: {ty}" for field, ty in fields), "}"]
        for n, (ty, (kind, value)) in enumerate(self.maps.items()):
            entries = [f"m[{key}] = {self.constant(value)}" for key in random.choices(KEYS[kind], k=random.randint(1, 5))]
            lines += [f"fn m{n}() -> {ty} {{", f"let m: {ty} = Map()", *entries, "return move m", "}"]
        for _ in range(random.randint(0, 3)):
            lines += self.with_result()
        # Functions that call each other and fail in different ways.
        if random.random() < 0.35:
            for _ in range(4):
                lines += self.with_result(fails=True)
        self.functions = [self.parameters() for _ in range(random.randint(1, 4))]
        for n in range(len(self.functions)):
            lines += self.function(n)
        # Ends normally, or at the limit for active calls.
        lines += ["fn deep(n: Int) {", "if n > 0 {", "deep(n - 1)", "}", "}"]
        self.returns = random.choice([None, None, None, "status", "status or error"])
        takes = "args: Array<String>" if self.given is not None else ""
        returns = {None: "", "status": " -> Int", "status or error": " -> Result<Int, String>"}
        lines.append(f"fn main({takes}){returns[self.returns]} {{")
        scope = {"r0": "Row", "r1": "Row", "calls": "none"}
        if takes:
            scope["args"] = "Array<String>"
        for row in ("r0", "r1"):
            fields = ", ".join(f"{field}: {'0' if field == 'calls' else self.constant(ty)}" for field, ty in self.structs["Row"][0])
            lines.append(f"let {row} = Row({fields})")
        for ty in random.choices(self.types, k=random.randint(0, 4)):
            lines.append(f"let {self.new(scope, ty)}: {ty} = {self.constant(ty)}")
        self.outer = set(scope)
        for _ in range(random.randint(1, 4)):
            # A block of its own, whose variables end before the call.
            lines += ["if true {", *self.block(scope, 2), "}"]
            lines += self.simple(scope, lambda: self.call(scope, random.randrange(len(self.functions))))
        if random.random() < 0.1:
            # Text that is replaced this often must not pile up.
            lines += ["for i in 0..3000 {", "r0.s = String#fromInt(i)", "}"]
        if random.random() < 0.04:
            # Grows until the memory for lists is used up.
            ty = random.choice(KINDS + self.types)
            some = self.constant(ty)
            lines += [f"let many: Array<{ty}> = []", f"for i in 0..{random.choice([10, 5000, 9000000])} {{",
                      f"Array#push(&mut many, {some})", "}", "print(Array#len(&many))"]
        if random.random() < 0.04:
            # Grows until the memory for maps is used up. A place that is free is used again.
            ty = random.choice(KINDS + self.types)
            some = self.constant(ty)
            lines += [f"let large: Map<Int, {ty}> = Map()", f"for i in 0..{random.choice([10, 2000, 300_000])} {{",
                      f"large[i * {random.choice([1, 7, -1])}] = {some}", f"if i % {random.choice([2, 3, 50])} == 0 {{",
                      f"let old = Map#remove(&mut large, i - {random.randint(0, 3)})", "}", "}", "print(Map#len(&large))"]
        if random.random() < 0.03:
            # Doubles until the memory for text is used up, unless it stops before.
            rounds = random.choice([5, 12, 40])
            lines += ['let long = "0123456789"', f"for i in 0..{rounds} {{", "long = long + long", "}",
                      "print(String#len(long))"]
        if random.random() < 0.1:
            lines.append(f"deep({random.choice([9000, 9998, 9999, 20_000])})")
        lines += ["print(r0.n, r0.s, r1.n, r1.s)", *([self.leave(scope)] if self.returns else []), "}"]
        return "\n".join(lines) + "\n"


def borrowed(has):
    """`&mut Int` as `&mut ` and `Int`. The first is empty for an owner."""
    mode = next((mode for mode in ("&mut ", "&") if has.startswith(mode)), "")
    return mode, has.removeprefix(mode)


def lines(random):
    """Input with every kind of line end, some of it not UTF-8."""
    parts = [b"", b"a", b"one two", "日本".encode(), b"\xff", b"cut\xe2\x82", b"a\rb", b"\r", b"0", b"x" * 300]
    ends = [b"\n", b"\n", b"\r\n"]
    text = b"".join(random.choice(parts) + random.choice(ends) for _ in range(random.choice([0, 1, 3, 10, 40])))
    return text + random.choice([b"", b"", b"last", b"last\r"])


def compare(sugu, folder, seed):
    """How both ended, or "too large", "too slow", or what differs."""
    source = random.Random(seed)
    writer = Writer(source)
    program, given = writer.program(), lines(source) if writer.reads else b""
    arguments, source = writer.given or [], program
    path = folder / f"{seed}.sg"
    path.write_text(source)
    ends = []
    for command in ("--interpret", "direct"):
        try:
            ran = subprocess.run([sugu, command, path.name, *arguments], cwd=folder, input=given,
                                 capture_output=True, timeout=20)
        except subprocess.TimeoutExpired:
            if command == "--interpret":
                # A few programs only end at the memory limit, which takes a debug build long.
                path.unlink()
                return "too slow", None
            return None, f"seed {seed}: `{command}` took too long\n{source}"
        ends.append((ran.returncode, ran.stdout, ran.stderr))
    path.unlink()
    status, _, message = ends[0]
    # Otherwise a program that the interpreter can't run, or that crashes both, would
    # count as fine. A crash has a negative status.
    refused = message.startswith((path.name.encode() + b":", b"sugu: "))
    valid = status >= 0 and not refused
    panicked = status == 101 and re.search(rb"^panic: ", message, re.M)
    if valid and ends[1] == TOO_LARGE:
        return "too large", None
    if valid and ends[0] == ends[1]:
        return "panicked" if panicked else "ended", None
    return None, f"seed {seed}\ninterpreter: {ends[0]}\ndirect: {ends[1]}\n{source}"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--seconds", type=float, default=30)
    parser.add_argument("--seed", type=int, help="try only this program")
    options = parser.parse_args()
    subprocess.run(["cargo", "build", "--quiet", "-p", "sugu"], cwd=REPO, check=True)
    sugu = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target")).resolve() / "debug/sugu"

    counts, seed = Counter(), options.seed if options.seed is not None else random.randrange(10**9)
    slow = []
    workers = min(8, os.cpu_count() or 1)
    end = time.monotonic() + options.seconds
    with tempfile.TemporaryDirectory(prefix="sugu-direct-") as folder, ThreadPoolExecutor(workers) as pool:
        while True:
            batch = range(seed, seed + (1 if options.seed is not None else workers * 8))
            ends = pool.map(lambda n: compare(sugu, Path(folder), n), batch)
            for tried, (status, failure) in zip(batch, ends):
                if failure:
                    sys.exit(failure)
                counts[status] += 1
                if status == "too slow":
                    slow.append(tried)
            seed = batch.stop
            if options.seed is not None or time.monotonic() > end:
                break
    print(f"{counts['ended']:,} programs ended normally and {counts['panicked']:,} panicked, all as in the interpreter. "
          f"{counts['too large']:,} were too large and {counts['too slow']:,} too slow.")
    if slow:
        print(f"Too slow in the interpreter: {', '.join(map(str, slow))}")
    if options.seed is not None and slow:
        sys.exit("nothing was compared")
    if counts["too large"] > max(1, counts.total() / 50):
        sys.exit("too many programs were too large, so stack frames may have grown by mistake")
    if counts["too slow"] > max(3, counts.total() / 50):
        sys.exit("too many programs were too slow, so the interpreter may loop forever")


if __name__ == "__main__":
    main()
