"""Random programs with text, structs, arrays, results, options, enums, maps, borrows and moves, against a model of docs/alpha.md.

The model was written from that document alone. It decides which programs break a rule
and what the others print. Nothing here may be copied from the compiler, or both could
share a mistake.

An expression is a tuple that starts with its kind:

    ("int", n)                       a number
    ("float", n)                     a decimal with a known short spelling
    ("text", characters)             a string literal
    ("holes", parts)                 plain text mixed with expressions to show
    ("place", (name, *fields))       a variable or a field inside it
    ("field", expression, fields)    a field of a returned struct
    ("struct", type, [(field, expression)])
    ("math", left, right, operator)
    ("plus", left, right)            two strings joined
    ("minus", expression, n)
    ("wrap", case, type, expression) with None instead of an expression for a case without a
                                     value. Results, options and enums share this form.
    ("try", expression)
    ("leap", expression, word)       `try` with `else break` or `else continue`
    ("leave", expression, name, result)  `else return`, with optional error name and return value
    ("fallback", option, expression)     `??`
    ("call", function, [(parameter, mode, expression or place)], named)
    ("move", name)
    ("list", type, [expression])
    ("index", array, index, fields)  an element of the array in a place, or a field of it
    ("last", array)                  the index of the last element
    ("map", type)                    an empty map

A place is a name with steps that lead inside: a field, or `("at", expression)` for an
element, which only a borrow may use. Reading an element is "index" instead. The value at a
key of a map works the same way, with the key as its index.

A mode is "", "&" or "&mut ". The selector of `Map#sortBy` isn't a value, so it has its
own statement ("sort", place, selector, optional direction). Other built-ins are ordinary calls.
"""

from itertools import takewhile
from operator import itemgetter

STRUCTS = {
    "Point": [("x", "Int"), ("y", "Int")],
    "Line": [("a", "Point"), ("n", "Int"), ("b", "Point")],
    "Tile": [("n", "Int"), ("spot", "Point")],
    "Board": [("tile", "Tile"), ("n", "Int"), ("line", "Line"), ("spare", "Tile")],
    "Bag": [("numbers", "Array<Int>"), ("n", "Int")],
    "Label": [("text", "String"), ("n", "Int")],
    # Large enough that a copy too many shows on the stack.
    "Wide": [("one", "Label"), ("line", "Line"), ("two", "Label"), ("three", "Label")],
    "Tried": [("n", "Int"), ("last", "Result<Int, String>"), ("maybe", "Option<Label>"), ("done", "Result<Nothing, String>")],
    "Page": [("title", "String"), ("lines", "Array<String>"), ("label", "Label")],
    "Book": [("n", "Int"), ("counts", "Map<String, Int>")],
    "Step": [("token", "Token"), ("level", "Level"), ("n", "Int")],
    "Crate": [("batch", "Batch"), ("n", "Int")],
}
# Most have the same error type, so `try` can pass a failure from one to another.
ENUMS = {
    "Token": [("Word", "String"), ("Number", "Int"), ("End", None)],
    # Only Level can be copied and has no payloads.
    "Level": [("Info", None), ("Warning", None), ("Error", None)],
    "State": [("Ready", None), ("Done", None)],
    "Shape": [("Dot", "Point"), ("Stroke", "Line"), ("Named", "Label")],
    "Big": [("Full", "Wide"), ("End", None)],
    "Batch": [("Items", "Array<Int>"), ("One", "Tile"), ("Done", None)],
    "Nest": [("Inner", "Batch"), ("Table", "Map<Int, String>"), ("Maybe", "Option<Token>"), ("End", None)],
}
RESULTS = ["Result<Token, String>", "Result<Int, String>", "Result<Label, String>", "Result<Tile, String>", "Result<Array<Int>, String>",
           "Result<String, Label>", "Result<Int, Tile>", "Result<Nothing, String>", "Result<Nothing, Label>", "Result<Nothing, Tile>"]
OPTIONS = ["Option<Token>", "Option<Int>", "Option<Label>", "Option<String>", "Option<Tile>", "Option<Array<Int>>",
           "Option<Map<Int, String>>"]
SUMS = [*RESULTS, *OPTIONS, *ENUMS]
ARRAYS = ["Array<Token>", "Array<Result<Nothing, String>>", "Array<Batch>", "Array<Option<Int>>", "Array<Result<Label, String>>", "Array<Wide>", "Array<String>", "Array<Label>", "Array<Page>", "Array<Int>", "Array<Point>", "Array<Tile>", "Array<Bag>", "Array<Array<Int>>"]
MAPS = ["Map<Int, Token>", "Map<String, Batch>", "Map<String, Int>", "Map<Int, String>", "Map<Int, Float>", "Map<String, Label>", "Map<Int, Tile>", "Map<String, Array<Int>>",
        "Map<String, Map<Int, String>>", "Map<Int, Wide>"]
MOVE_ONLY = {"Tile", "Board", "Bag", "Page", "Book", "Crate", "State", "Batch", "Nest", "Option<Map<Int, String>>", *MAPS, "Result<Tile, String>", "Result<Array<Int>, String>", "Result<Int, Tile>",
             "Result<Nothing, Tile>", "Option<Tile>", "Option<Array<Int>>", *ARRAYS}
TYPES = ["Int", "Int", "String", "String", "String", *STRUCTS, "Tile", *ARRAYS, *MAPS, *SUMS]
# Characters of one to four bytes.
CHARACTERS = ["a", "b", " ", "é", "€", "😀"]
# Longer strings would meet the memory limit, which isn't part of the model.
LONGEST = 100_000


def element(ty):
    """What an array holds, or what a map holds at its keys."""
    if ty in MAPS:
        return ty.removeprefix("Map<").removesuffix(">").split(", ", 1)[1]
    return ty.removeprefix("Array<").removesuffix(">")


def key_of(ty):
    return ty.removeprefix("Map<").split(", ", 1)[0]


def payloads(ty):
    """What each case holds, in the order of `sides`."""
    if ty in ENUMS:
        return [payload for _, payload in ENUMS[ty]]
    if ty in OPTIONS:
        return ty.removeprefix("Option<").removesuffix(">"), None
    value, error = ty.removeprefix("Result<").removesuffix(">").split(", ")
    return None if value == "Nothing" else value, error


def sides(ty):
    """The names of all cases."""
    if ty in ENUMS:
        return [name for name, _ in ENUMS[ty]]
    return ("Some", "None") if ty in OPTIONS else ("Ok", "Err")


def plain_case(ty):
    return ty in ENUMS and ty not in MOVE_ONLY and not any(payloads(ty))


def printable(ty):
    return ty in ("Int", "String", "Float", "Bool") or plain_case(ty)


def failure(ty):
    """What `try` passes on from this type. Two types fit when it is the same."""
    return "None" if ty in OPTIONS else payloads(ty)[1] if ty in RESULTS else None


def inside(ty):
    """Every path from a value of this type, with the type found there."""
    yield (), ty
    for field, inner in STRUCTS.get(ty, ()):
        for path, found in inside(inner):
            yield (field, *path), found


def text_of(place):
    text, *steps = place
    for step in steps:
        text += f".{step}" if isinstance(step, str) else f"[{written(step[1])}]"
    return text


