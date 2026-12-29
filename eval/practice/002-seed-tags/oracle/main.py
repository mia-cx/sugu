"""Read seed library tags, or say where each one goes wrong."""

import re

ESCAPE = re.compile(r"~(?:([;=~ ])|(n)|\{([0-9A-Fa-f]{1,6})\})")


class Problem(Exception):
    """A kind of problem and the column it is at."""


def read_characters(line):
    """Turn a line into (column, character, was it escaped)."""
    characters, at = [], 0
    while at < len(line):
        if line[at] != "~":
            characters.append((at + 1, line[at], False))
            at += 1
            continue
        found = ESCAPE.match(line, at)
        code = int(found[3], 16) if found and found[3] else 1
        if not found or code == 0 or code > 0x10FFFF or 0xD800 <= code <= 0xDFFF:
            characters.append((at + 1, None, True))  # a bad escape, reported when reached
            at += 1
            continue
        characters.append((at + 1, found[1] or (found[2] and "\n") or chr(code), True))
        at = found.end()
    return characters


def split(characters, mark, times=-1):
    parts = [[]]
    for item in characters:
        if item[1:] == (mark, False) and times != 0:
            parts.append([])
            times -= 1
        else:
            parts[-1].append(item)
    return parts


def trim(characters):
    kept = [i for i, (_, c, escaped) in enumerate(characters) if c != " " or escaped]
    return characters[kept[0]:kept[-1] + 1] if kept else []


def text(characters):
    for column, character, _ in characters:
        if character is None:
            raise Problem("bad escape", column)
    return "".join(character for _, character, _ in characters)


def read_tag(line):
    tag = {}
    for field in split(read_characters(line), ";"):
        field = trim(field)
        if not field:
            continue
        name, *value = split(field, "=", 1)
        start, first, _ = field[0]
        if not value and first is not None:
            raise Problem("no equals sign", start)
        if not name:
            raise Problem("no name", start)
        name = text(trim(name))
        if name in tag:
            raise Problem("name used twice", start)
        tag[name] = text(trim(value[0]))
    return tag


def solve(tags):
    results = []
    for number, line in enumerate(tags.split("\n"), 1):
        if not line.strip(" "):
            continue
        try:
            results.append({"line": number, "tag": read_tag(line)})
        except Problem as problem:
            kind, column = problem.args
            results.append({"line": number, "problem": kind, "column": column})
    return results
