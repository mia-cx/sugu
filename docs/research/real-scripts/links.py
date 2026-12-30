from pathlib import Path
import os
import re
import sys


def visit(folder):
    for path in sorted(folder.iterdir()):
        if path.is_symlink():
            continue
        if path.is_dir() and path.name not in {".git", "target", "node_modules"}:
            known.add(str(path))
            visit(path)
        elif path.is_file():
            known.add(str(path))
            if path.name.endswith(".md"):
                scan(path)


def scan(path):
    fenced = False
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.startswith("```"):
            fenced = not fenced
            continue
        if fenced:
            continue
        if re.match(r"^#{1,6} ", line):
            title = line.partition(" ")[2].strip()
            slug = re.sub("[^a-zA-Z0-9 _-]", "", title).lower().replace(" ", "-")
            base = key = f"{path}#{slug}"
            n = 0
            while key in known:
                n += 1
                key = f"{base}-{n}"
            known.add(key)
        for target in re.findall(r"\]\(([^)]*)\)", line):
            if target.startswith("/") or ":" in target:
                continue
            name, _, fragment = target.partition("#")
            file = os.path.normpath(path.parent / name) if name else str(path)
            links.append((path, number, target, file + ("#" + fragment if fragment else "")))


known = {"."}
links = []
visit(Path("."))
status = 0
for path, number, target, key in links:
    if key not in known:
        print(f"{path}:{number}: {target}")
        status = 1
sys.exit(status)