class Writer:
    """Makes programs whose types are right. Borrows may break the rules."""

    def __init__(self, random):
        self.random = random
        self.functions = {}
        # What was probably moved, so that most programs don't use it again.
        self.gone = set()
        # Variables that enclosing calls have borrowed, which can't change now.
        self.held = frozenset()
        # The arrays that loops run over. Mostly, nothing else changes them.
        self.looped = frozenset()
        self.returns = None
        # How many loops are around the statement being written.
        self.inside = 0
        self.names = 0

    def place(self, scope, ty, allowed=lambda mode: True, avoid=frozenset()):
        places = [(name, *path) for name, (has, mode) in scope.items()
                  if allowed(mode) and (name not in self.gone or self.random.random() < 0.01)
                  for path, found in inside(has) if found == ty and self.free((name, *path), avoid)]
        return self.random.choice(places) if places else None

    def free(self, place, avoid):
        """Whether `avoid`, which holds names and places, leaves this place alone."""
        return not any(overlap(place, (other,) if isinstance(other, str) else other) for other in avoid)

    def owner(self, scope, ty):
        """A variable to move. Now and then one that is borrowed."""
        names = [name for name, (has, mode) in scope.items() if has == ty and name not in self.gone
                 and (not mode and self.free((name,), self.held | self.looped) or self.random.random() < 0.02)]
        if not names:
            return None
        name = self.random.choice(names)
        self.gone.add(name)
        return "move", name

    def untouched(self, avoid=frozenset()):
        return avoid | self.looped if self.random.random() < 0.97 else avoid

    def borrowed(self, scope, ty, allowed=lambda mode: True, avoid=frozenset()):
        """A place for a borrow, which may also be an element of an array or a map."""
        random = self.random
        if not allowed("&"):
            avoid = self.untouched(avoid)
        if random.random() < 0.35:
            array = random.choice(ARRAYS + MAPS)
            paths = [path for path, found in inside(element(array)) if found == ty]
            if paths and (place := self.place(scope, array, allowed, avoid)):
                return *place, ("at", self.index(scope, place, array)), *random.choice(paths)
        return self.place(scope, ty, allowed, avoid)

    def index(self, scope, array, ty):
        """Mostly one that exists. Whether it does shows only when the program runs."""
        if ty in MAPS:
            return self.key(scope, ty)
        chance = self.random.random()
        if chance < 0.55:
            return "last", array
        return ("int", 0) if chance < 0.97 else self.expression(scope, "Int", 0)

    def key(self, scope, ty):
        """Mostly one of a few keys, so that maps often have it."""
        if self.random.random() < 0.85:
            return self.common(key_of(ty))
        return self.expression(scope, key_of(ty), 1)

    def common(self, ty):
        # Strings of different lengths, and some that differ only at the end.
        return ("int", self.random.choice([0, 1, 1, 2, 7])) if ty == "Int" else (
            "text", self.random.choice(["", "a", "a", "b", "é", "aaaaaaaa", "aaaaaaab"]))

    def from_map(self, scope, ty, depth):
        """Asks a map for something of this type. None if no map can give it."""
        random, found = self.random, []
        for map in MAPS:
            value = element(map)
            # Now and then a copy of what can't be copied.
            copies = value not in MOVE_ONLY or random.random() < 0.01
            wanted = [("index", path) for path, inner in inside(value) if inner == ty and ty not in MOVE_ONLY]
            wanted += [("Map#getOr", None)] * (value == ty and copies)
            wanted += [("Map#get", None)] * (ty == f"Option<{value}>" and copies)
            wanted += [("Map#remove", None)] * (ty == f"Option<{value}>")
            wanted += [("Map#len", None)] * (ty == "Int")
            if wanted:
                found.append((map, *random.choice(wanted)))
        if not found:
            return None
        map, name, path = random.choice(found)
        if name == "index":
            place = self.place(scope, map)
            return place and ("index", place, self.key(scope, map), path)
        takes = name == "Map#remove"
        place = self.borrowed(scope, map, (lambda mode: mode != "&") if takes else (lambda mode: True),
                              self.held if takes else frozenset())
        if not place:
            return None
        if name == "Map#len":
            return self.built_in(name, ("map", "&", place))
        outside, self.held = self.held, self.held | {place[0]}
        arguments = [("map", "&mut " if takes else "&", place), ("key", "", self.key(scope, map))]
        if name == "Map#getOr":
            arguments.append(("fallback", "", self.expression(scope, ty, depth - 1)))
        self.held = outside
        return self.built_in(name, *arguments)

    def from_array(self, scope, ty, depth):
        """Reads or takes something of this type from an array. None if there is none."""
        random = self.random
        takes = ty in MOVE_ONLY
        found = []
        for array in ARRAYS:
            paths = [path for path, inner in inside(element(array)) if inner == ty and (not takes or not path)]
            allowed = (lambda mode: mode != "&") if takes else (lambda mode: True)
            find = self.borrowed if takes else self.place
            place = find(scope, array, allowed, self.held if takes else frozenset())
            if place and paths:
                found.append((place, array, random.choice(paths)))
        if not found:
            return None
        place, array, path = random.choice(found)
        if not takes and (path or random.random() < 0.7):
            return "index", place, self.index(scope, place, array), path
        if not takes and (place[0] in self.held or scope[place[0]][1] == "&"):
            return "index", place, self.index(scope, place, array), path
        outside, self.held = self.held, self.held | {place[0]}
        call = "call", "Array#remove", [("array", "&mut ", place), ("index", "", self.index(scope, place, array))], False
        self.held = outside
        return call

    def replaced(self, scope, ty, depth):
        if not (place := self.borrowed(scope, ty, lambda mode: mode != "&", self.held)):
            return None
        outside, self.held = self.held, self.held | {place[0]}
        arguments = [("slot", "&mut ", place), ("next", "", self.expression(scope, ty, depth - 1))]
        self.held = outside
        named = self.random.random() < 0.3
        if named:
            self.random.shuffle(arguments)
        return "call", "replace", arguments, named

    def attempted(self, scope, ty, depth):
        """A result that has its type without help: one that a call or a variable gives."""
        makers = [name for name, function in self.functions.items() if function["returns"] == ty]
        if makers and self.random.random() < 0.7 and (call := self.call(scope, self.random.choice(makers), depth)):
            return call
        if ty in MOVE_ONLY:
            return self.owner(scope, ty)
        place = self.place(scope, ty)
        return place and ("place", place)

    def wrapped(self, ty, make):
        which = 0 if self.random.random() < 0.65 else self.random.randrange(1, len(sides(ty)))
        payload = payloads(ty)[which]
        return "wrap", sides(ty)[which], ty, payload and make(payload)

    def leave(self, scope, ty, value, depth):
        """Only the failure path can see the error or move values into the return."""
        inner, before = dict(scope), set(self.gone)
        name = None
        if ty in RESULTS and self.random.random() < 0.6:
            name = self.new_name(inner, failure(ty))
        elif ty in OPTIONS and self.random.random() < 0.02:
            name = "reason"  # None has nothing to name.
        returns = self.returns
        if self.random.random() < 0.03:
            returns = self.random.choice([None, "Int", "String"])
        result = returns and self.expression(inner, returns, depth)
        self.gone = before
        return "leave", value, name, result

    def literal(self):
        return "text", "".join(self.random.choices(CHARACTERS, k=self.random.choice([0, 1, 1, 2, 3, 5])))

    def built_in(self, name, *arguments):
        arguments, named = list(arguments), self.random.random() < 0.3
        if named:
            self.random.shuffle(arguments)
        return "call", name, arguments, named

    def text(self, scope, depth):
        """An operation that makes a string."""
        random, chance = self.random, self.random.random()
        if chance < 0.15:
            parts = []
            for _ in range(random.randint(1, 4)):
                parts.append(random.choice(["", "é", " } ", "\\(", "#", "$"]))
                choice = random.random()
                if choice < 0.1:
                    # These have the same shortest spelling in Python and Sugu.
                    part = "float", random.choice([0.0, -0.5, 1.25, 1000.0])
                elif choice < 0.3:
                    part = "less", self.expression(scope, "Int", depth - 1), 5
                else:
                    ty = "Label" if choice > 0.98 else random.choice(["Int", "String", "Level"])
                    part = self.expression(scope, ty, depth - 1)
                parts.append(part)
            return "holes", parts
        if chance < 0.35:
            right = "Int" if random.random() < 0.01 else "String"
            return "plus", self.expression(scope, "String", depth - 1), self.expression(scope, right, depth - 1)
        if chance < 0.5:
            return self.built_in("String#fromInt", ("value", "", self.expression(scope, "Int", depth - 1)))
        if chance < 0.7 and (parts := self.borrowed(scope, "Array<String>")):
            outside, self.held = self.held, self.held | {parts[0]}
            separator = self.expression(scope, "String", 0)
            self.held = outside
            return self.built_in("String#join", ("parts", "&", parts), ("separator", "", separator))
        whole, start, end = self.span(scope)
        return self.built_in("String#slice", ("text", "", whole), ("start", "", start), ("end", "", end))

    def span(self, scope):
        """A string and two positions in it, which are mostly right."""
        random = self.random
        place = self.place(scope, "String")
        if place and random.random() < 0.5:
            length = "call", "String#len", [("text", "", ("place", place))], False
            start = "int", random.choice([0, 0, 0, 0, 1, 2])
            return ("place", place), start, length if random.random() < 0.8 else ("minus", length, 1)
        whole = self.literal()
        # Positions between characters, and now and then any other.
        good = [len(whole[1][:at].encode()) for at in range(len(whole[1]) + 1)]
        pair = sorted(random.choices(good, k=2)) if random.random() < 0.8 else random.choices(range(-1, good[-1] + 2), k=2)
        return whole, *(("int", n) for n in pair)

    def expression(self, scope, ty, depth):
        random, chance = self.random, self.random.random()
        # Now and then what this function can't pass on, or `try` where nothing can be.
        fails = failure(self.returns) if random.random() < 0.995 else random.choice(["None", "String", "Label"])
        wanted = f"Option<{ty}>" if fails == "None" else f"Result<{ty}, {fails}>"
        if depth > 0 and wanted in SUMS and random.random() < 0.4:
            if attempted := self.attempted(scope, wanted, depth - 1):
                return "try", attempted
        if depth > 0 and random.random() < 0.16:
            option = f"Option<{ty}>"
            if random.random() < 0.04:
                option = f"Result<{ty}, String>"
            if option in SUMS and (left := self.attempted(scope, option, depth - 1)):
                other = ty if random.random() < 0.97 else random.choice(["Int", "String"])
                return "fallback", left, self.expression(scope, other, depth - 1)
        if depth > 0 and random.random() < (0.24 if self.inside else 0.12):
            wanted = [whole for whole in [*OPTIONS, *RESULTS] if payloads(whole)[0] == ty]
            if wanted and (attempted := self.attempted(scope, whole := random.choice(wanted), depth - 1)):
                if random.random() < (0.5 if self.inside else 0.99):
                    return self.leave(scope, whole, attempted, depth - 1)
                return "leap", attempted, random.choice(["break", "continue"])
        fitting = [name for name, function in self.functions.items() if function["returns"] == ty]
        if depth > 0 and fitting and chance < 0.38:
            if call := self.call(scope, random.choice(fitting), depth):
                return call
        others = [name for name, function in self.functions.items() if function["returns"] in STRUCTS]
        if depth > 0 and ty in ("Int", "String") and others and chance < 0.45:
            name = random.choice(others)
            paths = [path for path, found in inside(self.functions[name]["returns"]) if found == ty]
            if paths and (call := self.call(scope, name, depth)):
                return "field", call, random.choice(paths)
        if depth > 0 and chance < 0.52:
            if call := self.replaced(scope, ty, depth):
                return call
        if ty == "Int" and chance > 0.93 and (array := self.borrowed(scope, random.choice(ARRAYS))):
            return "call", "Array#len", [("array", "&", array)], False
        if ty == "Int" and random.random() < 0.08:
            whole, start, end = self.span(scope)
            if random.random() < 0.4:
                return self.built_in("String#len", ("text", "", whole))
            index = start if random.random() < 0.7 else ("minus", end, 1)
            return self.built_in("String#byteAt", ("text", "", whole), ("index", "", index))
        if random.random() < 0.2 and (found := self.from_array(scope, ty, depth)):
            return found
        if depth > -2 and random.random() < 0.15 and (found := self.from_map(scope, ty, depth)):
            return found
        place = self.place(scope, ty)
        if ty in MOVE_ONLY:
            if place and random.random() < 0.005:
                return "place", place
            place = None
            if chance < 0.85 and (owner := self.owner(scope, ty)):
                return owner
        if ty in MAPS:
            return "map", ty
        if ty in ARRAYS and random.random() < 0.25 and (element(ty) not in MOVE_ONLY or random.random() < 0.02):
            if array := self.borrowed(scope, ty):
                return "call", "Array#copy", [("array", "&", array)], False
        if ty in ARRAYS:
            count = random.choice([0, 1, 2, 3, 4]) if depth > -2 else 1
            return "list", ty, [self.expression(scope, element(ty), depth - 1) for _ in range(count)]
        if ty != "Int" and place and random.random() < 0.004 and len(place) == 1:
            return "move", place[0]
        if ty in SUMS:
            if place and chance < 0.6:
                return "place", place
            return self.wrapped(ty, lambda inner: self.expression(scope, inner, depth - 1))
        if ty == "String":
            if depth > 0 and random.random() < 0.6:
                return self.text(scope, depth)
            return ("place", place) if place and chance < 0.8 else self.literal()
        if ty == "Float":
            return self.fresh(ty)
        if ty != "Int":
            if place and (chance < 0.8 or depth < -1):
                return "place", place
            fields = [(field, self.expression(scope, inner, depth - 1)) for field, inner in STRUCTS[ty]]
            if random.random() < 0.4:
                random.shuffle(fields)
            return "struct", ty, fields
        if depth > 0 and chance < 0.75:
            parts = self.expression(scope, "Int", depth - 1), self.expression(scope, "Int", depth - 1)
            return "math", *parts, random.choice("+*")
        return ("place", place) if place and chance < 0.95 else ("int", random.randrange(10))

    def call(self, scope, name, depth):
        """None when there is nothing to borrow."""
        random, outside = self.random, self.held
        arguments, written, read = [], set(), set()
        for parameter, (ty, mode) in self.functions[name]["parameters"].items():
            if not mode:
                self.held = outside | written | read
                value = self.expression(scope, ty, depth - 1)
                self.held = outside
            else:
                writes = mode == "&mut "
                # Two borrows of one variable are fine when they don't overlap.
                careless = random.random() < 0.3 / len(self.functions[name]["parameters"])
                near = set() if careless else written | read if writes else written
                careful = random.random() < 0.98
                self.held = outside | written | read
                value = self.borrowed(scope, ty, lambda mode: not writes or mode != "&" or not careful,
                                      near | outside if writes and careful else near)
                self.held = outside
                if value is None:
                    return None
                (written if writes else read).add(value[0])
            arguments.append((parameter, mode, value))
        named = self.random.random() < 0.4
        if named:
            self.random.shuffle(arguments)
        return "call", name, arguments, named

    def new_name(self, scope, ty):
        self.names += 1
        name = f"v{self.names}"
        scope[name] = ty, ""
        return name

    def condition(self, scope):
        """Two tests, of which the second may be skipped."""
        def test():
            if self.random.random() < 0.3:
                sides = [self.expression(scope, "String", 1) for _ in range(2)]
                return "same", *sides, self.random.choice(["==", "!="])
            if self.random.random() < 0.2:
                # Now and then an enum whose cases hold values, which has no `==`.
                ty = "Level" if self.random.random() < 0.98 else "Token"
                sides = [self.expression(scope, ty, 0) for _ in range(2)]
                return "same", *sides, self.random.choice(["==", "!="])
            map = self.random.choice(MAPS)
            if self.random.random() < 0.3 and (place := self.borrowed(scope, map)):
                return self.built_in("Map#has", ("map", "&", place), ("key", "", self.key(scope, map)))
            return "less", self.expression(scope, "Int", 1), self.random.choice([20, 50, 200])

        tests = [test(), test()]
        return self.random.choice(["and", "or"]), *tests

    def block(self, scope, returns, depth):
        inner = dict(scope)
        body = [self.statement(inner, returns, depth - 1) for _ in range(self.random.randint(1, 3))]
        if returns and self.random.random() < 0.25:
            body.append(("return", self.expression(inner, returns, 1)))
        elif self.random.random() < (0.3 if self.inside else 0.001):
            body.append((self.random.choice(["break", "continue"]),))
            if self.random.random() < 0.15:
                # Never runs, and has to be right all the same.
                body.append(self.statement(inner, returns, 0))
                body.append((self.random.choice(["break", "continue"]),))
        return body

    def round(self, scope, returns, depth):
        """The body of a loop."""
        self.inside += 1
        body = self.block(scope, returns, depth)
        self.inside -= 1
        return body

    def arms(self, scope, ty, returns, depth, mode):
        """The arms of a match, now and then with a case missing or an `else` that can't be."""
        random, chance = self.random, self.random.random()
        cases, rest = list(zip(sides(ty), payloads(ty))), False
        random.shuffle(cases)
        if chance < 0.35 and ty in ENUMS:
            cases, rest = cases[:random.randrange(1, len(cases))], True
        elif chance > 0.99:
            rest = random.random() < 0.7
            cases = cases[:random.randrange(len(cases) + 1)]
        arms, before, after = [], set(self.gone), set()
        for which, payload in [*cases, *[("else", None)] * rest]:
            self.gone, inner = set(before), dict(scope)
            name = payload and self.new_name(inner, payload)
            if name:
                inner[name] = payload, mode
            # Often nothing happens without a value, as after an `if let` without `else`.
            idle = which == "None" and random.random() < 0.4
            arms.append((which, name, [] if idle else self.block(inner, returns, depth)))
            after |= self.gone
        self.gone = after
        return arms

    def statement(self, scope, returns=None, depth=2):
        """`returns` is the type of the function around it, if it returns something."""
        random, chance = self.random, self.random.random()
        if chance < 0.003:
            # A minus on its own line, or a constructor that looks like a call.
            return "call", ("int", -1) if random.random() < 0.5 else self.fresh(random.choice(["Point", "Token"]))
        if depth > 0 and random.random() < 0.12:
            ty = random.choice([*SUMS, *ENUMS])
            if random.random() < 0.4:
                if place := self.borrowed(scope, ty):
                    looped = self.looped
                    self.looped = looped | {tuple(takewhile(lambda step: isinstance(step, str), place))}
                    arms = self.arms(scope, ty, returns, depth, "&")
                    self.looped = looped
                    return "look", place, ty, arms
            elif subject := self.attempted(scope, ty, 1):
                return "match", subject, ty, self.arms(scope, ty, returns, depth, "")
        if depth > 0 and chance < 0.12:
            condition, before = self.condition(scope), set(self.gone)
            yes = self.block(scope, returns, depth)
            after, self.gone = self.gone, before
            no = self.block(scope, returns, depth) if random.random() < 0.6 else []
            self.gone |= after
            return "if", condition, yes, no
        if depth > 0 and chance < 0.2:
            # Counts by itself, so every loop ends.
            counter = f"i{self.names}"
            self.names += 1
            first = random.random() < 0.5
            # A jump can't stand in here, even if a loop is around this one.
            around, self.inside = self.inside, 0
            test = "less", self.expression(scope, "Int", 1), 200
            self.inside = around
            body = self.round(scope, returns, depth)
            for name in sorted(self.gone & set(scope)):
                if random.random() < 0.9:
                    self.gone.discard(name)
                    body.insert(len(body) - (body[-1][0] in ("return", "break", "continue")), (
                        "assign", (name,), self.fresh(scope[name][0])))
            return "while", counter, random.randint(1, 3), first, test, body
        if depth > 0 and 0.23 <= chance < 0.31:
            mode, array = random.choice(["&", "&mut ", "&mut "]), random.choice(ARRAYS + MAPS)
            if array in MAPS and random.random() < 0.98:
                mode = "&"
            writes = mode == "&mut "
            place = self.borrowed(scope, array, lambda has: not writes or has != "&")
            # A list inside a struct, whose other fields the body may change.
            owners = [(name, *path) for name, (has, own) in scope.items() if has == "Bag" and own != "&"
                      for path, found in inside(has) if found in ARRAYS and name not in self.gone]
            beside = random.choice(owners) if owners and random.random() < 0.5 else None
            if beside:
                place, array = beside, "Array<Int>"
            if place:
                outer, looped, gone = set(scope), self.looped, set(self.gone)
                inner = dict(scope)
                each = key_of(array) if array in MAPS else element(array)
                name = self.new_name(inner, each)
                inner[name] = each, mode
                # Only a map has a second name to give. Now and then an array is asked for one.
                value = None
                if random.random() < (0.5 if array in MAPS else 0.005):
                    value = self.new_name(inner, element(array))
                    inner[value] = element(array), mode
                self.looped = looped | {tuple(takewhile(lambda step: isinstance(step, str), place))}
                body = self.round(inner, returns, depth)
                paths = [path for path, found in inside(element(array)) if found in ("Int", "String")]
                if array in MAPS and paths and all(isinstance(step, str) for step in place) and random.random() < 0.6:
                    # The usual way to visit the values as well.
                    key = "place", (name,)
                    path = random.choice(paths)
                    read = ("place", (value, *path)) if value and random.random() < 0.8 else ("index", place, key, path)
                    body.insert(0, ("print", [key, read]))
                if beside and random.random() < 0.7:
                    whole = random.random() < 0.1
                    body.insert(0, ("assign", beside[:1], self.fresh("Bag")) if whole else (
                        "assign", (beside[0], "n"), self.expression(inner, "Int", 1)))
                self.looped = looped
                for lost in sorted(self.gone & outer - gone):
                    if random.random() < 0.9:
                        self.gone.discard(lost)
                        body.insert(len(body) - (body[-1][0] in ("return", "break", "continue")), (
                            "assign", (lost,), self.fresh(scope[lost][0])))
                if value:
                    return "pairs", name, value, mode, place, body
                return "each", name, mode, place, body
        if depth > 0 and chance < 0.25:
            # Often empty or reversed. The body may use and change its counter.
            start = ("int", random.randrange(4)) if random.random() < 0.7 else self.expression(scope, "Int", 1)
            end = "math", start, ("int", random.randrange(4)), "+"
            if random.random() < 0.2:
                end = "int", random.randrange(4)
            outer = set(scope)
            inner = dict(scope)
            counter = self.new_name(inner, "Int")
            body = self.round(inner, returns, depth)
            for name in sorted(self.gone & outer):
                if random.random() < 0.9:
                    self.gone.discard(name)
                    body.insert(len(body) - (body[-1][0] in ("return", "break", "continue")), (
                        "assign", (name,), self.fresh(scope[name][0])))
            return "for", counter, start, end, body
        if self.gone and chance < 0.3:
            if names := sorted(self.gone & set(scope)):
                name = random.choice(names)
                value = self.expression(scope, scope[name][0], 1)
                self.gone.discard(name)
                return "assign", (name,), value
        if 0.3 <= chance < 0.45:
            ty = random.choice(TYPES)
            value = self.expression(scope, ty, 2)
            return "let", self.new_name(scope, ty), value, ty
        if chance >= 0.86:
            array = random.choice(ARRAYS + MAPS)
            if place := self.place(scope, array, lambda mode: mode != "&" or random.random() < 0.02, self.untouched()):
                if array in MAPS:
                    if random.random() < 0.3:
                        return "sort", place, random.choice(["key", "value"]), None
                    if random.random() < 0.25:
                        return "call", self.built_in("Map#remove", ("map", "&mut ", place), ("key", "", self.key(scope, array)))
                    path, ty = (), element(array)
                    if random.random() < 0.3:
                        path, ty = random.choice(list(inside(ty)))
                    return "store", place, self.key(scope, array), path, self.expression(scope, ty, 1)
                if random.random() < 0.6:
                    place = self.borrowed(scope, array, lambda mode: mode != "&") or place
                    self.held = frozenset({place[0]})
                    value = self.expression(scope, element(array), 1)
                    self.held = frozenset()
                    return "call", ("call", "Array#push", [("array", "&mut ", place), ("value", "", value)], False)
                path, ty = random.choice(list(inside(element(array))))
                return "store", place, self.index(scope, place, array), path, self.expression(scope, ty, 1)
        if 0.45 <= chance < 0.8:
            ty = random.choice(TYPES)
            # Now and then, one that can only be read.
            if place := self.place(scope, ty, lambda mode: mode != "&" or random.random() < 0.03, self.untouched()):
                value = self.expression(scope, ty, 2)
                if len(place) == 1:
                    self.gone.discard(place[0])
                return "assign", place, value
        if chance >= 0.8 and self.functions:
            name = random.choice(list(self.functions))
            if call := self.call(scope, name, 2):
                ty = self.functions[name]["returns"]
                if (ty in OPTIONS or ty in RESULTS) and random.random() < 0.2:
                    return "call", self.leave(scope, ty, call, 1)
                if ty in SUMS and ty not in ENUMS and self.inside and random.random() < 0.3:
                    return "call", ("leap", call, random.choice(["break", "continue"]))
                if ty in SUMS and random.random() < (0.95 if ty in RESULTS else 0.5):
                    if failure(ty) == failure(self.returns) and (ty not in ENUMS or random.random() < 0.01):
                        if payloads(ty)[0] is None and random.random() < 0.05:
                            # There is nothing to keep.
                            return "let", self.new_name(scope, "Int"), ("try", call), "Int"
                        return "call", ("try", call)
                    return "let", self.new_name(scope, ty), call, ty
                return "call", call
        output = "printError" if random.random() < 0.2 else "print"
        if random.random() < 0.02:
            # Neither case holds a value. Token has payloads elsewhere and State has a single owner.
            case = random.choice([("wrap", "End", "Token", None), ("wrap", "Ready", "State", None)])
            return output, [case if random.random() < 0.5 else ("holes", ["", case])]
        kinds = ["Int", "Int", "String", "Level"]
        return output, [self.expression(scope, random.choice(kinds), 2) for _ in range(random.randint(1, 3))]

    def function(self):
        random = self.random
        parameters = {f"p{n}": (random.choice(TYPES), random.choice(["", "&", "&mut ", "&mut "]))
                      for n in range(random.randint(1, 3))}
        self.gone = set()
        scope, returns = dict(parameters), random.choice(SUMS if random.random() < 0.4 else TYPES)
        self.returns = returns
        body = [self.statement(scope, returns) for _ in range(random.randint(1, 3))]
        result = self.expression(scope, returns, 1)
        self.functions[f"f{len(self.functions)}"] = {
            "parameters": parameters, "returns": returns, "body": body, "result": result}

    def slim(self):
        """A function without variables of its own, which works on what it borrows. Its
        callers don't look at the stack, so it must not need much for its copies."""
        random = self.random
        parameters = {"p0": ("Wide", "&mut "), "p1": ("Wide", "&"), "p2": ("Array<Wide>", "&mut "),
                      "p3": ("Map<Int, Wide>", "&mut "), "p4": ("Big", "&mut ")}
        read = lambda *path: ("place", ("p1", *path))
        labels, key = ["one", "two", "three"], self.common("Int")
        choices = [
            ("assign", ("p0",), read()),
            ("assign", ("p0", random.choice(labels)), read(random.choice(labels))),
            ("assign", ("p0",), ("struct", "Wide", [
                *((label, read(random.choice(labels))) for label in labels), ("line", read("line"))])),
            ("call", ("call", "Array#push", [("array", "&mut ", ("p2",)), ("value", "", read())], False)),
            ("store", ("p2",), ("last", ("p2",)), (), read()),
            ("store", ("p3",), key, (), read()),
            ("assign", ("p4",), ("wrap", "Full", "Big", read())),
            ("look", ("p4",), "Big", [("Full", "e0", [("assign", ("p0",), ("place", ("e0",)))]), ("End", None, [
                ("assign", ("p0",), read())])]),
            ("assign", ("p0",), ("call", "Map#getOr", [("map", "&", ("p3",)), ("key", "", key), ("fallback", "", read())], False)),
            ("call", ("call", "Map#remove", [("map", "&mut ", ("p3",)), ("key", "", key)], False)),
        ]
        body = random.choices(choices, k=random.randint(1, 3))
        others = [name for name, function in self.functions.items() if function["parameters"] == parameters]
        borrowed = [(name, mode, (name,)) for name, (_, mode) in parameters.items()]
        # A call makes it one of those that the limit is about.
        result = ("call", random.choice(others), borrowed, False) if others else read("two", "n")
        self.functions[f"f{len(self.functions)}"] = {
            "parameters": parameters, "returns": "Int", "body": body, "result": result}

    def chain(self):
        """A function that may fail, or pass on the failure of an earlier one. It leaves a
        trace first and owns values that nobody else can free."""
        random = self.random
        parameters = {"p0": ("Int", ""), "p1": ("Array<String>", "&mut "), "p2": ("Tile", "")}
        returns = random.choice([ty for ty in RESULTS if ty.endswith(", String>")])
        success = payloads(returns)[0]
        n, trace = ("place", ("p0",)), ("place", ("p1",))
        note = lambda text: ("call", ("call", "Array#push", [
            ("array", "&mut ", ("p1",)), ("value", "", ("plus", text, ("call", "String#fromInt", [("value", "", n)], False)))], False))
        reason = "plus", self.literal(), ("call", "String#fromInt", [("value", "", n)], False)
        body = [note(self.literal())]
        if random.random() < 0.7:
            body.append(("if", ("and", ("less", n, random.randrange(30)), ("less", n, 200)),
                         [("return", ("wrap", "Err", returns, reason))], []))
        earlier = [(name, function["returns"]) for name, function in self.functions.items() if function.get("chain")]
        scope = {"p0": ("Int", ""), "p2": ("Tile", "")}
        for name, ty in random.sample(earlier, min(len(earlier), random.randint(0, 2))):
            tile = ("move", "p2") if "p2" in scope and random.random() < 0.5 else self.fresh("Tile")
            if tile[0] == "move":
                del scope["p2"]
            call = "call", name, [("p0", "", ("math", n, ("int", random.randrange(9)), "+")), ("p1", "&mut ", ("p1",)),
                                  ("p2", "", tile)], False
            got = payloads(ty)[0]
            attempt = "try", call
            if random.random() < 0.35:
                # Leave a trace of which call failed, even when both return the same error type.
                message = "plus", ("text", name), ("place", ("reason",))
                attempt = "leave", call, "reason", ("wrap", "Err", returns, message)
            chance = random.random()
            if chance < 0.15 or got is None:
                body.append(("call", attempt))
            elif chance < 0.35 and "p2" in scope and got == "Int":
                # The tile was already handed over when `try` leaves the function.
                del scope["p2"]
                body.append(("let", made := self.new_name(scope, "Array<Tile>"), ("list", "Array<Tile>", [
                    ("move", "p2"), ("struct", "Tile", [("n", attempt), ("spot", self.fresh("Point"))])]), "Array<Tile>"))
            else:
                body.append(("let", self.new_name(scope, got), attempt, got))
            body.append(note(self.literal()))
        owner = next((name for name, (ty, _) in scope.items() if ty == success), None)
        value = None if success is None else self.fresh(success) if not owner else ("move", owner) if success in MOVE_ONLY else ("place", (owner,))
        self.functions[f"f{len(self.functions)}"] = {"parameters": parameters, "returns": returns, "body": body,
                                                     "result": ("wrap", "Ok", returns, value), "chain": True}

    def tally(self):
        """Fill, trim and sort maps with up to 97 keys. Other functions rarely get beyond a few."""
        random = self.random
        i, n = ("place", ("i",)), ("place", ("p0",))
        # 97 is a prime, so each step visits every key once before any comes back.
        some = lambda step: ("math", i, ("int", step), "*")
        step = lambda: random.choice([1, 96, random.randrange(2, 96)])
        text = lambda number: self.built_in("String#fromInt", ("value", "", number))
        take = lambda map, key: ("call", self.built_in("Map#remove", ("map", "&mut ", (map,)), ("key", "", key)))
        body = [("let", "v0", ("map", "Map<String, Int>"), "Map<String, Int>"),
                ("let", "v1", ("map", "Map<Int, String>"), "Map<Int, String>")]
        for _ in range(random.randint(1, 2)):
            seldom = random.choice([0, 20, 50, 97])
            removes = [take("v0", text(some(step()))), take("v1", some(step()))]
            body.append(("for", "i", ("int", 0), ("int", random.randrange(130)), [
                ("store", ("v0",), text(some(step())), (), ("math", i, n, "+")),
                ("store", ("v1",), some(step()), (), text(i)),
                ("if", ("and", ("less", some(step()), seldom), ("less", i, 200)), removes, [])]))
            # Give several keys the same value. A second round changes a map after sorting.
            table = random.choice(["v0", "v1"])
            for k in random.sample(range(97), 5):
                key, value = (text(("int", k)), n) if table == "v0" else (("int", k), text(n))
                body.append(("store", (table,), key, (), value))
            for by in ("key", "value"):
                body.append(("sort", (table,), by, ("less", n, random.randrange(10))))
        for map in ("v0", "v1"):
            key = "place", ("k",)
            body.append(("each", "k", "&", (map,), [("print", [key, ("index", (map,), key, ())])]))
            keys = self.built_in("Map#keys", ("map", "&", (map,)))
            ty = "Array<String>" if map == "v0" else "Array<Int>"
            body += [("let", map + "keys", keys, ty), ("show", map + "keys", ty)]
        size = lambda map: ("call", "Map#len", [("map", "&", (map,))], False)
        self.functions[f"f{len(self.functions)}"] = {
            "parameters": {"p0": ("Int", "")}, "returns": "Int", "body": body,
            "result": ("math", size("v0"), size("v1"), "+"), "tally": True}

    def handing(self):
        """A function that copies text between a few variables, in branches and loops. Many
        copies are the last use of a value, where the compiler may hand it over. Nothing
        may show that, and a value that is used again has to stay."""
        random, names = self.random, ["p0", "p1", "v0", "v1"]
        some = lambda: ("place", (random.choice(names),))
        text = lambda: ("place", (random.choice(names), "text"))
        mine = [name for name, function in self.functions.items() if function.get("hands")]

        def value():
            chance = random.random()
            if chance < 0.45:
                return some()
            if chance < 0.7 and mine:
                # Often the same variable twice.
                return "call", random.choice(mine), [("p0", "", some()), ("p1", "", some())], False
            return "struct", "Label", [("text", random.choice([text(), ("plus", text(), self.literal())])),
                                       ("n", ("place", (random.choice(names), "n")))]

        def statement(depth):
            chance = random.random()
            if depth and chance < 0.2:
                test = "same", text(), text(), random.choice(["==", "!="])
                return "if", ("and", test, test), block(depth - 1), random.choice([[], block(depth - 1)])
            if depth and chance < 0.4:
                self.names += 1
                counter = f"i{self.names}"
                self.inside += 1
                body = block(depth - 1)
                self.inside -= 1
                return "for", counter, ("int", 0), ("int", random.randint(0, 3)), body
            if chance < 0.55:
                return "assign", (random.choice(names), "text"), text()
            if chance < 0.62:
                return "print", [text()]
            if chance < 0.68:
                return "return", some()
            if self.inside and chance < 0.76:
                return (random.choice(["break", "continue"]),)
            return "assign", (random.choice(names),), value()

        def block(depth):
            return [statement(depth) for _ in range(random.randint(1, 3))]

        body = [("let", "v0", ("place", ("p0",)), "Label"), ("let", "v1", ("place", ("p1",)), "Label")]
        # A literal is never freed, so a mistake shows only with text made here.
        for name in ("v0", "v1"):
            if random.random() < 0.7:
                body.append(("assign", (name, "text"), ("plus", ("place", (name, "text")), ("text", "+"))))
        body += [*block(2), *block(2)]
        parameters = {"p0": ("Label", ""), "p1": ("Label", random.choice(["", "", "&mut "]))}
        hands = not parameters["p1"][1]
        self.functions[f"f{len(self.functions)}"] = {
            "parameters": parameters, "returns": "Label", "body": body, "result": some(), "hands": hands}

    def fresh(self, ty):
        if ty in SUMS:
            return self.wrapped(ty, self.fresh)
        if ty == "Int":
            return "int", self.random.randrange(50)
        if ty == "String":
            return self.literal()
        if ty == "Float":
            return "float", self.random.choice([-2.5, 0.0, 0.25, 10.0])
        if ty in MAPS:
            return "map", ty
        if ty in ARRAYS:
            return "list", ty, [self.fresh(element(ty)) for _ in range(self.random.randint(2, 4))]
        return "struct", ty, [(field, self.fresh(inner)) for field, inner in STRUCTS[ty]]

    def main(self):
        self.gone, self.returns = set(), None
        scope = {f"m{n}": (ty, "") for n, ty in enumerate(["Int", "String", *STRUCTS, *ARRAYS, *MAPS, *SUMS])}
        body = [("let", name, self.fresh(ty), ty) for name, (ty, _) in scope.items()]
        # Maps start empty, so they get a few entries, some at the same key.
        for name, (ty, _) in scope.items():
            for path, map in inside(ty):
                for _ in range(self.random.randint(1, 4) if map in MAPS else 0):
                    key, value = self.common(key_of(map)), element(map)
                    body.append(("store", (name, *path), key, (), self.fresh(value)))
                    if value in MAPS:
                        body.append(("store", (name, *path, ("at", key)), self.common(key_of(value)), (),
                                     self.fresh(element(value))))
                if map in MAPS and self.random.random() < 0.12:
                    by = "value" if element(map) in ("Int", "String", "Float") else "key"
                    if self.random.random() < 0.05:
                        by = self.random.choice(["value", "value.n"])
                    body.append(("sort", (name, *path), by, None))
        if self.random.random() < 0.25:
            # Show both arrays afterwards, including the one that was only read.
            copyable = [ty for ty in ARRAYS if element(ty) not in MOVE_ONLY]
            ty = self.random.choice(ARRAYS if self.random.random() < 0.2 else copyable)
            array = self.place(scope, ty)
            more = self.new_name(scope, ty)
            body.append(("let", more, self.fresh(ty), ty))
            source = array if self.random.random() < 0.1 else (more,)
            body.append(("call", self.built_in("Array#append", ("array", "&mut ", array), ("more", "&", source))))
        start = list(scope.items())
        # Each chain runs a few times, with numbers that fail in different places.
        log = next(name for name, (ty, _) in scope.items() if ty == "Array<String>")
        for name, function in self.functions.items():
            if function.get("tally"):
                body.append(("print", [("call", name, [("p0", "", ("int", self.random.randrange(9)))], False)]))
            if function.get("chain"):
                for _ in range(2):
                    call = "call", name, [("p0", "", ("int", self.random.randrange(40))), ("p1", "&mut ", (log,)),
                                          ("p2", "", self.fresh("Tile"))], False
                    body.append(("let", tried := self.new_name(scope, function["returns"]), call, function["returns"]))
                    start.append((tried, (function["returns"], "")))
        body += [self.statement(scope) for _ in range(self.random.randint(2, 7))]
        # Everything that is left.
        body += [("show", name, ty) for name, (ty, _) in start if name not in self.gone]
        return body


