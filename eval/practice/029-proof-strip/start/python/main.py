"""Find readings on a proof strip without splitting a piece of type."""

import string


ACCENTS = {
    "\u0301": ("aeiouAEIOU", "áéíóúÁÉÍÓÚ"),
    "\u0308": ("aeiouAEIOU", "äëïöüÄËÏÖÜ"),
}
LETTERS = string.ascii_letters + "æÆœŒßẞ" + "".join(
    forms for _, forms in ACCENTS.values()
)


def read(text, pattern=False):
    """Return one value per piece together with its original span."""
    pieces = []
    pos = 0
    while pos < len(text):
        start = pos
        letter = text[pos]
        pos += 1
        if letter in " -":
            continue
        if letter == "?" and pattern:
            pieces.append((letter, start, pos))
            continue
        if letter not in LETTERS:
            return None
        if pos < len(text) and text[pos] in ACCENTS:
            bases, forms = ACCENTS[text[pos]]
            if letter not in bases:
                return None
            letter = forms[bases.index(letter)]
            pos += 1
        pieces.append((letter.lower(), start, pos))
    return pieces


def matches(row, pattern, start):
    """Compare one piece of type at a time."""
    end = start + len(pattern)
    if end > len(row):
        return None
    for actual, wanted in zip(row[start:end], pattern):
        if wanted[0] != "?" and actual[0] != wanted[0]:
            return None
    return row[end - 1][2]


def highlights(text, pattern):
    row = read(text)
    if row is None:
        return "damaged"
    spans = []
    for i, (_, start, _) in enumerate(row):
        end = matches(row, pattern, i)
        if end is not None:
            spans.append([start, end])
    return spans


def solve(value):
    """Validate the reading first, then report each strip independently."""
    pattern = read(value["reading"], pattern=True)
    if pattern is None:
        return "invalid"
    if not pattern:
        return "empty"
    return [highlights(text, pattern) for text in value["strips"]]
