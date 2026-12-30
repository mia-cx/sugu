from pathlib import Path
import sys


def visit(folder):
    for path in sorted(folder.iterdir()):
        if path.is_symlink():
            continue
        if path.is_dir():
            visit(path)
            continue
        if not path.is_file() or not path.name.endswith(".sg"):
            continue
        source = path.read_bytes().decode()
        first, lf, rest = source.partition("\n")
        newline = "\r\n" if lf and first.endswith("\r") else "\n"
        prefix, body = (first + "\n", rest) if first.startswith("#!") else ("", source)
        if body == header or body.startswith((header + "\n", header + "\r\n")):
            continue
        if apply:
            path.write_bytes((prefix + header + newline + body).encode())
        print(path)


args = sys.argv[1:]
if not args or args[1:] not in ([], ["--apply"]):
    sys.exit("usage: headers.py TEXT [--apply]")
if not args[0].strip(" \t\r\n") or "\r" in args[0] or "\n" in args[0]:
    sys.exit("give one line of header text")
header = "// " + args[0]
apply = len(args) == 2
visit(Path("."))
