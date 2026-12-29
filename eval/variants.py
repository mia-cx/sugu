"""Syntax variations of Sugu, tried one at a time.

A variation either rewrites what the agent reads (`show`) and turns what it writes back
into the syntax the checker knows (`read`), keeping line numbers, or it changes the project
once (`prepare`) and passes the checker a flag.
"""

import re

TOKEN = re.compile(r'//[^\n]*|"(?:\\.|[^"\\\n])*"|[A-Za-z_]\w*|\d+|->|::|==|!=|<=|>=|\s+|.', re.S)


def tokens(text):
    return TOKEN.findall(text)


def code_only(text, change):
    """Applies `change` to the text between strings and comments."""
    parts = re.split(r'(//[^\n]*|"(?:\\.|[^"\\\n])*")', text)
    return "".join(p if i % 2 else change(p) for i, p in enumerate(parts))


def find(text, pattern):
    """1-based lines where a pattern occurs outside strings and comments."""
    blank = code_only(text, lambda p: p)
    blank = re.sub(r'//[^\n]*|"(?:\\.|[^"\\\n])*"', '""', blank)
    return [blank[: m.start()].count("\n") + 1 for m in re.finditer(pattern, blank)]


class Variant:
    """The current design."""

    flags = ()
    reference_edits = ()
    bare = False

    def show(self, text):
        """Current syntax to this variation's, for sources, interfaces, prose and messages."""
        return text

    def prepare(self, files):
        """The whole project, for a variation that the checker itself can judge."""
        return files

    def read(self, text):
        """What the agent wrote to current syntax, and [(line, message)] for what it may not write."""
        return text, []

    def reference(self, text):
        for old, new in self.reference_edits:
            assert old in text, old
            text = text.replace(old, new)
        return self.show(text)


class Pub(Variant):
    """`pub` for `export`."""

    def show(self, text):
        return re.sub(r"\bexport\b", "pub", text).replace("exported", "public")

    def read(self, text):
        errors = [(line, "expected `fn`, found `export`") for line in find(text, r"\bexport\b")]
        return code_only(text, lambda p: re.sub(r"\bpub\b", "export", p)), errors


class PrivateFields(Variant):
    """`private` on each hidden field for `opaque` on the struct."""

    reference_edits = [(
        "`export opaque struct` hides its fields: only its own module can build it or use them. "
        "The order is `export opaque move struct`.",
        "`private` before a field, as in `private size: Size`, hides it: only its own module can use it, or build "
        "the struct. Mark every field of a struct or none. The order is `export move struct`.",
    )]

    def show(self, text):
        def fields(m):
            body = re.sub(r"(?m)^(\s+)(\w+: )", r"\1private \2", m[3])
            return f"{m[1]}{m[2]}{{{body}}}"
        text = re.sub(r"(export )opaque ((?:move )?struct \w+ )\{(.*?)\}", fields, text, flags=re.S)
        return re.sub(r"(?m)^opaque ((?:move )?struct \w+)$", r"\1 {\n    // private fields\n}", text)

    def read(self, text):
        errors = [(line, "expected `struct`, found `opaque`") for line in find(text, r"\bopaque\b")]

        def struct(m):
            head, body = m[1], re.sub(r"//[^\n]*", "", m[2])
            hidden = re.findall(r"(private\s+)?\b\w+\s*:(?!:)", body)
            if not any(hidden):
                return m[0]
            if not all(hidden):
                line = text[: m.start()].count("\n") + 1
                errors.append((line, "mark every field of a struct `private`, or none"))
            head = re.sub(r"((?:move )?struct)", r"opaque \1", head, count=1)
            return head + "{" + m[2].replace("private ", "") + "}"
        return re.sub(r"((?:export )?(?:move )?struct \w+\s*)\{(.*?)\}", struct, text, flags=re.S), errors


class ShortNeeds(Variant):
    """`needs FileRead, Log` for `needs {FileRead, Log}`."""

    def show(self, text):
        return re.sub(r"needs \{([^}]*)\}", r"needs \1", text)

    def read(self, text):
        errors = [(line, "expected a name, found `{`") for line in find(text, r"\bneeds\s*\{")]

        def signature(m):
            # In a parameter list, a comma ends the callback's own list.
            return m[1] + "{" + m[2].strip() + "}" + m[2][len(m[2].rstrip()):] + m[3]

        def change(p):
            p = re.sub(r"(\)[^(){}\n]*\bneeds )(\w+(?:, *\w+)*\s*)(\{)", signature, p)
            return p
        return code_only(text, change), errors