def shown(name, ty, level=0):
    """The lines that print everything inside a variable."""
    values = [".".join([name, *path]) for path, found in inside(ty) if found in ("Int", "String", "Float")]
    lines = [f"print({', '.join(values)})"] if values else []
    for path, found in inside(ty):
        place = ".".join([name, *path])
        if found in ARRAYS or found.startswith("Array<"):
            lines += [f"print(Array#len(&{place}))", f"for e{level} in &{place} {{",
                      *shown(f"e{level}", element(found), level + 1), "}"]
        if found in MAPS:
            # Both ways to visit everything show the same.
            pairs = len(place) % 2
            lines += [f"print(Map#len(&{place}))", f"for e{level}{f', x{level}' * pairs} in &{place} {{", f"print(e{level})",
                      *shown(f"x{level}" if pairs else f"{place}[e{level}]", element(found), level + 1), "}"]
        if plain_case(found):
            lines.append(f"print({place})")
        elif found in SUMS:
            lines.append(f"match {'&' * (found in MOVE_ONLY)}{place} {{")
            for which, payload in zip(sides(found), payloads(found)):
                inner = shown(f"e{level}", payload, level + 1) if payload else []
                lines += [f"{which}(e{level}) => {{" if payload else f"{which} => {{", f'print("{which}")', *inner, "}"]
            lines.append("}")
    return lines


