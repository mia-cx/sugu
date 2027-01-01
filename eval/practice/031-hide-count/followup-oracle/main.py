"""Summarise the latest returns from the bird hides."""


def observations(cards):
    """Keep the most recent usable card for each hide and species."""
    latest = {}
    for hide, bird, revision, count in cards:
        if count < -1:
            continue
        key = (hide, bird)
        if key not in latest or revision >= latest[key][0]:
            latest[key] = (revision, count)
    for (hide, bird), (_, count) in latest.items():
        if count != -1:
            yield hide, bird, count


def hide_report(cards):
    totals = {}
    for hide, _, count in observations(cards):
        birds, species = totals.get(hide, (0, 0))
        totals[hide] = birds + count, species + (count > 0)
    return [[hide, *totals[hide]] for hide in sorted(totals)]


def bird_report(cards):
    sightings = {}
    for hide, bird, count in observations(cards):
        sightings.setdefault(bird, []).append((count, hide))
    rows = []
    for bird, records in sorted(sightings.items()):
        peak = max(count for count, _ in records)
        tied = sorted(hide for count, hide in records if count == peak)
        rows.append([bird, peak, tied])
    return rows


def solve(value):
    """Make both reports from the same bundle of cards."""
    names = value.get("aliases", {})
    cards = [
        (hide, names.get(bird, bird), revision, count)
        for hide, bird, revision, count in value["cards"]
    ]
    return {
        "hides": hide_report(cards),
        "birds": bird_report(cards),
        "bad": [i for i, card in enumerate(cards, 1) if card[3] < -1],
    }