class DotCalls(Variant):
    """`pixels.read(...)` for `pixels#read(...)`."""

    def show(self, text):
        return re.sub(r"\b([A-Za-z_]\w*)#([A-Za-z_]\w*)", r"\1.\2", text)

    def read(self, text):
        errors = [(line, "expected the end of the line, found `#`") for line in find(text, r"\w#\w")]
        aliases = {m[2] or m[1].split("::")[-1] for m in re.finditer(r"(?m)^import ([\w:]+)(?: as (\w+))?", text)}
        locals_ = set(re.findall(r"\blet (\w+)", text)) | set(re.findall(r"[(,]\s*(\w+):(?!:)", text))

        def change(p):
            p = re.sub(r"(?<![\w.\])])([A-Za-z_]\w*)\.([A-Za-z_]\w*)(?=\()", r"\1#\2", p)
            return re.sub(r"(?<![\w.\])])([A-Za-z_]\w*)\.([A-Za-z_]\w*)",
                          lambda m: f"{m[1]}#{m[2]}" if m[1] in aliases - locals_ else m[0], p)
        text = re.sub(r"(?m)^///.*", lambda m: re.sub(r"\b(\w+)\.(\w+)\(", r"\1#\2(", m[0]), text)
        return code_only(text, change), errors


class NoMarks(Variant):
    """Calls without `&` and `&mut`: the parameter decides."""

    flags = ("--implicit-borrows",)
    reference_edits = [
        ("The caller writes the same mark: `f(x)`, `f(&x)`, `f(&mut x)`. Write it again when passing a `&` "
         "parameter on: `g(&x)`.", "The caller writes `f(x)` for all three."),
        ("`&` and `&mut` appear only on parameters and arguments, never in `let`, fields or results.",
         "`&` and `&mut` appear only on parameters, never on arguments or in `let`, fields or results."),
        ("One call cannot take `&mut x` and also borrow or move `x` in another argument.",
         "One call cannot change `x` through a `&mut` parameter and also borrow or move `x` in another argument."),
        ("`Array#push(&mut xs, item)`, `Array#pop(&mut xs)`", "`Array#push(xs, item)`, `Array#pop(xs)`"),
        ("`Array#length(&xs)`", "`Array#length(xs)`"),
        ("`text#length(&s) -> Int`, `text#byteAt(&s, index) -> Int`", "`text#length(s) -> Int`, `text#byteAt(s, index) -> Int`"),
        ("`text#lines(&s) ->", "`text#lines(s) ->"),
    ]

    def prepare(self, files):
        return {name: strip_marks(text) for name, text in files.items()}


def strip_marks(text):
    """Removes borrow marks outside signatures, also in documented examples."""
    text = re.sub(r"(?m)^///.*", lambda m: re.sub(r"&(mut )?", "", m[0]), text)
    out, signature = [], False
    toks = tokens(text)
    for i, tok in enumerate(toks):
        if tok == "fn" and not signature:
            signature = True
        elif tok == "{" and signature and not out_is_needs(out):
            signature = False
        if tok == "&" and not signature:
            continue
        if tok == "mut" and not signature:
            continue
        if tok.isspace() and not signature and i >= 2 and toks[i - 1] == "mut":
            continue
        out.append(tok)
    return "".join(out)


def out_is_needs(out):
    words = [t for t in out[-3:] if not t.isspace()]
    return bool(words) and words[-1] == "needs"


