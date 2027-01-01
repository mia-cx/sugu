"""Find readings on a proof strip without splitting a piece of type."""

import string


ACCENTS = {
    "\u0301": ("aeiouAEIOU", "áéíóúÁÉÍÓÚ"),
    "\u0308": ("aeiouAEIOU", "äëïöüÄËÏÖÜ"),
}
LETTERS = string.ascii_letters + "æÆœŒßẞ" + "".join(
    forms for _, forms in ACCENTS.values()
)
FOLDS = {"æ": "ae", "œ": "oe", "ß": "ss"}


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
        if letter in "?*" and pattern:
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


def expand(letter):
    return FOLDS.get(letter, letter)


def matches(row, pattern, start):
    """Consume whole pieces on the strip for each run of known letters."""
    index = start
    pending = ""
    for letter, _, _ in pattern:
        if letter == "?":
            if pending or index == len(row):
                return None
            index += 1
            continue
        for char in expand(letter):
            if not pending:
                if index == len(row):
                    return None
                pending = expand(row[index][0])
                index += 1
            if char != pending[0]:
                return None
            pending = pending[1:]
    if pending:
        return None
    return index


def highlights(text, pattern):
    row = read(text)
    if row is None:
        return "damaged"
    gap = next((i for i, piece in enumerate(pattern) if piece[0] == "*"), None)
    spans = []
    for i, (_, start, _) in enumerate(row):
        end = matches(row, pattern[:gap], i)
        if end is None:
            continue
        if gap is not None:
            for j in range(end, len(row) + 1):
                tail = matches(row, pattern[gap + 1:], j)
                if tail is not None:
                    end = tail
                    break
            else:
                continue
        spans.append([start, row[end - 1][2]])
    return spans


def solve(value):
    """Validate the reading first, then report each strip independently."""
    pattern = read(value["reading"], pattern=True)
    if pattern is None:
        return "invalid"
    if sum(letter == "*" for letter, _, _ in pattern) > 1:
        return "invalid"
    if not any(letter != "*" for letter, _, _ in pattern):
        return "empty"
    return [highlights(text, pattern) for text in value["strips"]]
