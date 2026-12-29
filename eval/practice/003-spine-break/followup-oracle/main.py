"""Lay out a spine label on one or two lines."""


def decode(title):
    """Strip the control marks and remember possible line endings."""
    letters = []
    cuts = []
    escape = False
    for place, char in enumerate(title, 1):
        if escape:
            if char not in ("|", "~", "\\"):
                return {"escape": place - 1}
            letters.append(char)
            escape = False
        elif char == "\\":
            escape = True
        elif char in "|~":
            cuts.append((len(letters), "-" if char == "~" else ""))
        else:
            letters.append(char)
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
    for cut, suffix in reversed(cuts):
        if cut + len(suffix) <= width and len(text) - cut <= width:
            return [text[:cut] + suffix, text[cut:]]
    return {"overflow": True}
