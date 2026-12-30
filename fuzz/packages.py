"""Random edits to a package. A check that remembers earlier ones must say what a fresh
one says, and a program built from the cache must print what the interpreter prints."""

FILES = ["main", "a", "b", "deep/c", "d"]
VALUES = {"Int": "1", "String": '"s"', "Bool": "true"}
# Each works with arrays or text in its own way. Some only free, some only grow and some
# do neither, so a module with just one of them needs just the right helpers. `label` is
# the only one that makes text, and only after some edits. The whole program then has to
# count its copies, also in files that nobody touched.
SHARED = {
    "list": "() -> Array<Int> { return [NUMBER, 2] }",
    "rows": "() -> Array<Array<Int>> { return [[1], [2, NUMBER]] }",
    "refill": "(dst: &mut Array<Int>, rows: &mut Array<Array<Int>>) { dst = Array#remove(&mut rows, 0) }",
    "grow": "(dst: &mut Array<Int>) { Array#push(&mut dst, NUMBER) }",
    "count": "(xs: &Array<Int>) -> Int { return Array#len(&xs) + xs[0] }",
    "own": "(xs: Array<Int>) -> Int { return xs[0] }",
    "pop": "(xs: &mut Array<Int>) -> Int { return Array#remove(&mut xs, 0) }",
    "swap": "(a: &mut Array<Int>, b: Array<Int>) -> Array<Int> { return replace(&mut a, move b) }",
    "label": '() -> String { return "n"TEXT }',
    "echo": "(s: String) -> String { return s }",
    "append": "(xs: &mut Array<String>, s: String) { Array#push(&mut xs, s) }",
}
SHARED_CALLS = {
    "list": "let xs = Q#list()\nprint(xs[0], Array#len(&xs))",
    "rows": "let rows = Q#rows()\nprint(rows[1][1])",
    "refill": "let xs = [5]\nlet rows = [[6, 7], [8]]\nQ#refill(&mut xs, &mut rows)\nprint(xs[1], Array#len(&rows))",
    "grow": "let xs: Array<Int> = []\nQ#grow(&mut xs)\nprint(xs[0])",
    "count": "let xs = [5, 6]\nprint(Q#count(&xs))",
    "own": "let xs = [5, 6]\nprint(Q#own(move xs))",
    "pop": "let xs = [5, 6]\nprint(Q#pop(&mut xs), Array#len(&xs))",
    "swap": "let xs = [5]\nlet old = Q#swap(&mut xs, [6, 7])\nprint(old[0], xs[1])",
    "label": "let s = Q#label()\nlet xs = [s, s]\ns = xs[1]\nprint(s, s == xs[0])",
    "echo": 'let s = Q#echo("e")\nprint(s, Q#echo(s))',
    "append": 'let xs = ["a"]\nQ#append(&mut xs, xs[0])\nprint(xs[1])',
}


def module(file):
    return file.replace("/", "::")


