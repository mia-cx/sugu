"""Random programs with structs and borrows, against a model of docs/alpha.md.

The model was written from that document alone. It decides which programs break a rule
and what the others print. Nothing here may be copied from the compiler, or both could
share a mistake.

An expression is a tuple that starts with its kind:

    ("int", n)                       a number
    ("place", (name, *fields))       a variable or a field inside it
    ("field", expression, fields)    a field of a returned struct
    ("struct", type, [(field, expression)])
    ("math", left, right, operator)
    ("call", function, [(parameter, mode, expression or place)], named)

A mode is "", "&" or "&mut ".
"""

STRUCTS = {
    "Point": [("x", "Int"), ("y", "Int")],
    "Line": [("a", "Point"), ("n", "Int"), ("b", "Point")],
    "Plan": [("line", "Line"), ("n", "Int"), ("spot", "Point")],
}
TYPES = ["Int", "Int", *STRUCTS]


def inside(ty):
    """Every path from a value of this type, with the type found there."""
    yield (), ty
    for field, inner in STRUCTS.get(ty, ()):
        for path, found in inside(inner):
            yield (field, *path), found


class Writer:
    """Makes programs whose types are right. Borrows may break the rules."""

    def __init__(self, random):
        self.random = random
        self.functions = {}

    def place(self, scope, ty, allowed=lambda mode: True):
        places = [(name, *path) for name, (has, mode) in scope.items() if allowed(mode)
                  for path, found in inside(has) if found == ty]
        return self.random.choice(places) if places else None

    def expression(self, scope, ty, depth):
        random, chance = self.random, self.random.random()
        fitting = [name for name, function in self.functions.items() if function["returns"] == ty]
        if depth > 0 and fitting and chance < 0.38:
            if call := self.call(scope, random.choice(fitting), depth):
                return call
        others = [name for name, function in self.functions.items() if function["returns"] != "Int"]
        if depth > 0 and ty == "Int" and others and chance < 0.45:
            name = random.choice(others)
            if call := self.call(scope, name, depth):
                paths = [path for path, found in inside(self.functions[name]["returns"]) if found == "Int"]
                return "field", call, random.choice(paths)
        place = self.place(scope, ty)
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
        arguments = []
        for parameter, (ty, mode) in self.functions[name]["parameters"].items():
            value = self.place(scope, ty) if mode else self.expression(scope, ty, depth - 1)
            if value is None:
                return None
            arguments.append((parameter, mode, value))
        named = self.random.random() < 0.4
        if named:
            self.random.shuffle(arguments)
        return "call", name, arguments, named

    def statement(self, scope):
        random, chance = self.random, self.random.random()
        if 0.3 <= chance < 0.45:
            ty = random.choice(TYPES)
            value = self.expression(scope, ty, 2)
            name = f"v{len(scope)}_{random.randrange(10**6)}"
            scope[name] = ty, ""
            return "let", name, value
        if 0.45 <= chance < 0.8:
            ty = random.choice(TYPES)
            # Now and then, one that can only be read.
            if place := self.place(scope, ty, lambda mode: mode != "&" or random.random() < 0.03):
                return "assign", place, self.expression(scope, ty, 2)
        if chance >= 0.8 and self.functions:
            if call := self.call(scope, random.choice(list(self.functions)), 2):
                return "call", call
        return "print", [self.expression(scope, "Int", 2) for _ in range(random.randint(1, 3))]

    def function(self):
        random = self.random
        parameters = {f"p{n}": (random.choice(TYPES), random.choice(["", "&", "&mut ", "&mut "]))
                      for n in range(random.randint(1, 3))}
        scope, returns = dict(parameters), random.choice(TYPES)
        body = [self.statement(scope) for _ in range(random.randint(1, 3))]
        result = self.expression(scope, returns, 1)
        self.functions[f"f{len(self.functions)}"] = {
            "parameters": parameters, "returns": returns, "body": body, "result": result}

    def main(self):
        def filled(ty):
            if ty == "Int":
                return "int", self.random.randrange(50)
            return "struct", ty, [(field, filled(inner)) for field, inner in STRUCTS[ty]]

        scope = {name: (ty, "") for name, ty in zip("ipls", ["Int", *STRUCTS])}
        body = [("let", name, filled(ty)) for name, (ty, _) in scope.items()]
        start = list(scope.items())
        body += [self.statement(scope) for _ in range(self.random.randint(2, 6))]
        ends = [("place", (name, *path)) for name, (ty, _) in start for path, found in inside(ty) if found == "Int"]
        return [*body, ("print", ends)]


def written(e):
    match e:
        case "int", n:
            return str(n)
        case "place", place:
            return ".".join(place)
        case "field", value, path:
            return ".".join([written(value), *path])
        case "struct", ty, fields:
            return f"{ty}(" + ", ".join(f"{field}: {written(value)}" for field, value in fields) + ")"
        case "math", left, right, operator:
            return f"(({written(left)} {operator} {written(right)}) % 97)"
        case "call", name, arguments, named:
            return f"{name}(" + ", ".join(
                (f"{parameter}: " if named else "") + mode + (".".join(value) if mode else written(value))
                for parameter, mode, value in arguments) + ")"


