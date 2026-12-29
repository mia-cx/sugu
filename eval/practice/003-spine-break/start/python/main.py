"""Lay out a spine label on one or two lines."""


def decode(title):
    """Strip the control marks and remember possible line endings."""
    letters = []
    cuts = []
    offset = 0
    escape = False
    for place, char in enumerate(title, 1):
        if escape:
            if char not in ("|", "\\"):
                return {"escape": place - 1}
            letters.append(char)
            offset += len(char.encode())
            escape = False
        elif char == "\\":
            escape = True
        elif char == "|":
            cuts.append(offset)
        else:
            letters.append(char)
            offset += len(char.encode())
    if escape:
        return {"escape": len(title)}
    return "".join(letters), cuts


def solve(value):
    """Return the printable lines or the first label error."""
    decoded = decode(value["title"])
    if isinstance(decoded, dict):
        return decoded
    text, cuts = decoded
    width = value["width"]
    if len(text) <= width:
        return [text]
    for cut in reversed(cuts):
        if cut <= width and len(text) - cut <= width:
            return [text[:cut], text[cut:]]
    return {"overflow": True}