class Module:
    """What one file offers and uses. Its text is right as long as the others keep
    offering what they did when `use` last looked."""

    def __init__(self, random, file):
        self.random, self.file = random, file
        self.imports, self.calls, self.parameter = {}, [], None
        self.returned = self.held = self.kept = None
        self.holds_deep = self.held_first = False
        self.offer()

    def offer(self):
        random = self.random
        names = random.sample("rgba", random.randint(1, 3))
        self.fields = [(name, random.choice(list(VALUES))) for name in names]
        self.argument = random.choice([None, "n", "m"])
        self.takes, self.gives = random.choice(["Int", "Bool"]), random.choice(["Int", "Bool"])
        self.public = random.random() < 0.95
        self.docs = random.randrange(4)
        self.held_first = random.random() < 0.5
        self.shared = set(random.sample(list(SHARED), random.choice([0, 0, 1, 1, 2, 4])))
        if random.random() < 0.4:
            self.shared.add("label")
        self.shared = sorted(self.shared)
        self.kept_in_array = random.random() < 0.3

    def value(self, prefix=""):
        return f"{prefix}P(" + ", ".join(f"{name}: {VALUES[ty]}" for name, ty in self.fields) + ")"

    def use(self, modules):
        """Imports some of the others, with calls that fit what they offer now."""
        random = self.random
        self.imports, self.calls = {}, []
        for file, other in modules.items():
            if other is self or random.random() < 0.4:
                continue
            name = module(file).split("::")[-1]
            self.imports[file] = q = name if random.random() < 0.7 else f"x{name}"
            argument = random.choice(["", f"{other.argument}: "]) + VALUES[other.takes] if other.argument else ""
            field, ty = random.choice(other.fields)
            choices = [
                f"{q}#f({argument})",
                f"let v: {other.gives} = {q}#f({argument})\nprint(v)",
                f"let h = {q}#hold()\n{q}#touch(&mut h)\nprint(h.n)",
            ]
            choices += [SHARED_CALLS[name].replace("Q", q) for name in other.shared]
            if other.public and other.kept_in_array:
                choices.append(f"let ps = {q}#several()\nprint(ps[0].{field}, Array#len(&ps))")
            if other.public:
                choices += [
                    f"print({q}#make().{field})",
                    f"let v = {other.value(q + '::')}\nv.{field} = {VALUES[ty]}\nprint(v.{field})",
                    f"let v: {q}::P = {q}#make()",
                ]
            if other.returned in modules and other.returned in other.imports:
                far = random.choice(modules[other.returned].fields)[0]
                choices += [f"print({q}#pass().{far})", f"let v = {q}#pass()\nprint({q}#take(&v))"]
            self.calls += random.sample(choices, random.randint(0, 3))
            if "label" in other.shared and random.random() < 0.5:
                self.calls.append(SHARED_CALLS["label"].replace("Q", q))
        public = [file for file in self.imports if modules[file].public]
        pick = lambda chance: random.choice(public) if public and random.random() < chance else None
        self.returned, self.held, self.parameter, self.kept = pick(0.6), pick(0.6), pick(0.5), pick(0.3)
        self.holds_deep = random.random() < 0.4

    def text(self, number):
        """`number` stands inside a function, where a change concerns nobody else."""
        export = "export " if self.public else ""
        parts = []
        for file, name in self.imports.items():
            alias = "" if name == module(file).split("::")[-1] else f" as {name}"
            parts.append(f"import {module(file)}{alias}")
        fields = "".join(f"{name}: {ty}\n" for name, ty in self.fields)
        parts += [
            f"/// {self.docs}\n{export}struct P {{\n{fields}}}",
            f"{export}fn make() -> P {{ return {self.value()} }}",
            f"export fn f({f'{self.argument}: {self.takes}' if self.argument else ''}) -> {self.gives} "
            f"{{ return {VALUES[self.gives]} }}",
        ]
        # A struct that holds one of this file and one of another, which may hold more.
        inner, value = ["n: Int"], [f"n: {number}"]
        if self.held in self.imports:
            q = self.imports[self.held]
            ty, make = ("H", "hold") if self.holds_deep else ("P", "make")
            inner = [f"one: {q}::{ty}", *inner] if self.held_first else [*inner, f"one: {q}::{ty}"]
            value.append(f"one: {q}#{make}()")
        if self.public:
            inner, value = [*inner, "own: P"], [*value, "own: make()"]
        lines = "\n".join(inner)
        parts += [
            f"export struct H {{\n{lines}\n}}",
            f"export fn hold() -> H {{ return H({', '.join(value)}) }}",
            "export fn touch(h: &mut H) { h.n = h.n + 1 }",
        ]
        text = f" + String#fromInt({number})" if number % 3 == 0 else ""
        parts += [f"export fn {name}{SHARED[name].replace('NUMBER', str(number)).replace('TEXT', text)}"
                  for name in self.shared]
        if self.public and self.kept_in_array:
            parts.append("export fn several() -> Array<P> { return [make(), make()] }")
        if self.returned in self.imports:
            q = self.imports[self.returned]
            parts += [f"export fn pass() -> {q}::P {{ return {q}#make() }}",
                      f"export fn take(p: &{q}::P) -> Int {{ return {number} }}"]
        if self.kept in self.imports:
            # Only a declaration. No function here mentions the type.
            parts.append(f"struct Kept {{\none: {self.imports[self.kept]}::P\n}}")
        if self.parameter in self.imports:
            parts.append(f"fn unused(p: {self.imports[self.parameter]}::P) {{ }}")
        parts += [f"fn use{n}() {{\n{call}\n}}" for n, call in enumerate(self.calls)]
        name = "main" if self.file == "main" else "show"
        uses = "".join(f"use{n}()\n" for n in range(len(self.calls)))
        parts.append(f"fn {name}() {{\n{uses}print({number})\n}}")
        return "\n".join(parts) + "\n"


def attack(random, sugu, failure):
    root = sugu.folder / "package"
    (root / "deep").mkdir(parents=True)
    path = lambda file: root / f"{file}.sg"
    modules = {file: Module(random, file) for file in FILES}
    for step, file in enumerate(FILES):
        modules[file].use(modules)
        path(file).write_text(modules[file].text(step))
    # Files that may be wrong after the last change, and are looked at again.
    stale = []
    step = 0
    while True:
        step += 1
        file, chance = random.choice(FILES), random.random()
        if stale and chance < 0.6:
            file = stale.pop()
            modules[file].use(modules)
        elif chance < 0.75:
            pass
        elif chance < 0.88:
            modules[file].offer()
            stale = [other for other in FILES if file in modules[other].imports]
        text = modules[file].text(step)
        if 0.88 <= chance < 0.94:
            at = random.randrange(len(text))
            text = text[:at] + random.choice(["", "(", "}"]) + text[at + 1:]
            stale.append(file)
        if chance >= 0.94 and file != "main":
            path(file).unlink(missing_ok=True)
            stale.append(file)
        else:
            path(file).write_text(text)

        shown = lambda: "\n".join(f"== {p.relative_to(root)}\n{p.read_text()}" for p in sorted(root.rglob("*.sg")))
        remembered, fresh = sugu("check", "--json", "package"), sugu("check", "--json", "--no-cache", "package")
        if remembered is None or fresh is None or fresh.returncode not in (0, 1):
            raise failure(f"step {step}: `check` fails: {remembered} {fresh}\n{shown()}")
        if (remembered.returncode, remembered.stdout) != (fresh.returncode, fresh.stdout):
            raise failure(f"step {step}: remembered: {remembered.stdout.decode()}\nfresh: {fresh.stdout.decode()}\n{shown()}")
        counts = {"edits": 1}
        if fresh.returncode == 0:
            counts["correct"] = 1
            direct = sugu("direct", "package")
            interpreted = sugu("--interpret", "package")
            # Another system has no generator, and says so.
            missing = direct and b"has no direct generator" in direct.stderr
            ends = lambda ran: ran and (ran.returncode, ran.stdout, ran.stderr)
            if not missing and ends(interpreted) != ends(direct):
                raise failure(f"step {step}: interpreted: {interpreted}\ndirect: {direct}\n{shown()}")
            if random.random() < 0.15:
                counts["built"] = 1
                native = sugu.native("package")
                if interpreted is None or interpreted.returncode or interpreted.stdout != native:
                    raise failure(f"step {step}: interpreted: {interpreted}\nnative: {native!r}\n{shown()}")
        yield counts