class Named(Variant):
    """Every call with two or more arguments names all of them."""

    flags = ("--labels=all",)
    reference_edits = [
        ("Arguments go by position, then by name: `grow(size, by: 2)`.",
         "A call with two or more arguments names each: `grow(size: size, by: 2)`. A call with one, a call to a "
         "callback, and `Array#` calls name none."),
        ("`text#byteAt(&s, index) -> Int`, `text#join(first, second) -> String`",
         "`text#byteAt(text: &s, index: i) -> Int`, `text#join(first: a, second: b) -> String`"),
    ]

    def prepare(self, files):
        params = {name.split("/")[-1][:-3]: signatures(text) for name, text in files.items()}
        params["text"] = {"byteAt": ["text", "index"], "join": ["first", "second"]}
        params["files"] = params.get("files") or {"write": ["name", "text"]}
        examples = [("(pixels::Size(width: 8, height: 8), red", "(size: pixels::Size(width: 8, height: 8), red"),
                    ("(&mut steps, &mut tiles)", "(history: &mut steps, tiles: &mut tiles)")]
        out = {}
        for name, text in files.items():
            text = label(text, name.split("/")[-1][:-3], params)
            for old, new in examples:
                text = re.sub(rf"(?m)^(///.*){re.escape(old)}", lambda m: m[1] + new, text)
            out[name] = text
        return out


def signatures(text):
    return {m[1]: re.findall(r"(?:^|, )(\w+): ", re.sub(r"fn\([^)]*\)", "f", m[2]))
            for m in re.finditer(r"(?m)^(?:export )?fn (\w+)\((.*)\)(?: ->| needs| \{)", text)}


# In `change-pixels`, code still written for the old interface names its parameters.
OLD_PIXELS = {"read": ["image", "x", "y", "channel"], "write": ["image", "x", "y", "channel", "value"]}


def label(text, own, params):
    """Adds parameter names to positional arguments of calls with two or more."""
    toks = tokens(text)
    insert = {}
    stack, before = [], []
    solid = [i for i, t in enumerate(toks) if not t.isspace() and not t.startswith("//")]
    at = {i: n for n, i in enumerate(solid)}
    get = lambda n: toks[solid[n]] if 0 <= n < len(solid) else ""
    for i in solid:
        n, tok = at[i], toks[i]
        if tok in "([{":
            call = None
            if tok == "(" and re.match(r"[A-Za-z_]", get(n - 1)) and get(n - 2) != "fn":
                module = get(n - 3) if get(n - 2) == "#" else own
                if get(n - 2) != "::":
                    call = params.get(module, {}).get(get(n - 1))
            stack.append((call, [i]))
        elif tok == "," and stack:
            stack[-1][1].append(i)
        elif tok in ")]}" and stack:
            call, starts = stack.pop()
            name = get(at[starts[0]] - 1)
            args = [s for s in starts if get(at[s] + 1) not in (")",)]
            if call and len(args) > len(call):
                call = OLD_PIXELS[name]
            if call and len(args) > 1:
                for slot, s in enumerate(args):
                    if get(at[s] + 2) != ":":
                        insert[solid[at[s] + 1]] = call[slot] + ": "
    return "".join(insert.get(i, "") + t for i, t in enumerate(toks))


class Positional(Variant):
    """Function calls never name an argument. Constructors still name fields."""

    flags = ("--labels=none",)
    reference_edits = [("Arguments go by position, then by name: `grow(size, by: 2)`.",
                        "Arguments go by position, without names: `grow(size, 2)`.")]

    # Naming an argument also skips defaults before it, so those must be written out.
    names = [("height: height), alpha: 0)", "height: height), 0, 0, 0, 0)"), ("(size, alpha: 0)", "(size, 0, 0, 0, 0)"), (", red: 255)", ", 255)"), ("(limit: 10)", "(10)"),
             ("(size, gap: 2)", "(size, 2)")]

    def prepare(self, files):
        out = {}
        for name, text in files.items():
            for old, new in self.names:
                text = text.replace(old, new)
            out[name] = text
        return out


class NoModuleLine(Variant):
    """Interfaces without their first line, `module a::b`, which sources do not have."""

    def show(self, text):
        return re.sub(r"\Amodule [\w:]+\n+", "", text)


class Bare(Variant):
    """Messages give the line and code only, to see what their words are worth."""

    bare = True


VARIANTS = {
    "current": Variant, "pub": Pub, "private-fields": PrivateFields, "short-needs": ShortNeeds, "dot-calls": DotCalls,
    "no-marks": NoMarks, "named": Named, "positional": Positional, "no-module-line": NoModuleLine, "bare-errors": Bare,
}