def written(e, whole=False):
    """A whole expression can end in `else return` or a chain of `??` without parentheses."""
    if not whole and e[0] in ("try", "leap", "leave", "fallback"):
        return f"({written(e, whole=True)})"
    match e:
        case ("int" | "float"), n:
            return str(n)
        case "text", characters:
            return f'"{characters}"'
        case "holes", parts:
            return '"' + "".join(part.replace("\\", "\\\\") if isinstance(part, str)
                                 else f"\\({written(part)})" for part in parts) + '"'
        case "wrap", which, ty, value:
            which = f"{ty}#{which}" if ty in ENUMS else which
            return f"{which}({written(value)})" if value else which + "()" * (which == "Ok")
        case "try", value:
            return f"try {written(value)}"
        case "leap", value, word:
            return f"try {written(value)} else {word}"
        case "leave", value, name, result:
            bind = f"{name} => " if name else ""
            tail = f" {written(result)}" if result else ""
            return f"try {written(value)} else {bind}return{tail}"
        case "fallback", left, right:
            return f"{written(left)} ?? {written(right, whole=True)}"
        case "plus", left, right:
            return f"({written(left)} + {written(right)})"
        case "minus", value, n:
            return f"{written(value)} - {n}"
        case "same", left, right, operator:
            return f"{written(left)} {operator} {written(right)}"
        case "place", place:
            return ".".join(place)
        case "field", value, path:
            return ".".join([written(value), *path])
        case "struct", ty, fields:
            return f"{ty}(" + ", ".join(f"{field}: {written(value)}" for field, value in fields) + ")"
        case "math", left, right, operator:
            return f"(({written(left)} {operator} {written(right)}) % 97)"
        case "move", name:
            return f"move {name}"
        case "list", _, values:
            return f"[{', '.join(map(written, values))}]"
        case "index", array, index, path:
            return ".".join([f"{text_of(array)}[{written(index)}]", *path])
        case "map", _:
            return "Map()"
        case "last", array:
            return f"Array#len(&{text_of(array)}) - 1"
        case "less", value, limit:
            return f"{written(value)} < {limit}"
        case ("and" | "or") as word, left, right:
            return f"{written(left)} {word} {written(right)}"
        case "call", name, arguments, named:
            return f"{name}(" + ", ".join(
                (f"{parameter}: " if named else "") + mode + (text_of(value) if mode else written(value))
                for parameter, mode, value in arguments) + ")"


