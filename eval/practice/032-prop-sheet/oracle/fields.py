"""The text of one field: parts, escapes and folded lines."""

WIDTH = 30
ESCAPES = {"\\": "\\\\", ";": "\\;", "\n": "\\n"}
MEANINGS = {code[1]: char for char, code in ESCAPES.items()}


def split_parts(text):
    """Split at the bare semicolons and resolve the escapes."""
    parts = [""]
    position = 0
    while position < len(text):
        char = text[position]
        position += 1
        if char == ";":
            parts.append("")
            continue
        if char == "\\" and text[position:position + 1] in MEANINGS:
            char = MEANINGS[text[position]]
            position += 1
        parts[-1] += char
    return parts


def join_parts(parts):
    return ";".join("".join(ESCAPES.get(char, char) for char in part) for part in parts)


def fold(text):
    """Break a field into lines. All but the first begin with a space."""
    lines = [text[:WIDTH]]
    for start in range(WIDTH, len(text), WIDTH - 1):
        lines.append(" " + text[start:start + WIDTH - 1])
    return lines


def unfold(lines):
    return lines[0] + "".join(line[1:] for line in lines[1:])
