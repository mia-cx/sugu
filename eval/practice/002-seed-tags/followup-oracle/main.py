"""Read seed library tags, or say where each one goes wrong."""

import re

ESCAPE = re.compile(r"~(?:([;=~ ])|(n)|\{([0-9A-Fa-f]{1,6})\})")


class Problem(Exception):
    """A kind of problem and the place, (line, column), it is at."""


def read_characters(line, number, at):
    """Turn a line, from index `at` on, into (place, character, was it escaped)."""
    characters = []
    while at < len(line):
        if line[at] != "~":
            characters.append(((number, at + 1), line[at], False))
            at += 1
            continue
        found = ESCAPE.match(line, at)
        code = int(found[3], 16) if found and found[3] else 1
        if not found or code == 0 or code > 0x10FFFF or 0xD800 <= code <= 0xDFFF:
            characters.append(((number, at + 1), None, True))  # a bad escape, reported when reached
            at += 1
            continue
        characters.append(((number, at + 1), found[1] or (found[2] and "\n") or chr(code), True))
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
    for place, character, _ in characters:
        if character is None:
            raise Problem("bad escape", place)
    return "".join(character for _, character, _ in characters)


def read_tag(characters):
    tag = {}
    for field in split(characters, ";"):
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


def goes_on(line):
    """Whether the line ends in a `~` that isn't itself escaped."""
    return (len(line) - len(line.rstrip("~"))) % 2 == 1


def solve(tags):
    lines = tags.split("\n")
    results, number = [], 0
    while number < len(lines):
        start, line = number + 1, lines[number]
        number += 1
        if not line.strip(" "):
            continue
        characters, indent = [], 0
        while goes_on(line) and number < len(lines):
            characters += read_characters(line[:-1], number, indent)
            line = lines[number]
            indent = len(line) - len(line.lstrip(" "))
            number += 1
        characters += read_characters(line, number, indent)
        try:
            results.append({"line": start, "tag": read_tag(characters)})
        except Problem as problem:
            kind, (row, column) = problem.args
            results.append({"line": row, "problem": kind, "column": column})
    return results