def otherwise(body):
    """The end of an `if` that does this in every other case."""
    lines = [*map(line, body)]
    if len(body) == 1 and lines[0].startswith("if "):
        return f"}} else {lines[0]}"
    return "\n".join(["} else {", *lines, "}"]) if body else "}"


def line(statement):
    match statement:
        case ("print" | "printError") as output, values:
            return f"{output}({', '.join(map(written, values))})"
        case "let", name, value, ty:
            # An empty array or one side of a result has no type of its own.
            named = f": {ty}" if any(part in written(value) for part in ("[]", "Map()", "Ok(", "Err(", "Some(", "None")) else ""
            return f"let {name}{named} = {written(value)}"
        case "store", array, index, path, value:
            return f"{written(('index', array, index, path))} = {written(value)}"
        case "show", name, ty:
            return "\n".join(shown(name, ty))
        case "sort", place, by, down:
            direction = f", descending: {written(down)}" if down else ""
            return f"Map#sortBy(&mut {text_of(place)}, by: .{by}{direction})"
        case ("match" | "look") as kind, subject, _, arms:
            subject = written(subject) if kind == "match" else "&" + text_of(subject)
            # `if let` is a match on an option with these arms, so either may stand here.
            if [which for which, _, _ in arms] == ["Some", "None"] and int(arms[0][1][1:]) % 3:
                (_, name, yes), (_, _, no) = arms
                return "\n".join([f"if let Some({name}) = {subject} {{", *map(line, yes), otherwise(no)])
            lines = [f"match {subject} {{"]
            for which, name, body in arms:
                short = len(body) == 1 and body[0][0] in ("print", "assign", "call", "return", "match", "look", "if", "break", "continue")
                inner = "\n".join(map(line, body))
                lines.append((f"{which}({name}) => " if name else f"{which} => ") + (inner if short else f"{{\n{inner}\n}}"))
            return "\n".join([*lines, "}"])
        case "assign", place, value:
            return f"{'.'.join(place)} = {written(value)}"
        case "call", call:
            return written(call, whole=True)
        case "return", value:
            return f"return {written(value)}"
        case ("break" | "continue") as word,:
            return word
        case "if", condition, yes, no:
            return "\n".join([f"if {written(condition)} {{", *map(line, yes), otherwise(no)])
        case "pairs", name, value, mode, table, body:
            return "\n".join([f"for {name}, {value} in {mode}{text_of(table)} {{", *map(line, body), "}"])
        case "each", name, mode, array, body:
            return "\n".join([f"for {name} in {mode}{text_of(array)} {{", *map(line, body), "}"])
        case "for", counter, start, end, body:
            bounds = f"{written(start, whole=True)}..{written(end, whole=True)}"
            return "\n".join([f"for {counter} in {bounds} {{", *map(line, body), "}"])
        case "while", counter, times, first, test, body:
            tests = [f"{counter} < {times}", written(test)]
            tests = " and ".join(tests if first else tests[::-1])
            return "\n".join([f"let {counter} = 0", f"while {tests} {{", f"{counter} = {counter} + 1",
                              *map(line, body), "}"])


