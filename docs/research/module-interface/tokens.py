"""Counts tokens for the five sample modules: full source against interface.

Usage: python3 tokens.py NAME [tokenizer.json]
NAME alone is a tiktoken encoding (set TIKTOKEN_CACHE_DIR to stay offline).
With a file, NAME is only the label and the file is read by Hugging Face `tokenizers`.
Run `module-interface check samples --fresh` first.
"""
import os, re, sys

name = sys.argv[1]
if len(sys.argv) > 2:
    from tokenizers import Tokenizer
    model = Tokenizer.from_file(sys.argv[2])
    count = lambda text: len(model.encode(text, add_special_tokens=False).ids)
else:
    import tiktoken
    model = tiktoken.get_encoding(name)
    count = lambda text: len(model.encode(text))

here = os.path.dirname(os.path.abspath(__file__))
modules = ["pixels", "palette", "dither", "history", "palette_files"]
source = {m: open(f"{here}/samples/src/ditherette/{m}.sg").read() for m in modules}
interface = {m: open(f"{here}/samples/out/ditherette.{m}.sgi").read() for m in modules}

no_docs = lambda t: re.sub(r"\n\n+", "\n\n", re.sub(r"(?m)^ *///.*\n", "", t))
bare = lambda t: re.sub(r"\n\n+", "\n\n", re.sub(r"(?m)^ *//.*\n", "", t))

print(f"### {name}\n\n| Module | Source | Interface | Share | Without docs |\n| --- | ---: | ---: | ---: | ---: |")
total = [0, 0, 0]
for m in modules:
    row = [count(source[m]), count(interface[m]), count(no_docs(interface[m]))]
    total = [a + b for a, b in zip(total, row)]
    print(f"| `{m}` | {row[0]} | {row[1]} | {row[1] / row[0]:.0%} | {row[2]} |")
print(f"| **All five** | {total[0]} | {total[1]} | {total[1] / total[0]:.0%} | {total[2]} |")
stripped = sum(count(bare(t)) for t in source.values())
print(f"\nSource without any comments: {stripped}. Interface without docs is {total[2] / stripped:.0%} of it.\n")

# What each kind of fact costs, by removing it from the full interface text.
cuts = {
    "doc comments": no_docs,
    "documented examples": lambda t: re.sub(r"(?ms)^/// ```\n.*?^/// ```\n", "", t),
    "`needs` clauses": lambda t: re.sub(r" needs (\{[^}]*\}|\w+)", "", t),
    "default values, leaving `= _`": lambda t: re.sub(r'(?m)^(?! *///)(.*)$', lambda l: re.sub(r'= ("[^"]*"|-?\w+)', "= _", l[0]), t),
    "`import` lines": lambda t: re.sub(r"(?m)^import .*\n", "", t),
    "parameter names": lambda t: re.sub(r"(?m)^fn .*$", lambda l: re.sub(r"\b\w+: ", "", l[0]), t),
}
print("| Removed | Tokens saved | Share of interface |\n| --- | ---: | ---: |")
for label, cut in cuts.items():
    saved = total[1] - sum(count(cut(t)) for t in interface.values())
    print(f"| {label} | {saved} | {saved / total[1]:.0%} |")