def line(statement):
    match statement:
        case "print", values:
            return f"print({', '.join(map(written, values))})"
        case "let", name, value:
            return f"let {name} = {written(value)}"
        case "assign", place, value:
            return f"{'.'.join(place)} = {written(value)}"
        case "call", call:
            return written(call)


def program(functions, main):
    parts = [f"struct {name} {{\n" + "".join(f"{field}: {ty}\n" for field, ty in fields) + "}"
             for name, fields in STRUCTS.items()]
    for name, f in functions.items():
        parameters = ", ".join(f"{p}: {mode}{ty}" for p, (ty, mode) in f["parameters"].items())
        body = "\n".join([*map(line, f["body"]), f"return {written(f['result'])}"])
        parts.append(f"fn {name}({parameters}) -> {f['returns']} {{\n{body}\n}}")
    return "\n".join([*parts, "fn main() {", *map(line, main), "}"]) + "\n"


def overlap(a, b):
    shorter = min(len(a), len(b))
    return a[:shorter] == b[:shorter]


def wrong(e, modes, reserved=()):
    """Whether an expression breaks a rule about borrows. `reserved` are the places that
    enclosing calls have borrowed already, and `modes` tells how parameters came in."""
    match e:
        case ("int" | "place", _):
            return False
        case "field", value, _:
            return wrong(value, modes, reserved)
        case "struct", _, fields:
            return any(wrong(value, modes, reserved) for _, value in fields)
        case "math", left, right, _:
            return wrong(left, modes, reserved) or wrong(right, modes, reserved)
        case "call", _, arguments, _:
            mine = []
            for _, mode, value in arguments:
                if not mode:
                    if wrong(value, modes, (*reserved, *(place for place, _ in mine))):
                        return True
                    continue
                writes = mode == "&mut "
                if writes and (modes.get(value[0]) == "&" or any(place[0] == value[0] for place in reserved)):
                    return True
                if any((writes or also) and overlap(place, value) for place, also in mine):
                    return True
                mine.append((value, writes))
            return False


def breaks_a_rule(statements, modes):
    for statement in statements:
        match statement:
            case "print", values:
                found = any(wrong(value, modes) for value in values)
            case "let", _, value:
                found = wrong(value, modes)
            case "assign", place, value:
                found = modes.get(place[0]) == "&" or wrong(value, modes)
            case "call", call:
                found = wrong(call, modes)
        if found:
            return True
    return False


class Machine:
    """Runs a program. A variable is a container and a key, so a borrow is the same pair
    in another scope. A struct is a dictionary that is copied when read as a value."""

    def __init__(self, functions):
        self.functions, self.printed = functions, []

    def find(self, scope, place):
        name, *path = place
        container, key = scope[name]
        for field in path:
            container, key = container[key], field
        return container, key

    def copy(self, value):
        return {field: self.copy(inner) for field, inner in value.items()} if isinstance(value, dict) else value

    def value(self, e, scope):
        match e:
            case "int", n:
                return n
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
            case "call", name, arguments, _:
                inner = {parameter: self.find(scope, value) if mode else ([self.value(value, scope)], 0)
                         for parameter, mode, value in arguments}
                self.run(self.functions[name]["body"], inner)
                return self.value(self.functions[name]["result"], inner)

    def run(self, statements, scope):
        for statement in statements:
            match statement:
                case "print", values:
                    self.printed.append(" ".join(str(self.value(value, scope)) for value in values))
                case "let", name, value:
                    scope[name] = [self.value(value, scope)], 0
                case "assign", place, value:
                    new = self.value(value, scope)
                    container, key = self.find(scope, place)
                    container[key] = new
                case "call", call:
                    self.value(call, scope)


def attack(random, sugu, failure):
    while True:
        writer = Writer(random)
        for _ in range(random.randint(1, 4)):
            writer.function()
        main = writer.main()
        text = program(writer.functions, main)
        (sugu.folder / "a.sg").write_text(text)

        refuse = breaks_a_rule(main, {}) or any(
            breaks_a_rule([*f["body"], ("print", [f["result"]])], {p: mode for p, (_, mode) in f["parameters"].items()})
            for f in writer.functions.values())
        ran = sugu("run", "a.sg")
        if ran is None or ran.returncode != refuse:
            raise failure(f"the model says {'refuse' if refuse else 'accept'}: {ran}\n{text}")
        if refuse:
            yield {"refused": 1}
            continue
        machine = Machine(writer.functions)
        machine.run(main, {})
        expected = "".join(f"{printed}\n" for printed in machine.printed).encode()
        if ran.stdout != expected:
            raise failure(f"the model prints:\n{expected.decode()}\nSugu prints:\n{ran.stdout.decode()}\n{text}")
        counts = {"accepted": 1}
        if random.random() < 0.15:
            counts["built"] = 1
            native = sugu.native("a.sg", "--no-cache")
            if native != expected:
                raise failure(f"the model prints:\n{expected.decode()}\nnative:\n{native!r}\n{text}")
        yield counts