def program(functions, main):
    parts = [("move " if name in MOVE_ONLY else "") + f"struct {name} {{\n" + "".join(f"{field}: {ty}\n" for field, ty in fields) + "}"
             for name, fields in STRUCTS.items()]
    parts += [("move " if name in MOVE_ONLY else "") + f"enum {name} {{\n" + "".join(
        f"{case}({payload})\n" if payload else f"{case}\n" for case, payload in cases) + "}" for name, cases in ENUMS.items()]
    for name, f in functions.items():
        parameters = ", ".join(f"{p}: {mode}{ty}" for p, (ty, mode) in f["parameters"].items())
        body = "\n".join([*map(line, f["body"]), f"return {written(f['result'])}"])
        parts.append(f"fn {name}({parameters}) -> {f['returns']} {{\n{body}\n}}")
    return "\n".join([*parts, "fn main() {", *map(line, main), "}"]) + "\n"


def overlap(a, b):
    for one, other in zip(a, b):
        # Elements of one array overlap, whatever their indices and fields. Only the name
        # of a loop always means the same element.
        if isinstance(one, tuple) and isinstance(other, tuple) and (one != other or one[0] == "at"):
            return True
        if one != other:
            return False
    return True


class Broken(Exception):
    """The program breaks a rule."""


class Rules:
    """Follows a function in the order it runs, and stops at the first broken rule."""

    def __init__(self, functions):
        self.functions = functions

    def function(self, parameters, body, returns=None):
        self.returns = returns
        # For each variable its type and mode, and in `moved` where it was moved, if
        # any path to this point did that.
        self.types = {name: ty for name, (ty, _) in parameters.items()}
        self.modes = {name: mode for name, (_, mode) in parameters.items()}
        self.moved = {}
        # The elements that names of loops stand for, with the loops that lend them,
        # and the arrays of the loops around this point.
        self.stands_for = {}
        self.loops = []
        # For each loop around this point: the variables from before it, what was moved
        # when it began, and what was moved at any `break`.
        self.rounds = []
        self.testing = False
        self.reached = True
        self.block(body)

    def full(self, place):
        """The same place, starting from a variable."""
        name, *steps = place
        return (*self.stands_for[name][0], *steps) if name in self.stands_for else place

    def change(self, place):
        """Checks that something at this place may change now."""
        self.need(self.modes.get(place[0]) != "&")
        lent = self.stands_for.get(place[0], ((), ()))[1]
        self.need(not any(overlap(self.full(place), array) for at, array in enumerate(self.loops) if at not in lent))

    def type_of(self, place):
        name, *steps = place
        ty = self.types[name]
        for step in steps:
            ty = dict(STRUCTS[ty])[step] if isinstance(step, str) else element(ty)
        return ty

    def reach(self, place, reserved):
        """Checks the variable of a place and the indices on the way."""
        self.need(place[0] not in self.moved)
        for step in place[1:]:
            if not isinstance(step, str):
                self.value(step[1], reserved)
                self.need(place[0] not in self.moved)

    def need(self, holds):
        if not holds:
            raise Broken

    def value(self, e, reserved=()):
        """Checks an expression and returns its type. `reserved` are the places that
        enclosing calls have borrowed already."""
        match e:
            case "int", _:
                return "Int"
            case "float", _:
                return "Float"
            case "text", _:
                return "String"
            case "holes", parts:
                for part in parts:
                    if not isinstance(part, str):
                        self.need(printable(self.value(part, reserved)))
                return "String"
            case "wrap", _, ty, value:
                if value:
                    self.value(value, reserved)
                return ty
            case ("try" | "leap" | "leave"), *_:
                got = self.attempt(e, reserved)
                # `Nothing` can't be used, only a statement of its own can stand here.
                self.need(got is not None)
                return got
            case "fallback", left, right:
                ty = self.value(left, reserved)
                self.need(ty in OPTIONS)
                # Moves on either side can reach the next statement.
                other = self.value(right, reserved)
                self.need(other == payloads(ty)[0])
                return other
            case "plus", left, right:
                self.need(self.value(left, reserved) == "String")
                self.need(self.value(right, reserved) == "String")
                return "String"
            case "minus", value, _:
                return self.value(value, reserved)
            case "same", left, right, _:
                ty = self.value(left, reserved)
                self.need(ty == self.value(right, reserved))
                self.need(ty == "String" or plain_case(ty))
            case "place", place:
                self.need(place[0] not in self.moved)
                ty = self.type_of(place)
                self.need(ty not in MOVE_ONLY)
                return ty
            case "move", name:
                self.need(name not in self.moved and self.types[name] in MOVE_ONLY)
                self.need(not self.modes.get(name) and all(place[0] != name for place in reserved))
                self.change((name,))
                self.moved[name] = object()
                return self.types[name]
            case "map", ty:
                return ty
            case "list", ty, values:
                for value in values:
                    self.value(value, reserved)
                return ty
            case "last", array:
                self.reach(array, reserved)
                return "Int"
            case "index", array, index, path:
                self.need(array[0] not in self.moved)
                self.value(index, reserved)
                self.need(array[0] not in self.moved)
                ty = dict(inside(element(self.type_of(array))))[tuple(path)]
                self.need(ty not in MOVE_ONLY)
                return ty
            case "field", value, path:
                ty = dict(inside(self.value(value, reserved)))[tuple(path)]
                self.need(ty not in MOVE_ONLY)
                return ty
            case "struct", ty, fields:
                for _, value in fields:
                    self.value(value, reserved)
                return ty
            case "math", left, right, _:
                self.value(left, reserved)
                self.value(right, reserved)
                return "Int"
            case "less", value, _:
                self.value(value, reserved)
                return "Bool"
            case ("and" | "or"), left, right:
                # The right side may not run, and a move there counts all the same.
                self.value(left, reserved)
                self.value(right, reserved)
            case "call", name, arguments, _:
                mine, ty = [], None
                for parameter, mode, value in arguments:
                    if not mode:
                        self.value(value, (*reserved, *(place for place, _ in mine)))
                        continue
                    writes = mode == "&mut "
                    self.reach(value, (*reserved, *(place for place, _ in mine)))
                    full = self.full(value)
                    if writes:
                        self.change(value)
                        self.need(all(place[0] != full[0] for place in reserved))
                    self.need(not any((writes or also) and overlap(place, full) for place, also in mine))
                    mine.append((full, writes))
                    ty = self.type_of(value)
                match name:
                    case "replace":
                        return ty
                    case "Array#len" | "Map#len" | "String#len" | "String#byteAt":
                        return "Int"
                    case "Map#has":
                        return "Bool"
                    case "Map#keys":
                        return f"Array<{key_of(ty)}>"
                    case "Map#get" | "Map#getOr":
                        self.need(element(ty) not in MOVE_ONLY)
                        return element(ty) if name == "Map#getOr" else f"Option<{element(ty)}>"
                    case "Map#remove":
                        return f"Option<{element(ty)}>"
                    case "String#slice" | "String#join" | "String#fromInt":
                        return "String"
                    case "Array#push":
                        return None
                    case "Array#append":
                        first, second = (self.type_of(place) for _, _, place in arguments)
                        self.need(first == second and element(first) not in MOVE_ONLY)
                        return None
                    case "Array#remove":
                        return element(ty)
                    case "Array#copy":
                        self.need(element(ty) not in MOVE_ONLY)
                        return ty
                return self.functions[name]["returns"]

    def round(self, body, before, done):
        """The body of a loop. `done` is what was moved when it ends by itself."""
        self.rounds.append((set(self.types), before, broken := {}))
        if not self.block(body):
            # What had a value before the loop needs one again for the next round.
            self.need(all(name in before for name in self.moved))
        self.rounds.pop()
        self.moved = done | broken

    def block(self, statements):
        """Whether every path through it returns or leaves the round."""
        outside = set(self.types)
        ends, reached = False, self.reached
        for statement in statements:
            ends = self.statement(statement) or ends
            self.reached = reached and not ends
        self.reached = reached
        for name in set(self.types) - outside:
            del self.types[name]
            self.moved.pop(name, None)
        return ends

    def attempt(self, e, reserved):
        """What `try` gives, which is None for `Nothing`."""
        ty = self.value(e[1], reserved)
        self.need(ty in OPTIONS or ty in RESULTS)
        match e:
            case "try", _:
                self.need(failure(ty) == failure(self.returns))
            case "leap", _, word:
                self.need(not self.testing)
                self.jump(word)
            case "leave", _, name, result:
                # The success path keeps anything moved into the return value.
                before = dict(self.moved)
                if name:
                    self.need(ty in RESULTS and name not in self.types)
                    self.types[name] = failure(ty)
                self.need((result is None) == (self.returns is None))
                if result:
                    self.need(self.value(result, reserved) == self.returns)
                self.types.pop(name, None)
                self.moved = before
        return payloads(ty)[0]

    def jump(self, word):
        """Leaves this round with what is moved by now."""
        self.need(self.rounds)
        names, before, broken = self.rounds[-1]
        moved = {name: at for name, at in self.moved.items() if name in names}
        if word == "break":
            broken |= moved if self.reached else {}
        elif self.reached:
            self.need(all(name in before for name in moved))

    def statement(self, statement):
        match statement:
            case "print" | "printError", values:
                for value in values:
                    self.need(printable(self.value(value)))
            case "call", (("try" | "leap" | "leave"), *_) as attempt:
                self.need(self.attempt(attempt, ()) not in RESULTS)
            case "call", call:
                self.need(call[0] == "call" and self.value(call) not in RESULTS)
            case "sort", place, by, down:
                self.reach(place, ())
                self.change(place)
                ty = self.type_of(place)
                self.need(ty in MAPS and by in ("key", "value"))
                self.need(by == "key" or element(ty) in ("Int", "Float", "String"))
                if down:
                    self.need(self.value(down, (self.full(place),)) == "Bool")
            case ("match" | "look") as kind, subject, ty, arms:
                names = [which for which, _, _ in arms]
                if names and names[-1] == "else":
                    self.need(ty in ENUMS and 0 < len(names) - 1 < len(sides(ty)))
                else:
                    self.need(set(names) == set(sides(ty)))
                if kind == "match":
                    self.value(subject)
                else:
                    self.reach(subject, ())
                    full = self.full(subject)
                    lent = self.stands_for.get(subject[0], ((), ()))[1]
                    self.loops.append(full)
                before, after, ends = dict(self.moved), {}, []
                for which, name, body in arms:
                    self.moved = dict(before)
                    if name:
                        self.types[name] = payloads(ty)[sides(ty).index(which)]
                        if kind == "look":
                            self.modes[name], self.stands_for[name] = "&", ((*full, which), lent)
                    ends.append(self.block(body))
                    for known in self.types, self.moved, self.modes, self.stands_for:
                        known.pop(name, None)
                    # Only an arm that goes on decides what is left.
                    if not ends[-1]:
                        after |= self.moved
                if kind == "look":
                    self.loops.pop()
                self.moved = after
                return all(ends)
            case "let", name, value, _:
                self.types[name] = self.value(value)
            case "store", array, index, _, value:
                self.change((*array, ("at", index)))
                self.need(array[0] not in self.moved)
                self.value(index)
                self.value(value)
                self.need(array[0] not in self.moved)
            case "show", name, _:
                self.need(name not in self.moved)
            case "assign", place, value:
                self.change(place)
                self.need(len(place) == 1 or place[0] not in self.moved)
                self.value(value)
                if len(place) == 1:
                    self.moved.pop(place[0], None)
                self.need(place[0] not in self.moved)
            case "return", value:
                self.value(value)
                return True
            case ("break" | "continue") as word,:
                self.jump(word)
                return True
            case "if", condition, yes, no:
                self.value(condition)
                before = dict(self.moved)
                first = self.block(yes)
                after, self.moved = self.moved, before
                second = self.block(no)
                # Only a branch that goes on decides what is left.
                if second:
                    self.moved = {}
                if not first:
                    self.moved |= after
                return first and second
            case "while", _, _, _, test, body:
                before = dict(self.moved)
                self.testing = True
                self.value(test)
                self.testing = False
                self.round(body, before, dict(self.moved))
            case "each", name, mode, array, body:
                self.reach(array, ())
                ty = self.type_of(array)
                if mode == "&mut ":
                    self.need(ty not in MAPS)
                    self.change(array)
                before = dict(self.moved)
                lent = self.stands_for.get(array[0], ((), ()))[1]
                self.stands_for[name] = (*self.full(array), ("each", name)), (*lent, len(self.loops))
                self.types[name], self.modes[name] = key_of(ty) if ty in MAPS else element(ty), mode
                self.loops.append(self.full(array))
                self.round(body, before, before)
                self.loops.pop()
                del self.stands_for[name], self.types[name], self.modes[name]
            case "pairs", name, value, mode, table, body:
                self.reach(table, ())
                ty = self.type_of(table)
                self.need(ty in MAPS and mode == "&")
                before = dict(self.moved)
                lent = self.stands_for.get(table[0], ((), ()))[1]
                for one, kind in (name, key_of(ty)), (value, element(ty)):
                    self.stands_for[one] = (*self.full(table), ("each", one)), (*lent, len(self.loops))
                    self.types[one], self.modes[one] = kind, mode
                self.loops.append(self.full(table))
                self.round(body, before, before)
                self.loops.pop()
                for one in name, value:
                    del self.stands_for[one], self.types[one], self.modes[one]
            case "for", counter, start, end, body:
                self.value(start)
                self.value(end)
                before = dict(self.moved)
                self.types[counter] = "Int"
                self.round(body, before, before)
                del self.types[counter]
        return False


def breaks_a_rule(functions, main):
    rules = Rules(functions)
    try:
        for f in functions.values():
            rules.function(f["parameters"], [*f["body"], ("return", f["result"])], f["returns"])
        rules.function({}, main)
    except Broken:
        return True
    return False


class Panic(Exception):
    """The program stops with this message."""


class Left(Exception):
    """`break` or `continue`, on its way to the innermost loop."""


class Failed(Exception):
    """A failed `try` made the function return this value."""


class TooLong(Exception):
    """A string grew beyond what the model compares."""


def displayed(value):
    if isinstance(value, dict):
        (name,) = value
        return name
    return str(value).lower() if isinstance(value, bool) else str(value)


class Machine:
    """Runs a program. A variable is a container and a key, so a borrow is the same pair
    in another scope. A struct is a dictionary that is copied when read as a value, and
    handed over when moved. A map is one too, in its current iteration order."""

    def __init__(self, functions):
        self.functions, self.printed, self.errors = functions, [], []

    def find(self, scope, place):
        name, *steps = place
        # All indices come first, then the way through the array.
        steps = [step if isinstance(step, str) else (self.value(step[1], scope),) for step in steps]
        container, key = scope[name]
        for step in steps:
            container = container[key]
            key = step if isinstance(step, str) else self.at(container, *step)
        return container, key

    def at(self, array, index):
        if isinstance(array, dict):
            if index not in array:
                raise Panic("key not found")
            return index
        if not 0 <= index < len(array):
            raise Panic("index out of range")
        return index

    def slice(self, text, start, end):
        text = text.encode()
        if not 0 <= start <= end <= len(text):
            raise Panic("slice out of range")
        # A byte of the form 10xxxxxx continues a character.
        if any(at < len(text) and text[at] & 0xC0 == 0x80 for at in (start, end)):
            raise Panic("slice splits a character")
        return text[start:end].decode()

    def short(self, text):
        if len(text) > LONGEST:
            raise TooLong
        return text

    def copy(self, value):
        if isinstance(value, list):
            return [self.copy(inner) for inner in value]
        return {field: self.copy(inner) for field, inner in value.items()} if isinstance(value, dict) else value

    def value(self, e, scope):
        match e:
            case ("int" | "float" | "text"), literal:
                return literal
            case "holes", parts:
                text = []
                for part in parts:
                    value = part if isinstance(part, str) else self.value(part, scope)
                    text.append(displayed(value))
                return self.short("".join(text))
            case "wrap", which, _, value:
                return {which: value and self.value(value, scope)}
            case "try", value:
                (which, payload), = self.value(value, scope).items()
                if which in ("Err", "None"):
                    raise Failed({which: payload})
                return payload
            case "leap", value, word:
                (which, payload), = self.value(value, scope).items()
                if which in ("Err", "None"):
                    raise Left(word)
                return payload
            case "leave", value, name, result:
                (which, payload), = self.value(value, scope).items()
                if which in ("Err", "None"):
                    inner = scope | {name: ([payload], 0)} if name else scope
                    raise Failed(result and self.value(result, inner))
                return payload
            case "fallback", left, right:
                (which, payload), = self.value(left, scope).items()
                return payload if which == "Some" else self.value(right, scope)
            case "plus", left, right:
                return self.short(self.value(left, scope) + self.value(right, scope))
            case "minus", value, n:
                return self.value(value, scope) - n
            case "same", left, right, operator:
                return (self.value(left, scope) == self.value(right, scope)) == (operator == "==")
            case "place", place:
                container, key = self.find(scope, place)
                return self.copy(container[key])
            case "field", value, path:
                found = self.value(value, scope)
                for field in path:
                    found = found[field]
                return found
            case "struct", _, fields:
                return {field: self.value(value, scope) for field, value in fields}
            case "math", left, right, operator:
                left, right = self.value(left, scope), self.value(right, scope)
                return (left + right if operator == "+" else left * right) % 97
            case "move", name:
                container, key = scope[name]
                value, container[key] = container[key], None
                return value
            case "map", _:
                return {}
            case "list", _, values:
                return [self.value(value, scope) for value in values]
            case "last", place:
                container, key = self.find(scope, place)
                return len(container[key]) - 1
            case "index", place, index, path:
                index = self.value(index, scope)
                container, key = self.find(scope, place)
                found = container[key][self.at(container[key], index)]
                for field in path:
                    found = found[field]
                return self.copy(found)
            case "less", value, limit:
                return self.value(value, scope) < limit
            case "and", left, right:
                return self.value(left, scope) and self.value(right, scope)
            case "or", left, right:
                return self.value(left, scope) or self.value(right, scope)
            case "call", name, arguments, _:
                inner = {parameter: self.find(scope, value) if mode else ([self.value(value, scope)], 0)
                         for parameter, mode, value in arguments}
                if name.startswith("String#"):
                    given = {parameter: container[key] for parameter, (container, key) in inner.items()}
                    match name:
                        case "String#len":
                            return len(given["text"].encode())
                        case "String#byteAt":
                            text = given["text"].encode()
                            return text[self.at(text, given["index"])]
                        case "String#slice":
                            return self.slice(**given)
                        case "String#join":
                            return self.short(given["separator"].join(given["parts"]))
                        case "String#fromInt":
                            return str(given["value"])
                if name.startswith("Array#"):
                    container, key = inner["array"]
                    array = container[key]
                    match name:
                        case "Array#len":
                            return len(array)
                        case "Array#copy":
                            return self.copy(array)
                        case "Array#push":
                            return array.append(inner["value"][0][0])
                        case "Array#append":
                            other, at = inner["more"]
                            return array.extend(self.copy(other[at]))
                        case "Array#remove":
                            return array.pop(self.at(array, inner["index"][0][0]))
                if name.startswith("Map#"):
                    container, key = inner["map"]
                    map, at = container[key], "key" in inner and inner["key"][0][0]
                    match name:
                        case "Map#len":
                            return len(map)
                        case "Map#has":
                            return at in map
                        case "Map#keys":
                            return list(map)
                        case "Map#getOr":
                            return self.copy(map[at]) if at in map else inner["fallback"][0][0]
                        case "Map#get":
                            return {"Some": self.copy(map[at])} if at in map else {"None": None}
                        case "Map#remove":
                            return {"Some": map.pop(at)} if at in map else {"None": None}
                if name == "replace":
                    container, key = inner["slot"]
                    old, container[key] = container[key], inner["next"][0][0]
                    return old
                try:
                    returned = self.run(self.functions[name]["body"], inner)
                    return returned[0] if returned else self.value(self.functions[name]["result"], inner)
                except Failed as failed:
                    return failed.args[0]

    def show(self, value, ty):
        numbers, rest = [], []
        for path, found in inside(ty):
            part = value
            for field in path:
                part = part[field]
            if found in ("Int", "String", "Float"):
                numbers.append(str(part))
            elif found.startswith("Array<"):
                rest.append((None, len(part)))
                rest += [(element(found), item) for item in part]
            elif found in MAPS:
                rest.append((None, len(part)))
                for key, held in part.items():
                    rest += [(None, key), (element(found), held)]
            elif found in SUMS:
                (which, payload), = part.items()
                rest.append((None, which))
                if inner := payloads(found)[sides(found).index(which)]:
                    rest.append((inner, payload))
        self.printed += [" ".join(numbers)] * bool(numbers)
        for ty, part in rest:
            if ty:
                self.show(part, ty)
            else:
                self.printed.append(str(part))

    def round(self, body, scope):
        """Whether the loop goes on after this round, and what the function returned."""
        try:
            returned = self.run(body, scope)
        except Left as left:
            return left.args[0] == "continue", None
        return not returned, returned

    def run(self, statements, scope):
        """The returned value in a list, or None when it reaches the end."""
        for statement in statements:
            returned = None
            match statement:
                case ("print" | "printError") as output, values:
                    stream = self.printed if output == "print" else self.errors
                    stream.append(" ".join(displayed(self.value(value, scope)) for value in values))
                case "let", name, value, _:
                    scope[name] = [self.value(value, scope)], 0
                case "store", place, index, path, value:
                    index = self.value(index, scope)
                    new = self.value(value, scope)
                    container, key = self.find(scope, place)
                    container, key = container[key], index
                    # Only an assignment to a whole entry of a map adds a key.
                    if path or isinstance(container, list):
                        self.at(container, key)
                    for field in path:
                        container, key = container[key], field
                    container[key] = new
                case "show", name, ty:
                    container, key = scope[name]
                    self.show(container[key], ty)
                case "sort", place, by, down:
                    container, key = self.find(scope, place)
                    reverse = self.value(down, scope) if down else False
                    select = itemgetter(0 if by == "key" else 1)
                    container[key] = dict(sorted(container[key].items(), key=select, reverse=reverse))
                case "match", subject, _, arms:
                    (which, payload), = self.value(subject, scope).items()
                    name, body = next(arm[1:] for arm in arms if arm[0] in (which, "else"))
                    returned = self.run(body, scope | {name: ([payload], 0)})
                case "look", place, _, arms:
                    container, key = self.find(scope, place)
                    which, = container[key]
                    name, body = next(arm[1:] for arm in arms if arm[0] in (which, "else"))
                    # The name stands for the payload where it is.
                    returned = self.run(body, scope | {name: (container[key], which)})
                case "assign", place, value:
                    new = self.value(value, scope)
                    container, key = self.find(scope, place)
                    container[key] = new
                case "call", call:
                    self.value(call, scope)
                case "return", value:
                    returned = [self.value(value, scope)]
                case ("break" | "continue") as word,:
                    raise Left(word)
                case "if", condition, yes, no:
                    returned = self.run(yes if self.value(condition, scope) else no, scope)
                case "while", _, times, first, test, body:
                    count, goes_on = 0, True
                    while goes_on:
                        if first and count >= times or not self.value(test, scope) or count >= times:
                            break
                        count += 1
                        goes_on, returned = self.round(body, scope)
                case "each", name, _, array, body:
                    container, key = self.find(scope, array)
                    array = container[key]
                    # Nothing can change a map while a loop runs over it.
                    rounds = [([key], 0) for key in array] if isinstance(array, dict) else [
                        (array, index) for index in range(len(array))]
                    for this in rounds:
                        goes_on, returned = self.round(body, scope | {name: this})
                        if not goes_on:
                            break
                case "pairs", name, value, _, table, body:
                    container, key = self.find(scope, table)
                    table = container[key]
                    for at in table:
                        # The second name stands for the entry where it is.
                        goes_on, returned = self.round(body, scope | {name: ([at], 0), value: (table, at)})
                        if not goes_on:
                            break
                case "for", counter, start, end, body:
                    for number in range(self.value(start, scope), self.value(end, scope)):
                        goes_on, returned = self.round(body, scope | {counter: ([number], 0)})
                        if not goes_on:
                            break
            if returned:
                return returned


def attack(random, sugu, failure):
    while True:
        writer = Writer(random)
        for _ in range(random.randint(1, 4)):
            writer.function()
        for _ in range(random.choice([0, 0, 2, 3])):
            writer.slim()
        for _ in range(random.choice([0, 0, 2, 3])):
            writer.handing()
        for _ in range(random.choice([0, 2, 3, 4])):
            writer.chain()
        if random.random() < 0.3:
            writer.tally()
        main = writer.main()
        text = program(writer.functions, main)
        (sugu.folder / "a.sg").write_text(text)

        refuse = breaks_a_rule(writer.functions, main)
        ran = sugu("--interpret", "a.sg")
        if refuse:
            if ran is None or ran.returncode != 1:
                raise failure(f"the model says refuse: {ran}\n{text}")
            yield {"refused": 1}
            continue
        machine, end = Machine(writer.functions), b""
        try:
            machine.run(main, {})
        except Failed as early:
            # `else return` in main ends the program normally.
            assert early.args == (None,)
        except Panic as panic:
            end = f"panic: {panic}\n".encode()
        except TooLong:
            continue
        expected = "".join(f"{printed}\n" for printed in machine.printed).encode()
        stderr = "".join(f"{printed}\n" for printed in machine.errors).encode()

        def differs(status, output, errors):
            """Where a panic happened isn't part of the model."""
            same_errors = errors.startswith(stderr + end) if end else errors == stderr
            return status != (101 if end else 0) or output != expected or not same_errors

        if ran is None or differs(ran.returncode, ran.stdout, ran.stderr):
            raise failure(f"the model prints:\n{(expected + stderr + end).decode()}\nSugu: {ran}\n{text}")
        counts = {"accepted": 1, "panicked": int(bool(end))}
        if random.random() < 0.15:
            counts["built"] = 1
            built = sugu("build", "--no-cache", "a.sg", "-o", "program", seconds=60)
            native = built and built.returncode == 0 and sugu.finished()
            if not native or differs(native.returncode, native.stdout, native.stderr):
                raise failure(f"the model prints:\n{(expected + stderr + end).decode()}\nbuilt: {built}\nnative: {native}\n{text}")
            if oversized := sugu.oversized("a.sg"):
                raise failure(f"more stack than callers assume: {oversized}\n{text}")
        yield counts
